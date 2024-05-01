use std::env;
use std::path::PathBuf;

use serde::Deserialize;
use crate::error::BotError;

#[derive(Debug, Clone, Deserialize)]
pub struct BotConfig {
    pub bot: BotSection,
    pub database: DatabaseSection,
    pub redis: RedisSection,
    pub shazam: ShazamSection,
    pub spotify: SpotifySection,
    pub musicbrainz: MusicBrainzSection,
    pub recognition: RecognitionSection,
    pub download: DownloadSection,
    pub worker: WorkerSection,
    pub rate_limit: RateLimitSection,
    pub logging: LoggingSection,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BotSection {
    pub token: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseSection {
    pub url: String,
    pub max_connections: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RedisSection {
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ShazamSection {
    pub api_key: Option<String>,
    pub rapidapi_key: Option<String>,
    pub rapidapi_host: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SpotifySection {
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MusicBrainzSection {
    pub user_agent: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RecognitionSection {
    pub sample_seconds: u32,
    pub min_confidence: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DownloadSection {
    pub dir: PathBuf,
    pub max_size_mb: u64,
    pub cleanup_interval_minutes: u64,
    pub expiry_hours: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorkerSection {
    pub concurrency: usize,
    pub retry_max: u32,
    pub retry_delay_seconds: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RateLimitSection {
    pub messages_per_minute: u64,
    pub recognitions_per_minute: u64,
    pub downloads_per_hour: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoggingSection {
    pub level: String,
    pub format: String,
}

fn env_var(key: &str) -> Result<String, BotError> {
    env::var(key).map_err(|_| BotError::Config(format!("Missing environment variable: {key}")))
}

fn env_opt(key: &str) -> Option<String> {
    env::var(key).ok()
}

fn env_opt_parse<T: std::str::FromStr>(key: &str, default: T) -> T {
    env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

impl BotConfig {
    pub fn from_env() -> Result<Self, BotError> {
        Ok(Self {
            bot: BotSection {
                token: env_var("BOT_TOKEN")?,
            },
            database: DatabaseSection {
                url: env_var("DATABASE_URL")?,
                max_connections: env_opt_parse("DATABASE_MAX_CONNECTIONS", 10),
            },
            redis: RedisSection {
                url: env_var("REDIS_URL")?,
            },
            shazam: ShazamSection {
                api_key: env_opt("SHAZAM_API_KEY"),
                rapidapi_key: env_opt("SHAZAM_RAPIDAPI_KEY"),
                rapidapi_host: env_opt("SHAZAM_RAPIDAPI_HOST"),
            },
            spotify: SpotifySection {
                client_id: env_opt("SPOTIFY_CLIENT_ID"),
                client_secret: env_opt("SPOTIFY_CLIENT_SECRET"),
            },
            musicbrainz: MusicBrainzSection {
                user_agent: env_opt("MUSICBRAINZ_USER_AGENT")
                    .unwrap_or_else(|| "MusicBot/0.1.0".to_string()),
            },
            recognition: RecognitionSection {
                sample_seconds: env_opt_parse("RECOGNITION_SAMPLE_SECONDS", 12),
                min_confidence: env_opt_parse("RECOGNITION_MIN_CONFIDENCE", 0.5),
            },
            download: DownloadSection {
                dir: PathBuf::from(env_opt("DOWNLOAD_DIR").unwrap_or_else(|| "/data/downloads".to_string())),
                max_size_mb: env_opt_parse("DOWNLOAD_MAX_SIZE_MB", 50),
                cleanup_interval_minutes: env_opt_parse("DOWNLOAD_CLEANUP_INTERVAL_MINUTES", 30),
                expiry_hours: env_opt_parse("DOWNLOAD_EXPIRY_HOURS", 24),
            },
            worker: WorkerSection {
                concurrency: env_opt_parse("WORKER_CONCURRENCY", 4) as usize,
                retry_max: env_opt_parse("WORKER_RETRY_MAX", 3),
                retry_delay_seconds: env_opt_parse("WORKER_RETRY_DELAY_SECONDS", 30),
            },
            rate_limit: RateLimitSection {
                messages_per_minute: env_opt_parse("RATE_LIMIT_MESSAGES_PER_MINUTE", 20),
                recognitions_per_minute: env_opt_parse("RATE_LIMIT_RECOGNITIONS_PER_MINUTE", 5),
                downloads_per_hour: env_opt_parse("RATE_LIMIT_DOWNLOADS_PER_HOUR", 10),
            },
            logging: LoggingSection {
                level: env_opt("LOG_LEVEL").unwrap_or_else(|| "info".to_string()),
                format: env_opt("LOG_FORMAT").unwrap_or_else(|| "json".to_string()),
            },
        })
    }

    pub fn from_env_with_prefix(prefix: &str) -> Result<Self, BotError> {
        let _ = prefix;
        Ok(Self {
            bot: BotSection {
                token: env_var("BOT_TOKEN").unwrap_or_default(),
            },
            database: DatabaseSection {
                url: env_var("DATABASE_URL")?,
                max_connections: env_opt_parse("DATABASE_MAX_CONNECTIONS", 10),
            },
            redis: RedisSection {
                url: env_var("REDIS_URL")?,
            },
            shazam: ShazamSection {
                api_key: env_opt("SHAZAM_API_KEY"),
                rapidapi_key: env_opt("SHAZAM_RAPIDAPI_KEY"),
                rapidapi_host: env_opt("SHAZAM_RAPIDAPI_HOST"),
            },
            spotify: SpotifySection {
                client_id: env_opt("SPOTIFY_CLIENT_ID"),
                client_secret: env_opt("SPOTIFY_CLIENT_SECRET"),
            },
            musicbrainz: MusicBrainzSection {
                user_agent: env_opt("MUSICBRAINZ_USER_AGENT")
                    .unwrap_or_else(|| "MusicBot/0.1.0".to_string()),
            },
            recognition: RecognitionSection {
                sample_seconds: env_opt_parse("RECOGNITION_SAMPLE_SECONDS", 12),
                min_confidence: env_opt_parse("RECOGNITION_MIN_CONFIDENCE", 0.5),
            },
            download: DownloadSection {
                dir: PathBuf::from(env_opt("DOWNLOAD_DIR").unwrap_or_else(|| "/data/downloads".to_string())),
                max_size_mb: env_opt_parse("DOWNLOAD_MAX_SIZE_MB", 50),
                cleanup_interval_minutes: env_opt_parse("DOWNLOAD_CLEANUP_INTERVAL_MINUTES", 30),
                expiry_hours: env_opt_parse("DOWNLOAD_EXPIRY_HOURS", 24),
            },
            worker: WorkerSection {
                concurrency: env_opt_parse("WORKER_CONCURRENCY", 4) as usize,
                retry_max: env_opt_parse("WORKER_RETRY_MAX", 3),
                retry_delay_seconds: env_opt_parse("WORKER_RETRY_DELAY_SECONDS", 30),
            },
            rate_limit: RateLimitSection {
                messages_per_minute: env_opt_parse("RATE_LIMIT_MESSAGES_PER_MINUTE", 20),
                recognitions_per_minute: env_opt_parse("RATE_LIMIT_RECOGNITIONS_PER_MINUTE", 5),
                downloads_per_hour: env_opt_parse("RATE_LIMIT_DOWNLOADS_PER_HOUR", 10),
            },
            logging: LoggingSection {
                level: env_opt("LOG_LEVEL").unwrap_or_else(|| "info".to_string()),
                format: env_opt("LOG_FORMAT").unwrap_or_else(|| "json".to_string()),
            },
        })
    }
}
