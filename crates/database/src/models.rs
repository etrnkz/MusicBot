use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct UserRow {
    pub id: i64,
    pub username: Option<String>,
    pub first_name: String,
    pub last_name: Option<String>,
    pub language_code: Option<String>,
    pub is_premium: bool,
    pub is_banned: bool,
    pub total_recognitions: i64,
    pub total_downloads: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct RecognitionRow {
    pub id: Uuid,
    pub user_id: i64,
    pub media_source: String,
    pub source_identifier: Option<String>,
    pub status: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub release_date: Option<String>,
    pub duration_seconds: Option<f64>,
    pub cover_art_url: Option<String>,
    pub shazam_url: Option<String>,
    pub spotify_url: Option<String>,
    pub apple_music_url: Option<String>,
    pub youtube_url: Option<String>,
    pub deezer_url: Option<String>,
    pub confidence: Option<f64>,
    pub fingerprint_hash: Option<String>,
    pub raw_response: Option<serde_json::Value>,
    pub error_message: Option<String>,
    pub processing_time_ms: Option<i32>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct DownloadRow {
    pub id: Uuid,
    pub user_id: i64,
    pub recognition_id: Option<Uuid>,
    pub track_title: String,
    pub track_artist: Option<String>,
    pub file_format: String,
    pub file_size_bytes: Option<i64>,
    pub file_path: Option<String>,
    pub status: String,
    pub error_message: Option<String>,
    pub is_album: bool,
    pub album_title: Option<String>,
    pub zip_path: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct UserPreferencesRow {
    pub user_id: i64,
    pub audio_format: String,
    pub audio_quality: String,
    pub auto_download: bool,
    pub send_cover_art: bool,
    pub preferred_metadata_source: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
