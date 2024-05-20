use async_trait::async_trait;
use musicbot_cache::Cache;
use musicbot_common::{
    BotError, EnergyLevel, GenreTag, MetadataProvider, MoodTag, PersonalizationProvider,
    PlaylistManager, RecommendationEngine, TabContent, TabId, TabProvider,
};
use musicbot_database::Database;
use musicbot_genres::GenreEngine;
use musicbot_mood_engine::MoodEngine;
use musicbot_personalization::PersonalizationService;
use musicbot_playlists::PlaylistService;
use musicbot_recommendation::RecommendationService;
use tracing::instrument;

pub struct TabService {
    #[allow(dead_code)]
    db: Database,
    #[allow(dead_code)]
    cache: Cache,
    recommendations: RecommendationService,
    personalization: PersonalizationService,
    #[allow(dead_code)]
    mood_engine: MoodEngine,
    #[allow(dead_code)]
    genre_engine: GenreEngine,
    playlists: PlaylistService,
}

impl TabService {
    pub fn new(
        db: Database,
        cache: Cache,
        recommendations: RecommendationService,
        personalization: PersonalizationService,
        playlists: PlaylistService,
    ) -> Self {
        Self {
            db,
            cache,
            recommendations,
            personalization,
            mood_engine: MoodEngine::new(),
            genre_engine: GenreEngine::new(),
            playlists,
        }
    }

    async fn for_you_tab(&self, user_id: i64, limit: u32) -> Result<TabContent, BotError> {
        let profile = self.personalization.get_profile(user_id).await?;
        let mut all = Vec::new();

        if let Ok(recs) = self.recommendations.recommend_from_mood(
            &profile.active_mood.clone().unwrap_or(MoodTag::Chill), limit / 2
        ).await {
            all.extend(recs.into_iter().map(|r| r.track));
        }

        if let Ok(history) = self.personalization.get_listening_history(user_id, 5).await {
            if !history.is_empty() {
                if let Ok(recs) = self.recommendations.continue_vibe(&history, limit / 2).await {
                    all.extend(recs.into_iter().map(|r| r.track));
                }
            }
        }

        all.truncate(limit as usize);
        Ok(TabContent {
            tab_id: TabId::ForYou,
            title: "🎧 For You".into(),
            tracks: all,
            playlists: vec![],
            moods: vec![],
            genres: vec![],
            offset: 0,
            has_more: false,
        })
    }

    async fn trending_tab(&self, _user_id: i64, limit: u32) -> Result<TabContent, BotError> {
        let search_terms = vec!["trending", "viral", "popular", "hit", "2025", "2026"];
        let mut all = Vec::new();
        let metadata = musicbot_metadata::MetadataAggregator::new(None, None, "MusicBot/0.1.0");

        for term in search_terms {
            if (all.len() as u32) >= limit { break; }
            if let Ok(tracks) = metadata.search(term, limit).await {
                all.extend(tracks);
            }
        }

        all.truncate(limit as usize);
        Ok(TabContent {
            tab_id: TabId::Trending,
            title: "🔥 Trending".into(),
            tracks: all,
            playlists: vec![],
            moods: vec![],
            genres: vec![],
            offset: 0,
            has_more: false,
        })
    }

    async fn mood_tab(&self, user_id: i64, limit: u32) -> Result<TabContent, BotError> {
        let profile = self.personalization.get_profile(user_id).await?;
        let moods: Vec<musicbot_common::MoodProfile> = MoodTag::all_builtin().iter().map(|m| {
            let is_active = profile.active_mood.as_ref().is_some_and(|a| std::mem::discriminant(a) == std::mem::discriminant(m));
            musicbot_common::MoodProfile {
                mood: m.clone(),
                energy: EnergyLevel::Medium,
                weight: if is_active { 2.0 } else { 1.0 },
                context: None,
                last_used: None,
            }
        }).collect();

        let mut tracks = Vec::new();
        for mood_profile in &moods {
            if (tracks.len() as u32) >= limit { break; }
            if let Ok(recs) = self.recommendations.recommend_from_mood(&mood_profile.mood, 2).await {
                tracks.extend(recs.into_iter().map(|r| r.track));
            }
        }
        tracks.truncate(limit as usize);

        Ok(TabContent {
            tab_id: TabId::Mood,
            title: "😊 Mood".into(),
            tracks,
            playlists: vec![],
            moods,
            genres: vec![],
            offset: 0,
            has_more: false,
        })
    }

    async fn genres_tab(&self, _limit: u32) -> Result<TabContent, BotError> {
        let genres = GenreTag::all_builtin().to_vec();
        Ok(TabContent {
            tab_id: TabId::Genres,
            title: "🎼 Genres".into(),
            tracks: vec![],
            playlists: vec![],
            moods: vec![],
            genres,
            offset: 0,
            has_more: false,
        })
    }

    async fn playlists_tab(&self, user_id: i64) -> Result<TabContent, BotError> {
        let playlists = self.playlists.list_user_playlists(user_id).await?;
        Ok(TabContent {
            tab_id: TabId::Playlists,
            title: "📂 Your Playlists".into(),
            tracks: vec![],
            playlists,
            moods: vec![],
            genres: vec![],
            offset: 0,
            has_more: false,
        })
    }

    async fn recently_recognized_tab(&self, user_id: i64, limit: u32) -> Result<TabContent, BotError> {
        let tracks = self.personalization.get_listening_history(user_id, limit).await?;
        Ok(TabContent {
            tab_id: TabId::RecentlyRecognized,
            title: "🆕 Recently Recognized".into(),
            tracks,
            playlists: vec![],
            moods: vec![],
            genres: vec![],
            offset: 0,
            has_more: false,
        })
    }

    async fn karaoke_tab(&self, limit: u32) -> Result<TabContent, BotError> {
        let metadata = musicbot_metadata::MetadataAggregator::new(None, None, "MusicBot/0.1.0");
        let tracks = metadata.search("karaoke instrumental backing track", limit).await?;
        Ok(TabContent {
            tab_id: TabId::Karaoke,
            title: "🎤 Karaoke".into(),
            tracks,
            playlists: vec![],
            moods: vec![],
            genres: vec![],
            offset: 0,
            has_more: false,
        })
    }

    async fn instrumental_tab(&self, limit: u32) -> Result<TabContent, BotError> {
        let metadata = musicbot_metadata::MetadataAggregator::new(None, None, "MusicBot/0.1.0");
        let tracks = metadata.search("instrumental piano ambient", limit).await?;
        Ok(TabContent {
            tab_id: TabId::Instrumentals,
            title: "🎹 Instrumentals".into(),
            tracks,
            playlists: vec![],
            moods: vec![],
            genres: vec![],
            offset: 0,
            has_more: false,
        })
    }
}

#[async_trait]
impl TabProvider for TabService {
    #[instrument(skip(self))]
    async fn get_tab_content(&self, user_id: i64, tab: &TabId, _offset: u32, limit: u32) -> Result<TabContent, BotError> {
        match tab {
            TabId::ForYou => self.for_you_tab(user_id, limit).await,
            TabId::Trending => self.trending_tab(user_id, limit).await,
            TabId::Mood => self.mood_tab(user_id, limit).await,
            TabId::Genres => self.genres_tab(limit).await,
            TabId::Playlists => self.playlists_tab(user_id).await,
            TabId::RecentlyRecognized => self.recently_recognized_tab(user_id, limit).await,
            TabId::Karaoke => self.karaoke_tab(limit).await,
            TabId::Instrumentals => self.instrumental_tab(limit).await,
            TabId::Albums => {
                let tracks = self.recommendations.recommend_from_mood(&MoodTag::Cinematic, limit).await
                    .unwrap_or_default().into_iter().map(|r| r.track).collect();
                Ok(TabContent {
                    tab_id: tab.clone(),
                    title: "💿 Albums".into(),
                    tracks, playlists: vec![], moods: vec![], genres: vec![],
                    offset: 0, has_more: false,
                })
            }
            TabId::SmartMixes => {
                let tracks = self.recommendations.recommend_from_mood(&MoodTag::Focus, limit).await
                    .unwrap_or_default().into_iter().map(|r| r.track).collect();
                Ok(TabContent {
                    tab_id: tab.clone(),
                    title: "🧠 Smart Mixes".into(),
                    tracks, playlists: vec![], moods: vec![], genres: vec![],
                    offset: 0, has_more: false,
                })
            }
            TabId::Chill => {
                let tracks = self.recommendations.recommend_from_mood(&MoodTag::Chill, limit).await?
                    .into_iter().map(|r| r.track).collect();
                Ok(TabContent {
                    tab_id: tab.clone(), title: "🌙 Chill".into(),
                    tracks, playlists: vec![], moods: vec![], genres: vec![],
                    offset: 0, has_more: false,
                })
            }
            TabId::Workout => {
                let tracks = self.recommendations.recommend_from_mood(&MoodTag::Workout, limit).await?
                    .into_iter().map(|r| r.track).collect();
                Ok(TabContent {
                    tab_id: tab.clone(), title: "🏋 Workout".into(),
                    tracks, playlists: vec![], moods: vec![], genres: vec![],
                    offset: 0, has_more: false,
                })
            }
            TabId::Sad => {
                let tracks = self.recommendations.recommend_from_mood(&MoodTag::Sad, limit).await?
                    .into_iter().map(|r| r.track).collect();
                Ok(TabContent {
                    tab_id: tab.clone(), title: "💔 Sad".into(),
                    tracks, playlists: vec![], moods: vec![], genres: vec![],
                    offset: 0, has_more: false,
                })
            }
            TabId::Party => {
                let tracks = self.recommendations.recommend_from_mood(&MoodTag::Party, limit).await?
                    .into_iter().map(|r| r.track).collect();
                Ok(TabContent {
                    tab_id: tab.clone(), title: "🎉 Party".into(),
                    tracks, playlists: vec![], moods: vec![], genres: vec![],
                    offset: 0, has_more: false,
                })
            }
            TabId::RainyDay => {
                let tracks = self.recommendations.recommend_from_mood(&MoodTag::RainyDay, limit).await?
                    .into_iter().map(|r| r.track).collect();
                Ok(TabContent {
                    tab_id: tab.clone(), title: "🌧 Rainy Day".into(),
                    tracks, playlists: vec![], moods: vec![], genres: vec![],
                    offset: 0, has_more: false,
                })
            }
            _ => Ok(TabContent {
                tab_id: tab.clone(),
                title: "Coming Soon".into(),
                tracks: vec![], playlists: vec![], moods: vec![], genres: vec![],
                offset: 0, has_more: false,
            }),
        }
    }

    #[instrument(skip(self))]
    async fn get_available_tabs(&self, user_id: i64) -> Result<Vec<TabId>, BotError> {
        let profile = self.personalization.get_profile(user_id).await?;
        let mut tabs = TabId::all().to_vec();

        if profile.favorite_genres.is_empty() {
            tabs.retain(|t| *t != TabId::Genres);
        }

        Ok(tabs)
    }

    #[instrument(skip(self))]
    async fn personalize_tabs(&self, user_id: i64, tabs: &[TabId]) -> Result<Vec<TabId>, BotError> {
        let profile = self.personalization.get_profile(user_id).await?;
        let mut personalized = tabs.to_vec();

        if profile.active_mood.is_some() {
            personalized.insert(0, TabId::ForYou);
            personalized.insert(1, TabId::ContinueVibe);
        }

        if profile.recommendation_style == musicbot_common::RecommendationStyle::MoodFocused {
            personalized.retain(|t| *t != TabId::Genres);
            personalized.insert(1, TabId::Mood);
        }

        personalized.dedup();
        Ok(personalized)
    }
}
