use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use musicbot_common::BotError;
use tracing::instrument;

#[instrument(skip(download_dir))]
pub async fn cleanup_old_files(download_dir: &PathBuf, expiry_hours: u64) -> Result<u64, BotError> {
    if !download_dir.exists() {
        return Ok(0);
    }

    let expiry_duration = Duration::from_secs(expiry_hours * 3600);
    let now = SystemTime::now();
    let mut removed_count: u64 = 0;

    let mut read_dir = tokio::fs::read_dir(download_dir).await?;
    while let Some(entry) = read_dir.next_entry().await? {
        let path = entry.path();

        let metadata = match tokio::fs::metadata(&path).await {
            Ok(m) => m,
            Err(_) => continue,
        };

        let modified = match metadata.modified() {
            Ok(t) => t,
            Err(_) => continue,
        };

        if metadata.is_file() {
            let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
            if age > expiry_duration {
                match tokio::fs::remove_file(&path).await {
                    Ok(_) => {
                        tracing::debug!(file = %path.display(), "Removed expired download");
                        removed_count += 1;
                    }
                    Err(e) => {
                        tracing::warn!(file = %path.display(), error = %e, "Failed to remove expired file");
                    }
                }
            }
        } else if metadata.is_dir() {
            let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
            if age > expiry_duration {
                match tokio::fs::remove_dir_all(&path).await {
                    Ok(_) => {
                        tracing::debug!(dir = %path.display(), "Removed expired directory");
                        removed_count += 1;
                    }
                    Err(e) => {
                        tracing::warn!(dir = %path.display(), error = %e, "Failed to remove expired dir");
                    }
                }
            }
        }
    }

    Ok(removed_count)
}
