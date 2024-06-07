pub mod commands;
pub mod dispatcher;
pub mod handlers;
pub mod keyboards;

use dashmap::DashMap;
use musicbot_anime::AnimeService;
use musicbot_assistant::AssistantEngine;
use musicbot_cache::Cache;
use musicbot_common::{BotConfig, TrackInfo};
use musicbot_database::Database;
use musicbot_downloader::{DownloadConfig, DownloadManager};
use musicbot_extractor::audio::AudioProcessor;
use musicbot_extractor::MediaExtractor;
use musicbot_i18n::I18nEngine;
use musicbot_lyrics::LyricsAggregator;
use musicbot_memory::MemoryService;
use musicbot_metadata::MetadataAggregator;
use musicbot_mood_engine::MoodEngine;
use musicbot_personalization::PersonalizationService;
use musicbot_playlist_engine::PlaylistEngine;
use musicbot_playlists::PlaylistService;
use musicbot_recommendation::RecommendationService;
use musicbot_recognizer::RecognizerEngine;
use musicbot_tabs::TabService;
use musicbot_trend_engine::TrendService;
use musicbot_vision::VisionService;
use teloxide::Bot;

pub struct BotState {
    pub teloxide_bot: Bot,
    pub config: BotConfig,
    pub database: Database,
    pub cache: Cache,
    pub recognizer: RecognizerEngine,
    pub extractor: MediaExtractor,
    pub downloader: DownloadManager,
    pub audio_processor: AudioProcessor,
    pub metadata: MetadataAggregator,
    pub i18n: I18nEngine,
    pub lyrics: LyricsAggregator,
    pub mood: MoodEngine,
    pub personalization: PersonalizationService,
    pub recommendations: RecommendationService,
    pub playlists: PlaylistService,
    pub tabs: TabService,
    pub playlist_engine: PlaylistEngine,
    pub assistant: AssistantEngine,
    pub vision: VisionService,
    pub trends: TrendService,
    pub anime: AnimeService,
    pub memory: MemoryService,
    pub track_store: DashMap<String, TrackInfo>,
}

impl BotState {
    pub async fn new(config: BotConfig) -> anyhow::Result<Self> {
        let database =
            Database::connect(&config.database.url, config.database.max_connections).await?;
        database.run_migrations().await?;

        let cache = Cache::connect(&config.redis.url).await?;
        let recognizer = RecognizerEngine::new(&config);

        let download_dir = config.download.dir.clone();
        let audio_processor = AudioProcessor::new(download_dir.clone());
        let extractor = MediaExtractor::new(download_dir.clone());

        let download_config = DownloadConfig {
            download_dir: download_dir.clone(),
            max_size_mb: config.download.max_size_mb,
            expiry_hours: config.download.expiry_hours,
        };
        let downloader = DownloadManager::new(download_config, AudioProcessor::new(download_dir));

        let metadata = MetadataAggregator::new(
            config.spotify.client_id.as_deref(),
            config.spotify.client_secret.as_deref(),
            &config.musicbrainz.user_agent,
        );

        let token = config.bot.token.clone();
        let teloxide_bot = Bot::new(&token);

        let i18n = I18nEngine::new();
        let lyrics = LyricsAggregator::new();
        let mood = MoodEngine::new();
        let personalization = PersonalizationService::new(database.clone(), cache.clone());
        let recommendations =
            RecommendationService::new(database.clone(), cache.clone(), metadata.clone());
        let playlists = PlaylistService::new(database.clone());
        let tabs = TabService::new(
            database.clone(),
            cache.clone(),
            recommendations.clone(),
            personalization.clone(),
            playlists.clone(),
        );
        let playlist_engine = PlaylistEngine::new(
            database.clone(),
            cache.clone(),
            recommendations.clone(),
            personalization.clone(),
        );
        let assistant = AssistantEngine::new(database.clone(), recommendations.clone());
        let vision = VisionService::new();
        let trends = TrendService::new(cache.clone());
        let anime = AnimeService::new(recommendations.clone());
        let memory = MemoryService::new(database.clone(), cache.clone());

        Ok(Self {
            teloxide_bot,
            config,
            database,
            cache,
            recognizer,
            extractor,
            downloader,
            audio_processor,
            metadata,
            i18n,
            lyrics,
            mood,
            personalization,
            recommendations,
            playlists,
            tabs,
            playlist_engine,
            assistant,
            vision,
            trends,
            anime,
            memory,
            track_store: DashMap::new(),
        })
    }

    pub async fn store_track(&self, track: &TrackInfo) -> String {
        let seed = track
            .links
            .youtube
            .as_deref()
            .or(track.links.spotify.as_deref())
            .or(track.links.deezer.as_deref())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{} - {}", track.artist, track.title));
        let key = keyboards::simple_hash(&seed);
        self.track_store.insert(key.clone(), track.clone());
        if let Ok(json) = serde_json::to_string(track) {
            let _ = self
                .cache
                .set_ex(&format!("track_key:{}", key), &json, 86400)
                .await;
        }
        key
    }

    pub async fn load_track(&self, key: &str, user_id: i64) -> Option<TrackInfo> {
        if let Some(t) = self.track_store.get(key) {
            return Some(t.clone());
        }
        if let Ok(Some(json)) = self.cache.get(&format!("track_key:{}", key)).await {
            if let Ok(track) = serde_json::from_str::<TrackInfo>(&json) {
                self.track_store.insert(key.to_string(), track.clone());
                return Some(track);
            }
        }
        use musicbot_common::PersonalizationProvider;
        self.personalization
            .get_listening_history(user_id, 1)
            .await
            .ok()
            .and_then(|mut h| if h.is_empty() { None } else { Some(h.remove(0)) })
    }
}
