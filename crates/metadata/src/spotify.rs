use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use musicbot_common::{BotError, MetadataProvider, MetadataSource, StreamingLinks, TrackInfo};
use reqwest::Client;
use serde::Deserialize;
use tokio::sync::Mutex;
use tracing::instrument;

#[derive(Debug, Deserialize)]
struct SpotifyTokenResponse {
    access_token: String,
    expires_in: u64,
    token_type: String,
}

#[derive(Debug, Deserialize)]
struct SpotifySearchResponse {
    tracks: Option<SpotifyTracks>,
}

#[derive(Debug, Deserialize)]
struct SpotifyTracks {
    items: Vec<SpotifyTrackItem>,
}

#[derive(Debug, Deserialize)]
struct SpotifyTrackItem {
    #[allow(dead_code)]
    id: String,
    name: String,
    artists: Vec<SpotifyArtist>,
    album: Option<SpotifyAlbum>,
    duration_ms: Option<i64>,
    external_urls: Option<SpotifyUrls>,
    #[allow(dead_code)]
    href: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SpotifyArtist {
    name: String,
}

#[derive(Debug, Deserialize)]
struct SpotifyAlbum {
    name: String,
    release_date: Option<String>,
    images: Option<Vec<SpotifyImage>>,
}

#[derive(Debug, Deserialize)]
struct SpotifyImage {
    url: String,
}

#[derive(Debug, Deserialize)]
struct SpotifyUrls {
    spotify: Option<String>,
}

#[derive(Clone)]
pub struct SpotifyClient {
    http: Client,
    client_id: String,
    client_secret: String,
    token: Arc<Mutex<TokenCache>>,
}

#[derive(Clone)]
struct TokenCache {
    access_token: Option<String>,
    expires_at: Instant,
}

impl SpotifyClient {
    pub fn new(http: Client, client_id: &str, client_secret: &str) -> Self {
        Self {
            http,
            client_id: client_id.to_string(),
            client_secret: client_secret.to_string(),
            token: Arc::new(Mutex::new(TokenCache {
                access_token: None,
                expires_at: Instant::now(),
            })),
        }
    }

    #[instrument(skip(self))]
    async fn ensure_token(&self) -> Result<String, BotError> {
        let mut cache = self.token.lock().await;
        if let Some(ref token) = cache.access_token {
            if Instant::now() < cache.expires_at {
                return Ok(token.clone());
            }
        }

        let params = [
            ("grant_type", "client_credentials"),
            ("client_id", &self.client_id),
            ("client_secret", &self.client_secret),
        ];

        let response = self.http
            .post("https://accounts.spotify.com/api/token")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .form(&params)
            .send()
            .await
            .map_err(|e| BotError::Metadata(format!("Spotify auth failed: {e}")))?;

        let token_resp: SpotifyTokenResponse = response.json().await
            .map_err(|e| BotError::Metadata(format!("Spotify token parse failed: {e}")))?;

        let access_token = format!("{} {}", token_resp.token_type, token_resp.access_token);
        cache.access_token = Some(access_token.clone());
        cache.expires_at = Instant::now() + Duration::from_secs(token_resp.expires_in.saturating_sub(60));

        Ok(access_token)
    }

    async fn search_tracks(&self, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        let token = self.ensure_token().await?;

        let response = self.http
            .get("https://api.spotify.com/v1/search")
            .header("Authorization", &token)
            .query(&[
                ("q", query),
                ("type", "track"),
                ("limit", &limit.to_string()),
            ])
            .send()
            .await
            .map_err(|e| BotError::Metadata(format!("Spotify search failed: {e}")))?;

        if !response.status().is_success() {
            return Err(BotError::Metadata(format!("Spotify search returned {}", response.status())));
        }

        let search_resp: SpotifySearchResponse = response.json().await
            .map_err(|e| BotError::Metadata(format!("Spotify parse failed: {e}")))?;

        Ok(Self::parse_tracks(search_resp.tracks))
    }

    fn parse_tracks(tracks: Option<SpotifyTracks>) -> Vec<TrackInfo> {
        tracks.map(|t| {
            t.items.into_iter().map(|item| {
                let artists_all: Vec<String> = item.artists.iter().map(|a| a.name.clone()).collect();
                let artist_str = artists_all.join(", ");

                let cover_art = item.album.as_ref()
                    .and_then(|a| a.images.as_ref())
                    .and_then(|imgs| imgs.first())
                    .map(|img| img.url.clone());

                let spotify_url = item.external_urls.as_ref()
                    .and_then(|u| u.spotify.clone());

                TrackInfo {
                    title: item.name,
                    artist: artist_str,
                    album: item.album.as_ref().map(|a| a.name.clone()),
                    genre: None,
                    label: None,
                    release_date: item.album.as_ref().and_then(|a| a.release_date.clone()),
                    duration_seconds: item.duration_ms.map(|ms| ms as f64 / 1000.0),
                    cover_art_url: cover_art,
                    links: StreamingLinks {
                        shazam: None,
                        spotify: spotify_url,
                        apple_music: None,
                        youtube: None,
                        deezer: None,
                    },
                    raw: None,
                }
            }).collect()
        }).unwrap_or_default()
    }
}

#[async_trait]
impl MetadataProvider for SpotifyClient {
    #[instrument(skip(self))]
    async fn lookup_track(&self, title: &str, artist: &str) -> Result<Option<TrackInfo>, BotError> {
        let query = format!("track:\"{title}\" artist:\"{artist}\"");
        let results = self.search_tracks(&query, 1).await?;
        Ok(results.into_iter().next())
    }

    #[instrument(skip(self))]
    async fn lookup_album(&self, album: &str, artist: &str) -> Result<Vec<TrackInfo>, BotError> {
        let query = format!("album:{} artist:{}", album, artist);
        self.search_tracks(&query, 20).await
    }

    #[instrument(skip(self))]
    async fn lookup_isrc(&self, isrc: &str) -> Result<Option<TrackInfo>, BotError> {
        let query = format!("isrc:{}", isrc);
        let results = self.search_tracks(&query, 1).await?;
        Ok(results.into_iter().next())
    }

    #[instrument(skip(self))]
    async fn search(&self, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        self.search_tracks(query, limit).await
    }

    fn source_name(&self) -> MetadataSource {
        MetadataSource::Spotify
    }
}
