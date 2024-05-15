use async_trait::async_trait;
use musicbot_common::{
    BotError, GenreTag, MetadataProvider, MoodTag, Recommendation,
    RecommendationContext, RecommendationEngine, RecommendationSource, TrackInfo,
};
use musicbot_database::Database;
use musicbot_cache::Cache;
use musicbot_metadata::MetadataAggregator;
use tracing::instrument;

#[derive(Clone)]
pub struct RecommendationService {
    #[allow(dead_code)]
    db: Database,
    #[allow(dead_code)]
    cache: Cache,
    metadata: MetadataAggregator,
}

impl RecommendationService {
    pub fn new(db: Database, cache: Cache, metadata: MetadataAggregator) -> Self {
        Self { db, cache, metadata }
    }

    fn score_track(&self, track: &TrackInfo, context: &RecommendationContext) -> f64 {
        let mut score = 0.0;

        if let Some(ref seed) = context.seed_track {
            if seed.artist == track.artist { score += 30.0; }
            if seed.genre.is_some() && track.genre.is_some()
                && seed.genre == track.genre { score += 25.0; }
            if seed.album.is_some() && track.album.is_some()
                && seed.album == track.album { score += 50.0; }
        }

        if let Some(ref _mood) = context.mood {
            score += 15.0;
        }
        if let Some(ref _genre) = context.genre {
            if track.genre.as_ref().is_some_and(|g| g.to_lowercase().contains(
                &format!("{:?}", _genre).to_lowercase()
            )) {
                score += 20.0;
            }
        }

        score
    }
}

#[async_trait]
impl RecommendationEngine for RecommendationService {
    #[instrument(skip(self))]
    async fn recommend_from_track(
        &self,
        track: &TrackInfo,
        context: &RecommendationContext,
    ) -> Result<Vec<Recommendation>, BotError> {
        let mut results = Vec::new();

        if let Ok(tracks) = self.metadata.search(&track.artist, 10).await {
            for t in tracks {
                if t.title != track.title {
                    let score = self.score_track(&t, context);
                    results.push(Recommendation {
                        track: t, score, reason: "Similar artist".into(),
                        source: RecommendationSource::ArtistSimilar,
                    });
                }
            }
        }

        if let Some(ref genre) = track.genre {
            let query = format!("genre:\"{genre}\"");
            if let Ok(tracks) = self.metadata.search(&query, 10).await {
                for t in tracks {
                    if t.title != track.title {
                        let score = self.score_track(&t, context) + 5.0;
                        results.push(Recommendation {
                            track: t, score, reason: "Same genre".into(),
                            source: RecommendationSource::GenreMatch,
                        });
                    }
                }
            }
        }

        results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        results.truncate(context.limit as usize);
        Ok(results)
    }

    #[instrument(skip(self))]
    async fn recommend_from_mood(&self, mood: &MoodTag, limit: u32) -> Result<Vec<Recommendation>, BotError> {
        let mood_keywords = match mood {
            MoodTag::Chill => "chill ambient lo-fi",
            MoodTag::Workout => "workout energy upbeat",
            MoodTag::Focus => "focus study ambient",
            MoodTag::Sleep => "sleep relaxing calm",
            MoodTag::Sad => "sad melancholic emotional",
            MoodTag::Happy => "happy upbeat cheerful",
            MoodTag::Party => "party dance electronic",
            MoodTag::Cinematic => "cinematic orchestral epic",
            MoodTag::LoFi => "lo-fi chill hip-hop",
            MoodTag::Jazz => "jazz lounge smooth",
            MoodTag::Electronic => "electronic house techno",
            MoodTag::Romantic => "romantic love slow",
            _ => "music",
        };

        let tracks = self.metadata.search(mood_keywords, limit).await?;
        Ok(tracks.into_iter().map(|t| Recommendation {
            track: t, score: 20.0, reason: format!("Matches {mood:?} mood"),
            source: RecommendationSource::MoodMatch,
        }).collect())
    }

    #[instrument(skip(self))]
    async fn recommend_from_genre(&self, genre: &GenreTag, limit: u32) -> Result<Vec<Recommendation>, BotError> {
        let genre_name = format!("{genre:?}");
        let tracks = self.metadata.search(&genre_name, limit).await?;
        Ok(tracks.into_iter().map(|t| Recommendation {
            track: t, score: 20.0, reason: format!("{genre_name} genre"),
            source: RecommendationSource::GenreMatch,
        }).collect())
    }

    #[instrument(skip(self))]
    async fn continue_vibe(
        &self,
        recent_tracks: &[TrackInfo],
        limit: u32,
    ) -> Result<Vec<Recommendation>, BotError> {
        if recent_tracks.is_empty() {
            return Ok(vec![]);
        }

        let last = &recent_tracks[recent_tracks.len() - 1];
        let context = RecommendationContext {
            seed_track: Some(last.clone()),
            mood: None, genre: None, energy: None,
            limit, exclude_recognition_ids: vec![],
        };
        self.recommend_from_track(last, &context).await
    }

    #[instrument(skip(self))]
    async fn similar_songs(&self, track: &TrackInfo, limit: u32) -> Result<Vec<Recommendation>, BotError> {
        let context = RecommendationContext {
            seed_track: Some(track.clone()),
            mood: None, genre: None, energy: None,
            limit, exclude_recognition_ids: vec![],
        };
        self.recommend_from_track(track, &context).await
    }
}
