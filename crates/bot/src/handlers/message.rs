use std::sync::Arc;

use musicbot_common::{
    AIAssistant, AnimeRecognizer, AssistantPersona, LocalizationProvider,
    LyricsProvider, MoodTag, PersonalizationProvider, Platform, PlaylistManager,
    RecommendationEngine, Recognizer, SongMemoryStore, TabProvider, TrendEngine,
};
use teloxide::prelude::*;
use teloxide::types::InputFile;
use tracing::instrument;

use crate::commands::Command;
use crate::handlers::media::{
    clip_text_utf8, download_and_send_track, ensure_user_exists, handle_photo_message,
    load_audio_prefs, recognize_telegram_media, send_chunked_text,
};
use crate::keyboards;
use crate::BotState;

#[instrument(skip(state, msg))]
pub async fn handle_message(state: Arc<BotState>, msg: Message) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let user_id = msg.from.as_ref().map(|u| u.id.0 as i64).unwrap_or(0);
    ensure_user_exists(&state, user_id, msg.from.as_ref()).await;

    if let Some(text) = msg.text().map(str::trim) {
        if let Some(url) = extract_first_url(text) {
            let platform = Platform::from_url(&url);
            if platform.supports_extraction() || is_track_metadata_domain(&url) {
                handle_url(state, msg, &url, user_id).await?;
            } else {
                state.teloxide_bot.send_message(msg.chat.id, "❌ Unsupported platform or URL.").await?;
            }
            return Ok(());
        }

        if !text.is_empty() && !text.starts_with('/') {
            let chat_id = msg.chat.id;
            let sent = state.teloxide_bot.send_message(chat_id, "🔍 Searching music...").await?;
            match state.recognizer.search_track(text, 8).await {
                Ok(tracks) if !tracks.is_empty() => {
                    let mut pairs = Vec::with_capacity(tracks.len());
                    for t in tracks {
                        let key = state.store_track(&t).await;
                        pairs.push((key, t));
                    }
                    let kb = keyboards::search_track_results_keyboard(&pairs);
                    let _ = state.teloxide_bot.edit_message_text(
                        chat_id,
                        sent.id,
                        format!("🔍 Search results for \"{}\" ({} found)", text, pairs.len()),
                    ).await;
                    let _ = state.teloxide_bot.edit_message_reply_markup(chat_id, sent.id).reply_markup(kb).await;
                }
                Ok(_) => {
                    let _ = state.teloxide_bot.edit_message_text(chat_id, sent.id, "❌ No playable results found.").await;
                }
                Err(e) => {
                    let _ = state.teloxide_bot.edit_message_text(chat_id, sent.id, format!("❌ Search failed: {e}")).await;
                }
            }
            return Ok(());
        } else if text.starts_with('/') {
            let _ = state
                .teloxide_bot
                .send_message(msg.chat.id, "❓ Unknown command. Use /help to see all available commands.")
                .await;
            return Ok(());
        }
    }

    if let Some(photos) = msg.photo() {
        handle_photo_message(&state, &msg, photos, user_id).await;
        return Ok(());
    }

    let doc_is_media = msg.document().is_some_and(|d| {
        d.mime_type
            .as_ref()
            .is_some_and(|m| m.type_() == "audio" || m.type_() == "video")
    });
    let has_media = msg.audio().is_some()
        || msg.voice().is_some()
        || msg.video().is_some()
        || msg.video_note().is_some()
        || msg.animation().is_some()
        || doc_is_media;
    if has_media {
        handle_media_message(state, msg, user_id).await?;
    }

    Ok(())
}

pub fn extract_first_url(text: &str) -> Option<String> {
    let known_hosts = [
        "youtube.com/", "youtu.be/", "tiktok.com/", "vm.tiktok.com/",
        "vt.tiktok.com/", "instagram.com/", "twitter.com/", "x.com/",
        "facebook.com/", "fb.watch/", "spotify.com/", "spotify.link/",
        "soundcloud.com/", "music.apple.com/", "deezer.com/", "deezer.page.link/",
    ];
    for word in text.split_whitespace() {
        let cleaned = word.trim_matches(|c: char| matches!(c, '<' | '>' | '"' | '\'' | ',' | '.' | ')' | '(' | '!' | '?' | ';'));
        let low = cleaned.to_lowercase();
        if low.starts_with("http://") || low.starts_with("https://") {
            return Some(cleaned.to_string());
        }
        if known_hosts.iter().any(|h| low.contains(h)) {
            return Some(format!("https://{cleaned}"));
        }
    }
    None
}

fn is_track_metadata_domain(url: &str) -> bool {
    let low = url.to_lowercase();
    low.contains("spotify.com")
        || low.contains("spotify.link")
        || low.contains("music.apple.com")
        || low.contains("deezer.com")
}

#[instrument(skip(state, msg))]
pub async fn handle_media_message(state: Arc<BotState>, msg: Message, user_id: i64) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let media_meta = msg.audio().map(|a| (a.file.id.clone(), a.file.size))
        .or_else(|| msg.voice().map(|v| (v.file.id.clone(), v.file.size)))
        .or_else(|| msg.video().map(|v| (v.file.id.clone(), v.file.size)))
        .or_else(|| msg.video_note().map(|v| (v.file.id.clone(), v.file.size)))
        .or_else(|| msg.animation().map(|a| (a.file.id.clone(), a.file.size)))
        .or_else(|| msg.document().map(|d| (d.file.id.clone(), d.file.size)));

    let Some((fid, file_size)) = media_meta else {
        return Ok(());
    };
    if file_size > 20 * 1024 * 1024 {
        state
            .teloxide_bot
            .send_message(msg.chat.id, "❌ File exceeds Telegram Bot API 20 MB limit. Send a shorter 15–30s clip!")
            .await?;
        return Ok(());
    }

    let chat_id = msg.chat.id;
    let sent = state.teloxide_bot.send_message(chat_id, "🔍 Recognizing music...").await?;

    tokio::spawn(async move {
        recognize_telegram_media(&state, &fid, user_id, chat_id, sent.id).await;
    });

    Ok(())
}

#[instrument(skip(state, msg))]
pub async fn handle_url(state: Arc<BotState>, msg: Message, url: &str, user_id: i64) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    ensure_user_exists(&state, user_id, msg.from.as_ref()).await;
    let url_owned = state.recognizer.resolve_redirect_url(url).await;
    let chat_id = msg.chat.id;
    let sent = state.teloxide_bot.send_message(chat_id, "⏳ Processing link...").await?;

    tokio::spawn(async move {
        let low = url_owned.to_lowercase();
        let is_social_video = !is_track_metadata_domain(&low)
            && !low.contains("tiktok.com/music/")
            && !low.contains("tiktok.com/sound/")
            && !low.contains("soundcloud.com")
            && (low.contains("instagram.com")
                || low.contains("tiktok.com")
                || low.contains("youtube.com/shorts/")
                || low.contains("twitter.com")
                || low.contains("x.com")
                || low.contains("facebook.com")
                || low.contains("fb.watch"));

        if is_social_video {
            if let Ok(vid_path) = state.downloader.download_social_video(&url_owned).await {
                let _ = state.teloxide_bot.send_video(chat_id, InputFile::file(&vid_path))
                    .caption("🎬 Downloaded via MusicBot")
                    .await;
                let _ = tokio::fs::remove_file(&vid_path).await;
            }
        }

        let resolved_meta = state
            .recognizer
            .recognize_from_url(&url_owned)
            .await
            .ok()
            .and_then(|r| r.track);

        let (_fmt, qual) = load_audio_prefs(&state, user_id).await;
        match state.downloader.download_from_url(&url_owned, qual).await {
            Ok((dl_res, dl_meta)) => {
                let track = dl_meta.or(resolved_meta).unwrap_or_else(|| musicbot_common::TrackInfo {
                    title: "Audio".into(),
                    artist: String::new(),
                    album: None,
                    genre: None,
                    label: None,
                    release_date: None,
                    duration_seconds: dl_res.duration_seconds,
                    cover_art_url: None,
                    links: musicbot_common::StreamingLinks {
                        shazam: None,
                        spotify: None,
                        apple_music: None,
                        youtube: Some(url_owned.clone()),
                        deezer: None,
                    },
                    raw: None,
                });
                let key = state.store_track(&track).await;
                let keyboard = keyboards::track_action_keyboard(&key);
                let path = std::path::PathBuf::from(&dl_res.file_path);
                let raw_caption = if track.artist.is_empty() {
                    format!("🎵 {}\n\n📥 Downloaded via MusicBot", track.title)
                } else {
                    format!("🎵 {} — {}\n\n📥 Downloaded via MusicBot", track.title, track.artist)
                };
                let _ = state.teloxide_bot
                    .send_audio(chat_id, InputFile::file(&path))
                    .title(clip_text_utf8(&track.title, 128))
                    .performer(clip_text_utf8(&track.artist, 128))
                    .caption(clip_text_utf8(&raw_caption, 1000))
                    .reply_markup(keyboard)
                    .await;
                let _ = tokio::fs::remove_file(&path).await;
                let _ = state.teloxide_bot.delete_message(chat_id, sent.id).await;
                if user_id > 0 {
                    let _ = state.personalization.record_listen(user_id, &track, None).await;
                    let _ = state.database.users().increment_downloads(user_id).await;
                }
            }
            Err(e) => {
                let _ = state.teloxide_bot.edit_message_text(chat_id, sent.id, format!("❌ Download failed: {e}")).await;
            }
        }
    });

    Ok(())
}

#[instrument(skip(state, msg))]
pub async fn handle_command(state: Arc<BotState>, msg: Message, cmd: Command) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let chat_id = msg.chat.id;
    let user_id = msg.from.as_ref().map(|u| u.id.0 as i64).unwrap_or(0);
    ensure_user_exists(&state, user_id, msg.from.as_ref()).await;
    if let Err(err) = execute_command(&state, &msg, user_id, cmd).await {
        tracing::warn!(error = %err, "Command execution failed");
        let _ = state
            .teloxide_bot
            .send_message(chat_id, format!("❌ Request failed: {err}"))
            .await;
    }
    Ok(())
}

async fn execute_command(
    state: &Arc<BotState>,
    msg: &Message,
    user_id: i64,
    cmd: Command,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let bot = &state.teloxide_bot;
    let lang = state
        .personalization
        .get_profile(user_id)
        .await
        .map(|p| p.bot_language)
        .unwrap_or_else(|_| "en".to_string());

    match cmd {
        Command::Start => {
            let welcome = state.i18n.translate("msg.start", &lang).await;
            bot.send_message(msg.chat.id, welcome).await?;
        }
        Command::Help => {
            let help = state.i18n.translate("msg.help", &lang).await;
            bot.send_message(msg.chat.id, help).await?;
        }
        Command::Search(query) => {
            let trimmed = query.trim();
            if trimmed.is_empty() {
                bot.send_message(msg.chat.id, "Usage: /search <song or artist>").await?;
                return Ok(());
            }
            let searching = state.i18n.translate_with_args("msg.searching", &lang, &[("query", trimmed)]).await;
            let sent = bot.send_message(msg.chat.id, searching).await?;
            match state.recognizer.search_track(trimmed, 8).await {
                Ok(tracks) if !tracks.is_empty() => {
                    let mut pairs = Vec::with_capacity(tracks.len());
                    for t in tracks {
                        let key = state.store_track(&t).await;
                        pairs.push((key, t));
                    }
                    let text = format!("🔍 Search results for \"{trimmed}\" ({} found):", pairs.len());
                    let keyboard = keyboards::search_track_results_keyboard(&pairs);
                    let _ = bot.edit_message_text(msg.chat.id, sent.id, text).await;
                    let _ = bot.edit_message_reply_markup(msg.chat.id, sent.id).reply_markup(keyboard).await;
                }
                Ok(_) => {
                    let _ = bot.edit_message_text(msg.chat.id, sent.id, state.i18n.translate("msg.no_results", &lang).await).await;
                }
                Err(e) => {
                    let _ = bot.edit_message_text(msg.chat.id, sent.id, format!("❌ Search failed: {e}")).await;
                }
            }
        }
        Command::Tabs => {
            let content = state.tabs.get_tab_content(user_id, &musicbot_common::TabId::ForYou, 0, 10).await?;
            let text = format!(
                "📌 {}\n\n{}",
                content.title,
                content.tracks.iter().take(5).map(|t| format!("🎵 {} — {}", t.title, t.artist)).collect::<Vec<_>>().join("\n")
            );
            let keyboard = keyboards::tab_navigation_keyboard(&content.tab_id);
            bot.send_message(msg.chat.id, text).reply_markup(keyboard).await?;
        }
        Command::Tab(tab_name) => {
            let tab_id = parse_tab_id(&tab_name);
            let content = state.tabs.get_tab_content(user_id, &tab_id, 0, 10).await?;
            let text = format!(
                "📌 {}\n\n{}",
                content.title,
                content
                    .tracks
                    .iter()
                    .take(5)
                    .map(|t| format!("🎵 {} — {}", t.title, t.artist))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            let keyboard = keyboards::tab_navigation_keyboard(&tab_id);
            bot.send_message(msg.chat.id, text).reply_markup(keyboard).await?;
        }
        Command::Settings => {
            let profile = state.personalization.get_profile(user_id).await?;
            let (fmt, qual) = load_audio_prefs(state, user_id).await;
            let text = format!(
                "⚙️ Settings\n\n🌐 Language: {}\n🎵 Format: {}\n📊 Quality: {:?}\n😊 Mood: {:?}\n🎯 Style: {:?}\n🚫 Explicit filter: {}",
                profile.bot_language,
                fmt,
                qual,
                profile.active_mood.unwrap_or(MoodTag::Chill),
                profile.recommendation_style,
                if profile.explicit_content_filter { "On" } else { "Off" },
            );
            let keyboard = keyboards::settings_keyboard();
            bot.send_message(msg.chat.id, text).reply_markup(keyboard).await?;
        }
        Command::Mood(mood_str) => {
            if let Some(tag) = parse_mood_tag(&mood_str) {
                let mut profile = state.personalization.get_profile(user_id).await.unwrap_or_default();
                profile.user_id = user_id;
                profile.active_mood = Some(tag.clone());
                state.personalization.update_profile(user_id, &profile).await?;
                bot.send_message(msg.chat.id, format!("✅ Mood set to {} {:?}!", tag.emoji(), tag)).await?;
            } else {
                let keyboard = keyboards::mood_selection_keyboard();
                bot.send_message(msg.chat.id, "😊 Select your mood:").reply_markup(keyboard).await?;
            }
        }
        Command::ClearMood => {
            let mut profile = state.personalization.get_profile(user_id).await?;
            profile.active_mood = None;
            state.personalization.update_profile(user_id, &profile).await?;
            bot.send_message(msg.chat.id, "✅ Mood cleared!").await?;
        }
        Command::Recommend => {
            let profile = state.personalization.get_profile(user_id).await?;
            let mood = profile.active_mood.unwrap_or(MoodTag::Chill);
            let recs = state.recommendations.recommend_from_mood(&mood, 10).await?;
            if recs.is_empty() {
                bot.send_message(msg.chat.id, "No recommendations available.").await?;
            } else {
                let text = format!(
                    "💡 Recommendations for {}\n\n{}",
                    mood.emoji(),
                    recs.iter().take(5).map(|r| format!("🎵 {} — {}\n{}", r.track.title, r.track.artist, r.reason)).collect::<Vec<_>>().join("\n\n")
                );
                bot.send_message(msg.chat.id, text).await?;
            }
        }
        Command::ContinueVibe => {
            let history = state.personalization.get_listening_history(user_id, 5).await?;
            if history.is_empty() {
                bot.send_message(msg.chat.id, "No listening history yet. Recognize some songs first!").await?;
            } else {
                let recs = state.recommendations.continue_vibe(&history, 10).await?;
                let text = format!(
                    "✨ Continue the Vibe\n\n{}",
                    recs.iter().take(5).map(|r| format!("🎵 {} — {}", r.track.title, r.track.artist)).collect::<Vec<_>>().join("\n")
                );
                bot.send_message(msg.chat.id, text).await?;
            }
        }
        Command::Playlists => {
            let playlists = state.playlists.list_user_playlists(user_id).await?;
            if playlists.is_empty() {
                bot.send_message(msg.chat.id, "📂 Your Playlists\n\nNo playlists yet. Use /createplaylist <name> to make one!").await?;
            } else {
                let keyboard = keyboards::playlist_selection_keyboard(&playlists);
                bot.send_message(msg.chat.id, "📂 Your Playlists").reply_markup(keyboard).await?;
            }
        }
        Command::CreatePlaylist(name) => {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                bot.send_message(msg.chat.id, "Usage: /createplaylist <playlist name>").await?;
                return Ok(());
            }
            let playlist = state.playlists.create_playlist(user_id, trimmed, None).await?;
            bot.send_message(msg.chat.id, format!("✅ Playlist \"{}\" created!", playlist.name)).await?;
        }
        Command::DeletePlaylist(name) => {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                bot.send_message(msg.chat.id, "Usage: /deleteplaylist <playlist name>").await?;
                return Ok(());
            }
            let playlists = state.playlists.list_user_playlists(user_id).await?;
            if let Some(p) = playlists.into_iter().find(|p| p.name.to_lowercase() == trimmed.to_lowercase()) {
                state.playlists.delete_playlist(&p.id).await?;
                bot.send_message(msg.chat.id, format!("🗑 Playlist \"{}\" deleted.", p.name)).await?;
            } else {
                bot.send_message(msg.chat.id, format!("❌ Playlist \"{trimmed}\" not found.")).await?;
            }
        }
        Command::Language(code) => {
            let normalized = code.trim().to_lowercase();
            let supported = ["en", "es", "fr", "de", "pt", "ru", "ja", "ko", "zh", "ar", "hi"];
            if supported.contains(&normalized.as_str()) {
                let mut profile = state.personalization.get_profile(user_id).await?;
                profile.bot_language = normalized.clone();
                state.personalization.update_profile(user_id, &profile).await?;
                bot.send_message(msg.chat.id, format!("✅ Language changed to {normalized}!")).await?;
            } else {
                let keyboard = keyboards::language_selection_keyboard();
                bot.send_message(msg.chat.id, "🌐 Select your language:").reply_markup(keyboard).await?;
            }
        }
        Command::ForYou => {
            let content = state.tabs.get_tab_content(user_id, &musicbot_common::TabId::ForYou, 0, 10).await?;
            let text = format!(
                "🎧 For You\n\n{}",
                content.tracks.iter().take(5).map(|t| format!("🎵 {} — {}", t.title, t.artist)).collect::<Vec<_>>().join("\n")
            );
            let keyboard = keyboards::tab_navigation_keyboard(&musicbot_common::TabId::ForYou);
            bot.send_message(msg.chat.id, text).reply_markup(keyboard).await?;
        }
        Command::Similar => {
            let history = state.personalization.get_listening_history(user_id, 1).await?;
            if let Some(track) = history.into_iter().next() {
                let recs = state.recommendations.similar_songs(&track, 10).await?;
                let text = format!(
                    "🎧 Similar to {} — {}\n\n{}",
                    track.title,
                    track.artist,
                    recs.iter().take(5).map(|r| format!("🎵 {} — {}", r.track.title, r.track.artist)).collect::<Vec<_>>().join("\n")
                );
                bot.send_message(msg.chat.id, text).await?;
            } else {
                bot.send_message(msg.chat.id, "No tracks in history yet.").await?;
            }
        }
        Command::Stats => {
            let user_data = state.database.pool();
            let (recognitions, downloads): (i64, i64) = sqlx::query_as(
                "SELECT total_recognitions, total_downloads FROM users WHERE id = $1"
            )
            .bind(user_id)
            .fetch_optional(user_data)
            .await?
            .unwrap_or((0, 0));
            let text = format!("📊 Your Statistics\n\nRecognitions: {recognitions}\nDownloads: {downloads}");
            bot.send_message(msg.chat.id, text).await?;
        }
        Command::History => {
            let tracks = state.personalization.get_listening_history(user_id, 10).await?;
            if tracks.is_empty() {
                bot.send_message(msg.chat.id, "No history yet.").await?;
            } else {
                let text = format!(
                    "📋 Recent Recognitions\n\n{}",
                    tracks.iter().map(|t| format!("🎵 {} — {}", t.title, t.artist)).collect::<Vec<_>>().join("\n")
                );
                bot.send_message(msg.chat.id, text).await?;
            }
        }
        Command::Lyrics => {
            let history = state.personalization.get_listening_history(user_id, 1).await?;
            if let Some(track) = history.into_iter().next() {
                match state.lyrics.fetch_lyrics(&track.title, &track.artist).await {
                    Ok(Some(data)) => {
                        if let Some(plain) = data.plain {
                            let text = format!("📝 Lyrics: {} — {}\n\n{}", track.title, track.artist, plain);
                            send_chunked_text(bot, msg.chat.id, &text).await;
                        } else {
                            bot.send_message(msg.chat.id, "📝 Lyrics not available for this track.").await?;
                        }
                    }
                    _ => {
                        bot.send_message(msg.chat.id, "No lyrics found.").await?;
                    }
                }
            } else {
                bot.send_message(msg.chat.id, "No recent tracks to look up lyrics for.").await?;
            }
        }
        Command::Format(fmt) => {
            let normalized = match fmt.trim().to_lowercase().as_str() {
                "mp3" | "flac" | "wav" | "ogg" | "aac" => fmt.trim().to_lowercase(),
                _ => "mp3".to_string(),
            };
            update_user_prefs(state, user_id, Some(&normalized), None, None).await?;
            bot.send_message(msg.chat.id, format!("✅ Audio format changed to {normalized}")).await?;
        }
        Command::Quality(qual) => {
            let normalized = match qual.trim().to_lowercase().as_str() {
                "low" | "medium" | "high" | "lossless" => qual.trim().to_lowercase(),
                _ => "medium".to_string(),
            };
            update_user_prefs(state, user_id, None, Some(&normalized), None).await?;
            bot.send_message(msg.chat.id, format!("✅ Audio quality changed to {normalized}")).await?;
        }
        Command::AutoDownload => {
            let new_value = update_user_prefs(state, user_id, None, None, Some(true)).await?;
            let status = if new_value { "enabled ✅" } else { "disabled ❌" };
            bot.send_message(msg.chat.id, format!("🔄 Auto-download {status}")).await?;
        }
        Command::Cancel => {
            bot.send_message(msg.chat.id, "✅ Operation cancelled.").await?;
        }
        Command::Trending => {
            let content = state.tabs.get_tab_content(user_id, &musicbot_common::TabId::Trending, 0, 10).await?;
            let text = format!(
                "🔥 Trending\n\n{}",
                content.tracks.iter().take(5).map(|t| format!("🎵 {} — {}", t.title, t.artist)).collect::<Vec<_>>().join("\n")
            );
            bot.send_message(msg.chat.id, text).await?;
        }
        Command::Identify(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                bot.send_message(msg.chat.id, "Usage: /identify <lyrics or song clue>").await?;
                return Ok(());
            }
            let sent = bot.send_message(msg.chat.id, "🔍 Searching...").await?;
            match state.recognizer.search_track(trimmed, 5).await {
                Ok(tracks) => {
                    if tracks.is_empty() {
                        let _ = bot.edit_message_text(msg.chat.id, sent.id, "❌ No tracks found.").await;
                    } else {
                        let result = &tracks[0];
                        let out = format!("🎵 {}\n👤 {}", result.title, result.artist);
                        let _ = bot.edit_message_text(msg.chat.id, sent.id, out).await;
                    }
                }
                Err(e) => {
                    let _ = bot.edit_message_text(msg.chat.id, sent.id, format!("❌ {e}")).await;
                }
            }
        }
        Command::Recognize => {
            bot.send_message(msg.chat.id, "Send me an audio file, voice message, video, photo, or music URL to identify!").await?;
        }
        Command::Download(arg) => {
            let trimmed = arg.trim();
            if trimmed.is_empty() {
                bot.send_message(msg.chat.id, "Usage: /download <url or song name>").await?;
            } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                handle_url(Arc::clone(state), msg.clone(), trimmed, user_id).await?;
            } else {
                let chat_id = msg.chat.id;
                let sent = bot.send_message(chat_id, "🔍 Searching & downloading...").await?;
                match state.recognizer.search_track(trimmed, 1).await {
                    Ok(mut tracks) if !tracks.is_empty() => {
                        let track = tracks.remove(0);
                        let key = state.store_track(&track).await;
                        let st = Arc::clone(state);
                        tokio::spawn(async move {
                            download_and_send_track(&st, &track, &key, user_id, chat_id, Some(sent.id)).await;
                        });
                    }
                    _ => {
                        let _ = bot.edit_message_text(chat_id, sent.id, "❌ No track found for that query.").await;
                    }
                }
            }
        }
        Command::AI(message) => {
            let trimmed = message.trim();
            if trimmed.is_empty() {
                bot.send_message(msg.chat.id, "Usage: /ai <question or mood prompt>").await?;
                return Ok(());
            }
            bot.send_message(msg.chat.id, "🤖 Thinking...").await?;
            match state.assistant.chat(user_id, trimmed).await {
                Ok(response) => {
                    bot.send_message(msg.chat.id, response).await?;
                }
                Err(e) => {
                    bot.send_message(msg.chat.id, format!("❌ {e}")).await?;
                }
            }
        }
        Command::Persona(name) => {
            let lower = name.to_lowercase();
            let persona = if lower.contains("neon") || lower.contains("dj") {
                AssistantPersona::NeonDJ
            } else if lower.contains("melancholy") || lower.contains("sad") || lower.contains("rain") {
                AssistantPersona::MelancholyAI
            } else if lower.contains("hyperpop") || lower.contains("pop") {
                AssistantPersona::HyperpopCurator
            } else if lower.contains("classical") || lower.contains("orchestra") || lower.contains("violin") {
                AssistantPersona::ClassicalGuide
            } else if lower.contains("anime") || lower.contains("ost") || lower.contains("jpop") || lower.contains("j-pop") {
                AssistantPersona::AnimeSoundtrackMaster
            } else {
                bot.send_message(
                    msg.chat.id,
                    format!(
                        "Available personas:\n{}\nTry: /persona Neon DJ",
                        AssistantPersona::all().iter().map(|p| format!("- {}", p.name())).collect::<Vec<_>>().join("\n")
                    ),
                ).await?;
                return Ok(());
            };
            state.assistant.set_persona(user_id, &persona).await?;
            bot.send_message(msg.chat.id, format!("✅ Persona changed to {}!\n\n{}", persona.name(), persona.description())).await?;
        }
        Command::Describe(query) => {
            let trimmed = query.trim();
            if trimmed.is_empty() {
                bot.send_message(msg.chat.id, "Usage: /describe <song name>").await?;
                return Ok(());
            }
            bot.send_message(msg.chat.id, "🔍 Looking up track...").await?;
            match state.recognizer.search_track(trimmed, 1).await {
                Ok(tracks) if !tracks.is_empty() => {
                    let desc = state.assistant.describe_track(&tracks[0]).await?;
                    bot.send_message(msg.chat.id, desc).await?;
                }
                _ => { bot.send_message(msg.chat.id, "❌ Track not found.").await?; }
            }
        }
        Command::ImageToMusic => {
            bot.send_message(msg.chat.id, "🖼 Send me an image and I'll match music to its visual mood and colors!").await?;
        }
        Command::TikTokTrending => {
            match state.trends.get_tiktok_trending(10).await {
                Ok(trends) => {
                    let text = format!(
                        "📱 TikTok Trending\n\n{}",
                        trends.iter().take(5).map(|t| format!("🎵 {} — {} (🔥 {:.0})", t.track.title, t.track.artist, t.trend_score)).collect::<Vec<_>>().join("\n")
                    );
                    bot.send_message(msg.chat.id, text).await?;
                }
                Err(e) => { bot.send_message(msg.chat.id, format!("❌ {e}")).await?; }
            }
        }
        Command::WhereHeardIt(track_name) => {
            let trimmed = track_name.trim();
            if trimmed.is_empty() {
                bot.send_message(msg.chat.id, "Usage: /whereheardit <song name>").await?;
                return Ok(());
            }
            match state.recognizer.search_track(trimmed, 1).await {
                Ok(tracks) if !tracks.is_empty() => {
                    match state.trends.where_heard_it(&tracks[0]).await {
                        Ok(trends) => {
                            let text = format!(
                                "📍 Where You've Heard It\n\n{}",
                                trends.iter().map(|t| format!("{:?} — {} (Score: {:.0})", t.platform, t.description, t.trend_score)).collect::<Vec<_>>().join("\n")
                            );
                            bot.send_message(msg.chat.id, text).await?;
                        }
                        Err(e) => { bot.send_message(msg.chat.id, format!("❌ {e}")).await?; }
                    }
                }
                _ => { bot.send_message(msg.chat.id, "❌ Track not found.").await?; }
            }
        }
        Command::AnimeOST(anime_title) => {
            let trimmed = anime_title.trim();
            if trimmed.is_empty() {
                bot.send_message(msg.chat.id, "Usage: /animeost <anime title>").await?;
                return Ok(());
            }
            match state.anime.search_anime_ost(trimmed).await {
                Ok(tracks) => {
                    if tracks.is_empty() {
                        bot.send_message(msg.chat.id, "❌ No anime OSTs found for that title.").await?;
                    } else {
                        let text = format!(
                            "🎌 Anime OSTs for {trimmed}\n\n{}",
                            tracks.iter().take(5).map(|a| format!("🎵 {} by {}\n📺 {}", a.track.title, a.track.artist, a.anime_title)).collect::<Vec<_>>().join("\n\n")
                        );
                        bot.send_message(msg.chat.id, text).await?;
                    }
                }
                Err(e) => { bot.send_message(msg.chat.id, format!("❌ {e}")).await?; }
            }
        }
        Command::AnimeTrending => {
            match state.anime.get_popular_anime_openings(10).await {
                Ok(tracks) => {
                    let text = format!(
                        "🔥 Trending Anime Openings\n\n{}",
                        tracks.iter().take(5).map(|a| format!("🎵 {} by {}\n📺 {} ({})", a.track.title, a.track.artist, a.anime_title, a.year.map(|y| y.to_string()).unwrap_or_default())).collect::<Vec<_>>().join("\n\n")
                    );
                    bot.send_message(msg.chat.id, text).await?;
                }
                Err(e) => { bot.send_message(msg.chat.id, format!("❌ {e}")).await?; }
            }
        }
        Command::SaveMemory(data) => {
            let parts: Vec<&str> = data.splitn(3, ',').collect();
            if parts.len() < 3 || parts.iter().any(|p| p.trim().is_empty()) {
                bot.send_message(msg.chat.id, "Usage: /savememory track_id, emotion, moment\ne.g. /savememory song123, nostalgic, Late Night Coding").await?;
                return Ok(());
            }
            let request = musicbot_common::CreateMemoryRequest {
                track_id: parts[0].trim().into(),
                emotion: parts[1].trim().into(),
                location: None,
                moment: parts[2].trim().into(),
                tags: vec![],
            };
            match state.memory.save_memory(user_id, &request).await {
                Ok(memory) => { bot.send_message(msg.chat.id, format!("💾 Memory saved! ID: {}", memory.id)).await?; }
                Err(e) => { bot.send_message(msg.chat.id, format!("❌ {e}")).await?; }
            }
        }
        Command::MyMemories => {
            match state.memory.get_memories(user_id).await {
                Ok(memories) => {
                    if memories.is_empty() {
                        bot.send_message(msg.chat.id, "💭 No memories saved yet. Use /savememory to save one!").await?;
                    } else {
                        let text = format!(
                            "💭 Your Music Memories\n\n{}",
                            memories.iter().take(10).map(|m| format!("📌 {}\n💖 {}\n📍 {}", m.moment, m.emotion, m.location.as_deref().unwrap_or(""))).collect::<Vec<_>>().join("\n\n")
                        );
                        bot.send_message(msg.chat.id, text).await?;
                    }
                }
                Err(e) => { bot.send_message(msg.chat.id, format!("❌ {e}")).await?; }
            }
        }
        Command::MemoryPlaylist => {
            match state.memory.generate_memory_playlist(user_id, None).await {
                Ok(tracks) => {
                    if tracks.is_empty() {
                        bot.send_message(msg.chat.id, "💭 No memories with tracks yet. Save some memories first!").await?;
                    } else {
                        let text = format!(
                            "💿 Memory Playlist\n\n{}",
                            tracks.iter().take(10).map(|t| format!("🎵 {} — {}", t.title, t.artist)).collect::<Vec<_>>().join("\n")
                        );
                        bot.send_message(msg.chat.id, text).await?;
                    }
                }
                Err(e) => { bot.send_message(msg.chat.id, format!("❌ {e}")).await?; }
            }
        }
        Command::Vibe => {
            let history = state.personalization.get_listening_history(user_id, 1).await?;
            if let Some(track) = history.into_iter().next() {
                let recs = state.recommendations.continue_vibe(&[track], 10).await?;
                let text = format!(
                    "🎧 Vibe Session\n\n{}",
                    recs.iter().take(5).map(|r| format!("🎵 {} — {}", r.track.title, r.track.artist)).collect::<Vec<_>>().join("\n")
                );
                bot.send_message(msg.chat.id, text).await?;
            } else {
                bot.send_message(msg.chat.id, "No recent tracks to start a vibe session. Recognize some music first!").await?;
            }
        }
        Command::Journey(template_name) => {
            let template = parse_journey_template(&template_name);
            let stages = template.stages();
            let text = format!(
                "🧠 Music Journey: {:?}\n\n{}",
                template,
                stages
                    .iter()
                    .map(|s| format!("{} → {} ({:?})", s.description, s.name, s.atmosphere))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            bot.send_message(msg.chat.id, text).await?;
        }
        Command::MyAura => {
            let history = state.personalization.get_listening_history(user_id, 20).await?;
            let total = history.len() as u64;
            let text = format!(
                "🌟 Your Audio Aura\n\n\
                👤 Music Personality: Eclectic Explorer\n\
                🎵 Total Listens: {total}\n\
                🎯 Top Genres: Various\n\
                💖 Energy Preference: Medium"
            );
            bot.send_message(msg.chat.id, text).await?;
        }
    }

    Ok(())
}

pub async fn update_user_prefs(
    state: &BotState,
    user_id: i64,
    new_format: Option<&str>,
    new_quality: Option<&str>,
    toggle_auto: Option<bool>,
) -> Result<bool, musicbot_common::BotError> {
    ensure_user_exists(state, user_id, None).await;
    let prefs_repo = state.database.preferences();
    let current = prefs_repo.get(user_id).await.ok().flatten();
    let (fmt, qual, auto_dl, cover, src) = match current {
        Some(p) => (
            p.audio_format,
            p.audio_quality,
            p.auto_download,
            p.send_cover_art,
            p.preferred_metadata_source,
        ),
        None => ("mp3".into(), "high".into(), false, true, "spotify".into()),
    };
    let final_fmt = new_format.unwrap_or(&fmt);
    let final_qual = new_quality.unwrap_or(&qual);
    let final_auto = if toggle_auto.unwrap_or(false) { !auto_dl } else { auto_dl };
    prefs_repo
        .upsert(user_id, final_fmt, final_qual, final_auto, cover, &src)
        .await?;
    Ok(final_auto)
}

fn parse_tab_id(input: &str) -> musicbot_common::TabId {
    use musicbot_common::TabId;
    let low = input.to_lowercase();
    let table: &[(&[&str], TabId)] = &[
        (&["for_you", "foryou", "for you"], TabId::ForYou),
        (&["trending", "trend"], TabId::Trending),
        (&["mood"], TabId::Mood),
        (&["genre"], TabId::Genres),
        (&["playlist"], TabId::Playlists),
        (&["chill"], TabId::Chill),
        (&["workout", "gym"], TabId::Workout),
        (&["sad"], TabId::Sad),
        (&["party"], TabId::Party),
        (&["karaoke"], TabId::Karaoke),
        (&["instrumental"], TabId::Instrumentals),
        (&["recent"], TabId::RecentlyRecognized),
    ];
    table
        .iter()
        .find(|(keys, _)| keys.iter().any(|k| low.contains(k)))
        .map(|(_, id)| id.clone())
        .unwrap_or(TabId::ForYou)
}

pub fn parse_mood_tag(input: &str) -> Option<MoodTag> {
    let low = input.to_lowercase();
    let table = [
        ("chill", MoodTag::Chill),
        ("workout", MoodTag::Workout),
        ("focus", MoodTag::Focus),
        ("sleep", MoodTag::Sleep),
        ("sad", MoodTag::Sad),
        ("happy", MoodTag::Happy),
        ("party", MoodTag::Party),
        ("cinematic", MoodTag::Cinematic),
        ("lofi", MoodTag::LoFi),
        ("jazz", MoodTag::Jazz),
        ("electronic", MoodTag::Electronic),
        ("romantic", MoodTag::Romantic),
    ];
    table
        .into_iter()
        .find(|(k, _)| low.contains(k))
        .map(|(_, tag)| tag)
}

fn parse_journey_template(input: &str) -> musicbot_common::JourneyTemplate {
    use musicbot_common::JourneyTemplate;
    let low = input.to_lowercase();
    let table = [
        ("sad", JourneyTemplate::SadToEuphoric),
        ("melancholy", JourneyTemplate::SadToEuphoric),
        ("cyber", JourneyTemplate::CyberpunkJourney),
        ("night", JourneyTemplate::CyberpunkJourney),
        ("romantic", JourneyTemplate::RomanticNight),
        ("anime", JourneyTemplate::AnimeEmotion),
        ("rain", JourneyTemplate::RainyDayFlow),
        ("workout", JourneyTemplate::WorkoutClimb),
        ("gym", JourneyTemplate::WorkoutClimb),
    ];
    table
        .into_iter()
        .find(|(k, _)| low.contains(k))
        .map(|(_, t)| t)
        .unwrap_or(JourneyTemplate::CalmToEnergetic)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_urls_including_bare_domains_and_trailing_punctuation() {
        assert_eq!(
            extract_first_url("listen to https://youtu.be/dQw4w9WgXcQ!").as_deref(),
            Some("https://youtu.be/dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_first_url("vm.tiktok.com/ZSGCBxLDR,").as_deref(),
            Some("https://vm.tiktok.com/ZSGCBxLDR")
        );
        assert_eq!(extract_first_url("hello world"), None);
    }
}
