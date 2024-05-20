use async_trait::async_trait;
use musicbot_common::{
    BotError, EnergyLevel, MetadataProvider, MoodTag, PersonalizationProvider,
    Playlist, Recommendation, RecommendationEngine, SmartPlaylist, SmartPlaylistEngine,
};
use musicbot_cache::Cache;
use musicbot_database::Database;
use musicbot_personalization::PersonalizationService;
use musicbot_recommendation::RecommendationService;
use tracing::instrument;
use uuid::Uuid;

pub struct PlaylistEngine {
    db: Database,
    #[allow(dead_code)]
    cache: Cache,
    recommendations: RecommendationService,
    personalization: PersonalizationService,
}

impl PlaylistEngine {
    pub fn new(
        db: Database,
        cache: Cache,
        recommendations: RecommendationService,
        personalization: PersonalizationService,
    ) -> Self {
        Self { db, cache, recommendations, personalization }
    }

    async fn build_playlist_from_recs(
        &self,
        user_id: i64,
        name: &str,
        description: &str,
        recs: Vec<Recommendation>,
    ) -> Result<Playlist, BotError> {
        let now = chrono::Utc::now();
        let playlist_id = Uuid::new_v4();

        sqlx::query(
            "INSERT INTO playlists (id, user_id, name, description, is_public) VALUES ($1, $2, $3, $4, true)"
        )
        .bind(playlist_id)
        .bind(user_id)
        .bind(name)
        .bind(description)
        .execute(self.db.pool())
        .await?;

        let mut total_duration = 0.0;
        for (i, rec) in recs.iter().enumerate() {
            let track_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO playlist_tracks (id, playlist_id, track_title, track_artist, track_album, track_duration_seconds, cover_art_url, spotify_url, youtube_url, position) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"
            )
            .bind(track_id)
            .bind(playlist_id)
            .bind(&rec.track.title)
            .bind(&rec.track.artist)
            .bind(&rec.track.album)
            .bind(rec.track.duration_seconds)
            .bind(&rec.track.cover_art_url)
            .bind(&rec.track.links.spotify)
            .bind(&rec.track.links.youtube)
            .bind(i as i32 + 1)
            .execute(self.db.pool())
            .await?;

            if let Some(d) = rec.track.duration_seconds {
                total_duration += d;
            }
        }

        let track_count = recs.len() as i32;
        sqlx::query(
            "UPDATE playlists SET track_count = $1, total_duration_seconds = $2, updated_at = NOW() WHERE id = $3"
        )
        .bind(track_count)
        .bind(total_duration)
        .bind(playlist_id)
        .execute(self.db.pool())
        .await?;

        Ok(Playlist {
            id: playlist_id,
            user_id,
            name: name.to_string(),
            description: Some(description.to_string()),
            cover_art_url: None,
            is_public: true,
            track_count: track_count as u32,
            total_duration_seconds: total_duration,
            tracks: vec![],
            created_at: now,
            updated_at: now,
        })
    }
}

#[async_trait]
impl SmartPlaylistEngine for PlaylistEngine {
    #[instrument(skip(self))]
    async fn generate_smart_playlist(
        &self,
        user_id: i64,
        template: &SmartPlaylist,
    ) -> Result<Playlist, BotError> {
        let mood = template.mood.clone().unwrap_or(MoodTag::Chill);
        let mut recs = self.recommendations.recommend_from_mood(&mood, template.track_count).await?;

        if let Some(ref energy) = template.energy {
            recs.retain(|r| {
                let track_energy = r.track.genre.as_ref().map(|g| {
                    let lower = g.to_lowercase();
                    if lower.contains("dance") || lower.contains("electronic") || lower.contains("rock") {
                        EnergyLevel::High
                    } else if lower.contains("ambient") || lower.contains("chill") || lower.contains("classical") {
                        EnergyLevel::Low
                    } else {
                        EnergyLevel::Medium
                    }
                }).unwrap_or(EnergyLevel::Medium);
                format!("{:?}", track_energy) == format!("{:?}", energy)
            });
        }

        recs.truncate(template.track_count as usize);
        self.build_playlist_from_recs(user_id, &template.name, &template.description, recs).await
    }

    #[instrument(skip(self))]
    async fn auto_generate_daily_mix(&self, user_id: i64) -> Result<Playlist, BotError> {
        let profile = self.personalization.get_profile(user_id).await?;
        let mood = profile.active_mood.unwrap_or(MoodTag::Chill);
        let recs = self.recommendations.recommend_from_mood(&mood, 15).await?;
        self.build_playlist_from_recs(user_id, "Daily Mix", "Your personalized daily mix based on your mood and listening history", recs).await
    }

    #[instrument(skip(self))]
    async fn late_night_mix(&self, user_id: i64) -> Result<Playlist, BotError> {
        let recs = self.recommendations.recommend_from_mood(&MoodTag::LateNight, 15).await?;
        self.build_playlist_from_recs(user_id, "Late Night Coding", "Late night coding session vibes - smooth, chill, and focused", recs).await
    }

    #[instrument(skip(self))]
    async fn deep_focus_mix(&self, user_id: i64) -> Result<Playlist, BotError> {
        let recs = self.recommendations.recommend_from_mood(&MoodTag::DeepFocus, 15).await?;
        self.build_playlist_from_recs(user_id, "Deep Focus", "Deep concentration music for studying and working", recs).await
    }

    #[instrument(skip(self))]
    async fn gym_energy_mix(&self, user_id: i64) -> Result<Playlist, BotError> {
        let recs = self.recommendations.recommend_from_mood(&MoodTag::GymEnergy, 15).await?;
        self.build_playlist_from_recs(user_id, "Gym Energy", "High energy workout playlist to fuel your exercise", recs).await
    }

    #[instrument(skip(self))]
    async fn similar_energy(
        &self,
        _user_id: i64,
        track: &musicbot_common::TrackInfo,
        limit: u32,
    ) -> Result<Vec<Recommendation>, BotError> {
        self.recommendations.similar_songs(track, limit).await
    }

    #[instrument(skip(self))]
    async fn same_artist_journey(
        &self,
        _user_id: i64,
        artist: &str,
        limit: u32,
    ) -> Result<Vec<Recommendation>, BotError> {
        let metadata = musicbot_metadata::MetadataAggregator::new(None, None, "MusicBot/0.1.0");
        let tracks = metadata.search(&format!("artist:\"{artist}\""), limit).await?;
        Ok(tracks.into_iter().map(|t| Recommendation {
            track: t, score: 100.0, reason: format!("Same artist: {artist}"),
            source: musicbot_common::RecommendationSource::ArtistSimilar,
        }).collect())
    }
}
