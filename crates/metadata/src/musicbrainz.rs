use async_trait::async_trait;
use musicbot_common::{BotError, MetadataProvider, MetadataSource, StreamingLinks, TrackInfo};
use reqwest::Client;
use serde::Deserialize;
use tracing::instrument;

#[derive(Debug, Deserialize)]
struct MbSearchResponse {
    recordings: Option<Vec<MbRecording>>,
}

#[derive(Debug, Deserialize)]
struct MbRecording {
    #[allow(dead_code)]
    id: String,
    title: String,
    length: Option<i64>,
    #[serde(rename = "artist-credit")]
    artist_credit: Option<Vec<MbArtistCredit>>,
    releases: Option<Vec<MbRelease>>,
}

#[derive(Debug, Deserialize)]
struct MbArtistCredit {
    name: String,
    #[serde(rename = "joinphrase")]
    joinphrase: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MbRelease {
    #[allow(dead_code)]
    id: String,
    title: String,
    date: Option<String>,
}

#[derive(Clone)]
pub struct MusicBrainzClient {
    http: Client,
    user_agent: String,
}

impl MusicBrainzClient {
    pub fn new(http: Client, user_agent: &str) -> Self {
        Self {
            http,
            user_agent: user_agent.to_string(),
        }
    }

    #[instrument(skip(self))]
    async fn search_recordings(&self, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        let response = self.http
            .get("https://musicbrainz.org/ws/2/recording/")
            .header("User-Agent", &self.user_agent)
            .header("Accept", "application/json")
            .query(&[
                ("query", query),
                ("limit", &limit.to_string()),
                ("fmt", "json"),
            ])
            .send()
            .await
            .map_err(|e| BotError::Metadata(format!("MusicBrainz search failed: {e}")))?;

        if response.status().is_client_error() || response.status().is_server_error() {
            return Err(BotError::Metadata(format!(
                "MusicBrainz returned {}",
                response.status()
            )));
        }

        let search_resp: MbSearchResponse = response.json().await
            .map_err(|e| BotError::Metadata(format!("MusicBrainz parse failed: {e}")))?;

        Ok(Self::parse_recordings(search_resp.recordings))
    }

    fn parse_recordings(recordings: Option<Vec<MbRecording>>) -> Vec<TrackInfo> {
        recordings.map(|recs| {
            recs.into_iter().map(|rec| {
                let artist = rec.artist_credit.as_ref()
                    .map(|credits| {
                        credits.iter()
                            .map(|c| {
                                let join = c.joinphrase.as_deref().unwrap_or("");
                                format!("{}{}", c.name, join)
                            })
                            .collect::<String>()
                    })
                    .unwrap_or_else(|| "Unknown".to_string());

                let release = rec.releases.as_ref()
                    .and_then(|r| r.first());

                TrackInfo {
                    title: rec.title,
                    artist,
                    album: release.map(|r| r.title.clone()),
                    genre: None,
                    label: None,
                    release_date: release.and_then(|r| r.date.clone()),
                    duration_seconds: rec.length.map(|l| l as f64 / 1000.0),
                    cover_art_url: None,
                    links: StreamingLinks {
                        shazam: None,
                        spotify: None,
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
impl MetadataProvider for MusicBrainzClient {
    #[instrument(skip(self))]
    async fn lookup_track(&self, title: &str, artist: &str) -> Result<Option<TrackInfo>, BotError> {
        let query = format!(r#"recording:"{title}" AND artist:"{artist}""#);
        let results = self.search_recordings(&query, 1).await?;
        Ok(results.into_iter().next())
    }

    #[instrument(skip(self))]
    async fn lookup_album(&self, album: &str, _artist: &str) -> Result<Vec<TrackInfo>, BotError> {
        let query = format!(r#"release:"{album}""#);
        self.search_recordings(&query, 20).await
    }

    #[instrument(skip(self))]
    async fn lookup_isrc(&self, isrc: &str) -> Result<Option<TrackInfo>, BotError> {
        let query = format!("isrc:{isrc}");
        let results = self.search_recordings(&query, 1).await?;
        Ok(results.into_iter().next())
    }

    #[instrument(skip(self))]
    async fn search(&self, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        self.search_recordings(query, limit).await
    }

    fn source_name(&self) -> MetadataSource {
        MetadataSource::MusicBrainz
    }
}
