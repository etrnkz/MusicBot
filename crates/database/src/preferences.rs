use sqlx::PgPool;
use tracing::instrument;

use crate::models::UserPreferencesRow;

pub struct PreferencesRepository {
    pool: PgPool,
}

impl PreferencesRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    #[instrument(skip(self))]
    pub async fn get(&self, user_id: i64) -> Result<Option<UserPreferencesRow>, sqlx::Error> {
        sqlx::query_as::<_, UserPreferencesRow>(
            "SELECT * FROM user_preferences WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn upsert(
        &self,
        user_id: i64,
        audio_format: &str,
        audio_quality: &str,
        auto_download: bool,
        send_cover_art: bool,
        preferred_metadata_source: &str,
    ) -> Result<UserPreferencesRow, sqlx::Error> {
        sqlx::query_as::<_, UserPreferencesRow>(
            r#"
            INSERT INTO user_preferences
                (user_id, audio_format, audio_quality, auto_download, send_cover_art, preferred_metadata_source)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (user_id) DO UPDATE SET
                audio_format = EXCLUDED.audio_format,
                audio_quality = EXCLUDED.audio_quality,
                auto_download = EXCLUDED.auto_download,
                send_cover_art = EXCLUDED.send_cover_art,
                preferred_metadata_source = EXCLUDED.preferred_metadata_source,
                updated_at = NOW()
            RETURNING *
            "#,
        )
        .bind(user_id)
        .bind(audio_format)
        .bind(audio_quality)
        .bind(auto_download)
        .bind(send_cover_art)
        .bind(preferred_metadata_source)
        .fetch_one(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn update_format(&self, user_id: i64, audio_format: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            INSERT INTO user_preferences (user_id, audio_format)
            VALUES ($1, $2)
            ON CONFLICT (user_id) DO UPDATE SET audio_format = EXCLUDED.audio_format, updated_at = NOW()
            "#,
        )
        .bind(user_id)
        .bind(audio_format)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
