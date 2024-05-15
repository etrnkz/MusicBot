use async_trait::async_trait;
use chrono::Utc;
use musicbot_common::{BotError, Playlist, PlaylistManager, PlaylistTrack};
use musicbot_database::Database;
use tracing::instrument;
use uuid::Uuid;

#[derive(Clone)]
pub struct PlaylistService {
    db: Database,
}

impl PlaylistService {
    pub fn new(db: Database) -> Self {
        Self { db }
    }
}

#[async_trait]
impl PlaylistManager for PlaylistService {
    #[instrument(skip(self))]
    async fn create_playlist(&self, user_id: i64, name: &str, description: Option<&str>) -> Result<Playlist, BotError> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO playlists (id, user_id, name, description) VALUES ($1, $2, $3, $4)"
        )
        .bind(id)
        .bind(user_id)
        .bind(name)
        .bind(description)
        .execute(self.db.pool())
        .await?;

        Ok(Playlist {
            id,
            user_id,
            name: name.to_string(),
            description: description.map(String::from),
            cover_art_url: None,
            is_public: false,
            track_count: 0,
            total_duration_seconds: 0.0,
            tracks: vec![],
            created_at: now,
            updated_at: now,
        })
    }

    #[instrument(skip(self))]
    async fn get_playlist(&self, playlist_id: &Uuid) -> Result<Option<Playlist>, BotError> {
        let row = sqlx::query_as::<_, (Uuid, i64, String, Option<String>, Option<String>, bool, i32, f64, chrono::DateTime<Utc>, chrono::DateTime<Utc>)>(
            "SELECT id, user_id, name, description, cover_art_url, is_public, track_count, total_duration_seconds, created_at, updated_at FROM playlists WHERE id = $1"
        )
        .bind(playlist_id)
        .fetch_optional(self.db.pool())
        .await?;

        match row {
            Some((id, uid, name, desc, cover, public, count, duration, created, updated)) => {
                let tracks = sqlx::query_as::<_, (Uuid, String, Option<String>, Option<String>, Option<f64>, Option<String>, Option<String>, Option<String>, i32)>(
                    "SELECT id, track_title, track_artist, track_album, track_duration_seconds, cover_art_url, spotify_url, youtube_url, position FROM playlist_tracks WHERE playlist_id = $1 ORDER BY position"
                )
                .bind(playlist_id)
                .fetch_all(self.db.pool())
                .await?;

                Ok(Some(Playlist {
                    id, user_id: uid, name, description: desc, cover_art_url: cover,
                    is_public: public, track_count: count as u32, total_duration_seconds: duration,
                    tracks: tracks.into_iter().map(|(tid, title, artist, album, dur, cover_url, sp_url, yt_url, pos)| PlaylistTrack {
                        id: tid, title, artist, album, duration_seconds: dur,
                        cover_art_url: cover_url, spotify_url: sp_url, youtube_url: yt_url, position: pos as u32,
                    }).collect(),
                    created_at: created, updated_at: updated,
                }))
            }
            None => Ok(None),
        }
    }

    #[instrument(skip(self))]
    async fn list_user_playlists(&self, user_id: i64) -> Result<Vec<Playlist>, BotError> {
        let rows = sqlx::query_as::<_, (Uuid, String, Option<String>, i32, f64, chrono::DateTime<Utc>)>(
            "SELECT id, name, description, track_count, total_duration_seconds, updated_at FROM playlists WHERE user_id = $1 ORDER BY updated_at DESC"
        )
        .bind(user_id)
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows.into_iter().map(|(id, name, desc, count, dur, updated)| Playlist {
            id, user_id, name, description: desc, cover_art_url: None,
            is_public: false, track_count: count as u32, total_duration_seconds: dur,
            tracks: vec![], created_at: updated, updated_at: updated,
        }).collect())
    }

    #[instrument(skip(self))]
    async fn add_track(&self, playlist_id: &Uuid, track: &PlaylistTrack) -> Result<(), BotError> {
        let next_pos: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position), 0) + 1 FROM playlist_tracks WHERE playlist_id = $1"
        )
        .bind(playlist_id)
        .fetch_one(self.db.pool())
        .await?;

        sqlx::query(
            "INSERT INTO playlist_tracks (playlist_id, track_title, track_artist, track_album, track_duration_seconds, cover_art_url, spotify_url, youtube_url, position) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)"
        )
        .bind(playlist_id)
        .bind(&track.title)
        .bind(&track.artist)
        .bind(&track.album)
        .bind(track.duration_seconds)
        .bind(&track.cover_art_url)
        .bind(&track.spotify_url)
        .bind(&track.youtube_url)
        .bind(next_pos)
        .execute(self.db.pool())
        .await?;

        sqlx::query(
            "UPDATE playlists SET track_count = track_count + 1, total_duration_seconds = total_duration_seconds + COALESCE($2, 0), updated_at = NOW() WHERE id = $1"
        )
        .bind(playlist_id)
        .bind(track.duration_seconds.unwrap_or(0.0))
        .execute(self.db.pool())
        .await?;

        Ok(())
    }

    #[instrument(skip(self))]
    async fn remove_track(&self, playlist_id: &Uuid, track_id: &Uuid) -> Result<(), BotError> {
        let track = sqlx::query_as::<_, (Option<f64>,)>(
            "SELECT track_duration_seconds FROM playlist_tracks WHERE id = $1 AND playlist_id = $2"
        )
        .bind(track_id)
        .bind(playlist_id)
        .fetch_optional(self.db.pool())
        .await?;

        sqlx::query("DELETE FROM playlist_tracks WHERE id = $1 AND playlist_id = $2")
            .bind(track_id)
            .bind(playlist_id)
            .execute(self.db.pool())
            .await?;

        if let Some((dur,)) = track {
            sqlx::query(
                "UPDATE playlists SET track_count = GREATEST(track_count - 1, 0), total_duration_seconds = GREATEST(total_duration_seconds - COALESCE($2, 0), 0), updated_at = NOW() WHERE id = $1"
            )
            .bind(playlist_id)
            .bind(dur.unwrap_or(0.0))
            .execute(self.db.pool())
            .await?;
        }

        Ok(())
    }

    #[instrument(skip(self))]
    async fn reorder_tracks(&self, playlist_id: &Uuid, track_ids: &[Uuid]) -> Result<(), BotError> {
        for (i, tid) in track_ids.iter().enumerate() {
            sqlx::query("UPDATE playlist_tracks SET position = $1 WHERE id = $2 AND playlist_id = $3")
                .bind(i as i32 + 1)
                .bind(tid)
                .bind(playlist_id)
                .execute(self.db.pool())
                .await?;
        }
        Ok(())
    }

    #[instrument(skip(self))]
    async fn rename_playlist(&self, playlist_id: &Uuid, name: &str) -> Result<(), BotError> {
        sqlx::query("UPDATE playlists SET name = $1, updated_at = NOW() WHERE id = $2")
            .bind(name)
            .bind(playlist_id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    #[instrument(skip(self))]
    async fn delete_playlist(&self, playlist_id: &Uuid) -> Result<(), BotError> {
        sqlx::query("DELETE FROM playlist_tracks WHERE playlist_id = $1")
            .bind(playlist_id)
            .execute(self.db.pool())
            .await?;
        sqlx::query("DELETE FROM playlists WHERE id = $1")
            .bind(playlist_id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    #[instrument(skip(self))]
    async fn export_playlist(&self, playlist_id: &Uuid) -> Result<String, BotError> {
        let playlist = self.get_playlist(playlist_id).await?
            .ok_or_else(|| BotError::NotFound("Playlist not found".into()))?;
        Ok(serde_json::to_string_pretty(&playlist)?)
    }

    #[instrument(skip(self))]
    async fn import_playlist(&self, user_id: i64, data: &str) -> Result<Playlist, BotError> {
        let imported: Playlist = serde_json::from_str(data)?;
        let playlist = self.create_playlist(user_id, &imported.name, imported.description.as_deref()).await?;
        for track in imported.tracks {
            self.add_track(&playlist.id, &track).await?;
        }
        self.get_playlist(&playlist.id).await?
            .ok_or_else(|| BotError::NotFound("Imported playlist not found".into()))
    }
}
