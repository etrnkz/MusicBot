use async_trait::async_trait;
use musicbot_cache::Cache;
use musicbot_common::{
    BotError, CreateMemoryRequest, SongMemory, SongMemoryStore, TrackInfo,
};
use musicbot_database::Database;
use tracing::instrument;
use uuid::Uuid;

pub struct MemoryService {
    db: Database,
    #[allow(dead_code)]
    cache: Cache,
}

impl MemoryService {
    pub fn new(db: Database, cache: Cache) -> Self {
        Self { db, cache }
    }
}

#[async_trait]
impl SongMemoryStore for MemoryService {
    #[instrument(skip(self))]
    async fn save_memory(&self, user_id: i64, req: &CreateMemoryRequest) -> Result<SongMemory, BotError> {
        let id = Uuid::new_v4().to_string();
        let now = chrono::Utc::now();

        sqlx::query(
            "INSERT INTO song_memories (id, user_id, track_id, emotion, location, moment, tags, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"
        )
        .bind(&id)
        .bind(user_id)
        .bind(&req.track_id)
        .bind(&req.emotion)
        .bind(&req.location)
        .bind(&req.moment)
        .bind(serde_json::to_value(&req.tags).unwrap_or_else(|_| serde_json::json!([])))
        .bind(now)
        .execute(self.db.pool())
        .await?;

        Ok(SongMemory {
            id,
            user_id,
            track: track_from_id(&req.track_id),
            emotion: req.emotion.clone(),
            location: req.location.clone(),
            moment: req.moment.clone(),
            timestamp: now,
            tags: req.tags.clone(),
        })
    }

    #[instrument(skip(self))]
    async fn get_memories(&self, user_id: i64) -> Result<Vec<SongMemory>, BotError> {
        let rows = sqlx::query_as::<_, (String, i64, String, String, Option<String>, String, serde_json::Value, chrono::DateTime<chrono::Utc>)>(
            "SELECT id, user_id, track_id, emotion, location, moment, tags, created_at FROM song_memories WHERE user_id = $1 ORDER BY created_at DESC"
        )
        .bind(user_id)
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows.into_iter().map(|(id, uid, track_id, emotion, location, moment, tags_json, ts)| {
            let tags: Vec<String> = serde_json::from_value(tags_json).unwrap_or_default();
            SongMemory {
                id,
                user_id: uid,
                track: track_from_id(&track_id),
                emotion,
                location,
                moment,
                timestamp: ts,
                tags,
            }
        }).collect())
    }

    #[instrument(skip(self))]
    async fn get_memories_by_emotion(&self, user_id: i64, emotion: &str) -> Result<Vec<SongMemory>, BotError> {
        let rows = sqlx::query_as::<_, (String, i64, String, String, Option<String>, String, serde_json::Value, chrono::DateTime<chrono::Utc>)>(
            "SELECT id, user_id, track_id, emotion, location, moment, tags, created_at FROM song_memories WHERE user_id = $1 AND LOWER(emotion) = LOWER($2) ORDER BY created_at DESC"
        )
        .bind(user_id)
        .bind(emotion)
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows.into_iter().map(|(id, uid, tid, emotion, location, moment, tags_json, ts)| {
            let tags: Vec<String> = serde_json::from_value(tags_json).unwrap_or_default();
            SongMemory {
                id,
                user_id: uid,
                track: track_from_id(&tid),
                emotion,
                location,
                moment,
                timestamp: ts,
                tags,
            }
        }).collect())
    }

    #[instrument(skip(self))]
    async fn get_memories_by_tag(&self, user_id: i64, tag: &str) -> Result<Vec<SongMemory>, BotError> {
        let all = self.get_memories(user_id).await?;
        Ok(all.into_iter().filter(|m| m.tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase())).collect())
    }

    #[instrument(skip(self))]
    async fn delete_memory(&self, user_id: i64, memory_id: &str) -> Result<(), BotError> {
        sqlx::query("DELETE FROM song_memories WHERE id = $1 AND user_id = $2")
            .bind(memory_id)
            .bind(user_id)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    #[instrument(skip(self))]
    async fn generate_memory_playlist(&self, user_id: i64, tag: Option<&str>) -> Result<Vec<TrackInfo>, BotError> {
        let memories = match tag {
            Some(t) => self.get_memories_by_tag(user_id, t).await?,
            None => self.get_memories(user_id).await?,
        };
        Ok(memories.into_iter().map(|m| m.track).collect())
    }
}

fn track_from_id(track_id: &str) -> TrackInfo {
    let trimmed = track_id.trim();
    let (title, artist) = if let Some((a, t)) = trimmed.split_once(" - ") {
        (t.trim().to_string(), a.trim().to_string())
    } else {
        (
            if trimmed.is_empty() { "Memory Track".to_string() } else { trimmed.to_string() },
            String::new(),
        )
    };
    TrackInfo {
        title,
        artist,
        album: None,
        genre: None,
        label: None,
        release_date: None,
        duration_seconds: None,
        cover_art_url: None,
        links: musicbot_common::StreamingLinks {
            shazam: None,
            spotify: None,
            apple_music: None,
            youtube: None,
            deezer: None,
        },
        raw: None,
    }
}
