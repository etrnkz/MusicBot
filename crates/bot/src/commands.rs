#![allow(unreachable_code)]

use teloxide::macros::BotCommands;

#[derive(BotCommands, Clone, Debug)]
#[command(
    rename_rule = "lowercase",
    description = "MusicBot commands"
)]
pub enum Command {
    #[command(description = "Start the bot")]
    Start,

    #[command(description = "Show help information")]
    Help,

    #[command(description = "Search for a track")]
    Search(String),

    #[command(description = "Recognize music from a file or URL")]
    Recognize,

    #[command(description = "Download a track by URL or query")]
    Download(String),

    #[command(description = "Show user statistics")]
    Stats,

    #[command(description = "Show recent recognitions")]
    History,

    #[command(description = "Configure audio format (mp3, flac, ogg, wav, aac)")]
    Format(String),

    #[command(description = "Configure audio quality (low, medium, high, lossless)")]
    Quality(String),

    #[command(description = "Toggle auto-download")]
    AutoDownload,

    #[command(description = "Cancel current operation")]
    Cancel,

    #[command(description = "Show trending tracks")]
    Trending,

    #[command(description = "Identify music from text")]
    Identify(String),

    // ─── New Commands ────────────────────────────────────────────────
    #[command(description = "Show lyrics for current track")]
    Lyrics,

    #[command(description = "Open interactive music tabs")]
    Tabs,

    #[command(description = "Switch tab by name")]
    Tab(String),

    #[command(description = "Show user settings")]
    Settings,

    #[command(description = "Set your mood")]
    Mood(String),

    #[command(description = "Clear your mood")]
    ClearMood,

    #[command(description = "Get music recommendations")]
    Recommend,

    #[command(description = "Continue the vibe with similar music")]
    ContinueVibe,

    #[command(description = "Show your playlists")]
    Playlists,

    #[command(description = "Create a new playlist")]
    CreatePlaylist(String),

    #[command(description = "Delete a playlist")]
    DeletePlaylist(String),

    #[command(description = "Set bot language")]
    Language(String),

    #[command(description = "Show trending tabs")]
    ForYou,

    #[command(description = "View similar songs to last track")]
    Similar,

    // ─── AI Assistant Commands ─────────────────────────────────────────
    #[command(description = "Chat with AI music assistant")]
    AI(String),

    #[command(description = "Set AI assistant persona")]
    Persona(String),

    #[command(description = "Describe a track")]
    Describe(String),

    // ─── Vision Commands ────────────────────────────────────────────────
    #[command(description = "Get music recommendations from an image")]
    ImageToMusic,

    // ─── Trend Commands ─────────────────────────────────────────────────
    #[command(description = "Show TikTok trending music")]
    TikTokTrending,

    #[command(description = "Show where you've heard a track before")]
    WhereHeardIt(String),

    // ─── Anime Commands ─────────────────────────────────────────────────
    #[command(description = "Search anime OST by anime title")]
    AnimeOST(String),

    #[command(description = "Show trending anime openings")]
    AnimeTrending,

    // ─── Memory Commands ────────────────────────────────────────────────
    #[command(description = "Save a song memory (track_id, emotion, moment)")]
    SaveMemory(String),

    #[command(description = "List your saved music memories")]
    MyMemories,

    #[command(description = "Generate a playlist from your memories")]
    MemoryPlaylist,

    // ─── Vibe & Journey Commands ─────────────────────────────────────────
    #[command(description = "Start an AI vibe session")]
    Vibe,

    #[command(description = "Create an emotional music journey")]
    Journey(String),

    // ─── Audio Aura ──────────────────────────────────────────────────────
    #[command(description = "Show your music personality and audio aura")]
    MyAura,
}
