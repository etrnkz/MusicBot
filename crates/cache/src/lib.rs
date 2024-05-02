pub mod queue;
pub mod recognition;
pub mod session;

use std::time::Duration;

use musicbot_common::BotError;
use redis::aio::ConnectionManager;
use tracing::info;

#[derive(Clone)]
pub struct Cache {
    conn: ConnectionManager,
}

impl Cache {
    pub async fn connect(redis_url: &str) -> Result<Self, BotError> {
        info!("Connecting to Redis...");
        let client = redis::Client::open(redis_url)
            .map_err(|e| BotError::Redis(format!("Failed to create Redis client: {e}")))?;
        let conn = ConnectionManager::new(client)
            .await
            .map_err(|e| BotError::Redis(format!("Failed to connect to Redis: {e}")))?;
        info!("Redis connection established");
        Ok(Self { conn })
    }

    pub fn connection(&self) -> &ConnectionManager {
        &self.conn
    }

    pub async fn health_check(&self) -> Result<(), BotError> {
        let mut conn = self.conn.clone();
        redis::cmd("PING")
            .query_async::<String>(&mut conn)
            .await
            .map_err(|e| BotError::Redis(format!("Health check failed: {e}")))?;
        Ok(())
    }

    pub async fn set_ex(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), BotError> {
        let mut conn = self.conn.clone();
        redis::cmd("SETEX")
            .arg(key)
            .arg(ttl_secs)
            .arg(value)
            .query_async::<()>(&mut conn)
            .await
            .map_err(|e| BotError::Redis(format!("SETEX failed: {e}")))?;
        Ok(())
    }

    pub async fn get(&self, key: &str) -> Result<Option<String>, BotError> {
        let mut conn = self.conn.clone();
        redis::cmd("GET")
            .arg(key)
            .query_async::<Option<String>>(&mut conn)
            .await
            .map_err(|e| BotError::Redis(format!("GET failed: {e}")))
    }

    pub async fn del(&self, key: &str) -> Result<(), BotError> {
        let mut conn = self.conn.clone();
        redis::cmd("DEL")
            .arg(key)
            .query_async::<()>(&mut conn)
            .await
            .map_err(|e| BotError::Redis(format!("DEL failed: {e}")))
    }

    pub async fn exists(&self, key: &str) -> Result<bool, BotError> {
        let mut conn = self.conn.clone();
        redis::cmd("EXISTS")
            .arg(key)
            .query_async::<i32>(&mut conn)
            .await
            .map_err(|e| BotError::Redis(format!("EXISTS failed: {e}")))
            .map(|r| r > 0)
    }

    pub async fn acquire_lock(&self, key: &str, ttl_secs: u64) -> Result<bool, BotError> {
        let mut conn = self.conn.clone();
        let result: Option<String> = redis::cmd("SET")
            .arg(key)
            .arg("1")
            .arg("NX")
            .arg("EX")
            .arg(ttl_secs)
            .query_async(&mut conn)
            .await
            .map_err(|e| BotError::Redis(format!("Lock acquire failed: {e}")))?;
        Ok(result.is_some())
    }

    pub async fn release_lock(&self, key: &str) -> Result<(), BotError> {
        self.del(key).await
    }

    pub fn build_key(parts: &[&str]) -> String {
        parts.join(":")
    }
}

pub fn default_ttl() -> Duration {
    Duration::from_secs(86400)
}

pub fn recognition_cache_ttl() -> Duration {
    Duration::from_secs(604800)
}
