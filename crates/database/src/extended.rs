use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgPool;

pub struct ExtendedRepository {
    pool: PgPool,
}

impl ExtendedRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    // ─── User Languages ──────────────────────────────────────────────

    pub async fn get_user_language(&self, user_id: i64) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT bot_language FROM user_languages WHERE user_id = $1")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
    }

    pub async fn upsert_user_language(
        &self,
        user_id: i64,
        bot_language: &str,
        lyrics_language: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"INSERT INTO user_languages (user_id, bot_language, preferred_lyrics_language)
               VALUES ($1, $2, $3)
               ON CONFLICT (user_id) DO UPDATE SET
                   bot_language = EXCLUDED.bot_language,
                   preferred_lyrics_language = EXCLUDED.preferred_lyrics_language,
                   updated_at = NOW()"#
        )
        .bind(user_id)
        .bind(bot_language)
        .bind(lyrics_language)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ─── Lyrics ──────────────────────────────────────────────────────

    pub async fn get_lyrics(&self, title: &str, artist: &str) -> Result<Option<(String, Option<Value>, Option<Value>, String, bool, bool)>, sqlx::Error> {
        sqlx::query_as::<_, (String, Option<Value>, Option<Value>, String, bool, bool)>(
            "SELECT plain_lyrics, synced_lyrics, translated_lyrics, language, is_instrumental, is_explicit FROM lyrics WHERE track_title = $1 AND track_artist = $2 ORDER BY last_fetched_at DESC LIMIT 1"
        )
        .bind(title)
        .bind(artist)
        .fetch_optional(&self.pool)
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn upsert_lyrics(&self, title: &str, artist: &str, source: &str, plain: Option<&str>, synced: Option<&Value>, language: &str, instrumental: bool, explicit: bool) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"INSERT INTO lyrics (track_title, track_artist, source, plain_lyrics, synced_lyrics, language, is_instrumental, is_explicit)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
               ON CONFLICT (track_title, track_artist, source) DO UPDATE SET
                   plain_lyrics = EXCLUDED.plain_lyrics,
                   synced_lyrics = EXCLUDED.synced_lyrics,
                   language = EXCLUDED.language,
                   is_instrumental = EXCLUDED.is_instrumental,
                   is_explicit = EXCLUDED.is_explicit,
                   last_fetched_at = NOW()"#
        )
        .bind(title)
        .bind(artist)
        .bind(source)
        .bind(plain)
        .bind(synced)
        .bind(language)
        .bind(instrumental)
        .bind(explicit)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ─── User Moods ──────────────────────────────────────────────────

    pub async fn set_user_mood(&self, user_id: i64, mood_tag: &str, context: Option<&str>) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"INSERT INTO user_moods (user_id, mood_tag, context, last_used_at)
               VALUES ($1, $2, $3, NOW())
               ON CONFLICT (user_id, mood_tag, context) DO UPDATE SET
                   weight = user_moods.weight + 1,
                   last_used_at = NOW()"#
        )
        .bind(user_id)
        .bind(mood_tag)
        .bind(context)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_user_moods(&self, user_id: i64) -> Result<Vec<(String, f64, Option<DateTime<Utc>>)>, sqlx::Error> {
        sqlx::query_as::<_, (String, f64, Option<DateTime<Utc>>)>(
            "SELECT mood_tag, weight, last_used_at FROM user_moods WHERE user_id = $1 ORDER BY weight DESC"
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
    }

    // ─── Recommendation Cache ────────────────────────────────────────

    pub async fn get_cached_recommendations(&self, user_id: i64, seed: &str) -> Result<Option<Value>, sqlx::Error> {
        let row: Option<(Value,)> = sqlx::query_as(
            "SELECT recommendations FROM recommendation_cache WHERE user_id = $1 AND seed_track = $2 AND expires_at > NOW() ORDER BY created_at DESC LIMIT 1"
        )
        .bind(user_id)
        .bind(seed)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(v,)| v))
    }

    pub async fn cache_recommendations(&self, user_id: i64, seed: &str, recommendations: &Value, context: Option<&str>, ttl_hours: i64) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO recommendation_cache (user_id, seed_track, recommendations, context, expires_at) VALUES ($1, $2, $3, $4, NOW() + $5 * INTERVAL '1 hour')"
        )
        .bind(user_id)
        .bind(seed)
        .bind(recommendations)
        .bind(context)
        .bind(ttl_hours)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ─── Listening History ───────────────────────────────────────────

    pub async fn get_recent_tracks(&self, user_id: i64, limit: i64) -> Result<Vec<(String, Option<String>, Option<String>, Option<String>)>, sqlx::Error> {
        sqlx::query_as::<_, (String, Option<String>, Option<String>, Option<String>)>(
            "SELECT DISTINCT ON (track_title, track_artist) track_title, track_artist, genre, mood_tag FROM user_listening_history WHERE user_id = $1 ORDER BY track_title, track_artist, listened_at DESC LIMIT $2"
        )
        .bind(user_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
    }

    // ─── Extended Preferences ────────────────────────────────────────

    pub async fn get_recommendation_style(&self, user_id: i64) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT preferred_recommendation_style FROM extended_preferences WHERE user_id = $1")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
    }

    pub async fn upsert_extended_preferences(
        &self,
        user_id: i64,
        style: Option<&str>,
        explicit_filter: Option<bool>,
        genres: Option<&Value>,
        energy: Option<&str>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"INSERT INTO extended_preferences (user_id, preferred_recommendation_style, explicit_content_filter, favorite_genres, listening_energy_level)
               VALUES ($1, COALESCE($2, 'balanced'), COALESCE($3, true), COALESCE($4, '[]'::jsonb), COALESCE($5, 'medium'))
               ON CONFLICT (user_id) DO UPDATE SET
                   preferred_recommendation_style = COALESCE($2, extended_preferences.preferred_recommendation_style),
                   explicit_content_filter = COALESCE($3, extended_preferences.explicit_content_filter),
                   favorite_genres = COALESCE($4, extended_preferences.favorite_genres),
                   listening_energy_level = COALESCE($5, extended_preferences.listening_energy_level),
                   updated_at = NOW()"#
        )
        .bind(user_id)
        .bind(style)
        .bind(explicit_filter)
        .bind(genres)
        .bind(energy)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
