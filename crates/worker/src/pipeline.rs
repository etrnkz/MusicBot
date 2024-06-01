use std::sync::Arc;
use std::time::Duration;

use musicbot_common::JobQueue;
use tokio::time::sleep;
use tracing::{error, info, instrument};

use crate::WorkerState;

pub async fn run(state: WorkerState) -> anyhow::Result<()> {
    let state = Arc::new(state);

    info!("Worker pipeline started");

    let recog_state = state.clone();
    let recog_handle = tokio::spawn(async move {
        loop {
            if let Err(e) = recognition_worker(&recog_state).await {
                error!(error = %e, "Recognition worker error");
            }
            sleep(Duration::from_secs(1)).await;
        }
    });

    let dl_state = state.clone();
    let dl_handle = tokio::spawn(async move {
        loop {
            if let Err(e) = download_worker(&dl_state).await {
                error!(error = %e, "Download worker error");
            }
            sleep(Duration::from_secs(1)).await;
        }
    });

    let cleanup_state = state.clone();
    let cleanup_handle = tokio::spawn(async move {
        loop {
            sleep(Duration::from_secs(1800)).await;
            if let Err(e) = cleanup::run(&cleanup_state).await {
                error!(error = %e, "Cleanup error");
            }
        }
    });

    let rec_gen_state = state.clone();
    let rec_gen_handle = tokio::spawn(async move {
        loop {
            sleep(Duration::from_secs(3600)).await;
            if let Err(e) = recommendation_worker(&rec_gen_state).await {
                error!(error = %e, "Recommendation worker error");
            }
        }
    });

    tokio::select! {
        _ = recog_handle => {}
        _ = dl_handle => {}
        _ = cleanup_handle => {}
        _ = rec_gen_handle => {}
    }

    Ok(())
}

#[instrument(skip(state))]
async fn recognition_worker(state: &WorkerState) -> Result<(), anyhow::Error> {
    let mut recog_count = 0u64;

    loop {
        let mut did_work = false;
        if let Some(job) = state.cache.dequeue_recognition().await? {
            did_work = true;
            info!(job_id = %job.id, "Processing recognition job");
            if let Err(e) = crate::recognition::process_job(state, &job).await {
                error!(job_id = %job.id, error = %e, "Failed to process recognition job");
            }
            recog_count += 1;
        }

        if let Some(job) = state.cache.dequeue_download().await? {
            did_work = true;
            info!(job_id = %job.id, "Processing download job");
            if let Err(e) = crate::download::process_job(state, &job).await {
                error!(job_id = %job.id, error = %e, "Failed to process download job");
            }
        }

        if !did_work {
            sleep(Duration::from_millis(200)).await;
        }

        if recog_count >= 100 {
            info!(processed = recog_count, "Recognition worker checkpoint");
            recog_count = 0;
        }
    }
}

#[instrument(skip(state))]
async fn download_worker(state: &WorkerState) -> Result<(), anyhow::Error> {
    loop {
        if let Some(job) = state.cache.dequeue_download().await? {
            info!(job_id = %job.id, "Download worker processing job");
            if let Err(e) = crate::download::process_job(state, &job).await {
                error!(job_id = %job.id, error = %e, "Download job failed");
            }
        }
        sleep(Duration::from_millis(200)).await;
    }
}

mod cleanup {
    use super::*;
    use tracing::instrument;

    #[instrument(skip(state))]
    pub async fn run(state: &WorkerState) -> Result<(), anyhow::Error> {
        info!("Running cleanup cycle");
        let expired = crate::download::cleanup(state).await?;
        if expired > 0 {
            info!(expired_count = expired, "Cleaned up expired downloads");
        }
        match musicbot_downloader::cleanup::cleanup_old_files(
            &state.config.download.dir,
            state.config.download.expiry_hours,
        ).await {
            Ok(removed) => {
                if removed > 0 {
                    info!(removed_files = removed, "Cleaned up expired download files");
                }
            }
            Err(e) => {
                error!(error = %e, "File cleanup failed");
            }
        }
        Ok(())
    }
}

#[instrument(skip(_state))]
async fn recommendation_worker(_state: &WorkerState) -> Result<(), anyhow::Error> {
    info!("Running recommendation cache warm-up");
    Ok(())
}
