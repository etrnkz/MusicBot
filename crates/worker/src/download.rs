use musicbot_common::{
    DownloadJob, Downloader, JobQueue, StreamingLinks, TrackInfo, Recognizer, CacheProvider,
};
use musicbot_downloader::{DownloadConfig, DownloadManager};
use musicbot_extractor::audio::AudioProcessor;
use tracing::{info, instrument};

use crate::WorkerState;

#[instrument(skip(state))]
pub async fn process_job(state: &WorkerState, job: &DownloadJob) -> Result<(), anyhow::Error> {
    info!(job_id = %job.id, title = %job.track_title, "Processing download");

    let start = std::time::Instant::now();
    let query = match &job.track_artist {
        Some(artist) if !artist.trim().is_empty() => format!("{} {}", artist, job.track_title),
        _ => job.track_title.clone(),
    };

    let track = if let Some(ref url) = job.url {
        TrackInfo {
            title: job.track_title.clone(),
            artist: job.track_artist.clone().unwrap_or_default(),
            album: None,
            genre: None,
            label: None,
            release_date: None,
            duration_seconds: None,
            cover_art_url: None,
            links: StreamingLinks {
                shazam: None,
                spotify: None,
                apple_music: None,
                youtube: Some(url.clone()),
                deezer: None,
            },
            raw: None,
        }
    } else {
        match state.recognizer.search_track(&query, 1).await {
            Ok(mut tracks) if !tracks.is_empty() => tracks.remove(0),
            _ => TrackInfo {
                title: job.track_title.clone(),
                artist: job.track_artist.clone().unwrap_or_default(),
                album: None,
                genre: None,
                label: None,
                release_date: None,
                duration_seconds: None,
                cover_art_url: None,
                links: StreamingLinks {
                    shazam: None,
                    spotify: None,
                    apple_music: None,
                    youtube: None,
                    deezer: None,
                },
                raw: None,
            },
        }
    };

    let dl_config = DownloadConfig {
        download_dir: state.config.download.dir.clone(),
        max_size_mb: state.config.download.max_size_mb,
        expiry_hours: state.config.download.expiry_hours,
    };
    let manager = DownloadManager::new(
        dl_config,
        AudioProcessor::new(state.config.download.dir.clone()),
    );

    match manager
        .download_track(&track, job.format.clone(), job.quality.clone())
        .await
    {
        Ok(res) => {
            let elapsed = start.elapsed();
            info!(
                job_id = %job.id,
                file_path = %res.file_path,
                file_size = res.file_size,
                time_ms = %elapsed.as_millis(),
                "Download job completed"
            );
            let _ = state
                .cache
                .set_download_url(&job.id.to_string(), &res.file_path, 3600)
                .await;
            state.cache.acknowledge(&job.id).await?;
        }
        Err(e) => {
            tracing::error!(job_id = %job.id, error = %e, "Download failed");
            if job.retry_count < job.max_retries {
                let mut retry_job = job.clone();
                retry_job.retry_count += 1;
                state.cache.enqueue_download(retry_job).await?;
                info!(
                    job_id = %job.id,
                    retry = job.retry_count + 1,
                    "Download requeued for retry"
                );
            } else {
                state.cache.acknowledge(&job.id).await?;
            }
        }
    }

    Ok(())
}

#[instrument(skip(state))]
pub async fn cleanup(state: &WorkerState) -> Result<u64, anyhow::Error> {
    let deleted = musicbot_downloader::cleanup::cleanup_old_files(
        &state.config.download.dir,
        state.config.download.expiry_hours,
    )
    .await?;
    Ok(deleted)
}
