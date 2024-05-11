use std::time::{Duration, SystemTime, UNIX_EPOCH};

use musicbot_common::web::{
    parse_deezer_tracks, parse_itunes_tracks, resolve_redirect_url, resolve_track_url, url_encode,
    BROWSER_UA,
};
use musicbot_common::{BotError, StreamingLinks, TrackInfo};
use reqwest::Client;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::shazam_algo::{extract_pcm_16k_mono, make_segment_signatures};

pub struct ShazamClient {
    http: Client,
    rapidapi_key: Option<String>,
    rapidapi_host: Option<String>,
}

impl ShazamClient {
    pub fn new(
        _api_key: Option<String>,
        rapidapi_key: Option<String>,
        rapidapi_host: Option<String>,
    ) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent(BROWSER_UA)
            .build()
            .unwrap_or_default();

        Self {
            http,
            rapidapi_key: rapidapi_key.filter(|s| !s.trim().is_empty()),
            rapidapi_host: rapidapi_host.filter(|s| !s.trim().is_empty()),
        }
    }

    pub async fn recognize(&self, audio_data: &[u8]) -> Result<TrackInfo, BotError> {
        let pcm = extract_pcm_16k_mono(audio_data).await?;
        self.recognize_pcm(&pcm).await
    }

    pub async fn recognize_pcm(&self, pcm_16k_mono: &[i16]) -> Result<TrackInfo, BotError> {
        let sigs = make_segment_signatures(pcm_16k_mono);
        if sigs.is_empty() {
            return Err(BotError::Recognition("Audio clip too short or silent to fingerprint".into()));
        }

        for sig in &sigs {
            let uri = sig.encode_to_uri();
            let sample_ms = sig.sample_ms();
            for country in ["US", "GB"] {
                match self.send_amp_recognize(&uri, sample_ms, country).await {
                    Ok(Some(track)) => return Ok(track),
                    Ok(None) => continue,
                    Err(true) => tokio::time::sleep(Duration::from_millis(1200)).await,
                    Err(false) => break,
                }
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }

        if let Some(key) = &self.rapidapi_key {
            let pcm_bytes: Vec<u8> = pcm_16k_mono.iter().flat_map(|s| s.to_le_bytes()).collect();
            if let Ok(track) = self.recognize_via_rapidapi(&pcm_bytes, key).await {
                return Ok(track);
            }
        }

        Err(BotError::Recognition("No matching track found via Shazam".into()))
    }

    async fn send_amp_recognize(
        &self,
        uri: &str,
        sample_ms: u32,
        country: &str,
    ) -> Result<Option<TrackInfo>, bool> {
        let uuid1 = Uuid::new_v4().to_string().to_uppercase();
        let uuid2 = Uuid::new_v4().to_string().to_uppercase();
        let url = format!(
            "https://amp.shazam.com/discovery/v5/en-US/{}/iphone/-/tag/{}/{}?sync=true&webv3=true&sampling=true&connected=&shazamapiversion=v3&sharehub=true&hubv5minorversion=v5.1&hidelb=true&video=v3",
            country, uuid1, uuid2
        );
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let payload = json!({
            "timezone": "Europe/Moscow",
            "signature": { "uri": uri, "samplems": sample_ms },
            "timestamp": timestamp,
            "context": {},
            "geolocation": {},
        });

        let resp = self
            .http
            .post(&url)
            .header("X-Shazam-Platform", "IPHONE")
            .header("X-Shazam-AppVersion", "14.1.0")
            .header("Accept", "*/*")
            .header("Accept-Language", "en-US")
            .json(&payload)
            .send()
            .await
            .map_err(|_| false)?;

        if resp.status().as_u16() == 429 {
            return Err(true);
        }
        if !resp.status().is_success() {
            return Err(false);
        }

        let body: Value = resp.json().await.map_err(|_| false)?;
        Ok(parse_shazam_amp_response(&body))
    }

    async fn recognize_via_rapidapi(&self, raw_pcm: &[u8], api_key: &str) -> Result<TrackInfo, BotError> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let host = self.rapidapi_host.as_deref().unwrap_or("shazam.p.rapidapi.com");
        let resp = self
            .http
            .post(format!("https://{}/songs/v2/detect", host))
            .header("X-RapidAPI-Key", api_key)
            .header("X-RapidAPI-Host", host)
            .header("Content-Type", "text/plain")
            .body(STANDARD.encode(raw_pcm))
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(BotError::Recognition(format!("RapidAPI status {}", resp.status())));
        }
        let v: Value = resp.json().await?;
        parse_shazam_amp_response(&v).ok_or_else(|| BotError::Recognition("No match".into()))
    }

    pub async fn search(&self, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let lim = limit.clamp(1, 25);

        if let Ok(resp) = self.http.get(format!("https://api.deezer.com/search?q={}&limit={}", url_encode(trimmed), lim)).send().await {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    let tracks = parse_deezer_tracks(&v);
                    if !tracks.is_empty() {
                        return Ok(tracks);
                    }
                }
            }
        }

        if let Ok(resp) = self.http.get(format!("https://itunes.apple.com/search?term={}&media=music&limit={}", url_encode(trimmed), lim)).send().await {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<Value>().await {
                    let tracks = parse_itunes_tracks(&v);
                    if !tracks.is_empty() {
                        return Ok(tracks);
                    }
                }
            }
        }

        if let Some(key) = &self.rapidapi_key {
            let host = self.rapidapi_host.as_deref().unwrap_or("shazam.p.rapidapi.com");
            let url = format!("https://{}/search?term={}&locale=en-US&offset=0&limit={}", host, url_encode(trimmed), lim);
            let resp = self.http.get(&url).header("X-RapidAPI-Key", key).header("X-RapidAPI-Host", host).send().await?;
            if resp.status().is_success() {
                let body: Value = resp.json().await?;
                if let Some(hits) = body.pointer("/tracks/hits").and_then(Value::as_array) {
                    return Ok(hits.iter().filter_map(|h| h.get("track").and_then(parse_shazam_track_object)).collect());
                }
            }
        }

        Ok(Vec::new())
    }

    pub async fn recognize_url(&self, raw_url: &str) -> Result<TrackInfo, BotError> {
        resolve_track_url(&self.http, raw_url)
            .await
            .map_err(|e| BotError::Recognition(e.to_string()))
    }

    pub async fn resolve_redirect_url(&self, raw_url: &str) -> String {
        resolve_redirect_url(&self.http, raw_url).await
    }
}

fn parse_shazam_amp_response(body: &Value) -> Option<TrackInfo> {
    let matches = body.get("matches").and_then(Value::as_array);
    let track = matches
        .and_then(|m| m.first())
        .and_then(|best| best.get("track"))
        .or_else(|| body.get("track"))
        .or_else(|| matches.and_then(|m| m.first()))?;
    parse_shazam_track_object(track)
}

fn parse_shazam_track_object(track: &Value) -> Option<TrackInfo> {
    let title = track.get("title").or_else(|| track.get("heading")).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())?;
    let artist = track.get("subtitle").or_else(|| track.get("artist")).and_then(Value::as_str).unwrap_or("Unknown Artist").trim();
    let cover = track.pointer("/images/coverarthq").or_else(|| track.pointer("/images/coverart")).or_else(|| track.pointer("/images/background")).and_then(Value::as_str).map(str::to_string);
    let mut album = None;
    let mut release_date = None;
    let mut label = None;

    if let Some(sections) = track.get("sections").and_then(Value::as_array) {
        for sec in sections {
            if let Some(meta) = sec.get("metadata").and_then(Value::as_array) {
                for m in meta {
                    let k = m.get("title").and_then(Value::as_str).unwrap_or("");
                    let v = m.get("text").and_then(Value::as_str).unwrap_or("");
                    match k {
                        "Album" if !v.is_empty() => album = Some(v.to_string()),
                        "Released" if !v.is_empty() => release_date = Some(v.to_string()),
                        "Label" if !v.is_empty() => label = Some(v.to_string()),
                        _ => {}
                    }
                }
            }
        }
    }

    Some(TrackInfo {
        title: title.to_string(),
        artist: artist.to_string(),
        album,
        genre: track.pointer("/genres/primary").and_then(Value::as_str).map(str::to_string),
        label,
        release_date,
        duration_seconds: None,
        cover_art_url: cover,
        links: StreamingLinks {
            shazam: track.get("url").and_then(Value::as_str).map(str::to_string),
            spotify: None,
            apple_music: None,
            youtube: None,
            deezer: None,
        },
        raw: Some(track.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_shazam_amp_response_json() {
        let sample = json!({
            "matches": [{
                "track": {
                    "title": "Hello",
                    "subtitle": "Adele",
                    "url": "https://www.shazam.com/track/12345",
                    "images": { "coverart": "https://example.com/cover.jpg" },
                    "genres": { "primary": "Pop" },
                    "sections": [{ "metadata": [{ "title": "Album", "text": "25" }, { "title": "Released", "text": "2015" }] }]
                }
            }]
        });
        let track = parse_shazam_amp_response(&sample).unwrap();
        assert_eq!(track.title, "Hello");
        assert_eq!(track.artist, "Adele");
        assert_eq!(track.album.as_deref(), Some("25"));
    }
}
