use std::time::Duration;

use async_trait::async_trait;
use musicbot_cache::Cache;
use musicbot_common::web::{parse_deezer_tracks, url_encode};
use musicbot_common::{BotError, TrackInfo, TrendEngine, TrendInfo, TrendingPlatform};
use reqwest::Client;
use serde_json::Value;

pub struct TrendService {
    cache: Cache,
    http: Client,
}

impl TrendService {
    pub fn new(cache: Cache) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent("MusicBot/1.0")
            .build()
            .unwrap_or_default();
        Self { cache, http }
    }

    async fn fetch_trends(&self, platform: TrendingPlatform, limit: u32) -> Result<Vec<TrendInfo>, BotError> {
        let lim = limit.clamp(1, 25);
        let cache_key = format!("trends:{:?}:{}", platform, lim);
        if let Ok(Some(raw)) = self.cache.get(&cache_key).await {
            if let Ok(cached) = serde_json::from_str::<Vec<TrendInfo>>(&raw) {
                if !cached.is_empty() {
                    return Ok(cached);
                }
            }
        }

        let endpoint = match platform {
            TrendingPlatform::Viral | TrendingPlatform::InstagramReels => {
                format!("https://api.deezer.com/chart/0/tracks?limit={}", lim)
            }
            TrendingPlatform::TikTok => format!("https://api.deezer.com/search?q=tiktok%20viral&limit={}", lim),
            TrendingPlatform::YouTubeShorts => format!("https://api.deezer.com/search?q=shorts%20hits&limit={}", lim),
            TrendingPlatform::AnimeEdits => format!("https://api.deezer.com/search?q=anime%20opening&limit={}", lim),
            TrendingPlatform::Phonk => format!("https://api.deezer.com/search?q=phonk%20drift&limit={}", lim),
            TrendingPlatform::Meme => format!("https://api.deezer.com/search?q=viral%20remix&limit={}", lim),
        };

        let resp = self.http.get(&endpoint).send().await?;
        if !resp.status().is_success() {
            return Err(BotError::Metadata(format!("Trending API status {}", resp.status())));
        }

        let payload: Value = resp.json().await?;
        let mut trends = wrap_deezer_trends(&payload, &platform, lim);
        if trends.is_empty() && !matches!(platform, TrendingPlatform::Viral) {
            if let Ok(r2) = self.http.get(format!("https://api.deezer.com/chart/0/tracks?limit={}", lim)).send().await {
                if let Ok(v2) = r2.json::<Value>().await {
                    trends = wrap_deezer_trends(&v2, &platform, lim);
                }
            }
        }

        if !trends.is_empty() {
            if let Ok(serialized) = serde_json::to_string(&trends) {
                let _ = self.cache.set_ex(&cache_key, &serialized, 1800).await;
            }
        }
        Ok(trends)
    }
}

fn wrap_deezer_trends(payload: &Value, platform: &TrendingPlatform, limit: u32) -> Vec<TrendInfo> {
    parse_deezer_tracks(payload)
        .into_iter()
        .take(limit as usize)
        .enumerate()
        .map(|(i, track)| {
            let url = track.links.deezer.clone();
            TrendInfo {
                track,
                platform: platform.clone(),
                trend_score: (0.98 - (i as f64) * 0.025).max(0.1),
                description: format!("#{} on {:?} Chart", i + 1, platform),
                url,
            }
        })
        .collect()
}

#[async_trait]
impl TrendEngine for TrendService {
    async fn get_trending_now(&self, platform: &TrendingPlatform, limit: u32) -> Result<Vec<TrendInfo>, BotError> {
        self.fetch_trends(platform.clone(), limit).await
    }

    async fn where_heard_it(&self, track: &TrackInfo) -> Result<Vec<TrendInfo>, BotError> {
        let q = format!("{} {}", track.artist, track.title);
        let url = format!("https://api.deezer.com/search/playlist?q={}&limit=5", url_encode(q.trim()));
        let payload: Value = self.http.get(&url).send().await?.json().await?;
        let out = payload
            .get("data")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                let name = item.get("title").and_then(Value::as_str).filter(|s| !s.is_empty())?;
                Some(TrendInfo {
                    track: track.clone(),
                    platform: TrendingPlatform::Viral,
                    trend_score: (0.9 - (i as f64) * 0.1).max(0.2),
                    description: format!("Featured in playlist: {}", name),
                    url: item.get("link").and_then(Value::as_str).map(str::to_string),
                })
            })
            .collect();
        Ok(out)
    }

    async fn get_viral_tracks(&self, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        Ok(self.fetch_trends(TrendingPlatform::Viral, limit).await?.into_iter().map(|t| t.track).collect())
    }

    async fn get_tiktok_trending(&self, limit: u32) -> Result<Vec<TrendInfo>, BotError> {
        self.fetch_trends(TrendingPlatform::TikTok, limit).await
    }

    async fn get_anime_edit_trends(&self, limit: u32) -> Result<Vec<TrendInfo>, BotError> {
        self.fetch_trends(TrendingPlatform::AnimeEdits, limit).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_deezer_chart_payload() {
        let sample = json!({
            "data": [{
                "title": "Blinding Lights",
                "duration": 200,
                "link": "https://www.deezer.com/track/999",
                "artist": { "name": "The Weeknd" },
                "album": { "title": "After Hours", "cover_big": "https://example.com/c.jpg" }
            }]
        });
        let list = wrap_deezer_trends(&sample, &TrendingPlatform::Viral, 5);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].track.title, "Blinding Lights");
        assert_eq!(list[0].track.artist, "The Weeknd");
    }
}
