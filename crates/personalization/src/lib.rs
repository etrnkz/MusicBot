use async_trait::async_trait;
use musicbot_common::{
    BotError, EnergyLevel, GenreTag, MoodTag, PersonalizationProvider, TrackInfo,
    UserExtendedProfile,
};
use musicbot_cache::Cache;
use musicbot_database::Database;
use tracing::instrument;

#[derive(Clone)]
pub struct PersonalizationService {
    db: Database,
    cache: Cache,
}

impl PersonalizationService {
    pub fn new(db: Database, cache: Cache) -> Self {
        Self { db, cache }
    }
}

#[async_trait]
impl PersonalizationProvider for PersonalizationService {
    #[instrument(skip(self))]
    async fn get_profile(&self, user_id: i64) -> Result<UserExtendedProfile, BotError> {
        let cache_key = format!("profile:{user_id}");
        if let Some(cached) = self.cache.get(&cache_key).await? {
            if let Ok(profile) = serde_json::from_str(&cached) {
                return Ok(profile);
            }
        }

        let row = sqlx::query_as::<_, (String, String, String, bool, Option<String>, Option<Vec<String>>, Option<String>)>(
            "SELECT COALESCE(ulp.bot_language, 'en'), COALESCE(ulp.preferred_lyrics_language, 'en'), COALESCE(ep.preferred_recommendation_style, 'balanced'), COALESCE(ep.explicit_content_filter, true), ep.recommendation_mood, ep.favorite_genres, ep.listening_energy_level FROM user_languages ulp FULL JOIN extended_preferences ep ON ulp.user_id = ep.user_id WHERE COALESCE(ulp.user_id, ep.user_id) = $1"
        )
        .bind(user_id)
        .fetch_optional(self.db.pool())
        .await?;

        let profile = match row {
            Some((lang, lyrics_lang, style, explicit, mood_opt, genres_arr, energy)) => {
                let active_mood = mood_opt.as_deref().and_then(parse_mood_tag_db);
                let genres = genres_arr
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|s| {
                        let s = s.to_lowercase();
                        match s.as_str() {
                            "pop" => Some(GenreTag::Pop),
                            "rock" => Some(GenreTag::Rock),
                            "hiphop" | "hip-hop" | "hip_hop" => Some(GenreTag::HipHop),
                            "electronic" => Some(GenreTag::Electronic),
                            "jazz" => Some(GenreTag::Jazz),
                            "classical" => Some(GenreTag::Classical),
                            "lofi" | "lo-fi" => Some(GenreTag::LoFi),
                            "ambient" => Some(GenreTag::Ambient),
                            "instrumental" => Some(GenreTag::Instrumental),
                            _ => None,
                        }
                    }).collect();

                let energy_level = energy.as_deref().map(|e| match e {
                    "very_low" | "very-low" => EnergyLevel::VeryLow,
                    "low" => EnergyLevel::Low,
                    "medium" => EnergyLevel::Medium,
                    "high" => EnergyLevel::High,
                    "very_high" | "very-high" => EnergyLevel::VeryHigh,
                    _ => EnergyLevel::Medium,
                }).unwrap_or(EnergyLevel::Medium);

                let style = match style.as_str() {
                    "genre_focused" => musicbot_common::RecommendationStyle::GenreFocused,
                    "mood_focused" => musicbot_common::RecommendationStyle::MoodFocused,
                    "energy_focused" => musicbot_common::RecommendationStyle::EnergyFocused,
                    "discovery" => musicbot_common::RecommendationStyle::Discovery,
                    "familiar" => musicbot_common::RecommendationStyle::Familiar,
                    _ => musicbot_common::RecommendationStyle::Balanced,
                };

                UserExtendedProfile {
                    user_id,
                    bot_language: lang,
                    preferred_lyrics_language: lyrics_lang,
                    recommendation_style: style,
                    explicit_content_filter: explicit,
                    active_mood,
                    favorite_genres: genres,
                    listening_energy_level: energy_level,
                    ..Default::default()
                }
            }
            None => UserExtendedProfile {
                user_id,
                ..Default::default()
            },
        };

        if let Ok(json) = serde_json::to_string(&profile) {
            let _ = self.cache.set_ex(&cache_key, &json, 3600).await;
        }

        Ok(profile)
    }

    #[instrument(skip(self))]
    async fn update_profile(&self, user_id: i64, profile: &UserExtendedProfile) -> Result<(), BotError> {
        sqlx::query(
            r#"INSERT INTO user_languages (user_id, bot_language, preferred_lyrics_language)
               VALUES ($1, $2, $3)
               ON CONFLICT (user_id) DO UPDATE SET bot_language = EXCLUDED.bot_language, preferred_lyrics_language = EXCLUDED.preferred_lyrics_language, updated_at = NOW()"#
        )
        .bind(user_id)
        .bind(&profile.bot_language)
        .bind(&profile.preferred_lyrics_language)
        .execute(self.db.pool())
        .await?;

        let genres_arr: Vec<String> = profile
            .favorite_genres
            .iter()
            .map(|g| format!("{g:?}").to_lowercase())
            .collect();

        let energy_str = format!("{:?}", profile.listening_energy_level).to_lowercase();
        let style_str = format!("{:?}", profile.recommendation_style).to_lowercase();
        let mood_str = profile.active_mood.as_ref().map(|m| format!("{m:?}").to_lowercase());

        sqlx::query(
            r#"INSERT INTO extended_preferences (user_id, preferred_recommendation_style, explicit_content_filter, recommendation_mood, favorite_genres, listening_energy_level)
               VALUES ($1, $2, $3, $4, $5, $6)
               ON CONFLICT (user_id) DO UPDATE SET
                   preferred_recommendation_style = EXCLUDED.preferred_recommendation_style,
                   explicit_content_filter = EXCLUDED.explicit_content_filter,
                   recommendation_mood = EXCLUDED.recommendation_mood,
                   favorite_genres = EXCLUDED.favorite_genres,
                   listening_energy_level = EXCLUDED.listening_energy_level,
                   updated_at = NOW()"#
        )
        .bind(user_id)
        .bind(&style_str)
        .bind(profile.explicit_content_filter)
        .bind(&mood_str)
        .bind(&genres_arr)
        .bind(&energy_str)
        .execute(self.db.pool())
        .await?;

        let cache_key = format!("profile:{user_id}");
        let _ = self.cache.del(&cache_key).await;
        Ok(())
    }

    #[instrument(skip(self))]
    async fn record_listen(&self, user_id: i64, track: &TrackInfo, mood: Option<MoodTag>) -> Result<(), BotError> {
        let mood_tag = mood.map(|m| format!("{m:?}").to_lowercase());
        sqlx::query(
            "INSERT INTO user_listening_history (user_id, track_title, track_artist, genre, mood_tag) VALUES ($1, $2, $3, $4, $5)"
        )
        .bind(user_id)
        .bind(&track.title)
        .bind(&track.artist)
        .bind(&track.genre)
        .bind(&mood_tag)
        .execute(self.db.pool())
        .await?;

        sqlx::query("UPDATE users SET total_recognitions = total_recognitions + 1, updated_at = NOW() WHERE id = $1")
            .bind(user_id)
            .execute(self.db.pool())
            .await?;

        Ok(())
    }

    #[instrument(skip(self))]
    async fn get_listening_history(&self, user_id: i64, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        let rows = sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
            "SELECT track_title, track_artist, genre FROM (SELECT DISTINCT ON (track_title, track_artist) track_title, track_artist, genre, listened_at FROM user_listening_history WHERE user_id = $1 ORDER BY track_title, track_artist, listened_at DESC) sub ORDER BY listened_at DESC LIMIT $2"
        )
        .bind(user_id)
        .bind(limit as i64)
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows.into_iter().map(|(title, artist, genre)| TrackInfo {
            title, artist: artist.unwrap_or_default(), genre,
            album: None, label: None, release_date: None, duration_seconds: None,
            cover_art_url: None, links: musicbot_common::StreamingLinks {
                shazam: None, spotify: None, apple_music: None, youtube: None, deezer: None,
            }, raw: None,
        }).collect())
    }

    #[instrument(skip(self))]
    async fn get_favorite_genres(&self, user_id: i64) -> Result<Vec<GenreTag>, BotError> {
        let rows = sqlx::query_scalar::<_, Option<String>>(
            "SELECT genre FROM user_listening_history WHERE user_id = $1 AND genre IS NOT NULL GROUP BY genre ORDER BY COUNT(*) DESC LIMIT 5"
        )
        .bind(user_id)
        .fetch_all(self.db.pool())
        .await?;

        Ok(rows.into_iter().flatten().filter_map(|g| {
            match g.to_lowercase().as_str() {
                "pop" => Some(GenreTag::Pop),
                "rock" => Some(GenreTag::Rock),
                "hip-hop" | "hip hop" => Some(GenreTag::HipHop),
                "electronic" => Some(GenreTag::Electronic),
                "jazz" => Some(GenreTag::Jazz),
                "classical" => Some(GenreTag::Classical),
                "ambient" => Some(GenreTag::Ambient),
                "lo-fi" | "lofi" => Some(GenreTag::LoFi),
                "instrumental" => Some(GenreTag::Instrumental),
                _ => None,
            }
        }).collect())
    }
}

fn parse_mood_tag_db(raw: &str) -> Option<MoodTag> {
    match raw.trim().to_lowercase().as_str() {
        "chill" => Some(MoodTag::Chill),
        "workout" => Some(MoodTag::Workout),
        "focus" => Some(MoodTag::Focus),
        "sleep" => Some(MoodTag::Sleep),
        "sad" => Some(MoodTag::Sad),
        "happy" => Some(MoodTag::Happy),
        "party" => Some(MoodTag::Party),
        "cinematic" => Some(MoodTag::Cinematic),
        "lofi" | "lo_fi" | "lo-fi" => Some(MoodTag::LoFi),
        "jazz" => Some(MoodTag::Jazz),
        "electronic" => Some(MoodTag::Electronic),
        "romantic" => Some(MoodTag::Romantic),
        "rainyday" | "rainy_day" => Some(MoodTag::RainyDay),
        _ => None,
    }
}
