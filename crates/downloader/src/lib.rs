pub mod cleanup;
pub mod tiktok;
pub mod web_backends;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use musicbot_common::web::{
    is_metadata_track_url, is_tiktok_sound_url, resolve_redirect_url, resolve_track_url,
};
use musicbot_common::{AudioFormat, AudioQuality, BotError, DownloadResult, Downloader, TrackInfo};
use musicbot_extractor::audio::AudioProcessor;
use musicbot_extractor::ytdlp::YtDlpBackend;
use reqwest::Client;
use tokio::sync::Mutex;
use tracing::{instrument, warn};
use uuid::Uuid;

pub struct DownloadManager {
    config: Arc<DownloadConfig>,
    audio_processor: AudioProcessor,
    http: Client,
    active_downloads: Arc<Mutex<std::collections::HashSet<Uuid>>>,
}

pub struct DownloadConfig {
    pub download_dir: PathBuf,
    pub max_size_mb: u64,
    pub expiry_hours: u64,
}

impl DownloadManager {
    pub fn new(config: DownloadConfig, audio_processor: AudioProcessor) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_default();
        Self {
            config: Arc::new(config),
            audio_processor,
            http,
            active_downloads: Arc::new(Mutex::new(std::collections::HashSet::new())),
        }
    }

    async fn ensure_dir(&self) -> Result<(), BotError> {
        tokio::fs::create_dir_all(&self.config.download_dir).await?;
        Ok(())
    }

    fn format_to_str(format: &AudioFormat) -> &'static str {
        match format {
            AudioFormat::Mp3 => "mp3",
            AudioFormat::Flac => "flac",
            AudioFormat::Wav => "wav",
            AudioFormat::Ogg => "ogg",
            AudioFormat::Aac => "aac",
        }
    }

    fn quality_to_str(quality: &AudioQuality) -> &'static str {
        match quality {
            AudioQuality::Low => "low",
            AudioQuality::Medium => "medium",
            AudioQuality::High => "high",
            AudioQuality::Lossless => "lossless",
        }
    }

    /// Download audio (and resolve metadata if available) straight from a social/music URL.
    pub async fn download_from_url(
        &self,
        raw_url: &str,
        quality: AudioQuality,
    ) -> Result<(DownloadResult, Option<TrackInfo>), BotError> {
        self.ensure_dir().await?;
        let canonical = resolve_redirect_url(&self.http, raw_url).await;

        if is_tiktok_sound_url(&canonical) {
            if let Ok((bytes, oembed_meta)) =
                tiktok::download_tiktok_sound(&self.http, &canonical).await
            {
                let res = self
                    .persist_mp3_and_transcode(&bytes, &AudioFormat::Mp3, &quality, None)
                    .await?;
                let meta_track = oembed_meta.map(|(title, artist)| TrackInfo {
                    title,
                    artist,
                    album: None,
                    genre: None,
                    label: None,
                    release_date: None,
                    duration_seconds: None,
                    cover_art_url: None,
                    links: musicbot_common::web::empty_links(),
                    raw: None,
                });
                return Ok((res, meta_track));
            }
        }

        if is_metadata_track_url(&canonical) {
            if let Ok(resolved) = resolve_track_url(&self.http, &canonical).await {
                let res = self
                    .download_track(&resolved, AudioFormat::Mp3, quality)
                    .await?;
                return Ok((res, Some(resolved)));
            }
        }

        let synthetic = TrackInfo {
            title: "Audio".into(),
            artist: String::new(),
            album: None,
            genre: None,
            label: None,
            release_date: None,
            duration_seconds: None,
            cover_art_url: None,
            links: musicbot_common::StreamingLinks {
                shazam: None,
                spotify: None,
                apple_music: None,
                youtube: Some(canonical),
                deezer: None,
            },
            raw: None,
        };
        let res = self
            .download_track(&synthetic, AudioFormat::Mp3, quality)
            .await?;
        Ok((res, None))
    }

    pub async fn download_social_video(&self, raw_url: &str) -> Result<PathBuf, BotError> {
        self.ensure_dir().await?;
        let canonical = resolve_redirect_url(&self.http, raw_url).await;
        let extractor = YtDlpBackend::new(self.config.download_dir.clone());
        extractor.download_video(&canonical).await
    }
}

#[async_trait]
impl Downloader for DownloadManager {
    #[instrument(skip(self))]
    async fn download_track(
        &self,
        track: &TrackInfo,
        format: AudioFormat,
        quality: AudioQuality,
    ) -> Result<DownloadResult, BotError> {
        self.ensure_dir().await?;
        let id = Uuid::new_v4();
        self.active_downloads.lock().await.insert(id);

        let result = self.download_internal(track, &format, &quality).await;

        self.active_downloads.lock().await.remove(&id);
        result
    }

    #[instrument(skip(self))]
    async fn download_album(
        &self,
        tracks: &[TrackInfo],
        album_title: &str,
        format: AudioFormat,
        quality: AudioQuality,
    ) -> Result<Vec<DownloadResult>, BotError> {
        self.ensure_dir().await?;
        let sanitized_title: String = album_title
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == ' ' { c } else { '_' })
            .collect();

        let album_dir = self.config.download_dir.join(&sanitized_title);
        tokio::fs::create_dir_all(&album_dir).await?;

        let mut results = Vec::new();
        for track in tracks {
            match self.download_internal(track, &format, &quality).await {
                Ok(result) => results.push(result),
                Err(e) => warn!(track = %track.title, error = %e, "Failed to download track for album"),
            }
        }

        let zip_path = self.create_album_zip(&album_dir, album_title, &format).await?;
        tracing::info!(album = %album_title, path = %zip_path, "Album ZIP created");

        Ok(results)
    }

    #[instrument(skip(self))]
    async fn get_download_path(&self, id: &Uuid) -> Result<Option<String>, BotError> {
        let dir = &self.config.download_dir;
        let mut read_dir = tokio::fs::read_dir(dir).await?;
        while let Some(entry) = read_dir.next_entry().await? {
            let path = entry.path();
            if let Some(name) = path.file_stem() {
                if name.to_string_lossy().contains(&id.to_string()) {
                    return Ok(Some(path.to_string_lossy().to_string()));
                }
            }
        }
        Ok(None)
    }

    #[instrument(skip(self))]
    async fn cleanup_expired(&self) -> Result<u64, BotError> {
        self::cleanup::cleanup_old_files(&self.config.download_dir, self.config.expiry_hours).await
    }
}

impl DownloadManager {
    async fn create_album_zip(
        &self,
        album_dir: &std::path::Path,
        album_title: &str,
        format: &AudioFormat,
    ) -> Result<String, BotError> {
        let sanitized_title: String = album_title
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == ' ' { c } else { '_' })
            .collect();
        let zip_path = self
            .config
            .download_dir
            .join(format!("{sanitized_title}.zip"));
        let ext = Self::format_to_str(format);

        let album_dir = album_dir.to_path_buf();

        tokio::task::spawn_blocking(move || -> Result<String, BotError> {
            let file = std::fs::File::create(&zip_path)
                .map_err(|e| BotError::Download(format!("Failed to create ZIP: {e}")))?;
            let mut zip_writer = zip::ZipWriter::new(std::io::BufWriter::new(file));

            let options: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);

            for entry in std::fs::read_dir(&album_dir)
                .map_err(|e| BotError::Download(format!("Failed to read album dir: {e}")))?
            {
                let entry = entry.map_err(|e| BotError::Download(format!("Dir entry error: {e}")))?;
                let path = entry.path();
                if path.extension().is_some_and(|e| e == ext) {
                    let file_name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("track.mp3")
                        .to_string();
                    let data = std::fs::read(&path)
                        .map_err(|e| BotError::Download(format!("Failed to read file: {e}")))?;
                    zip_writer
                        .start_file(&file_name, options)
                        .map_err(|e| BotError::Download(format!("ZIP start_file failed: {e}")))?;
                    std::io::Write::write_all(&mut zip_writer, &data)
                        .map_err(|e| BotError::Download(format!("ZIP write failed: {e}")))?;
                }
            }

            zip_writer
                .finish()
                .map_err(|e| BotError::Download(format!("ZIP finish failed: {e}")))?;

            let _ = std::fs::remove_dir_all(&album_dir);
            Ok(zip_path.to_string_lossy().to_string())
        })
        .await
        .map_err(|e| BotError::Download(format!("ZIP creation task failed: {e}")))?
    }

    async fn download_internal(
        &self,
        track: &TrackInfo,
        format: &AudioFormat,
        quality: &AudioQuality,
    ) -> Result<DownloadResult, BotError> {
        let extractor = YtDlpBackend::new(self.config.download_dir.clone());
        let search_query = format!("{} {}", track.artist, track.title).trim().to_string();

        // Check direct downloadable URL or search YouTube if track has metadata only
        let candidate_url = track.links.youtube.as_deref().map(str::to_string);
        if let Some(ref direct) = candidate_url {
            let resolved = resolve_redirect_url(&self.http, direct).await;
            if is_tiktok_sound_url(&resolved) {
                if let Ok((bytes, _)) = tiktok::download_tiktok_sound(&self.http, &resolved).await {
                    return self
                        .persist_mp3_and_transcode(
                            &bytes,
                            format,
                            quality,
                            track.duration_seconds,
                        )
                        .await;
                }
            }
        }

        let yt_url = match candidate_url {
            Some(u) if web_backends::extract_youtube_id(&u).is_some() => Some(u),
            Some(u) if !is_metadata_track_url(&u) && !u.contains("shazam.com") => Some(u),
            _ => {
                if !search_query.is_empty() {
                    extractor
                        .search(&search_query, 1)
                        .await
                        .ok()
                        .and_then(|v| v.into_iter().next().map(|m| m.url))
                } else {
                    None
                }
            }
        };

        let yt_vid = yt_url
            .as_deref()
            .and_then(web_backends::extract_youtube_id);

        // 1. OneForAll (fast keyless YouTube->MP3 128k)
        if let Some(ref url) = yt_url {
            if web_backends::extract_youtube_id(url).is_some() {
                let q = match quality {
                    AudioQuality::High | AudioQuality::Lossless => "192",
                    _ => "128",
                };
                match web_backends::download_via_oneforall(&self.http, url, q).await {
                    Ok(bytes) => {
                        return self
                            .persist_mp3_and_transcode(
                                &bytes,
                                format,
                                quality,
                                track.duration_seconds,
                            )
                            .await;
                    }
                    Err(e) => warn!(error = %e, "OneForAll failed, falling through cascade"),
                }
            }
        }

        // 2. Spotsaver fallback
        if yt_vid.is_some() || !search_query.is_empty() {
            match web_backends::download_via_spotsaver(
                &self.http,
                yt_vid.as_deref(),
                &track.title,
                &track.artist,
            )
            .await
            {
                Ok(bytes) => {
                    return self
                        .persist_mp3_and_transcode(&bytes, format, quality, track.duration_seconds)
                        .await;
                }
                Err(e) => warn!(error = %e, "Spotsaver failed, falling back to yt-dlp"),
            }
        }

        // 3. Local yt-dlp fallback
        let ytdlp_target = yt_url
            .or_else(|| {
                if search_query.is_empty() {
                    None
                } else {
                    Some(format!("ytsearch1:{}", search_query))
                }
            })
            .ok_or_else(|| BotError::Download("No download source available for track".into()))?;

        let fmt = Self::format_to_str(format);
        let qual = Self::quality_to_str(quality);
        let downloaded = if matches!(format, AudioFormat::Mp3) {
            let br = match quality {
                AudioQuality::Low => "96K",
                AudioQuality::Medium => "128K",
                AudioQuality::High => "192K",
                AudioQuality::Lossless => "320K",
            };
            let path = extractor.download_mp3(&ytdlp_target, br).await?;
            return self.check_size_and_build(path, format.clone(), track.duration_seconds).await;
        } else {
            let raw = extractor.download_audio(&ytdlp_target).await?;
            let out = self.audio_processor.transcode(&raw, fmt, qual).await?;
            let _ = tokio::fs::remove_file(&raw).await;
            out
        };

        self.check_size_and_build(downloaded, format.clone(), track.duration_seconds)
            .await
    }

    async fn persist_mp3_and_transcode(
        &self,
        bytes: &[u8],
        format: &AudioFormat,
        quality: &AudioQuality,
        duration_seconds: Option<f64>,
    ) -> Result<DownloadResult, BotError> {
        let raw_mp3 = self
            .config
            .download_dir
            .join(format!("dl_{}.mp3", Uuid::new_v4()));
        tokio::fs::write(&raw_mp3, bytes).await?;

        let final_path = if matches!(format, AudioFormat::Mp3)
            && bytes.len() <= 8 * 1024 * 1024
        {
            raw_mp3
        } else {
            let fmt = Self::format_to_str(format);
            let qual = Self::quality_to_str(quality);
            let out = self.audio_processor.transcode(&raw_mp3, fmt, qual).await?;
            let _ = tokio::fs::remove_file(&raw_mp3).await;
            out
        };

        self.check_size_and_build(final_path, format.clone(), duration_seconds)
            .await
    }

    async fn check_size_and_build(
        &self,
        file_path: PathBuf,
        format: AudioFormat,
        duration_seconds: Option<f64>,
    ) -> Result<DownloadResult, BotError> {
        let file_size = tokio::fs::metadata(&file_path).await?.len();
        let max_bytes = self.config.max_size_mb * 1024 * 1024;
        if file_size > max_bytes {
            let _ = tokio::fs::remove_file(&file_path).await;
            return Err(BotError::FileTooLarge(file_size / (1024 * 1024)));
        }

        Ok(DownloadResult {
            file_path: file_path.to_string_lossy().to_string(),
            file_size,
            format,
            duration_seconds,
        })
    }
}
