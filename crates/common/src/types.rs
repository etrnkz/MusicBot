use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MediaSourceType {
    Audio,
    Voice,
    Video,
    Url,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    YouTube,
    YouTubeShorts,
    TikTok,
    InstagramReel,
    TwitterX,
    Facebook,
    SoundCloud,
    Spotify,
    AppleMusic,
    Deezer,
    Unknown,
}

impl Platform {
    pub fn from_url(url: &str) -> Self {
        let url = url.to_lowercase();
        if url.contains("youtube.com") || url.contains("youtu.be") {
            if url.contains("shorts") {
                Self::YouTubeShorts
            } else {
                Self::YouTube
            }
        } else if url.contains("tiktok.com") {
            Self::TikTok
        } else if url.contains("instagram.com") {
            Self::InstagramReel
        } else if url.contains("twitter.com") || url.contains("x.com") {
            Self::TwitterX
        } else if url.contains("facebook.com") || url.contains("fb.com") {
            Self::Facebook
        } else if url.contains("soundcloud.com") {
            Self::SoundCloud
        } else if url.contains("open.spotify.com") || url.contains("spotify.com") {
            Self::Spotify
        } else if url.contains("music.apple.com") || url.contains("apple.com") {
            Self::AppleMusic
        } else if url.contains("deezer.com") {
            Self::Deezer
        } else {
            Self::Unknown
        }
    }

    pub fn supports_extraction(&self) -> bool {
        matches!(
            self,
            Self::YouTube
                | Self::YouTubeShorts
                | Self::TikTok
                | Self::InstagramReel
                | Self::TwitterX
                | Self::Facebook
                | Self::SoundCloud
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackInfo {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub release_date: Option<String>,
    pub duration_seconds: Option<f64>,
    pub cover_art_url: Option<String>,
    pub links: StreamingLinks,
    pub raw: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamingLinks {
    pub shazam: Option<String>,
    pub spotify: Option<String>,
    pub apple_music: Option<String>,
    pub youtube: Option<String>,
    pub deezer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecognitionResult {
    pub id: Uuid,
    pub track: Option<TrackInfo>,
    pub confidence: f64,
    pub fingerprint_hash: Option<String>,
    pub processing_time_ms: u64,
    pub status: RecognitionStatus,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RecognitionStatus {
    Pending,
    Processing,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadRequest {
    pub id: Uuid,
    pub user_id: i64,
    pub recognition_id: Option<Uuid>,
    pub track_title: String,
    pub track_artist: Option<String>,
    pub format: AudioFormat,
    pub quality: AudioQuality,
    pub is_album: bool,
    pub album_title: Option<String>,
    pub tracks: Vec<TrackInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AudioFormat {
    Mp3,
    Flac,
    Wav,
    Ogg,
    Aac,
}

impl std::fmt::Display for AudioFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mp3 => write!(f, "mp3"),
            Self::Flac => write!(f, "flac"),
            Self::Wav => write!(f, "wav"),
            Self::Ogg => write!(f, "ogg"),
            Self::Aac => write!(f, "aac"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AudioQuality {
    Low,
    Medium,
    High,
    Lossless,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Completed { file_path: String, file_size: u64 },
    Failed { error: String },
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPreferences {
    pub audio_format: AudioFormat,
    pub audio_quality: AudioQuality,
    pub auto_download: bool,
    pub send_cover_art: bool,
    pub preferred_metadata_source: MetadataSource,
}

impl Default for UserPreferences {
    fn default() -> Self {
        Self {
            audio_format: AudioFormat::Mp3,
            audio_quality: AudioQuality::High,
            auto_download: false,
            send_cover_art: true,
            preferred_metadata_source: MetadataSource::Spotify,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MetadataSource {
    Spotify,
    MusicBrainz,
    Shazam,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: i64,
    pub username: Option<String>,
    pub first_name: String,
    pub last_name: Option<String>,
    pub language_code: Option<String>,
    pub is_premium: bool,
    pub is_banned: bool,
    pub total_recognitions: i64,
    pub total_downloads: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecognitionRecord {
    pub id: Uuid,
    pub user_id: i64,
    pub media_source: MediaSourceType,
    pub source_identifier: Option<String>,
    pub status: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover_art_url: Option<String>,
    pub confidence: Option<f64>,
    pub processing_time_ms: Option<i32>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedAudio {
    pub data: bytes::Bytes,
    pub format: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_seconds: f64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecognitionJob {
    pub id: Uuid,
    pub user_id: i64,
    pub chat_id: i64,
    pub message_id: Option<i32>,
    pub media_source: MediaSourceType,
    pub file_path: Option<String>,
    pub url: Option<String>,
    pub retry_count: u32,
    pub max_retries: u32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadJob {
    pub id: Uuid,
    pub user_id: i64,
    pub chat_id: i64,
    pub message_id: Option<i32>,
    pub recognition_id: Uuid,
    pub track_title: String,
    pub track_artist: Option<String>,
    pub url: Option<String>,
    pub format: AudioFormat,
    pub quality: AudioQuality,
    pub is_album: bool,
    pub retry_count: u32,
    pub max_retries: u32,
    pub created_at: DateTime<Utc>,
}

// ─── Tab Navigation ──────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum TabId {
    ForYou,
    Trending,
    Mood,
    Genres,
    Albums,
    SmartMixes,
    Playlists,
    Karaoke,
    Chill,
    Workout,
    Sad,
    Party,
    RainyDay,
    Instrumentals,
    RecentlyRecognized,
    Lyrics,
    SimilarSongs,
    ContinueVibe,
}

impl TabId {
    pub fn all() -> &'static [TabId] {
        &[
            Self::ForYou, Self::Trending, Self::Mood, Self::Genres,
            Self::Albums, Self::SmartMixes, Self::Playlists, Self::Karaoke,
            Self::Chill, Self::Workout, Self::Sad, Self::Party,
            Self::RainyDay, Self::Instrumentals, Self::RecentlyRecognized,
        ]
    }

    pub fn emoji(&self) -> &'static str {
        match self {
            Self::ForYou => "🎧", Self::Trending => "🔥", Self::Mood => "😊",
            Self::Genres => "🎼", Self::Albums => "💿", Self::SmartMixes => "🧠",
            Self::Playlists => "📂", Self::Karaoke => "🎤", Self::Chill => "🌙",
            Self::Workout => "🏋", Self::Sad => "💔", Self::Party => "🎉",
            Self::RainyDay => "🌧", Self::Instrumentals => "🎹",
            Self::RecentlyRecognized => "🆕", Self::Lyrics => "📝",
            Self::SimilarSongs => "🔗", Self::ContinueVibe => "✨",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::ForYou => "For You", Self::Trending => "Trending",
            Self::Mood => "Mood", Self::Genres => "Genres",
            Self::Albums => "Albums", Self::SmartMixes => "Smart Mixes",
            Self::Playlists => "Playlists", Self::Karaoke => "Karaoke",
            Self::Chill => "Chill", Self::Workout => "Workout",
            Self::Sad => "Sad", Self::Party => "Party",
            Self::RainyDay => "Rainy Day", Self::Instrumentals => "Instrumentals",
            Self::RecentlyRecognized => "Recent",
            Self::Lyrics => "Lyrics", Self::SimilarSongs => "Similar",
            Self::ContinueVibe => "Continue Vibe",
        }
    }

    pub fn i18n_key(&self) -> &'static str {
        match self {
            Self::ForYou => "tab.for_you", Self::Trending => "tab.trending",
            Self::Mood => "tab.mood", Self::Genres => "tab.genres",
            Self::Albums => "tab.albums", Self::SmartMixes => "tab.smart_mixes",
            Self::Playlists => "tab.playlists", Self::Karaoke => "tab.karaoke",
            Self::Chill => "tab.chill", Self::Workout => "tab.workout",
            Self::Sad => "tab.sad", Self::Party => "tab.party",
            Self::RainyDay => "tab.rainy_day", Self::Instrumentals => "tab.instrumentals",
            Self::RecentlyRecognized => "tab.recently_recognized",
            Self::Lyrics => "tab.lyrics", Self::SimilarSongs => "tab.similar_songs",
            Self::ContinueVibe => "tab.continue_vibe",
        }
    }
}

// ─── Mood & Energy ───────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MoodTag {
    Chill,
    Workout,
    Focus,
    Sleep,
    Sad,
    Happy,
    Party,
    Cinematic,
    LoFi,
    Jazz,
    Electronic,
    Romantic,
    RainyDay,
    LateNight,
    DeepFocus,
    GymEnergy,
    AfterHours,
    Synthwave,
    SadHours,
    Coding,
    Study,
    Travel,
    Morning,
    Evening,
    Custom(String),
}

impl MoodTag {
    pub fn all_builtin() -> &'static [MoodTag] {
        &[
            Self::Chill, Self::Workout, Self::Focus, Self::Sleep,
            Self::Sad, Self::Happy, Self::Party, Self::Cinematic,
            Self::LoFi, Self::Jazz, Self::Electronic, Self::Romantic,
        ]
    }

    pub fn emoji(&self) -> &'static str {
        match self {
            Self::Chill => "🌙", Self::Workout => "🏋", Self::Focus => "🎯",
            Self::Sleep => "😴", Self::Sad => "💔", Self::Happy => "😊",
            Self::Party => "🎉", Self::Cinematic => "🎬", Self::LoFi => "☕",
            Self::Jazz => "🎷", Self::Electronic => "🔊", Self::Romantic => "💕",
            Self::RainyDay => "🌧", Self::LateNight => "🌃", Self::DeepFocus => "🧘",
            Self::GymEnergy => "💪", Self::AfterHours => "🌆", Self::Synthwave => "🌴",
            Self::SadHours => "🌑", Self::Coding => "💻", Self::Study => "📚",
            Self::Travel => "✈️", Self::Morning => "🌅", Self::Evening => "🌄",
            Self::Custom(_) => "🎵",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum EnergyLevel {
    #[default]
    VeryLow,
    Low,
    Medium,
    High,
    VeryHigh,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MoodProfile {
    pub mood: MoodTag,
    pub energy: EnergyLevel,
    pub weight: f64,
    pub context: Option<String>,
    pub last_used: Option<DateTime<Utc>>,
}

// ─── Genre ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum GenreTag {
    Pop, Rock, HipHop, RB, Electronic, Dance, Jazz, Classical,
    Blues, Country, Folk, Metal, Punk, Reggae, Soul, Funk,
    Indie, Alternative, LoFi, Ambient, Cinematic, Synthwave,
    House, Techno, Trance, Dubstep, DrumAndBass,
    KPop, JPop, Latin, Afrobeat, Reggaeton, Salsa,
    Acoustic, Instrumental, Vocal, Choral, Opera,
    Soundtrack, Anime, VideoGame, Podcast, Audiobook,
    Other(String),
}

impl GenreTag {
    pub fn all_builtin() -> &'static [GenreTag] {
        &[
            Self::Pop, Self::Rock, Self::HipHop, Self::RB, Self::Electronic,
            Self::Dance, Self::Jazz, Self::Classical, Self::Blues, Self::Country,
            Self::Folk, Self::Metal, Self::Punk, Self::Reggae, Self::Soul,
            Self::Funk, Self::Indie, Self::Alternative, Self::LoFi, Self::Ambient,
            Self::Cinematic, Self::Synthwave, Self::House, Self::Techno,
            Self::Trance, Self::Dubstep, Self::DrumAndBass, Self::KPop,
            Self::JPop, Self::Latin, Self::Afrobeat, Self::Reggaeton,
            Self::Acoustic, Self::Instrumental,
        ]
    }

    pub fn emoji(&self) -> &'static str {
        match self {
            Self::Pop => "🎤", Self::Rock => "🎸", Self::HipHop => "🎙",
            Self::RB => "🎵", Self::Electronic => "🔊", Self::Dance => "💃",
            Self::Jazz => "🎷", Self::Classical => "🎻", Self::Blues => "🎸",
            Self::Country => "🤠", Self::Folk => "🪕", Self::Metal => "🤘",
            Self::Punk => "⚡", Self::Reggae => "🌴", Self::Soul => "🎤",
            Self::Funk => "🕺", Self::Indie => "🎸", Self::Alternative => "🎸",
            Self::LoFi => "☕", Self::Ambient => "🌊", Self::Cinematic => "🎬",
            Self::Synthwave => "🌴", Self::House => "🏠", Self::Techno => "🎛",
            Self::Trance => "🌀", Self::Dubstep => "💥", Self::DrumAndBass => "🥁",
            Self::KPop => "🇰🇷", Self::JPop => "🇯🇵", Self::Latin => "🕺",
            Self::Afrobeat => "🌍", Self::Reggaeton => "🔥", Self::Acoustic => "🎸",
            Self::Instrumental => "🎹", _ => "🎵",
        }
    }
}

// ─── Lyrics ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricsData {
    pub plain: Option<String>,
    pub synced: Option<Vec<SyncedLine>>,
    pub translated: Option<Vec<TranslatedLine>>,
    pub language: String,
    pub source: String,
    pub is_instrumental: bool,
    pub is_explicit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncedLine {
    pub time_seconds: f64,
    pub text: String,
    pub duration: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslatedLine {
    pub original: String,
    pub translation: String,
    pub language: String,
    pub time_seconds: Option<f64>,
}

// ─── Playlist ────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: Uuid,
    pub user_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub cover_art_url: Option<String>,
    pub is_public: bool,
    pub track_count: u32,
    pub total_duration_seconds: f64,
    pub tracks: Vec<PlaylistTrack>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistTrack {
    pub id: Uuid,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_seconds: Option<f64>,
    pub cover_art_url: Option<String>,
    pub spotify_url: Option<String>,
    pub youtube_url: Option<String>,
    pub position: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartPlaylist {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub mood: Option<MoodTag>,
    pub genre: Option<GenreTag>,
    pub energy: Option<EnergyLevel>,
    pub min_duration: Option<f64>,
    pub max_duration: Option<f64>,
    pub track_count: u32,
    pub is_auto_refresh: bool,
    pub refresh_interval_hours: Option<u32>,
}

// ─── Recommendation ──────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recommendation {
    pub track: TrackInfo,
    pub score: f64,
    pub reason: String,
    pub source: RecommendationSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RecommendationSource {
    MoodMatch,
    GenreMatch,
    EnergyMatch,
    ArtistSimilar,
    ListeningHistory,
    Trending,
    Collaborative,
    SmartMixin,
    ContinueVibe,
    SameEra,
    TempoMatch,
    AcousticMatch,
    Danceability,
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecommendationContext {
    pub seed_track: Option<TrackInfo>,
    pub mood: Option<MoodTag>,
    pub genre: Option<GenreTag>,
    pub energy: Option<EnergyLevel>,
    pub limit: u32,
    pub exclude_recognition_ids: Vec<Uuid>,
}

// ─── Tab Content ─────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabContent {
    pub tab_id: TabId,
    pub title: String,
    pub tracks: Vec<TrackInfo>,
    pub playlists: Vec<Playlist>,
    pub moods: Vec<MoodProfile>,
    pub genres: Vec<GenreTag>,
    pub offset: u32,
    pub has_more: bool,
}

// ─── User Extended Profile ───────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UserExtendedProfile {
    pub user_id: i64,
    pub bot_language: String,
    pub preferred_lyrics_language: String,
    pub recommendation_style: RecommendationStyle,
    pub explicit_content_filter: bool,
    pub favorite_genres: Vec<GenreTag>,
    pub recently_played_genres: Vec<(GenreTag, u32)>,
    pub listening_energy_level: EnergyLevel,
    pub active_mood: Option<MoodTag>,
    pub mood_history: Vec<MoodProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RecommendationStyle {
    Balanced,
    GenreFocused,
    MoodFocused,
    EnergyFocused,
    Discovery,
    Familiar,
}

impl Default for RecommendationStyle {
    fn default() -> Self {
        Self::Balanced
    }
}

// ─── Inline Action Buttons ───────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TrackAction {
    Lyrics,
    Karaoke,
    Instrumental,
    Album,
    SimilarSongs,
    Trending,
    Download,
    AddToPlaylist,
    TranslateLyrics,
    ShareTrack,
    RecommendMore,
    ContinueVibe,
    ViewArtist,
    ViewAlbum,
    Like,
    Dislike,
}

// ─── AI Assistant ─────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AssistantPersona {
    NeonDJ,
    MelancholyAI,
    HyperpopCurator,
    ClassicalGuide,
    AnimeSoundtrackMaster,
}

impl AssistantPersona {
    pub fn name(&self) -> &'static str {
        match self {
            Self::NeonDJ => "🌌 Neon DJ",
            Self::MelancholyAI => "🌧 Melancholy AI",
            Self::HyperpopCurator => "⚡ Hyperpop Curator",
            Self::ClassicalGuide => "🎻 Classical Guide",
            Self::AnimeSoundtrackMaster => "🎌 Anime Soundtrack Master",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::NeonDJ => "Energetic electronic and synthwave curator. High BPM, futuristic vibes.",
            Self::MelancholyAI => "Emotional, introspective, and atmospheric selections. Rainy day feels.",
            Self::HyperpopCurator => "Bold, glitchy, genre-bending hyperpop and experimental tracks.",
            Self::ClassicalGuide => "Timeless classical masterpieces and orchestral arrangements.",
            Self::AnimeSoundtrackMaster => "Curated anime OSTs, J-pop openings, and emotional soundtracks.",
        }
    }

    pub fn all() -> Vec<Self> {
        vec![Self::NeonDJ, Self::MelancholyAI, Self::HyperpopCurator, Self::ClassicalGuide, Self::AnimeSoundtrackMaster]
    }
}

// ─── Atmosphere / Vibe ────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Atmosphere {
    Chill,
    Sad,
    Euphoric,
    Cinematic,
    Dark,
    Nostalgic,
    Dreamy,
    Romantic,
    Cyberpunk,
    Ambient,
    Energetic,
    Melancholic,
    Rainy,
    NightDrive,
    Tropical,
    Mystical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VibeContext {
    pub bpm: Option<f64>,
    pub key: Option<String>,
    pub energy: EnergyLevel,
    pub atmosphere: Option<Atmosphere>,
    pub genre: Option<GenreTag>,
    pub mood: Option<MoodTag>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VibeMatch {
    pub track: TrackInfo,
    pub compatibility: f64,
    pub reason: String,
}

// ─── Trend Engine ─────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TrendingPlatform {
    TikTok,
    InstagramReels,
    YouTubeShorts,
    AnimeEdits,
    Meme,
    Phonk,
    Viral,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendInfo {
    pub track: TrackInfo,
    pub platform: TrendingPlatform,
    pub trend_score: f64,
    pub description: String,
    pub url: Option<String>,
}

// ─── Song Memory ───────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SongMemory {
    pub id: String,
    pub user_id: i64,
    pub track: TrackInfo,
    pub emotion: String,
    pub location: Option<String>,
    pub moment: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateMemoryRequest {
    pub track_id: String,
    pub emotion: String,
    pub location: Option<String>,
    pub moment: String,
    pub tags: Vec<String>,
}

// ─── Music Personality / Audio Aura ───────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioAura {
    pub user_id: i64,
    pub personality: MusicPersonality,
    pub top_moods: Vec<MoodTag>,
    pub top_genres: Vec<GenreTag>,
    pub mood_heatmap: Vec<(NaiveDate, MoodTag)>,
    pub total_listens: u64,
    pub energy_preference: EnergyLevel,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MusicPersonality {
    CyberpunkNightDriver,
    DreamwaveWanderer,
    MelancholicSynthTraveler,
    BassHead,
    LoFiDreamer,
    ClassicalConnoisseur,
    AnimeEnthusiast,
    EclecticExplorer,
    VibeCollector,
    EmotionalListener,
}

impl MusicPersonality {
    pub fn name(&self) -> &'static str {
        match self {
            Self::CyberpunkNightDriver => "Cyberpunk Night Driver",
            Self::DreamwaveWanderer => "Dreamwave Wanderer",
            Self::MelancholicSynthTraveler => "Melancholic Synth Traveler",
            Self::BassHead => "Bass Head",
            Self::LoFiDreamer => "Lo-Fi Dreamer",
            Self::ClassicalConnoisseur => "Classical Connoisseur",
            Self::AnimeEnthusiast => "Anime Enthusiast",
            Self::EclecticExplorer => "Eclectic Explorer",
            Self::VibeCollector => "Vibe Collector",
            Self::EmotionalListener => "Emotional Listener",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::CyberpunkNightDriver => "You thrive on neon-lit night drives with synthwave and dark electronic vibes.",
            Self::DreamwaveWanderer => "Dreamy, nostalgic, and atmospheric — you chase ethereal soundscapes.",
            Self::MelancholicSynthTraveler => "You find beauty in melancholy. Rainy streets, emotional synths, and introspective moments.",
            Self::BassHead => "You live for heavy bass, drops, and energy. Dubstep, trap, and bass music are your fuel.",
            Self::LoFiDreamer => "Chill beats, lo-fi hip hop, and smooth jazz are your study and relaxation companions.",
            Self::ClassicalConnoisseur => "You appreciate timeless compositions, orchestral arrangements, and classical masterpieces.",
            Self::AnimeEnthusiast => "Anime OSTs, J-pop openings, and emotional soundtracks define your playlist.",
            Self::EclecticExplorer => "You explore every genre, every mood, every corner of music.",
            Self::VibeCollector => "You collect vibes, not songs. Every playlist is a carefully crafted atmosphere.",
            Self::EmotionalListener => "You listen with your heart. Every song tells a story and you feel every note.",
        }
    }
}

// ─── Image / Vision ───────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageAnalysis {
    pub dominant_colors: Vec<String>,
    pub detected_scene: Option<String>,
    pub overall_brightness: f64,
    pub color_temperature: String,
    pub aesthetic_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicFromImage {
    pub analysis: ImageAnalysis,
    pub suggested_moods: Vec<MoodTag>,
    pub suggested_atmospheres: Vec<Atmosphere>,
    pub suggested_genres: Vec<GenreTag>,
    pub recommended_tracks: Vec<TrackInfo>,
}

// ─── Anime ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AnimeGenre {
    Opening,
    Ending,
    InsertSong,
    Soundtrack,
    CharacterSong,
    ImageSong,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimeTrack {
    pub track: TrackInfo,
    pub anime_title: String,
    pub song_type: AnimeGenre,
    pub episode_range: Option<(u32, u32)>,
    pub studio: Option<String>,
    pub year: Option<u32>,
}

// ─── AI Generated Playlist Journey ────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmotionalJourney {
    pub name: String,
    pub stages: Vec<JourneyStage>,
    pub tracks: Vec<TrackInfo>,
    pub total_duration_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JourneyStage {
    pub name: String,
    pub atmosphere: Atmosphere,
    pub track_count: u32,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum JourneyTemplate {
    CalmToEnergetic,
    SadToEuphoric,
    DarkToCinematic,
    RomanticNight,
    CyberpunkJourney,
    AnimeEmotion,
    RainyDayFlow,
    WorkoutClimb,
    FocusFlow,
    PartyEscalation,
}

impl JourneyTemplate {
    pub fn stages(&self) -> Vec<JourneyStage> {
        match self {
            Self::CalmToEnergetic => vec![
                JourneyStage { name: "Calm".into(), atmosphere: Atmosphere::Ambient, track_count: 4, description: "Start with peaceful ambient sounds".into() },
                JourneyStage { name: "Building".into(), atmosphere: Atmosphere::Dreamy, track_count: 4, description: "Gradually introduce rhythm".into() },
                JourneyStage { name: "Euphoric".into(), atmosphere: Atmosphere::Euphoric, track_count: 4, description: "Peak energy and emotion".into() },
                JourneyStage { name: "Energetic".into(), atmosphere: Atmosphere::Energetic, track_count: 3, description: "Full power finale".into() },
            ],
            Self::SadToEuphoric => vec![
                JourneyStage { name: "Melancholy".into(), atmosphere: Atmosphere::Sad, track_count: 4, description: "Emotional and reflective".into() },
                JourneyStage { name: "Reflective".into(), atmosphere: Atmosphere::Melancholic, track_count: 4, description: "Looking inward".into() },
                JourneyStage { name: "Hope".into(), atmosphere: Atmosphere::Nostalgic, track_count: 4, description: "Finding light".into() },
                JourneyStage { name: "Euphoric".into(), atmosphere: Atmosphere::Euphoric, track_count: 3, description: "Joyful release".into() },
            ],
            Self::CyberpunkJourney => vec![
                JourneyStage { name: "Neon Streets".into(), atmosphere: Atmosphere::Cyberpunk, track_count: 5, description: "Dark electronic city vibes".into() },
                JourneyStage { name: "Night Drive".into(), atmosphere: Atmosphere::NightDrive, track_count: 5, description: "Synthwave cruising".into() },
                JourneyStage { name: "Digital Dream".into(), atmosphere: Atmosphere::Dreamy, track_count: 5, description: "Atmospheric cyber landscapes".into() },
            ],
            _ => vec![
                JourneyStage { name: "Start".into(), atmosphere: Atmosphere::Ambient, track_count: 4, description: "Begin the journey".into() },
                JourneyStage { name: "Middle".into(), atmosphere: Atmosphere::Energetic, track_count: 4, description: "Build momentum".into() },
                JourneyStage { name: "Peak".into(), atmosphere: Atmosphere::Euphoric, track_count: 4, description: "Peak experience".into() },
                JourneyStage { name: "Cooldown".into(), atmosphere: Atmosphere::Chill, track_count: 3, description: "Gentle landing".into() },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_detection_and_extraction_flags() {
        assert_eq!(Platform::from_url("https://youtube.com/shorts/abc"), Platform::YouTubeShorts);
        assert_eq!(Platform::from_url("https://www.tiktok.com/@u/video/123"), Platform::TikTok);
        assert_eq!(Platform::from_url("https://open.spotify.com/track/xyz"), Platform::Spotify);
        assert!(Platform::YouTube.supports_extraction());
        assert!(!Platform::Spotify.supports_extraction());
    }
}
