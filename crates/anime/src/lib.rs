use std::time::Duration;

use async_trait::async_trait;
use musicbot_common::web::{empty_links, parse_itunes_tracks, url_encode};
use musicbot_common::{AnimeGenre, AnimeRecognizer, AnimeTrack, BotError, TrackInfo};
use musicbot_recommendation::RecommendationService;
use reqwest::Client;
use serde_json::Value;

pub struct AnimeService {
    recommendations: RecommendationService,
    http: Client,
}

impl AnimeService {
    pub fn new(recommendations: RecommendationService) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent("MusicBot/1.0")
            .build()
            .unwrap_or_default();
        Self {
            recommendations,
            http,
        }
    }

    async fn search_itunes_anime(&self, query: &str, limit: u32) -> Result<Vec<AnimeTrack>, BotError> {
        let url = format!(
            "https://itunes.apple.com/search?term={}&media=music&limit={}",
            url_encode(query),
            limit.clamp(1, 25)
        );
        let resp = self.http.get(&url).send().await?;
        if !resp.status().is_success() {
            return Err(BotError::Metadata(format!(
                "iTunes anime search status {}",
                resp.status()
            )));
        }
        let body: Value = resp.json().await?;
        Ok(parse_itunes_tracks(&body)
            .into_iter()
            .map(|track| {
                let low = track.title.to_lowercase();
                let song_type = if low.contains("ending") {
                    AnimeGenre::Ending
                } else if low.contains("ost") || low.contains("theme") {
                    AnimeGenre::Soundtrack
                } else {
                    AnimeGenre::Opening
                };
                let anime_title = track.album.clone().unwrap_or_else(|| query.to_string());
                AnimeTrack {
                    track,
                    anime_title,
                    song_type,
                    episode_range: None,
                    studio: None,
                    year: None,
                }
            })
            .collect())
    }

    async fn fetch_jikan_top_themes(&self, limit: u32) -> Result<Vec<AnimeTrack>, BotError> {
        let url = format!("https://api.jikan.moe/v4/top/anime?limit={}", limit.clamp(1, 10));
        let resp = self.http.get(&url).send().await?;
        if !resp.status().is_success() {
            return self.search_itunes_anime("anime opening", limit).await;
        }
        let body: Value = resp.json().await?;
        let mut results = Vec::new();
        if let Some(items) = body.get("data").and_then(Value::as_array) {
            for item in items.iter().take(limit as usize) {
                let anime_title = item
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let mal_id = item.get("mal_id").and_then(Value::as_u64);
                let year = item.get("year").and_then(Value::as_u64).map(|y| y as u32);
                let studio = item
                    .get("studios")
                    .and_then(Value::as_array)
                    .and_then(|s| s.first())
                    .and_then(|s| s.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let cover = item
                    .pointer("/images/jpg/image_url")
                    .and_then(Value::as_str)
                    .map(str::to_string);

                if anime_title.is_empty() {
                    continue;
                }

                if let Some(id) = mal_id {
                    let t_url = format!("https://api.jikan.moe/v4/anime/{}/themes", id);
                    if let Ok(tr) = self.http.get(&t_url).send().await {
                        if let Ok(tv) = tr.json::<Value>().await {
                            if let Some(op_str) = tv
                                .pointer("/data/openings")
                                .and_then(Value::as_array)
                                .and_then(|a| a.first())
                                .and_then(Value::as_str)
                            {
                                let (title, artist) = parse_jikan_theme_entry(op_str);
                                results.push(AnimeTrack {
                                    track: TrackInfo {
                                        title,
                                        artist,
                                        album: Some(format!("{} (OST)", anime_title)),
                                        genre: Some("Anime".into()),
                                        label: studio.clone(),
                                        release_date: year.map(|y| y.to_string()),
                                        duration_seconds: None,
                                        cover_art_url: cover.clone(),
                                        links: empty_links(),
                                        raw: Some(item.clone()),
                                    },
                                    anime_title: anime_title.to_string(),
                                    song_type: AnimeGenre::Opening,
                                    episode_range: None,
                                    studio,
                                    year,
                                });
                            }
                        }
                    }
                }
            }
        }

        if results.is_empty() {
            return self.search_itunes_anime("anime opening", limit).await;
        }
        Ok(results)
    }
}

pub fn parse_jikan_theme_entry(raw: &str) -> (String, String) {
    // Format is usually `1: "Track Title" by Artist Name (eps 1-24)`
    let cleaned = raw
        .trim()
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == ':' || c == ' ')
        .split(" (eps")
        .next()
        .unwrap_or(raw)
        .trim();

    if let Some((title_part, artist_part)) = cleaned.split_once("\" by ") {
        let title = title_part.trim_matches(|c| c == '"' || c == ' ').to_string();
        let artist = artist_part.trim().to_string();
        return (title, artist);
    }
    if let Some((title_part, artist_part)) = cleaned.split_once(" by ") {
        let title = title_part.trim_matches(|c| c == '"' || c == ' ').to_string();
        let artist = artist_part.trim().to_string();
        return (title, artist);
    }
    (cleaned.trim_matches('"').to_string(), "Unknown Artist".to_string())
}

#[async_trait]
impl AnimeRecognizer for AnimeService {
    async fn recognize_anime_song(&self, _audio_data: &[u8]) -> Result<Option<AnimeTrack>, BotError> {
        let _ = &self.recommendations;
        Ok(None)
    }

    async fn search_anime_ost(&self, anime_title: &str) -> Result<Vec<AnimeTrack>, BotError> {
        let trimmed = anime_title.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        self.search_itunes_anime(&format!("{} anime", trimmed), 10)
            .await
    }

    async fn get_anime_recommendations(
        &self,
        anime_title: &str,
        limit: u32,
    ) -> Result<Vec<AnimeTrack>, BotError> {
        let q = if anime_title.trim().is_empty() {
            "jpop anime".to_string()
        } else {
            format!("{} soundtrack", anime_title.trim())
        };
        self.search_itunes_anime(&q, limit).await
    }

    async fn get_popular_anime_openings(&self, limit: u32) -> Result<Vec<AnimeTrack>, BotError> {
        self.fetch_jikan_top_themes(limit).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jikan_opening_theme_string() {
        let (title, artist) = parse_jikan_theme_entry(r#"1: "Gurenge" by LiSA (eps 1-26)"#);
        assert_eq!(title, "Gurenge");
        assert_eq!(artist, "LiSA");
    }
}
