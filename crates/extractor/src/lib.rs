pub mod audio;
pub mod ytdlp;

use async_trait::async_trait;
use musicbot_common::{BotError, ExtractedAudio, Extractor, MediaInfo, Platform};
use tracing::instrument;

pub struct MediaExtractor {
    ytdlp: ytdlp::YtDlpBackend,
    audio_processor: audio::AudioProcessor,
}

impl MediaExtractor {
    pub fn new(download_dir: std::path::PathBuf) -> Self {
        Self {
            ytdlp: ytdlp::YtDlpBackend::new(download_dir.clone()),
            audio_processor: audio::AudioProcessor::new(download_dir),
        }
    }

    pub fn new_with_config(
        ytdlp: ytdlp::YtDlpBackend,
        audio_processor: audio::AudioProcessor,
    ) -> Self {
        Self {
            ytdlp,
            audio_processor,
        }
    }
}

impl MediaExtractor {
    #[instrument(skip(self))]
    pub async fn search(&self, query: &str, limit: u32) -> Result<Vec<MediaInfo>, BotError> {
        self.ytdlp.search(query, limit).await
    }
}

#[async_trait]
impl Extractor for MediaExtractor {
    #[instrument(skip(self))]
    async fn extract_audio(&self, url: &str) -> Result<ExtractedAudio, BotError> {
        let platform = Platform::from_url(url);
        if !platform.supports_extraction() {
            return Err(BotError::UnsupportedPlatform);
        }

        let media_info = self.ytdlp.extract_info(url).await?;
        let output_path = self.ytdlp.download_audio(url).await?;
        let normalized = self.audio_processor.normalize(&output_path).await?;

        let audio_data = tokio::fs::read(&normalized).await?;
        let duration = self.audio_processor.get_duration(&normalized).await?;

        let _ = tokio::fs::remove_file(&output_path).await;
        let _ = tokio::fs::remove_file(&normalized).await;

        Ok(ExtractedAudio {
            data: bytes::Bytes::from(audio_data),
            format: "wav".into(),
            sample_rate: 16000,
            channels: 1,
            duration_seconds: duration,
            title: media_info.title.clone().into(),
            artist: media_info.artist.clone(),
            source_url: Some(url.to_string()),
        })
    }

    #[instrument(skip(self))]
    async fn extract_info(&self, url: &str) -> Result<MediaInfo, BotError> {
        self.ytdlp.extract_info(url).await
    }

    #[instrument(skip(self))]
    async fn extract_playlist(&self, url: &str) -> Result<Vec<MediaInfo>, BotError> {
        self.ytdlp.extract_playlist(url).await
    }

    fn supported_platforms(&self) -> Vec<Platform> {
        vec![
            Platform::YouTube,
            Platform::YouTubeShorts,
            Platform::TikTok,
            Platform::InstagramReel,
            Platform::TwitterX,
            Platform::Facebook,
            Platform::SoundCloud,
        ]
    }
}
