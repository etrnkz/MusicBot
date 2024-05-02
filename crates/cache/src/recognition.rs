use async_trait::async_trait;
use musicbot_common::{
    BotError, CacheProvider, TrackInfo, UserSession,
};
use tracing::instrument;

use crate::Cache;

const CACHE_PREFIX: &str = "recognition";
const DOWNLOAD_PREFIX: &str = "download_url";
const SESSION_PREFIX: &str = "session";

#[async_trait]
impl CacheProvider for Cache {
    #[instrument(skip(self))]
    async fn get_recognition(&self, fingerprint_hash: &str) -> Result<Option<TrackInfo>, BotError> {
        let key = Cache::build_key(&[CACHE_PREFIX, fingerprint_hash]);
        let data = self.get(&key).await?;
        match data {
            Some(json) => {
                let track: TrackInfo = serde_json::from_str(&json)
                    .map_err(|e| BotError::Redis(format!("Deserialization failed: {e}")))?;
                Ok(Some(track))
            }
            None => Ok(None),
        }
    }

    #[instrument(skip(self))]
    async fn set_recognition(
        &self,
        fingerprint_hash: &str,
        track: &TrackInfo,
        ttl_secs: u64,
    ) -> Result<(), BotError> {
        let key = Cache::build_key(&[CACHE_PREFIX, fingerprint_hash]);
        let json = serde_json::to_string(track)?;
        self.set_ex(&key, &json, ttl_secs).await
    }

    #[instrument(skip(self))]
    async fn get_download_url(&self, track_id: &str) -> Result<Option<String>, BotError> {
        let key = Cache::build_key(&[DOWNLOAD_PREFIX, track_id]);
        self.get(&key).await
    }

    #[instrument(skip(self))]
    async fn set_download_url(
        &self,
        track_id: &str,
        url: &str,
        ttl_secs: u64,
    ) -> Result<(), BotError> {
        let key = Cache::build_key(&[DOWNLOAD_PREFIX, track_id]);
        self.set_ex(&key, url, ttl_secs).await
    }

    #[instrument(skip(self))]
    async fn get_user_session(&self, user_id: i64) -> Result<Option<UserSession>, BotError> {
        let key = Cache::build_key(&[SESSION_PREFIX, &user_id.to_string()]);
        let data = self.get(&key).await?;
        match data {
            Some(json) => {
                let session: UserSession = serde_json::from_str(&json)
                    .map_err(|e| BotError::Redis(format!("Deserialization failed: {e}")))?;
                Ok(Some(session))
            }
            None => Ok(None),
        }
    }

    #[instrument(skip(self))]
    async fn set_user_session(
        &self,
        user_id: i64,
        session: &UserSession,
    ) -> Result<(), BotError> {
        let key = Cache::build_key(&[SESSION_PREFIX, &user_id.to_string()]);
        let json = serde_json::to_string(session)?;
        let ttl = crate::default_ttl().as_secs();
        self.set_ex(&key, &json, ttl).await
    }
}
