use musicbot_common::{CacheProvider, JobQueue, MediaSourceType, PersonalizationProvider, Recognizer, RecognitionJob};
use tracing::{error, info, instrument};

use crate::WorkerState;

#[instrument(skip(state, job))]
pub async fn process_job(state: &WorkerState, job: &RecognitionJob) -> Result<(), anyhow::Error> {
    info!(job_id = %job.id, url = ?job.url, "Processing recognition");

    let start = std::time::Instant::now();

    let result = match job.media_source {
        MediaSourceType::Url => {
            if let Some(ref url) = job.url {
                state.recognizer.recognize_from_url(url).await
            } else {
                anyhow::bail!("URL job {} without URL", job.id);
            }
        }
        MediaSourceType::Audio | MediaSourceType::Voice | MediaSourceType::Video => {
            if let Some(ref path) = job.file_path {
                let audio_data = tokio::fs::read(path).await
                    .map_err(|e| anyhow::anyhow!("Failed to read audio file {}: {}", path, e))?;
                state.recognizer.recognize_from_audio(&audio_data).await
            } else {
                anyhow::bail!("{:?} job {} without file_path", job.media_source, job.id);
            }
        }
    };

    match result {
        Ok(recognition) => {
            let elapsed = start.elapsed();
            info!(job_id = %job.id, title = ?recognition.track.as_ref().map(|t| &t.title), confidence = recognition.confidence, time_ms = %elapsed.as_millis(), "Recognition completed");

            if let Some(ref track) = recognition.track {
                if let Some(ref hash) = recognition.fingerprint_hash {
                    let _ = state.cache.set_recognition(hash, track, 604800).await;
                }

                let _ = state.personalization.record_listen(job.user_id, track, None).await;
            }

            state.cache.acknowledge(&job.id).await?;
        }
        Err(e) => {
            error!(job_id = %job.id, error = %e, "Recognition failed");

            if job.retry_count < job.max_retries {
                let mut retry_job = job.clone();
                retry_job.retry_count += 1;
                state.cache.enqueue_recognition(retry_job).await?;
                info!(job_id = %job.id, retry = job.retry_count + 1, "Requeued for retry");
            } else {
                state.cache.acknowledge(&job.id).await?;
            }
        }
    }

    Ok(())
}
