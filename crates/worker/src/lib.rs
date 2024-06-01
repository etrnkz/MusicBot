pub mod download;
pub mod pipeline;
pub mod recognition;

use musicbot_cache::Cache;
use musicbot_common::BotConfig;
use musicbot_database::Database;
use musicbot_metadata::MetadataAggregator;
use musicbot_personalization::PersonalizationService;
use musicbot_recommendation::RecommendationService;
use musicbot_recognizer::RecognizerEngine;

pub struct WorkerState {
    pub config: BotConfig,
    pub database: Database,
    pub cache: Cache,
    pub recognizer: RecognizerEngine,
    pub metadata: MetadataAggregator,
    pub personalization: PersonalizationService,
    pub recommendations: RecommendationService,
}

impl WorkerState {
    pub async fn new(config: BotConfig) -> anyhow::Result<Self> {
        let database = Database::connect(&config.database.url, config.database.max_connections).await?;
        database.run_migrations().await?;
        let cache = Cache::connect(&config.redis.url).await?;
        let recognizer = RecognizerEngine::new(&config);
        let metadata = MetadataAggregator::new(
            config.spotify.client_id.as_deref(),
            config.spotify.client_secret.as_deref(),
            &config.musicbrainz.user_agent,
        );
        let personalization = PersonalizationService::new(database.clone(), cache.clone());
        let recommendations = RecommendationService::new(database.clone(), cache.clone(), metadata.clone());

        Ok(Self {
            config,
            database,
            cache,
            recognizer,
            metadata,
            personalization,
            recommendations,
        })
    }
}
