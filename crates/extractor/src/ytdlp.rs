use musicbot_common::{BotError, MediaInfo, Platform};
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::Command;
use tracing::{debug, instrument};
use uuid::Uuid;

const YTDLP_CMD_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, serde::Deserialize)]
struct YtDlpJson {
    id: Option<String>,
    title: Option<String>,
    uploader: Option<String>,
    channel: Option<String>,
    artist: Option<String>,
    duration: Option<f64>,
    webpage_url: Option<String>,
    url: Option<String>,
    thumbnail: Option<String>,
    entries: Option<Vec<YtDlpJson>>,
}

pub struct YtDlpBackend {
    download_dir: PathBuf,
    ytdlp_path: String,
    ffmpeg_path: String,
}

impl YtDlpBackend {
    pub fn new(download_dir: PathBuf) -> Self {
        let ytdlp_path = std::env::var("YTDLP_PATH").unwrap_or_else(|_| "yt-dlp".into());
        let ffmpeg_path = std::env::var("FFMPEG_PATH").unwrap_or_else(|_| "ffmpeg".into());
        Self {
            download_dir,
            ytdlp_path,
            ffmpeg_path,
        }
    }

    pub fn with_paths(ytdlp_path: String, ffmpeg_path: String, download_dir: PathBuf) -> Self {
        Self {
            download_dir,
            ytdlp_path,
            ffmpeg_path,
        }
    }

    #[instrument(skip(self))]
    pub async fn extract_info(&self, url: &str) -> Result<MediaInfo, BotError> {
        let mut cmd = Command::new(&self.ytdlp_path);
        cmd.args([
            "--dump-json",
            "--no-download",
            "--no-warnings",
            "--flat-playlist",
            url,
        ])
        .kill_on_drop(true);
        let output = tokio::time::timeout(YTDLP_CMD_TIMEOUT, cmd.output())
            .await
            .map_err(|_| BotError::YtDlp("yt-dlp info timed out".into()))?
            .map_err(|e| BotError::YtDlp(format!("Failed to run yt-dlp: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(BotError::YtDlp(format!("yt-dlp error: {stderr}")));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let parsed: YtDlpJson = serde_json::from_str(stdout.trim())
            .map_err(|e| BotError::YtDlp(format!("Failed to parse yt-dlp JSON: {e}")))?;

        let webpage = parsed
            .webpage_url
            .or(parsed.url)
            .unwrap_or_else(|| url.to_string());
        let platform = Platform::from_url(&webpage);

        Ok(MediaInfo {
            title: parsed.title.unwrap_or_else(|| "Unknown".into()),
            artist: parsed.artist.or(parsed.uploader).or(parsed.channel),
            duration_seconds: parsed.duration,
            url: url.to_string(),
            platform,
            webpage_url: webpage,
            thumbnail: parsed.thumbnail,
        })
    }

    #[instrument(skip(self))]
    pub async fn download_audio(&self, url: &str) -> Result<PathBuf, BotError> {
        self.download_audio_format(url, "wav", Some("0")).await
    }

    #[instrument(skip(self))]
    pub async fn download_mp3(&self, url: &str, bitrate: &str) -> Result<PathBuf, BotError> {
        self.download_audio_format(url, "mp3", Some(bitrate)).await
    }

    #[instrument(skip(self))]
    pub async fn download_audio_format(
        &self,
        url: &str,
        audio_format: &str,
        audio_quality: Option<&str>,
    ) -> Result<PathBuf, BotError> {
        std::fs::create_dir_all(&self.download_dir)?;
        let job_prefix = format!("ytdlp_{}", Uuid::new_v4());
        let output_template = self.download_dir.join(format!("{}.%(ext)s", job_prefix));
        let output_template_str = output_template
            .to_str()
            .ok_or_else(|| BotError::YtDlp("Invalid download path".into()))?;

        let quality = audio_quality.unwrap_or("128K");
        let mut cmd = Command::new(&self.ytdlp_path);
        cmd.args([
            "-x",
            "--audio-format",
            audio_format,
            "--audio-quality",
            quality,
            "--no-warnings",
            "--no-playlist",
            "-o",
            output_template_str,
            "--ffmpeg-location",
            &self.ffmpeg_path,
            "--max-filesize",
            "50M",
            url,
        ])
        .kill_on_drop(true);
        let output = tokio::time::timeout(YTDLP_CMD_TIMEOUT, cmd.output())
            .await
            .map_err(|_| BotError::YtDlp("yt-dlp audio download timed out".into()))?
            .map_err(|e| BotError::YtDlp(format!("Failed to run yt-dlp: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(BotError::YtDlp(format!("Audio download failed: {stderr}")));
        }

        self.find_unique_output_file(&job_prefix)
    }

    #[instrument(skip(self))]
    pub async fn download_video(&self, url: &str) -> Result<PathBuf, BotError> {
        std::fs::create_dir_all(&self.download_dir)?;
        let job_prefix = format!("ytdlp_vid_{}", Uuid::new_v4());
        let output_template = self.download_dir.join(format!("{}.%(ext)s", job_prefix));
        let output_template_str = output_template
            .to_str()
            .ok_or_else(|| BotError::YtDlp("Invalid download path".into()))?;

        let mut cmd = Command::new(&self.ytdlp_path);
        cmd.args([
            "-f",
            "bestvideo[filesize<45M]+bestaudio[filesize<10M]/best[filesize<50M]/best",
            "--merge-output-format",
            "mp4",
            "--no-warnings",
            "--no-playlist",
            "-o",
            output_template_str,
            "--ffmpeg-location",
            &self.ffmpeg_path,
            "--max-filesize",
            "50M",
            url,
        ])
        .kill_on_drop(true);
        let output = tokio::time::timeout(YTDLP_CMD_TIMEOUT, cmd.output())
            .await
            .map_err(|_| BotError::YtDlp("yt-dlp video download timed out".into()))?
            .map_err(|e| BotError::YtDlp(format!("Failed to run yt-dlp video: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(BotError::YtDlp(format!("Video download failed: {stderr}")));
        }

        self.find_unique_output_file(&job_prefix)
    }

    #[instrument(skip(self))]
    pub async fn extract_playlist(&self, url: &str) -> Result<Vec<MediaInfo>, BotError> {
        let mut cmd = Command::new(&self.ytdlp_path);
        cmd.args([
            "--dump-json",
            "--no-download",
            "--no-warnings",
            "--flat-playlist",
            url,
        ])
        .kill_on_drop(true);
        let output = tokio::time::timeout(YTDLP_CMD_TIMEOUT, cmd.output())
            .await
            .map_err(|_| BotError::YtDlp("yt-dlp info timed out".into()))?
            .map_err(|e| BotError::YtDlp(format!("Failed to run yt-dlp: {e}")))?;

        if !output.status.success() {
            return Err(BotError::YtDlp("Playlist extraction failed".into()));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut results = Vec::new();

        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(entry) = serde_json::from_str::<YtDlpJson>(trimmed) {
                if let Some(entries) = entry.entries {
                    for sub in entries {
                        let sub_url = sub.webpage_url.or(sub.url).unwrap_or_default();
                        results.push(MediaInfo {
                            title: sub.title.unwrap_or_else(|| "Unknown".into()),
                            artist: sub.artist.or(sub.uploader).or(sub.channel),
                            duration_seconds: sub.duration,
                            platform: Platform::from_url(&sub_url),
                            url: sub_url.clone(),
                            webpage_url: sub_url,
                            thumbnail: sub.thumbnail,
                        });
                    }
                } else {
                    let item_url = entry.webpage_url.or(entry.url).unwrap_or_default();
                    results.push(MediaInfo {
                        title: entry.title.unwrap_or_else(|| "Unknown".into()),
                        artist: entry.artist.or(entry.uploader).or(entry.channel),
                        duration_seconds: entry.duration,
                        platform: Platform::from_url(&item_url),
                        url: item_url.clone(),
                        webpage_url: item_url,
                        thumbnail: entry.thumbnail,
                    });
                }
            }
        }

        debug!(count = results.len(), "Extracted playlist entries");
        Ok(results)
    }

    #[instrument(skip(self))]
    pub async fn search(&self, query: &str, limit: u32) -> Result<Vec<MediaInfo>, BotError> {
        let search_url = format!("ytsearch{}:{}", limit, query);
        let output = Command::new(&self.ytdlp_path)
            .args([
                "--dump-json",
                "--no-download",
                "--no-warnings",
                "--flat-playlist",
                &search_url,
            ])
            .output()
            .await
            .map_err(|e| BotError::YtDlp(format!("Search failed: {e}")))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut results = Vec::new();

        for line in stdout.lines() {
            if let Ok(entry) = serde_json::from_str::<YtDlpJson>(line.trim()) {
                let id = entry.id.unwrap_or_default();
                let item_url = entry
                    .webpage_url
                    .or(entry.url)
                    .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={id}"));
                results.push(MediaInfo {
                    title: entry.title.unwrap_or_else(|| "Unknown".into()),
                    artist: entry.artist.or(entry.uploader).or(entry.channel),
                    duration_seconds: entry.duration,
                    platform: Platform::YouTube,
                    url: item_url.clone(),
                    webpage_url: item_url,
                    thumbnail: entry.thumbnail,
                });
            }
        }

        Ok(results)
    }

    /// Scan only files matching the unique job prefix so concurrent downloads never collide.
    fn find_unique_output_file(&self, prefix: &str) -> Result<PathBuf, BotError> {
        find_prefixed_file(&self.download_dir, prefix)
    }
}

pub fn find_prefixed_file(dir: &std::path::Path, prefix: &str) -> Result<PathBuf, BotError> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| BotError::YtDlp(format!("Failed to read download dir: {e}")))?;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if name.starts_with(prefix) && !name.ends_with(".part") && !name.ends_with(".ytdl") {
                return Ok(path);
            }
        }
    }

    Err(BotError::YtDlp(format!(
        "No output file found for job prefix {}",
        prefix
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_only_unique_prefixed_file_ignoring_other_jobs() {
        let temp_dir = std::env::temp_dir().join(format!("mb_ytdlp_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let other = temp_dir.join("ytdlp_other.wav");
        let part = temp_dir.join("ytdlp_job123.mp3.part");
        let target = temp_dir.join("ytdlp_job123.mp3");
        std::fs::write(&other, b"old").unwrap();
        std::fs::write(&part, b"partial").unwrap();
        std::fs::write(&target, b"actual").unwrap();

        let found = find_prefixed_file(&temp_dir, "ytdlp_job123").unwrap();
        assert_eq!(found, target);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
