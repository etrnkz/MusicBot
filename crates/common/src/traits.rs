use async_trait::async_trait;
use uuid::Uuid;

use crate::error::BotError;
use crate::types::*;

#[async_trait]
pub trait Recognizer: Send + Sync {
    async fn recognize_from_audio(&self, audio_data: &[u8]) -> Result<RecognitionResult, BotError>;
    async fn recognize_from_url(&self, url: &str) -> Result<RecognitionResult, BotError>;
    async fn recognize_with_fingerprint(&self, fingerprint: &[u8]) -> Result<RecognitionResult, BotError>;
    async fn search_track(&self, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError>;
}

#[async_trait]
pub trait Extractor: Send + Sync {
    async fn extract_audio(&self, url: &str) -> Result<ExtractedAudio, BotError>;
    async fn extract_info(&self, url: &str) -> Result<MediaInfo, BotError>;
    async fn extract_playlist(&self, url: &str) -> Result<Vec<MediaInfo>, BotError>;
    fn supported_platforms(&self) -> Vec<Platform>;
}

#[async_trait]
pub trait Downloader: Send + Sync {
    async fn download_track(&self, track: &TrackInfo, format: AudioFormat, quality: AudioQuality)
        -> Result<DownloadResult, BotError>;
    async fn download_album(
        &self,
        tracks: &[TrackInfo],
        album_title: &str,
        format: AudioFormat,
        quality: AudioQuality,
    ) -> Result<Vec<DownloadResult>, BotError>;
    async fn get_download_path(&self, id: &Uuid) -> Result<Option<String>, BotError>;
    async fn cleanup_expired(&self) -> Result<u64, BotError>;
}

#[async_trait]
pub trait MetadataProvider: Send + Sync {
    async fn lookup_track(&self, title: &str, artist: &str) -> Result<Option<TrackInfo>, BotError>;
    async fn lookup_album(&self, album: &str, artist: &str) -> Result<Vec<TrackInfo>, BotError>;
    async fn lookup_isrc(&self, isrc: &str) -> Result<Option<TrackInfo>, BotError>;
    async fn search(&self, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError>;
    fn source_name(&self) -> MetadataSource;
}

#[async_trait]
pub trait CacheProvider: Send + Sync {
    async fn get_recognition(&self, fingerprint_hash: &str) -> Result<Option<TrackInfo>, BotError>;
    async fn set_recognition(&self, fingerprint_hash: &str, track: &TrackInfo, ttl_secs: u64) -> Result<(), BotError>;
    async fn get_download_url(&self, track_id: &str) -> Result<Option<String>, BotError>;
    async fn set_download_url(&self, track_id: &str, url: &str, ttl_secs: u64) -> Result<(), BotError>;
    async fn get_user_session(&self, user_id: i64) -> Result<Option<UserSession>, BotError>;
    async fn set_user_session(&self, user_id: i64, session: &UserSession) -> Result<(), BotError>;
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UserSession {
    pub user_id: i64,
    pub last_interaction: chrono::DateTime<chrono::Utc>,
    pub recent_searches: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MediaInfo {
    pub title: String,
    pub artist: Option<String>,
    pub duration_seconds: Option<f64>,
    pub url: String,
    pub platform: Platform,
    pub webpage_url: String,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DownloadResult {
    pub file_path: String,
    pub file_size: u64,
    pub format: AudioFormat,
    pub duration_seconds: Option<f64>,
}

#[async_trait]
pub trait JobQueue: Send + Sync {
    async fn enqueue_recognition(&self, job: RecognitionJob) -> Result<(), BotError>;
    async fn dequeue_recognition(&self) -> Result<Option<RecognitionJob>, BotError>;
    async fn enqueue_download(&self, job: DownloadJob) -> Result<(), BotError>;
    async fn dequeue_download(&self) -> Result<Option<DownloadJob>, BotError>;
    async fn acknowledge(&self, job_id: &Uuid) -> Result<(), BotError>;
    async fn requeue(&self, job_id: &Uuid, delay_secs: u64) -> Result<(), BotError>;
    async fn queue_length(&self, queue_type: &str) -> Result<u64, BotError>;
}

// ─── Lyrics Provider ─────────────────────────────────────────────

#[async_trait]
pub trait LyricsProvider: Send + Sync {
    async fn fetch_lyrics(&self, title: &str, artist: &str) -> Result<Option<LyricsData>, BotError>;
    async fn fetch_synced_lyrics(&self, title: &str, artist: &str) -> Result<Option<Vec<SyncedLine>>, BotError>;
    async fn translate_lyrics(&self, lyrics: &str, target_lang: &str) -> Result<String, BotError>;
    async fn detect_instrumental(&self, title: &str, artist: &str) -> Result<bool, BotError>;
}

// ─── Recommendation Engine ───────────────────────────────────────

#[async_trait]
pub trait RecommendationEngine: Send + Sync {
    async fn recommend_from_track(&self, track: &TrackInfo, context: &RecommendationContext) -> Result<Vec<Recommendation>, BotError>;
    async fn recommend_from_mood(&self, mood: &MoodTag, limit: u32) -> Result<Vec<Recommendation>, BotError>;
    async fn recommend_from_genre(&self, genre: &GenreTag, limit: u32) -> Result<Vec<Recommendation>, BotError>;
    async fn continue_vibe(&self, recent_tracks: &[TrackInfo], limit: u32) -> Result<Vec<Recommendation>, BotError>;
    async fn similar_songs(&self, track: &TrackInfo, limit: u32) -> Result<Vec<Recommendation>, BotError>;
}

// ─── Mood Classifier ─────────────────────────────────────────────

#[async_trait]
pub trait MoodClassifier: Send + Sync {
    async fn classify_track(&self, track: &TrackInfo) -> Result<MoodTag, BotError>;
    async fn estimate_energy(&self, track: &TrackInfo) -> Result<EnergyLevel, BotError>;
    async fn suggest_mood_playlist(&self, mood: &MoodTag, limit: u32) -> Result<Vec<TrackInfo>, BotError>;
}

// ─── Genre Classifier ────────────────────────────────────────────

#[async_trait]
pub trait GenreClassifier: Send + Sync {
    async fn classify_track(&self, track: &TrackInfo) -> Result<GenreTag, BotError>;
    async fn subgenres(&self, genre: &GenreTag) -> Vec<GenreTag>;
    async fn suggest_genre_playlist(&self, genre: &GenreTag, limit: u32) -> Result<Vec<TrackInfo>, BotError>;
}

// ─── Tab Provider ────────────────────────────────────────────────

#[async_trait]
pub trait TabProvider: Send + Sync {
    async fn get_tab_content(&self, user_id: i64, tab: &TabId, offset: u32, limit: u32) -> Result<TabContent, BotError>;
    async fn get_available_tabs(&self, user_id: i64) -> Result<Vec<TabId>, BotError>;
    async fn personalize_tabs(&self, user_id: i64, tabs: &[TabId]) -> Result<Vec<TabId>, BotError>;
}

// ─── Personalization Provider ────────────────────────────────────

#[async_trait]
pub trait PersonalizationProvider: Send + Sync {
    async fn get_profile(&self, user_id: i64) -> Result<UserExtendedProfile, BotError>;
    async fn update_profile(&self, user_id: i64, profile: &UserExtendedProfile) -> Result<(), BotError>;
    async fn record_listen(&self, user_id: i64, track: &TrackInfo, mood: Option<MoodTag>) -> Result<(), BotError>;
    async fn get_listening_history(&self, user_id: i64, limit: u32) -> Result<Vec<TrackInfo>, BotError>;
    async fn get_favorite_genres(&self, user_id: i64) -> Result<Vec<GenreTag>, BotError>;
}

// ─── Playlist Manager ────────────────────────────────────────────

#[async_trait]
pub trait PlaylistManager: Send + Sync {
    async fn create_playlist(&self, user_id: i64, name: &str, description: Option<&str>) -> Result<Playlist, BotError>;
    async fn get_playlist(&self, playlist_id: &Uuid) -> Result<Option<Playlist>, BotError>;
    async fn list_user_playlists(&self, user_id: i64) -> Result<Vec<Playlist>, BotError>;
    async fn add_track(&self, playlist_id: &Uuid, track: &PlaylistTrack) -> Result<(), BotError>;
    async fn remove_track(&self, playlist_id: &Uuid, track_id: &Uuid) -> Result<(), BotError>;
    async fn reorder_tracks(&self, playlist_id: &Uuid, track_ids: &[Uuid]) -> Result<(), BotError>;
    async fn rename_playlist(&self, playlist_id: &Uuid, name: &str) -> Result<(), BotError>;
    async fn delete_playlist(&self, playlist_id: &Uuid) -> Result<(), BotError>;
    async fn export_playlist(&self, playlist_id: &Uuid) -> Result<String, BotError>;
    async fn import_playlist(&self, user_id: i64, data: &str) -> Result<Playlist, BotError>;
}

// ─── Smart Playlist Engine ───────────────────────────────────────

#[async_trait]
pub trait SmartPlaylistEngine: Send + Sync {
    async fn generate_smart_playlist(&self, user_id: i64, template: &SmartPlaylist) -> Result<Playlist, BotError>;
    async fn auto_generate_daily_mix(&self, user_id: i64) -> Result<Playlist, BotError>;
    async fn late_night_mix(&self, user_id: i64) -> Result<Playlist, BotError>;
    async fn deep_focus_mix(&self, user_id: i64) -> Result<Playlist, BotError>;
    async fn gym_energy_mix(&self, user_id: i64) -> Result<Playlist, BotError>;
    async fn similar_energy(&self, user_id: i64, track: &TrackInfo, limit: u32) -> Result<Vec<Recommendation>, BotError>;
    async fn same_artist_journey(&self, user_id: i64, artist: &str, limit: u32) -> Result<Vec<Recommendation>, BotError>;
}

// ─── i18n / Localization ─────────────────────────────────────────

#[async_trait]
pub trait LocalizationProvider: Send + Sync {
    async fn translate(&self, key: &str, lang: &str) -> String;
    async fn translate_with_args(&self, key: &str, lang: &str, args: &[(&str, &str)]) -> String;
    fn supported_languages(&self) -> Vec<&'static str>;
    fn default_language(&self) -> &'static str;
}

// ─── AI Assistant ─────────────────────────────────────────────────

#[async_trait]
pub trait AIAssistant: Send + Sync {
    async fn chat(&self, user_id: i64, message: &str) -> Result<String, BotError>;
    async fn recommend_for_query(&self, user_id: i64, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError>;
    async fn set_persona(&self, user_id: i64, persona: &AssistantPersona) -> Result<(), BotError>;
    async fn get_persona(&self, user_id: i64) -> Result<AssistantPersona, BotError>;
    async fn generate_playlist_name(&self, tracks: &[TrackInfo], vibe: &str) -> Result<String, BotError>;
    async fn describe_track(&self, track: &TrackInfo) -> Result<String, BotError>;
}

// ─── Vibe Continuation Engine ─────────────────────────────────────

#[async_trait]
pub trait VibeEngine: Send + Sync {
    async fn find_next_track(&self, current: &TrackInfo, context: &VibeContext) -> Result<Option<VibeMatch>, BotError>;
    async fn find_next_tracks(&self, current: &TrackInfo, context: &VibeContext, count: u32) -> Result<Vec<VibeMatch>, BotError>;
    async fn create_vibe_session(&self, seed_track: &TrackInfo, length: u32) -> Result<Vec<VibeMatch>, BotError>;
    async fn analyze_track_vibe(&self, track: &TrackInfo) -> Result<VibeContext, BotError>;
}

// ─── Trend Engine ─────────────────────────────────────────────────

#[async_trait]
pub trait TrendEngine: Send + Sync {
    async fn get_trending_now(&self, platform: &TrendingPlatform, limit: u32) -> Result<Vec<TrendInfo>, BotError>;
    async fn where_heard_it(&self, track: &TrackInfo) -> Result<Vec<TrendInfo>, BotError>;
    async fn get_viral_tracks(&self, limit: u32) -> Result<Vec<TrackInfo>, BotError>;
    async fn get_tiktok_trending(&self, limit: u32) -> Result<Vec<TrendInfo>, BotError>;
    async fn get_anime_edit_trends(&self, limit: u32) -> Result<Vec<TrendInfo>, BotError>;
}

// ─── Vision Analyzer ──────────────────────────────────────────────

#[async_trait]
pub trait VisionAnalyzer: Send + Sync {
    async fn analyze_image(&self, image_data: &[u8]) -> Result<ImageAnalysis, BotError>;
    async fn music_from_image(&self, image_data: &[u8], limit: u32) -> Result<MusicFromImage, BotError>;
    async fn detect_scene(&self, image_data: &[u8]) -> Result<String, BotError>;
    async fn extract_colors(&self, image_data: &[u8]) -> Result<Vec<String>, BotError>;
}

// ─── Anime Recognizer ─────────────────────────────────────────────

#[async_trait]
pub trait AnimeRecognizer: Send + Sync {
    async fn recognize_anime_song(&self, audio_data: &[u8]) -> Result<Option<AnimeTrack>, BotError>;
    async fn search_anime_ost(&self, anime_title: &str) -> Result<Vec<AnimeTrack>, BotError>;
    async fn get_anime_recommendations(&self, anime_title: &str, limit: u32) -> Result<Vec<AnimeTrack>, BotError>;
    async fn get_popular_anime_openings(&self, limit: u32) -> Result<Vec<AnimeTrack>, BotError>;
}

// ─── Song Memory ──────────────────────────────────────────────────

#[async_trait]
pub trait SongMemoryStore: Send + Sync {
    async fn save_memory(&self, user_id: i64, memory: &CreateMemoryRequest) -> Result<SongMemory, BotError>;
    async fn get_memories(&self, user_id: i64) -> Result<Vec<SongMemory>, BotError>;
    async fn get_memories_by_emotion(&self, user_id: i64, emotion: &str) -> Result<Vec<SongMemory>, BotError>;
    async fn get_memories_by_tag(&self, user_id: i64, tag: &str) -> Result<Vec<SongMemory>, BotError>;
    async fn delete_memory(&self, user_id: i64, memory_id: &str) -> Result<(), BotError>;
    async fn generate_memory_playlist(&self, user_id: i64, tag: Option<&str>) -> Result<Vec<TrackInfo>, BotError>;
}

// ─── Audio Aura ───────────────────────────────────────────────────

#[async_trait]
pub trait AudioAuraAnalyzer: Send + Sync {
    async fn get_aura(&self, user_id: i64) -> Result<AudioAura, BotError>;
    async fn analyze_personality(&self, user_id: i64) -> Result<MusicPersonality, BotError>;
    async fn get_mood_heatmap(&self, user_id: i64, days: u32) -> Result<Vec<(chrono::NaiveDate, MoodTag)>, BotError>;
    async fn get_listening_stats(&self, user_id: i64) -> Result<(u64, EnergyLevel, Vec<MoodTag>), BotError>;
}

// ─── Extended Playlist Journey ────────────────────────────────────

#[async_trait]
pub trait JourneyEngine: Send + Sync {
    async fn generate_journey(&self, template: &JourneyTemplate, limit: u32) -> Result<EmotionalJourney, BotError>;
    async fn personalize_journey(&self, user_id: i64, template: &JourneyTemplate) -> Result<EmotionalJourney, BotError>;
    async fn suggest_journey_template(&self, user_id: i64) -> Result<JourneyTemplate, BotError>;
}
