pub mod musicbrainz;
pub mod spotify;

use async_trait::async_trait;
use musicbot_common::{BotError, MetadataProvider as MetadataProviderTrait, MetadataSource, TrackInfo};
use tracing::instrument;

#[derive(Clone)]
pub struct MetadataAggregator {
    spotify: Option<spotify::SpotifyClient>,
    musicbrainz: musicbrainz::MusicBrainzClient,
}

impl MetadataAggregator {
    pub fn new(spotify_client_id: Option<&str>, spotify_client_secret: Option<&str>, musicbrainz_user_agent: &str) -> Self {
        let http_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .expect("Failed to create HTTP client");

        let spotify = spotify_client_id.zip(spotify_client_secret).map(|(id, secret)| {
            spotify::SpotifyClient::new(http_client.clone(), id, secret)
        });

        let musicbrainz = musicbrainz::MusicBrainzClient::new(http_client, musicbrainz_user_agent);

        Self {
            spotify,
            musicbrainz,
        }
    }

    pub fn get_provider(&self, source: &MetadataSource) -> &dyn MetadataProviderTrait {
        match source {
            MetadataSource::Spotify => {
                self.spotify.as_ref()
                    .map(|s| s as &dyn MetadataProviderTrait)
                    .unwrap_or(&self.musicbrainz as &dyn MetadataProviderTrait)
            }
            MetadataSource::MusicBrainz => &self.musicbrainz as &dyn MetadataProviderTrait,
            MetadataSource::Shazam => &self.musicbrainz as &dyn MetadataProviderTrait,
        }
    }

    pub fn available_sources(&self) -> Vec<MetadataSource> {
        let mut sources = vec![MetadataSource::MusicBrainz];
        if self.spotify.is_some() {
            sources.push(MetadataSource::Spotify);
        }
        sources
    }
}

#[async_trait]
impl MetadataProviderTrait for MetadataAggregator {
    #[instrument(skip(self))]
    async fn lookup_track(&self, title: &str, artist: &str) -> Result<Option<TrackInfo>, BotError> {
        if let Some(ref spotify) = self.spotify {
            if let Ok(Some(track)) = spotify.lookup_track(title, artist).await {
                return Ok(Some(track));
            }
        }
        self.musicbrainz.lookup_track(title, artist).await
    }

    #[instrument(skip(self))]
    async fn lookup_album(&self, album: &str, artist: &str) -> Result<Vec<TrackInfo>, BotError> {
        if let Some(ref spotify) = self.spotify {
            if let Ok(tracks) = spotify.lookup_album(album, artist).await {
                if !tracks.is_empty() {
                    return Ok(tracks);
                }
            }
        }
        self.musicbrainz.lookup_album(album, artist).await
    }

    #[instrument(skip(self))]
    async fn lookup_isrc(&self, isrc: &str) -> Result<Option<TrackInfo>, BotError> {
        if let Some(ref spotify) = self.spotify {
            if let Ok(Some(track)) = spotify.lookup_isrc(isrc).await {
                return Ok(Some(track));
            }
        }
        self.musicbrainz.lookup_isrc(isrc).await
    }

    #[instrument(skip(self))]
    async fn search(&self, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        if let Some(ref spotify) = self.spotify {
            if let Ok(tracks) = spotify.search(query, limit).await {
                if !tracks.is_empty() {
                    return Ok(tracks);
                }
            }
        }
        self.musicbrainz.search(query, limit).await
    }

    fn source_name(&self) -> MetadataSource {
        MetadataSource::Spotify
    }
}
