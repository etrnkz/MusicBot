pub mod client;
pub mod fingerprint;
pub mod shazam_algo;
pub mod signature;

use std::time::Instant;

use async_trait::async_trait;
use musicbot_common::{BotConfig, BotError, RecognitionResult, RecognitionStatus, Recognizer, TrackInfo};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub struct RecognizerEngine {
    shazam_client: client::ShazamClient,
    local_fingerprinter: fingerprint::Fingerprinter,
}

impl RecognizerEngine {
    pub fn new(config: &BotConfig) -> Self {
        let shazam_client = client::ShazamClient::new(
            config.shazam.api_key.clone(),
            config.shazam.rapidapi_key.clone(),
            config.shazam.rapidapi_host.clone(),
        );
        let local_fingerprinter =
            fingerprint::Fingerprinter::new(config.recognition.sample_seconds);

        Self {
            shazam_client,
            local_fingerprinter,
        }
    }

    pub async fn resolve_redirect_url(&self, url: &str) -> String {
        self.shazam_client.resolve_redirect_url(url).await
    }
}

#[async_trait]
impl Recognizer for RecognizerEngine {
    async fn recognize_from_audio(&self, audio_data: &[u8]) -> Result<RecognitionResult, BotError> {
        let start = Instant::now();
        let pcm = shazam_algo::extract_pcm_16k_mono(audio_data).await?;
        let pcm_bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        let fp = self.local_fingerprinter.generate_fingerprint(&pcm_bytes)?;

        let mut res = match self.shazam_client.recognize_pcm(&pcm).await {
            Ok(track) => RecognitionResult {
                id: Uuid::new_v4(),
                track: Some(track),
                confidence: 0.95,
                fingerprint_hash: Some(fp.hash),
                processing_time_ms: start.elapsed().as_millis() as u64,
                status: RecognitionStatus::Completed,
                error: None,
            },
            Err(e) => RecognitionResult {
                id: Uuid::new_v4(),
                track: None,
                confidence: 0.0,
                fingerprint_hash: Some(fp.hash),
                processing_time_ms: start.elapsed().as_millis() as u64,
                status: RecognitionStatus::Failed,
                error: Some(e.to_string()),
            },
        };

        if let Some(ref mut track) = res.track {
            if track.cover_art_url.is_none() {
                if let Ok(hits) = self
                    .shazam_client
                    .search(&format!("{} {}", track.artist, track.title), 1)
                    .await
                {
                    if let Some(first) = hits.into_iter().next() {
                        track.cover_art_url = first.cover_art_url;
                        if track.album.is_none() {
                            track.album = first.album;
                        }
                        if track.duration_seconds.is_none() {
                            track.duration_seconds = first.duration_seconds;
                        }
                    }
                }
            }
        }
        Ok(res)
    }

    async fn recognize_from_url(&self, url: &str) -> Result<RecognitionResult, BotError> {
        let start = Instant::now();
        let resolved = self.shazam_client.resolve_redirect_url(url).await;
        match self.shazam_client.recognize_url(&resolved).await {
            Ok(track) => Ok(RecognitionResult {
                id: Uuid::new_v4(),
                track: Some(track),
                confidence: 0.92,
                fingerprint_hash: None,
                processing_time_ms: start.elapsed().as_millis() as u64,
                status: RecognitionStatus::Completed,
                error: None,
            }),
            Err(e) => Ok(RecognitionResult {
                id: Uuid::new_v4(),
                track: None,
                confidence: 0.0,
                fingerprint_hash: None,
                processing_time_ms: start.elapsed().as_millis() as u64,
                status: RecognitionStatus::Failed,
                error: Some(e.to_string()),
            }),
        }
    }

    async fn recognize_with_fingerprint(
        &self,
        fingerprint: &[u8],
    ) -> Result<RecognitionResult, BotError> {
        let start = Instant::now();
        let hash = hex::encode(Sha256::digest(fingerprint));
        match self.shazam_client.recognize(fingerprint).await {
            Ok(track) => Ok(RecognitionResult {
                id: Uuid::new_v4(),
                track: Some(track),
                confidence: 0.95,
                fingerprint_hash: Some(hash),
                processing_time_ms: start.elapsed().as_millis() as u64,
                status: RecognitionStatus::Completed,
                error: None,
            }),
            Err(e) => Ok(RecognitionResult {
                id: Uuid::new_v4(),
                track: None,
                confidence: 0.0,
                fingerprint_hash: Some(hash),
                processing_time_ms: start.elapsed().as_millis() as u64,
                status: RecognitionStatus::Failed,
                error: Some(e.to_string()),
            }),
        }
    }

    async fn search_track(&self, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        self.shazam_client.search(query, limit).await
    }
}
