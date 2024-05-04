use async_trait::async_trait;
use musicbot_common::{
    BotError, LyricsData, LyricsProvider, SyncedLine,
};
use regex::Regex;
use tracing::instrument;

pub struct LyricsAggregator {
    genius: GeniusClient,
    lrclib: LrclibClient,
}

impl LyricsAggregator {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .expect("Failed to build HTTP client");
        Self {
            genius: GeniusClient::new(http.clone()),
            lrclib: LrclibClient::new(http),
        }
    }
}

#[async_trait]
impl LyricsProvider for LyricsAggregator {
    #[instrument(skip(self))]
    async fn fetch_lyrics(&self, title: &str, artist: &str) -> Result<Option<LyricsData>, BotError> {
        if let Ok(Some(synced)) = self.lrclib.fetch_synced(title, artist).await {
            return Ok(Some(LyricsData {
                plain: Some(synced.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")),
                synced: Some(synced),
                translated: None,
                language: "en".into(),
                source: "lrclib".into(),
                is_instrumental: false,
                is_explicit: false,
            }));
        }
        self.genius.fetch_lyrics(title, artist).await
    }

    #[instrument(skip(self))]
    async fn fetch_synced_lyrics(&self, title: &str, artist: &str) -> Result<Option<Vec<SyncedLine>>, BotError> {
        self.lrclib.fetch_synced(title, artist).await
    }

    #[instrument(skip(self, lyrics))]
    async fn translate_lyrics(&self, lyrics: &str, target_lang: &str) -> Result<String, BotError> {
        if target_lang.is_empty() || target_lang == "en" {
            return Ok(lyrics.to_string());
        }
        // Chunk to avoid URL length limits (MyMemory free API, no key required)
        const CHUNK_SIZE: usize = 450;
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| BotError::Metadata(format!("HTTP client build failed: {e}")))?;
        let mut out = String::new();
        let chars: Vec<char> = lyrics.chars().collect();
        for chunk in chars.chunks(CHUNK_SIZE) {
            let text: String = chunk.iter().collect();
            if text.trim().is_empty() {
                out.push_str(&text);
                continue;
            }
            let resp = client
                .get("https://api.mymemory.translated.net/get")
                .query(&[("q", text.as_str()), ("langpair", format!("en|{target_lang}").as_str())])
                .send()
                .await
                .map_err(|e| BotError::Metadata(format!("Translation request failed: {e}")))?;
            if !resp.status().is_success() {
                return Err(BotError::Metadata(format!("Translation API returned {}", resp.status())));
            }
            let body: serde_json::Value = resp.json().await
                .map_err(|e| BotError::Metadata(format!("Translation parse failed: {e}")))?;
            if let Some(translated) = body["responseData"]["translatedText"].as_str() {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(translated);
            } else if let Some(msg) = body["responseStatus"].as_str() {
                return Err(BotError::Metadata(format!("Translation failed: {msg}")));
            } else {
                return Err(BotError::Metadata("Translation response malformed".into()));
            }
        }
        Ok(out)
    }

    #[instrument(skip(self))]
    async fn detect_instrumental(&self, title: &str, artist: &str) -> Result<bool, BotError> {
        let lower_title = title.to_lowercase();
        let lower_artist = artist.to_lowercase();
        let instrumental_keywords = [
            "instrumental", "remix", "extended", "version", "mix",
            "karaoke", "backing track", "without vocals", "no vocals",
            "acoustic instrumental", "piano instrumental",
        ];
        for kw in &instrumental_keywords {
            if lower_title.contains(kw) || lower_artist.contains(kw) {
                return Ok(true);
            }
        }
        if let Ok(Some(data)) = self.fetch_lyrics(title, artist).await {
            if data.plain.as_ref().is_none_or(|l| l.trim().is_empty()) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

struct GeniusClient {
    http: reqwest::Client,
}

impl GeniusClient {
    fn new(http: reqwest::Client) -> Self {
        Self { http }
    }

    async fn fetch_lyrics(&self, title: &str, artist: &str) -> Result<Option<LyricsData>, BotError> {
        let search_query = format!("{} {}", artist, title);
        let resp = self.http
            .get("https://api.genius.com/search")
            .query(&[("q", &search_query)])
            .send()
            .await
            .map_err(|e| BotError::Metadata(format!("Genius search failed: {e}")))?;

        let body: serde_json::Value = resp.json().await?;
        let hit = body["response"]["hits"].as_array()
            .and_then(|hits| hits.first())
            .and_then(|h| h["result"].as_object());

        let api_path = hit.and_then(|r| r["api_path"].as_str());
        let path = match api_path {
            Some(p) => p.to_string(),
            None => return Ok(None),
        };

        let page_url = format!("https://genius.com{path}");
        let page_resp = self.http.get(&page_url)
            .header("User-Agent", "Mozilla/5.0")
            .send()
            .await
            .map_err(|e| BotError::Metadata(format!("Genius page fetch failed: {e}")))?;

        let html = page_resp.text().await?;
        let lyrics = Self::extract_lyrics_from_html(&html);

        Ok(lyrics.map(|l| LyricsData {
            plain: Some(l),
            synced: None,
            translated: None,
            language: "en".into(),
            source: "genius".into(),
            is_instrumental: false,
            is_explicit: false,
        }))
    }

    fn extract_lyrics_from_html(html: &str) -> Option<String> {
        let re = Regex::new(r#"data-lyrics-container="true">(.*?)</div>"#).ok()?;
        let lyrics: Vec<String> = re.captures_iter(html)
            .filter_map(|cap| cap.get(1))
            .map(|m| {
                let text = m.as_str();
                let text = regex::Regex::new(r"<[^>]+>").unwrap().replace_all(text, "");
                let text = text.replace("&amp;", "&").replace("&quot;", "\"");
                text.replace("<br/>", "\n").trim().to_string()
            })
            .filter(|l| !l.is_empty())
            .collect();

        if lyrics.is_empty() { None } else { Some(lyrics.join("\n\n")) }
    }
}

struct LrclibClient {
    http: reqwest::Client,
}

impl LrclibClient {
    fn new(http: reqwest::Client) -> Self {
        Self { http }
    }

    async fn fetch_synced(&self, title: &str, artist: &str) -> Result<Option<Vec<SyncedLine>>, BotError> {
        let resp = self.http
            .get("https://lrclib.net/api/get")
            .query(&[
                ("artist_name", artist),
                ("track_name", title),
            ])
            .send()
            .await
            .map_err(|e| BotError::Metadata(format!("LRCLib fetch failed: {e}")))?;

        if !resp.status().is_success() {
            return Ok(None);
        }

        let body: serde_json::Value = resp.json().await?;
        let synced = body["syncedLyrics"].as_str()
            .or_else(|| body["plainLyrics"].as_str());

        match synced {
            Some(text) if !text.is_empty() => Ok(Some(Self::parse_lrc(text))),
            _ => Ok(None),
        }
    }

    fn parse_lrc(lrc: &str) -> Vec<SyncedLine> {
        let re = Regex::new(r"\[(\d+):(\d+)\.(\d+)\](.*)").unwrap();
        lrc.lines().filter_map(|line| {
            re.captures(line).map(|cap| {
                let minutes: f64 = cap[1].parse().unwrap_or(0.0);
                let seconds: f64 = cap[2].parse().unwrap_or(0.0);
                let centis: f64 = cap[3].parse().unwrap_or(0.0);
                let text = cap[4].trim().to_string();
                let time_seconds = minutes * 60.0 + seconds + centis / 100.0;
                SyncedLine { time_seconds, text, duration: None }
            })
        }).collect()
    }
}

impl Default for LyricsAggregator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lrc_timestamps() {
        let parsed = LrclibClient::parse_lrc("[00:12.50]Hello from the other side\n[01:02.00]Line two");
        assert_eq!(parsed.len(), 2);
        assert!((parsed[0].time_seconds - 12.5).abs() < 0.01);
        assert_eq!(parsed[0].text, "Hello from the other side");
        assert!((parsed[1].time_seconds - 62.0).abs() < 0.01);
    }
}
