use std::path::PathBuf;

use musicbot_common::BotError;
use tokio::process::Command;
use tracing::instrument;

pub struct AudioProcessor {
    work_dir: PathBuf,
    ffmpeg_path: String,
}

impl AudioProcessor {
    pub fn new(work_dir: PathBuf) -> Self {
        Self {
            work_dir,
            ffmpeg_path: "ffmpeg".into(),
        }
    }

    pub fn with_ffmpeg_path(ffmpeg_path: String, work_dir: PathBuf) -> Self {
        Self {
            work_dir,
            ffmpeg_path,
        }
    }

    #[instrument(skip(self))]
    pub async fn normalize(&self, input_path: &PathBuf) -> Result<PathBuf, BotError> {
        let output_path = self.work_dir.join(format!(
            "normalized_{}.wav",
            input_path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("audio")
        ));

        let output = Command::new(&self.ffmpeg_path)
            .args([
                "-i",
                input_path.to_str().ok_or_else(|| BotError::Ffmpeg("Invalid input path".into()))?,
                "-ac", "1",
                "-ar", "16000",
                "-sample_fmt", "s16",
                "-y",
                output_path.to_str().ok_or_else(|| BotError::Ffmpeg("Invalid output path".into()))?,
            ])
            .output()
            .await
            .map_err(|e| BotError::Ffmpeg(format!("Failed to run ffmpeg: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(BotError::Ffmpeg(format!("Audio normalization failed: {stderr}")));
        }

        Ok(output_path)
    }

    #[instrument(skip(self))]
    pub async fn extract_sample(
        &self,
        input_path: &PathBuf,
        duration_seconds: u32,
    ) -> Result<PathBuf, BotError> {
        let output_path = self.work_dir.join(format!(
            "sample_{}.wav",
            input_path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("audio")
        ));

        let output = Command::new(&self.ffmpeg_path)
            .args([
                "-i",
                input_path.to_str().ok_or_else(|| BotError::Ffmpeg("Invalid input path".into()))?,
                "-t",
                &duration_seconds.to_string(),
                "-ac", "1",
                "-ar", "16000",
                "-sample_fmt", "s16",
                "-y",
                output_path.to_str().ok_or_else(|| BotError::Ffmpeg("Invalid output path".into()))?,
            ])
            .output()
            .await
            .map_err(|e| BotError::Ffmpeg(format!("Failed to run ffmpeg: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(BotError::Ffmpeg(format!("Sample extraction failed: {stderr}")));
        }

        Ok(output_path)
    }

    #[instrument(skip(self))]
    pub async fn transcode(
        &self,
        input_path: &PathBuf,
        output_format: &str,
        quality: &str,
    ) -> Result<PathBuf, BotError> {
        let output_path = self.work_dir.join(format!(
            "{}.{}",
            input_path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("output"),
            output_format
        ));

        let input_str = input_path.to_str()
            .ok_or_else(|| BotError::Ffmpeg("Invalid input path".into()))?.to_string();
        let output_str = output_path.to_str()
            .ok_or_else(|| BotError::Ffmpeg("Invalid output path".into()))?.to_string();

        let mut args: Vec<String> = vec!["-i".into(), input_str, "-y".into()];

        let codec_args: &[&str] = match (output_format, quality) {
            ("mp3", "low") => &["-codec:a", "libmp3lame", "-b:a", "64k"],
            ("mp3", "medium") => &["-codec:a", "libmp3lame", "-b:a", "128k"],
            ("mp3", "high") => &["-codec:a", "libmp3lame", "-b:a", "256k"],
            ("mp3", "lossless") => &["-codec:a", "libmp3lame", "-b:a", "320k"],
            ("flac", _) => &["-codec:a", "flac"],
            ("ogg", _) => &["-codec:a", "libvorbis", "-b:a", "192k"],
            ("aac", _) => &["-codec:a", "aac", "-b:a", "256k"],
            ("wav", _) => &["-codec:a", "pcm_s16le"],
            _ => &["-codec:a", "libmp3lame", "-b:a", "192k"],
        };
        args.extend(codec_args.iter().map(|s| s.to_string()));
        args.push(output_str);

        let output = Command::new(&self.ffmpeg_path)
            .args(&args)
            .output()
            .await
            .map_err(|e| BotError::Ffmpeg(format!("Failed to run ffmpeg: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(BotError::Ffmpeg(format!("Transcoding failed: {stderr}")));
        }

        Ok(output_path)
    }

    #[instrument(skip(self))]
    pub async fn get_duration(&self, input_path: &PathBuf) -> Result<f64, BotError> {
        let output = Command::new(&self.ffmpeg_path)
            .args([
                "-i",
                input_path.to_str().ok_or_else(|| BotError::Ffmpeg("Invalid input path".into()))?,
                "-f", "null",
                "-",
            ])
            .output()
            .await
            .map_err(|e| BotError::Ffmpeg(format!("Failed to get duration: {e}")))?;

        let stderr = String::from_utf8_lossy(&output.stderr);
        let duration_line = stderr.lines()
            .find(|line| line.contains("Duration:"))
            .ok_or_else(|| BotError::Ffmpeg("Could not find duration in ffmpeg output".into()))?;

        let duration_str = duration_line
            .split("Duration:")
            .nth(1)
            .and_then(|s| s.split(',').next())
            .ok_or_else(|| BotError::Ffmpeg("Could not parse duration".into()))?
            .trim();

        let parts: Vec<&str> = duration_str.split(':').collect();
        if parts.len() != 3 {
            return Err(BotError::Ffmpeg(format!("Invalid duration format: {duration_str}")));
        }

        let hours: f64 = parts[0].parse().map_err(|_| BotError::Ffmpeg("Invalid hours".into()))?;
        let minutes: f64 = parts[1].parse().map_err(|_| BotError::Ffmpeg("Invalid minutes".into()))?;
        let seconds: f64 = parts[2].parse().map_err(|_| BotError::Ffmpeg("Invalid seconds".into()))?;

        Ok(hours * 3600.0 + minutes * 60.0 + seconds)
    }
}
