use chrono::{DateTime, Utc};
use sqlx::PgPool;
use tracing::instrument;
use uuid::Uuid;

use crate::models::{DownloadRow, RecognitionRow};

pub struct HistoryRepository {
    pool: PgPool,
}

impl HistoryRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    #[instrument(skip(self))]
    pub async fn insert_recognition(
        &self,
        user_id: i64,
        media_source: &str,
        source_identifier: Option<&str>,
        status: &str,
    ) -> Result<RecognitionRow, sqlx::Error> {
        sqlx::query_as::<_, RecognitionRow>(
            r#"
            INSERT INTO recognition_history (user_id, media_source, source_identifier, status)
            VALUES ($1, $2, $3, $4)
            RETURNING *
            "#,
        )
        .bind(user_id)
        .bind(media_source)
        .bind(source_identifier)
        .bind(status)
        .fetch_one(&self.pool)
        .await
    }

    #[allow(clippy::too_many_arguments)]
    #[instrument(skip(self))]
    pub async fn update_recognition_result(
        &self,
        id: Uuid,
        status: &str,
        title: Option<&str>,
        artist: Option<&str>,
        album: Option<&str>,
        genre: Option<&str>,
        label: Option<&str>,
        release_date: Option<&str>,
        duration_seconds: Option<f64>,
        cover_art_url: Option<&str>,
        shazam_url: Option<&str>,
        spotify_url: Option<&str>,
        apple_music_url: Option<&str>,
        youtube_url: Option<&str>,
        deezer_url: Option<&str>,
        confidence: Option<f64>,
        fingerprint_hash: Option<&str>,
        raw_response: Option<&serde_json::Value>,
        error_message: Option<&str>,
        processing_time_ms: Option<i32>,
    ) -> Result<RecognitionRow, sqlx::Error> {
        sqlx::query_as::<_, RecognitionRow>(
            r#"
            UPDATE recognition_history SET
                status = $2,
                title = $3,
                artist = $4,
                album = $5,
                genre = $6,
                label = $7,
                release_date = $8,
                duration_seconds = $9,
                cover_art_url = $10,
                shazam_url = $11,
                spotify_url = $12,
                apple_music_url = $13,
                youtube_url = $14,
                deezer_url = $15,
                confidence = $16,
                fingerprint_hash = $17,
                raw_response = $18,
                error_message = $19,
                processing_time_ms = $20
            WHERE id = $1
            RETURNING *
            "#,
        )
        .bind(id)
        .bind(status)
        .bind(title)
        .bind(artist)
        .bind(album)
        .bind(genre)
        .bind(label)
        .bind(release_date)
        .bind(duration_seconds)
        .bind(cover_art_url)
        .bind(shazam_url)
        .bind(spotify_url)
        .bind(apple_music_url)
        .bind(youtube_url)
        .bind(deezer_url)
        .bind(confidence)
        .bind(fingerprint_hash)
        .bind(raw_response)
        .bind(error_message)
        .bind(processing_time_ms)
        .fetch_one(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn get_recognition(&self, id: Uuid) -> Result<Option<RecognitionRow>, sqlx::Error> {
        sqlx::query_as::<_, RecognitionRow>(
            "SELECT * FROM recognition_history WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn get_user_recognitions(
        &self,
        user_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<RecognitionRow>, sqlx::Error> {
        sqlx::query_as::<_, RecognitionRow>(
            r#"
            SELECT * FROM recognition_history
            WHERE user_id = $1
            ORDER BY created_at DESC
            LIMIT $2 OFFSET $3
            "#,
        )
        .bind(user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn get_recognition_by_fingerprint(
        &self,
        fingerprint_hash: &str,
    ) -> Result<Option<RecognitionRow>, sqlx::Error> {
        sqlx::query_as::<_, RecognitionRow>(
            r#"
            SELECT * FROM recognition_history
            WHERE fingerprint_hash = $1 AND status = 'completed'
            ORDER BY created_at DESC
            LIMIT 1
            "#,
        )
        .bind(fingerprint_hash)
        .fetch_optional(&self.pool)
        .await
    }

    #[allow(clippy::too_many_arguments)]
    #[instrument(skip(self))]
    pub async fn insert_download(
        &self,
        user_id: i64,
        recognition_id: Option<Uuid>,
        track_title: &str,
        track_artist: Option<&str>,
        file_format: &str,
        is_album: bool,
        album_title: Option<&str>,
        expires_at: DateTime<Utc>,
    ) -> Result<DownloadRow, sqlx::Error> {
        sqlx::query_as::<_, DownloadRow>(
            r#"
            INSERT INTO download_history
                (user_id, recognition_id, track_title, track_artist, file_format, is_album, album_title, expires_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            RETURNING *
            "#,
        )
        .bind(user_id)
        .bind(recognition_id)
        .bind(track_title)
        .bind(track_artist)
        .bind(file_format)
        .bind(is_album)
        .bind(album_title)
        .bind(expires_at)
        .fetch_one(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn update_download_status(
        &self,
        id: Uuid,
        status: &str,
        file_path: Option<&str>,
        file_size_bytes: Option<i64>,
        error_message: Option<&str>,
        zip_path: Option<&str>,
    ) -> Result<DownloadRow, sqlx::Error> {
        sqlx::query_as::<_, DownloadRow>(
            r#"
            UPDATE download_history SET
                status = $2,
                file_path = $3,
                file_size_bytes = $4,
                error_message = $5,
                zip_path = $6
            WHERE id = $1
            RETURNING *
            "#,
        )
        .bind(id)
        .bind(status)
        .bind(file_path)
        .bind(file_size_bytes)
        .bind(error_message)
        .bind(zip_path)
        .fetch_one(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn get_user_downloads(
        &self,
        user_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<DownloadRow>, sqlx::Error> {
        sqlx::query_as::<_, DownloadRow>(
            r#"
            SELECT * FROM download_history
            WHERE user_id = $1
            ORDER BY created_at DESC
            LIMIT $2 OFFSET $3
            "#,
        )
        .bind(user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn get_expired_downloads(&self) -> Result<Vec<DownloadRow>, sqlx::Error> {
        sqlx::query_as::<_, DownloadRow>(
            r#"
            SELECT * FROM download_history
            WHERE expires_at < NOW() AND status = 'completed'
            "#,
        )
        .fetch_all(&self.pool)
        .await
    }

    #[instrument(skip(self))]
    pub async fn cleanup_expired_downloads(&self) -> Result<u64, sqlx::Error> {
        let result = sqlx::query(
            r#"
            UPDATE download_history SET status = 'expired'
            WHERE expires_at < NOW() AND status = 'completed'
            "#,
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected())
    }
}
