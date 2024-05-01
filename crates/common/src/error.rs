use thiserror::Error;

#[derive(Error, Debug)]
pub enum BotError {
    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Database error: {0}")]
    Database(String),

    #[error("Redis error: {0}")]
    Redis(String),

    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Recognition failed: {0}")]
    Recognition(String),

    #[error("Extraction failed: {0}")]
    Extraction(String),

    #[error("Download failed: {0}")]
    Download(String),

    #[error("Metadata lookup failed: {0}")]
    Metadata(String),

    #[error("Audio processing error: {0}")]
    AudioProcessing(String),

    #[error("FFmpeg error: {0}")]
    Ffmpeg(String),

    #[error("yt-dlp error: {0}")]
    YtDlp(String),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Telegram API error: {0}")]
    Telegram(String),

    #[error("Rate limited. Please wait {0} seconds.")]
    RateLimited(u64),

    #[error("User is banned")]
    UserBanned,

    #[error("File too large: {0} MB exceeds maximum")]
    FileTooLarge(u64),

    #[error("Unsupported platform or media type")]
    UnsupportedPlatform,

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Internal error: {0}")]
    Internal(String),

    #[error("Job queue error: {0}")]
    JobQueue(String),
}

impl From<String> for BotError {
    fn from(s: String) -> Self {
        BotError::Internal(s)
    }
}

impl From<&str> for BotError {
    fn from(s: &str) -> Self {
        BotError::Internal(s.to_string())
    }
}

macro_rules! impl_from_error {
    ($from:ty, $variant:ident) => {
        impl From<$from> for BotError {
            fn from(e: $from) -> Self {
                BotError::$variant(e.to_string())
            }
        }
    };
}

impl_from_error!(sqlx::Error, Database);
impl_from_error!(redis::RedisError, Redis);
