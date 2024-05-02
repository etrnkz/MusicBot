use musicbot_common::BotError;
use tracing::instrument;

use crate::Cache;

impl Cache {
    #[instrument(skip(self))]
    pub async fn increment_rate_limit(
        &self,
        user_id: i64,
        action: &str,
        window_secs: u64,
    ) -> Result<u64, BotError> {
        let key = Cache::build_key(&["ratelimit", &user_id.to_string(), action]);
        let count: u64 = redis::cmd("INCR")
            .arg(&key)
            .query_async(&mut self.conn.clone())
            .await
            .map_err(|e| BotError::Redis(format!("INCR failed: {e}")))?;

        if count == 1 {
            let _: () = redis::cmd("EXPIRE")
                .arg(&key)
                .arg(window_secs)
                .query_async(&mut self.conn.clone())
                .await
                .map_err(|e| BotError::Redis(format!("EXPIRE failed: {e}")))?;
        }

        Ok(count)
    }

    #[instrument(skip(self))]
    pub async fn check_rate_limit(
        &self,
        user_id: i64,
        action: &str,
        max_count: u64,
        window_secs: u64,
    ) -> Result<bool, BotError> {
        let key = Cache::build_key(&["ratelimit", &user_id.to_string(), action]);
        let count: Option<u64> = redis::cmd("GET")
            .arg(&key)
            .query_async(&mut self.conn.clone())
            .await
            .map_err(|e| BotError::Redis(format!("GET failed: {e}")))?;

        let current = count.unwrap_or(0);
        if current >= max_count {
            return Ok(false);
        }

        self.increment_rate_limit(user_id, action, window_secs).await?;
        Ok(true)
    }

    #[instrument(skip(self))]
    pub async fn get_ttl(&self, key: &str) -> Result<Option<u64>, BotError> {
        let ttl: i64 = redis::cmd("TTL")
            .arg(key)
            .query_async(&mut self.conn.clone())
            .await
            .map_err(|e| BotError::Redis(format!("TTL failed: {e}")))?;
        if ttl > 0 {
            Ok(Some(ttl as u64))
        } else {
            Ok(None)
        }
    }
}
