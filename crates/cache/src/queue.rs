use async_trait::async_trait;
use musicbot_common::{BotError, DownloadJob, JobQueue, RecognitionJob};
use tracing::instrument;
use uuid::Uuid;

use crate::Cache;

const RECOGNITION_QUEUE: &str = "queue:recognition";
const DOWNLOAD_QUEUE: &str = "queue:download";
const PROCESSING_SET: &str = "queue:processing";

#[async_trait]
impl JobQueue for Cache {
    #[instrument(skip(self))]
    async fn enqueue_recognition(&self, job: RecognitionJob) -> Result<(), BotError> {
        let json = serde_json::to_string(&job)?;
        let mut conn = self.conn.clone();
        redis::cmd("LPUSH")
            .arg(RECOGNITION_QUEUE)
            .arg(&json)
            .query_async::<()>(&mut conn)
            .await
            .map_err(|e| BotError::JobQueue(format!("Enqueue failed: {e}")))?;
        tracing::debug!(job_id = %job.id, "Enqueued recognition job");
        Ok(())
    }

    #[instrument(skip(self))]
    async fn dequeue_recognition(&self) -> Result<Option<RecognitionJob>, BotError> {
        let mut conn = self.conn.clone();
        let result: Option<String> = redis::cmd("BRPOPLPUSH")
            .arg(RECOGNITION_QUEUE)
            .arg(format!("{}:{}", PROCESSING_SET, RECOGNITION_QUEUE))
            .arg(5)
            .query_async(&mut conn)
            .await
            .map_err(|e| BotError::JobQueue(format!("Dequeue failed: {e}")))?;

        match result {
            Some(json) => {
                let job: RecognitionJob = serde_json::from_str(&json)
                    .map_err(|e| BotError::JobQueue(format!("Deserialization failed: {e}")))?;
                Ok(Some(job))
            }
            None => Ok(None),
        }
    }

    #[instrument(skip(self))]
    async fn enqueue_download(&self, job: DownloadJob) -> Result<(), BotError> {
        let json = serde_json::to_string(&job)?;
        let mut conn = self.conn.clone();
        redis::cmd("LPUSH")
            .arg(DOWNLOAD_QUEUE)
            .arg(&json)
            .query_async::<()>(&mut conn)
            .await
            .map_err(|e| BotError::JobQueue(format!("Enqueue failed: {e}")))?;
        tracing::debug!(job_id = %job.id, "Enqueued download job");
        Ok(())
    }

    #[instrument(skip(self))]
    async fn dequeue_download(&self) -> Result<Option<DownloadJob>, BotError> {
        let mut conn = self.conn.clone();
        let result: Option<String> = redis::cmd("BRPOPLPUSH")
            .arg(DOWNLOAD_QUEUE)
            .arg(format!("{}:{}", PROCESSING_SET, DOWNLOAD_QUEUE))
            .arg(5)
            .query_async(&mut conn)
            .await
            .map_err(|e| BotError::JobQueue(format!("Dequeue failed: {e}")))?;

        match result {
            Some(json) => {
                let job: DownloadJob = serde_json::from_str(&json)
                    .map_err(|e| BotError::JobQueue(format!("Deserialization failed: {e}")))?;
                Ok(Some(job))
            }
            None => Ok(None),
        }
    }

    #[instrument(skip(self))]
    async fn acknowledge(&self, job_id: &Uuid) -> Result<(), BotError> {
        let processing_key_rec = format!("{}:{}", PROCESSING_SET, RECOGNITION_QUEUE);
        let processing_key_dl = format!("{}:{}", PROCESSING_SET, DOWNLOAD_QUEUE);
        let job_json = serde_json::to_string(&job_id)?;

        let mut conn = self.conn.clone();
        let _: () = redis::cmd("LREM")
            .arg(&processing_key_rec)
            .arg(1)
            .arg(&job_json)
            .query_async(&mut conn)
            .await
            .map_err(|e| BotError::JobQueue(format!("Acknowledge failed: {e}")))?;

        let mut conn = self.conn.clone();
        let _: () = redis::cmd("LREM")
            .arg(&processing_key_dl)
            .arg(1)
            .arg(&job_json)
            .query_async(&mut conn)
            .await
            .map_err(|e| BotError::JobQueue(format!("Acknowledge failed: {e}")))?;
        Ok(())
    }

    #[instrument(skip(self))]
    async fn requeue(&self, job_id: &Uuid, delay_secs: u64) -> Result<(), BotError> {
        let processing_key_rec = format!("{}:{}", PROCESSING_SET, RECOGNITION_QUEUE);
        let processing_key_dl = format!("{}:{}", PROCESSING_SET, DOWNLOAD_QUEUE);

        let mut conn = self.conn.clone();
        let job_json: Option<String> = redis::cmd("LINDEX")
            .arg(&processing_key_rec)
            .arg(-1)
            .query_async(&mut conn)
            .await
            .map_err(|e| BotError::JobQueue(format!("Requeue failed: {e}")))?;

        if let Some(json) = job_json {
            let mut conn = self.conn.clone();
            let _: () = redis::cmd("LREM")
                .arg(&processing_key_rec)
                .arg(1)
                .arg(&json)
                .query_async(&mut conn)
                .await
                .map_err(|e| BotError::JobQueue(format!("Requeue remove failed: {e}")))?;

            if delay_secs > 0 {
                let delayed_key = format!("queue:delayed:{}", job_id);
                self.set_ex(&delayed_key, &json, delay_secs).await?;
            } else {
                let mut conn = self.conn.clone();
                let _: () = redis::cmd("RPUSH")
                    .arg(RECOGNITION_QUEUE)
                    .arg(&json)
                    .query_async(&mut conn)
                    .await
                    .map_err(|e| BotError::JobQueue(format!("Requeue push failed: {e}")))?;
            }
            return Ok(());
        }

        let mut conn = self.conn.clone();
        let job_json: Option<String> = redis::cmd("LINDEX")
            .arg(&processing_key_dl)
            .arg(-1)
            .query_async(&mut conn)
            .await
            .map_err(|e| BotError::JobQueue(format!("Requeue failed: {e}")))?;

        if let Some(json) = job_json {
            let mut conn = self.conn.clone();
            let _: () = redis::cmd("LREM")
                .arg(&processing_key_dl)
                .arg(1)
                .arg(&json)
                .query_async(&mut conn)
                .await
                .map_err(|e| BotError::JobQueue(format!("Requeue remove failed: {e}")))?;

            if delay_secs > 0 {
                let delayed_key = format!("queue:delayed:{}", job_id);
                self.set_ex(&delayed_key, &json, delay_secs).await?;
            } else {
                let mut conn = self.conn.clone();
                let _: () = redis::cmd("RPUSH")
                    .arg(DOWNLOAD_QUEUE)
                    .arg(&json)
                    .query_async(&mut conn)
                    .await
                    .map_err(|e| BotError::JobQueue(format!("Requeue push failed: {e}")))?;
            }
        }
        Ok(())
    }

    #[instrument(skip(self))]
    async fn queue_length(&self, queue_type: &str) -> Result<u64, BotError> {
        let key = match queue_type {
            "recognition" => RECOGNITION_QUEUE,
            "download" => DOWNLOAD_QUEUE,
            _ => return Err(BotError::JobQueue(format!("Unknown queue type: {queue_type}"))),
        };
        let mut conn = self.conn.clone();
        let length: u64 = redis::cmd("LLEN")
            .arg(key)
            .query_async(&mut conn)
            .await
            .map_err(|e| BotError::JobQueue(format!("LLEN failed: {e}")))?;
        Ok(length)
    }
}
