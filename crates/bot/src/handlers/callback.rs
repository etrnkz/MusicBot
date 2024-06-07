use std::sync::Arc;

use musicbot_common::{
    LyricsProvider, PersonalizationProvider, PlaylistManager, RecommendationEngine, TabProvider,
};
use teloxide::prelude::*;
use teloxide::types::{ChatId, MessageId};
use tracing::instrument;

use crate::handlers::media::{ensure_user_exists, send_chunked_text};
use crate::handlers::message::{parse_mood_tag, update_user_prefs};
use crate::keyboards;
use crate::BotState;

fn callback_target(q: &CallbackQuery, user_id: i64) -> (ChatId, Option<MessageId>) {
    match &q.message {
        Some(m) => (m.chat().id, Some(m.id())),
        None => (ChatId(user_id), None),
    }
}

async fn edit_or_send(
    bot: &Bot,
    chat_id: ChatId,
    msg_id: Option<MessageId>,
    text: String,
    keyboard: teloxide::types::InlineKeyboardMarkup,
) {
    if let Some(mid) = msg_id {
        let _ = bot.edit_message_text(chat_id, mid, &text).await;
        let _ = bot.edit_message_reply_markup(chat_id, mid).reply_markup(keyboard).await;
    } else {
        let _ = bot.send_message(chat_id, text).reply_markup(keyboard).await;
    }
}

#[instrument(skip(state, q))]
pub async fn handle_callback(
    state: Arc<BotState>,
    q: CallbackQuery,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if let Err(err) = dispatch_callback(&state, &q).await {
        tracing::warn!(error = %err, "Callback handling error");
        let _ = state
            .teloxide_bot
            .answer_callback_query(&q.id)
            .text("❌ Something went wrong. Please try again.")
            .await;
    }
    Ok(())
}

async fn dispatch_callback(
    state: &Arc<BotState>,
    q: &CallbackQuery,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let bot = &state.teloxide_bot;
    let Some(data) = q.data.clone() else {
        let _ = bot.answer_callback_query(&q.id).await;
        return Ok(());
    };
    let user_id = q.from.id.0 as i64;
    ensure_user_exists(state, user_id, Some(&q.from)).await;
    let (chat_id, msg_id) = callback_target(q, user_id);

    if data == "close" || data == "tab:close" {
        if let Some(mid) = msg_id {
            let _ = bot.delete_message(chat_id, mid).await;
        }
        let _ = bot.answer_callback_query(&q.id).await;
        return Ok(());
    }

    if data.starts_with("tab:") {
        let tab_key = data.trim_start_matches("tab:");
        let tab_id = match tab_key {
            "tab.for_you" | "for_you" => musicbot_common::TabId::ForYou,
            "tab.trending" | "trending" => musicbot_common::TabId::Trending,
            "tab.mood" | "mood" => musicbot_common::TabId::Mood,
            "tab.genres" | "genres" => musicbot_common::TabId::Genres,
            "tab.playlists" | "playlists" => musicbot_common::TabId::Playlists,
            "tab.chill" | "chill" => musicbot_common::TabId::Chill,
            "tab.workout" | "workout" => musicbot_common::TabId::Workout,
            "tab.sad" | "sad" => musicbot_common::TabId::Sad,
            "tab.party" | "party" => musicbot_common::TabId::Party,
            "tab.rainy_day" | "rainy_day" => musicbot_common::TabId::RainyDay,
            "tab.karaoke" | "karaoke" => musicbot_common::TabId::Karaoke,
            "tab.instrumentals" | "instrumentals" => musicbot_common::TabId::Instrumentals,
            "tab.recently_recognized" | "recently_recognized" => musicbot_common::TabId::RecentlyRecognized,
            "tab.smart_mixes" | "smart_mixes" => musicbot_common::TabId::SmartMixes,
            "tab.albums" | "albums" => musicbot_common::TabId::Albums,
            _ => musicbot_common::TabId::ForYou,
        };

        let content = state.tabs.get_tab_content(user_id, &tab_id, 0, 10).await?;
        let mut text = format!("📌 {}\n\n", content.title);

        for track in content.tracks.iter().take(8) {
            text.push_str(&format!("🎵 {} — {}\n", track.title, track.artist));
        }
        if content.tracks.is_empty() {
            text.push_str("No tracks available in this tab yet.");
        }

        let keyboard = keyboards::tab_navigation_keyboard(&tab_id);
        let _ = bot.answer_callback_query(&q.id).await;
        edit_or_send(bot, chat_id, msg_id, text, keyboard).await;
        return Ok(());
    }

    if data.starts_with("search:select:") {
        let key = data.trim_start_matches("search:select:").to_string();
        if let Some(track) = state.load_track(&key, user_id).await {
            let _ = bot.answer_callback_query(&q.id).text("⬇️ Downloading...").await;
            let status = bot
                .send_message(chat_id, format!("⏳ Downloading {} — {}...", track.title, track.artist))
                .await?;
            let st = Arc::clone(state);
            tokio::spawn(async move {
                crate::handlers::media::download_and_send_track(&st, &track, &key, user_id, chat_id, Some(status.id)).await;
            });
        } else {
            let _ = bot
                .answer_callback_query(&q.id)
                .text("Search result expired, please search again.")
                .await;
        }
        return Ok(());
    }

    if data.starts_with("act:") {
        handle_track_action(state, q, user_id, chat_id, &data).await?;
        return Ok(());
    }

    if data.starts_with("mood:") {
        let mood_val = data.trim_start_matches("mood:");
        match mood_val {
            "clear" => {
                let mut profile = state.personalization.get_profile(user_id).await?;
                profile.active_mood = None;
                state.personalization.update_profile(user_id, &profile).await?;
                let _ = bot.answer_callback_query(&q.id).text("✅ Mood cleared!").await;
            }
            "back" => {
                let _ = bot.answer_callback_query(&q.id).await;
                edit_or_send(bot, chat_id, msg_id, "⚙️ Settings".into(), keyboards::settings_keyboard()).await;
            }
            _ => {
                if let Some(tag) = parse_mood_tag(mood_val) {
                    let mut profile = state.personalization.get_profile(user_id).await.unwrap_or_default();
                    profile.user_id = user_id;
                    profile.active_mood = Some(tag.clone());
                    let _ = state.personalization.update_profile(user_id, &profile).await;
                    let _ = bot
                        .answer_callback_query(&q.id)
                        .text(format!("✅ Mood set to {} {:?}", tag.emoji(), tag))
                        .await;
                } else {
                    let _ = bot.answer_callback_query(&q.id).text("Unknown mood").await;
                }
            }
        }
        return Ok(());
    }

    if data.starts_with("genre:") {
        let genre_val = data.trim_start_matches("genre:");
        if genre_val == "back" {
            let _ = bot.answer_callback_query(&q.id).await;
            edit_or_send(bot, chat_id, msg_id, "⚙️ Settings".into(), keyboards::settings_keyboard()).await;
        } else {
            let _ = bot
                .answer_callback_query(&q.id)
                .text(format!("🎼 Selected genre: {genre_val}"))
                .await;
        }
        return Ok(());
    }

    if data.starts_with("playlist:") {
        handle_playlist_action(state, q, user_id, chat_id, msg_id, &data).await?;
        return Ok(());
    }

    if data.starts_with("settings:") {
        let setting = data.trim_start_matches("settings:");
        match setting {
            "language" => {
                let _ = bot.answer_callback_query(&q.id).await;
                edit_or_send(bot, chat_id, msg_id, "🌐 Select Language".into(), keyboards::language_selection_keyboard()).await;
            }
            "mood" => {
                let _ = bot.answer_callback_query(&q.id).await;
                edit_or_send(bot, chat_id, msg_id, "😊 Select your mood".into(), keyboards::mood_selection_keyboard()).await;
            }
            "back" => {
                let _ = bot.answer_callback_query(&q.id).await;
                edit_or_send(bot, chat_id, msg_id, "⚙️ Settings".into(), keyboards::settings_keyboard()).await;
            }
            "format" => {
                let keyboard = keyboards::simple_keyboard(vec![
                    ("🎵 MP3", "format:mp3"),
                    ("💿 FLAC", "format:flac"),
                    ("🎧 OGG", "format:ogg"),
                    ("📀 WAV", "format:wav"),
                    ("🔙 Back", "settings:back"),
                ]);
                let _ = bot.answer_callback_query(&q.id).await;
                edit_or_send(bot, chat_id, msg_id, "🎵 Select audio format".into(), keyboard).await;
            }
            "quality" => {
                let keyboard = keyboards::simple_keyboard(vec![
                    ("🔈 Low", "quality:low"),
                    ("🔉 Medium", "quality:medium"),
                    ("🔊 High", "quality:high"),
                    ("💎 Lossless", "quality:lossless"),
                    ("🔙 Back", "settings:back"),
                ]);
                let _ = bot.answer_callback_query(&q.id).await;
                edit_or_send(bot, chat_id, msg_id, "📊 Select audio quality".into(), keyboard).await;
            }
            "style" => {
                let keyboard = keyboards::simple_keyboard(vec![
                    ("⚖️ Balanced", "style:balanced"),
                    ("🎼 Genre", "style:genre_focused"),
                    ("😊 Mood", "style:mood_focused"),
                    ("⚡ Energy", "style:energy_focused"),
                    ("🔙 Back", "settings:back"),
                ]);
                let _ = bot.answer_callback_query(&q.id).await;
                edit_or_send(bot, chat_id, msg_id, "🎯 Select recommendation style".into(), keyboard).await;
            }
            "explicit" => {
                let mut profile = state.personalization.get_profile(user_id).await?;
                profile.explicit_content_filter = !profile.explicit_content_filter;
                state.personalization.update_profile(user_id, &profile).await?;
                let status = if profile.explicit_content_filter { "enabled ✅" } else { "disabled ❌" };
                let _ = bot
                    .answer_callback_query(&q.id)
                    .text(format!("🚫 Explicit filter {status}"))
                    .await;
            }
            _ => {
                let _ = bot
                    .answer_callback_query(&q.id)
                    .text(format!("⚙️ Unknown setting: {setting}"))
                    .await;
            }
        }
        return Ok(());
    }

    if data.starts_with("lang:") {
        let lang = data.trim_start_matches("lang:");
        let mut profile = state.personalization.get_profile(user_id).await?;
        profile.bot_language = lang.to_string();
        state.personalization.update_profile(user_id, &profile).await?;
        let _ = bot
            .answer_callback_query(&q.id)
            .text(format!("✅ Language changed to {lang}!"))
            .await;
        return Ok(());
    }

    if data.starts_with("format:") {
        let fmt = data.trim_start_matches("format:");
        update_user_prefs(state, user_id, Some(fmt), None, None).await?;
        let _ = bot
            .answer_callback_query(&q.id)
            .text(format!("✅ Format changed to {fmt}!"))
            .await;
        return Ok(());
    }

    if data.starts_with("quality:") {
        let qual = data.trim_start_matches("quality:");
        update_user_prefs(state, user_id, None, Some(qual), None).await?;
        let _ = bot
            .answer_callback_query(&q.id)
            .text(format!("✅ Quality changed to {qual}!"))
            .await;
        return Ok(());
    }

    if data.starts_with("style:") {
        let style_str = data.trim_start_matches("style:");
        let mut profile = state.personalization.get_profile(user_id).await?;
        profile.recommendation_style = match style_str {
            "genre_focused" => musicbot_common::RecommendationStyle::GenreFocused,
            "mood_focused" => musicbot_common::RecommendationStyle::MoodFocused,
            "energy_focused" => musicbot_common::RecommendationStyle::EnergyFocused,
            "discovery" => musicbot_common::RecommendationStyle::Discovery,
            "familiar" => musicbot_common::RecommendationStyle::Familiar,
            _ => musicbot_common::RecommendationStyle::Balanced,
        };
        state.personalization.update_profile(user_id, &profile).await?;
        let _ = bot
            .answer_callback_query(&q.id)
            .text(format!("✅ Style changed to {style_str}!"))
            .await;
        return Ok(());
    }

    if data.starts_with("confirm:") || data.starts_with("cancel:") {
        let action = data.split(':').nth(1).unwrap_or("");
        let confirmed = data.starts_with("confirm:");
        let _ = bot
            .answer_callback_query(&q.id)
            .text(if confirmed {
                format!("✅ Confirmed: {action}")
            } else {
                format!("❌ Cancelled: {action}")
            })
            .await;
        return Ok(());
    }

    let _ = bot.answer_callback_query(&q.id).await;
    Ok(())
}

async fn handle_track_action(
    state: &Arc<BotState>,
    q: &CallbackQuery,
    user_id: i64,
    chat_id: ChatId,
    data: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let bot = &state.teloxide_bot;
    let parts: Vec<&str> = data.split(':').collect();
    if parts.len() < 3 {
        let _ = bot.answer_callback_query(&q.id).text("Invalid action.").await;
        return Ok(());
    }
    let action_str = parts[1];
    let track_key = parts[2];
    let resolved_track = state.load_track(track_key, user_id).await;

    match action_str {
        "lyrics" => {
            if let Some(track) = resolved_track {
                match state.lyrics.fetch_lyrics(&track.title, &track.artist).await {
                    Ok(Some(lyrics)) => {
                        if let Some(plain) = lyrics.plain {
                            let text = format!("📝 Lyrics: {} — {}\n\n{}", track.title, track.artist, plain);
                            let _ = bot.answer_callback_query(&q.id).await;
                            send_chunked_text(bot, chat_id, &text).await;
                        } else {
                            let _ = bot.answer_callback_query(&q.id).text("No lyrics found.").await;
                        }
                    }
                    _ => {
                        let _ = bot.answer_callback_query(&q.id).text("No lyrics found.").await;
                    }
                }
            } else {
                let _ = bot.answer_callback_query(&q.id).text("Track expired, please search again.").await;
            }
        }
        "karaoke" => {
            if let Some(track) = resolved_track {
                match state.lyrics.fetch_synced_lyrics(&track.title, &track.artist).await {
                    Ok(Some(synced)) if !synced.is_empty() => {
                        let _ = bot.answer_callback_query(&q.id).await;
                        let text = format!(
                            "🎤 Synced Lyrics: {} — {}\n\n{}",
                            track.title,
                            track.artist,
                            synced
                                .iter()
                                .map(|l| format!("[{:.1}s] {}", l.time_seconds, l.text))
                                .collect::<Vec<_>>()
                                .join("\n")
                        );
                        send_chunked_text(bot, chat_id, &text).await;
                    }
                    _ => {
                        let _ = bot.answer_callback_query(&q.id).text("No synced lyrics found.").await;
                    }
                }
            } else {
                let _ = bot.answer_callback_query(&q.id).text("Track expired, please search again.").await;
            }
        }
        "instrumental" => {
            if let Some(track) = resolved_track {
                match state.lyrics.detect_instrumental(&track.title, &track.artist).await {
                    Ok(true) => {
                        let _ = bot.answer_callback_query(&q.id).text("🎼 This track appears to be instrumental!").await;
                    }
                    Ok(false) => {
                        let _ = bot.answer_callback_query(&q.id).text("🎤 This track has vocals.").await;
                    }
                    _ => {
                        let _ = bot.answer_callback_query(&q.id).text("Could not determine.").await;
                    }
                }
            } else {
                let _ = bot.answer_callback_query(&q.id).text("Track expired, please search again.").await;
            }
        }
        "download" => {
            if let Some(track) = resolved_track {
                let _ = bot.answer_callback_query(&q.id).text("⬇️ Downloading...").await;
                let status = bot
                    .send_message(chat_id, format!("⏳ Downloading {} — {}...", track.title, track.artist))
                    .await?;
                let st = Arc::clone(state);
                let key = track_key.to_string();
                tokio::spawn(async move {
                    crate::handlers::media::download_and_send_track(&st, &track, &key, user_id, chat_id, Some(status.id)).await;
                });
            } else {
                let _ = bot.answer_callback_query(&q.id).text("Track expired, please search again.").await;
            }
        }
        "similar_songs" | "similarsongs" => {
            if let Some(track) = resolved_track {
                match state.recommendations.similar_songs(&track, 5).await {
                    Ok(recs) if !recs.is_empty() => {
                        let _ = bot.answer_callback_query(&q.id).await;
                        let text = format!(
                            "🎧 Similar to {}\n\n{}",
                            track.title,
                            recs.iter().map(|r| format!("🎵 {} — {}", r.track.title, r.track.artist)).collect::<Vec<_>>().join("\n")
                        );
                        send_chunked_text(bot, chat_id, &text).await;
                    }
                    _ => {
                        let _ = bot.answer_callback_query(&q.id).text("No similar songs found.").await;
                    }
                }
            } else {
                let _ = bot.answer_callback_query(&q.id).text("Track expired, please search again.").await;
            }
        }
        "continue_vibe" | "continuevibe" => {
            let history = state.personalization.get_listening_history(user_id, 5).await?;
            if !history.is_empty() {
                if let Ok(recs) = state.recommendations.continue_vibe(&history, 5).await {
                    let _ = bot.answer_callback_query(&q.id).await;
                    let text = format!(
                        "✨ Continue the Vibe\n\n{}",
                        recs.iter().map(|r| format!("🎵 {} — {}", r.track.title, r.track.artist)).collect::<Vec<_>>().join("\n")
                    );
                    send_chunked_text(bot, chat_id, &text).await;
                    return Ok(());
                }
            }
            let _ = bot.answer_callback_query(&q.id).text("Play a track first.").await;
        }
        "recommend_more" | "recommendmore" => {
            if let Some(track) = resolved_track {
                let context = musicbot_common::RecommendationContext {
                    seed_track: Some(track.clone()),
                    mood: None,
                    genre: None,
                    energy: None,
                    limit: 5,
                    exclude_recognition_ids: vec![],
                };
                if let Ok(recs) = state.recommendations.recommend_from_track(&track, &context).await {
                    let _ = bot.answer_callback_query(&q.id).await;
                    let text = format!(
                        "🎯 More Like {}\n\n{}",
                        track.title,
                        recs.iter().map(|r| format!("🎵 {} — {}", r.track.title, r.track.artist)).collect::<Vec<_>>().join("\n")
                    );
                    send_chunked_text(bot, chat_id, &text).await;
                    return Ok(());
                }
            }
            let _ = bot.answer_callback_query(&q.id).text("No recommendations found.").await;
        }
        "add_to_playlist" | "addtoplaylist" => {
            let mut playlists = state.playlists.list_user_playlists(user_id).await?;
            if playlists.is_empty() {
                if let Ok(created) = state.playlists.create_playlist(user_id, "Favorites", None).await {
                    playlists.push(created);
                }
            }
            let keyboard = keyboards::playlist_pick_for_track_keyboard(&playlists, track_key);
            let _ = bot.answer_callback_query(&q.id).await;
            let _ = bot.send_message(chat_id, "📂 Pick a playlist to save this track:").reply_markup(keyboard).await;
        }
        "translate_lyrics" | "translatelyrics" => {
            let profile = state.personalization.get_profile(user_id).await?;
            let target = &profile.preferred_lyrics_language;
            if let Some(track) = resolved_track {
                if let Ok(Some(lyrics)) = state.lyrics.fetch_lyrics(&track.title, &track.artist).await {
                    if let Some(plain) = lyrics.plain {
                        match state.lyrics.translate_lyrics(&plain, target).await {
                            Ok(translated) => {
                                let _ = bot.answer_callback_query(&q.id).await;
                                let text = format!("🌐 Translated ({})\n\n{}", target, translated);
                                send_chunked_text(bot, chat_id, &text).await;
                                return Ok(());
                            }
                            _ => {}
                        }
                    }
                }
                let _ = bot.answer_callback_query(&q.id).text("Translation not available.").await;
            } else {
                let _ = bot.answer_callback_query(&q.id).text("Track expired, please search again.").await;
            }
        }
        "album" => {
            if let Some(track) = resolved_track {
                let info = format!(
                    "💿 {}\n👤 {}\n📅 {}",
                    track.album.as_deref().unwrap_or("Single"),
                    track.artist,
                    track.release_date.as_deref().unwrap_or("Unknown")
                );
                let _ = bot.answer_callback_query(&q.id).await;
                let _ = bot.send_message(chat_id, info).await;
            } else {
                let _ = bot.answer_callback_query(&q.id).text("Track expired, please search again.").await;
            }
        }
        "trending" => {
            use musicbot_common::TrendEngine;
            if let Ok(trends) = state.trends.get_viral_tracks(5).await {
                let _ = bot.answer_callback_query(&q.id).await;
                let text = format!(
                    "🔥 Trending Now\n\n{}",
                    trends.iter().map(|t| format!("🎵 {} — {}", t.title, t.artist)).collect::<Vec<_>>().join("\n")
                );
                send_chunked_text(bot, chat_id, &text).await;
            } else {
                let _ = bot.answer_callback_query(&q.id).text("Trending unavailable.").await;
            }
        }
        "sharetrack" | "share_track" => {
            if let Some(track) = resolved_track {
                let link = track.links.youtube.as_deref()
                    .or(track.links.spotify.as_deref())
                    .or(track.links.deezer.as_deref())
                    .unwrap_or("https://shazam.com");
                let _ = bot.answer_callback_query(&q.id).await;
                let _ = bot.send_message(chat_id, format!("📤 {} — {}\n{}", track.title, track.artist, link)).await;
            } else {
                let _ = bot.answer_callback_query(&q.id).text("Track expired, please search again.").await;
            }
        }
        "like" => {
            let _ = state.cache.set_ex(&format!("fav:{}:{}", user_id, track_key), "1", 86400 * 30).await;
            if let Some(track) = resolved_track {
                let _ = state.personalization.record_listen(user_id, &track, None).await;
            }
            let _ = bot.answer_callback_query(&q.id).text("❤️ Added to Likes!").await;
        }
        "dislike" => {
            let _ = state.cache.del(&format!("fav:{}:{}", user_id, track_key)).await;
            let _ = bot.answer_callback_query(&q.id).text("👎 Removed / Noted!").await;
        }
        _ => {
            let _ = bot.answer_callback_query(&q.id).text(format!("Action: {action_str}")).await;
        }
    }

    Ok(())
}

async fn handle_playlist_action(
    state: &Arc<BotState>,
    q: &CallbackQuery,
    user_id: i64,
    chat_id: ChatId,
    msg_id: Option<MessageId>,
    data: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let bot = &state.teloxide_bot;
    let parts: Vec<&str> = data.split(':').collect();
    match parts.get(1) {
        Some(&"view") => {
            if let Some(pid_str) = parts.get(2) {
                if let Ok(pid) = uuid::Uuid::parse_str(pid_str) {
                    if let Some(playlist) = state.playlists.get_playlist(&pid).await? {
                        let body = if playlist.tracks.is_empty() {
                            "No tracks in this playlist yet.".to_string()
                        } else {
                            playlist
                                .tracks
                                .iter()
                                .take(10)
                                .enumerate()
                                .map(|(i, t)| format!("{}. {} — {}", i + 1, t.title, t.artist.as_deref().unwrap_or("Unknown")))
                                .collect::<Vec<_>>()
                                .join("\n")
                        };
                        let text = format!(
                            "📂 {}\n{} tracks | ⏱ {:.1}s\n\n{}",
                            playlist.name, playlist.track_count, playlist.total_duration_seconds, body
                        );
                        let keyboard = keyboards::playlist_action_keyboard(pid);
                        let _ = bot.answer_callback_query(&q.id).await;
                        edit_or_send(bot, chat_id, msg_id, text, keyboard).await;
                        return Ok(());
                    }
                }
            }
            let _ = bot.answer_callback_query(&q.id).text("Playlist not found.").await;
        }
        Some(&"add") => {
            if let (Some(pid_str), Some(tkey)) = (parts.get(2), parts.get(3)) {
                if let (Ok(pid), Some(track)) = (uuid::Uuid::parse_str(pid_str), state.load_track(tkey, user_id).await) {
                    let pl_track = musicbot_common::PlaylistTrack {
                        id: uuid::Uuid::new_v4(),
                        title: track.title.clone(),
                        artist: if track.artist.is_empty() { None } else { Some(track.artist.clone()) },
                        album: track.album.clone(),
                        duration_seconds: track.duration_seconds,
                        cover_art_url: track.cover_art_url.clone(),
                        spotify_url: track.links.spotify.clone(),
                        youtube_url: track.links.youtube.clone(),
                        position: 0,
                    };
                    if state.playlists.add_track(&pid, &pl_track).await.is_ok() {
                        let _ = bot.answer_callback_query(&q.id).text(format!("✅ Added \"{}\" to playlist!", track.title)).await;
                        return Ok(());
                    }
                }
            }
            let _ = bot.answer_callback_query(&q.id).text("Could not add track to playlist.").await;
        }
        Some(&"play") => {
            if let Some(pid_str) = parts.get(2) {
                if let Ok(pid) = uuid::Uuid::parse_str(pid_str) {
                    if let Some(playlist) = state.playlists.get_playlist(&pid).await? {
                        if playlist.tracks.is_empty() {
                            let _ = bot.answer_callback_query(&q.id).text("Playlist is empty.").await;
                            return Ok(());
                        }
                        let mut pairs = Vec::with_capacity(playlist.tracks.len().min(8));
                        for pt in playlist.tracks.iter().take(8) {
                            let t = musicbot_common::TrackInfo {
                                title: pt.title.clone(),
                                artist: pt.artist.clone().unwrap_or_default(),
                                album: pt.album.clone(),
                                genre: None,
                                label: None,
                                release_date: None,
                                duration_seconds: pt.duration_seconds,
                                cover_art_url: pt.cover_art_url.clone(),
                                links: musicbot_common::StreamingLinks {
                                    shazam: None,
                                    spotify: pt.spotify_url.clone(),
                                    apple_music: None,
                                    youtube: pt.youtube_url.clone(),
                                    deezer: None,
                                },
                                raw: None,
                            };
                            let k = state.store_track(&t).await;
                            pairs.push((k, t));
                        }
                        let kb = keyboards::search_track_results_keyboard(&pairs);
                        let _ = bot.answer_callback_query(&q.id).await;
                        edit_or_send(bot, chat_id, msg_id, format!("▶️ {}: select a track to download", playlist.name), kb).await;
                        return Ok(());
                    }
                }
            }
            let _ = bot.answer_callback_query(&q.id).text("Playlist not found.").await;
        }
        Some(&"create") => {
            let _ = bot
                .answer_callback_query(&q.id)
                .text("Use /createplaylist <name> to create a playlist!")
                .await;
        }
        Some(&"rename") => {
            let _ = bot
                .answer_callback_query(&q.id)
                .text("Use /createplaylist or /deleteplaylist to manage playlist names.")
                .await;
        }
        Some(&"reorder") => {
            if let Some(pid_str) = parts.get(2) {
                if let Ok(pid) = uuid::Uuid::parse_str(pid_str) {
                    if let Some(playlist) = state.playlists.get_playlist(&pid).await? {
                        let rev_ids: Vec<uuid::Uuid> = playlist.tracks.iter().rev().map(|t| t.id).collect();
                        let _ = state.playlists.reorder_tracks(&pid, &rev_ids).await;
                        let _ = bot.answer_callback_query(&q.id).text("🔀 Playlist order reversed!").await;
                        return Ok(());
                    }
                }
            }
            let _ = bot.answer_callback_query(&q.id).text("Playlist not found.").await;
        }
        Some(&"delete") => {
            if let Some(pid_str) = parts.get(2) {
                if let Ok(pid) = uuid::Uuid::parse_str(pid_str) {
                    state.playlists.delete_playlist(&pid).await?;
                    let _ = bot.answer_callback_query(&q.id).text("🗑 Playlist deleted!").await;
                    return Ok(());
                }
            }
            let _ = bot.answer_callback_query(&q.id).text("Invalid playlist.").await;
        }
        Some(&"export") => {
            if let Some(pid_str) = parts.get(2) {
                if let Ok(pid) = uuid::Uuid::parse_str(pid_str) {
                    if let Ok(json) = state.playlists.export_playlist(&pid).await {
                        let _ = bot.answer_callback_query(&q.id).await;
                        send_chunked_text(bot, chat_id, &format!("📤 Exported Playlist\n\n{}", json)).await;
                        return Ok(());
                    }
                }
            }
            let _ = bot.answer_callback_query(&q.id).text("Playlist not found.").await;
        }
        Some(&"back") => {
            let playlists = state.playlists.list_user_playlists(user_id).await?;
            let keyboard = keyboards::playlist_selection_keyboard(&playlists);
            let _ = bot.answer_callback_query(&q.id).await;
            edit_or_send(bot, chat_id, msg_id, "📂 Your Playlists".into(), keyboard).await;
        }
        _ => {
            let _ = bot.answer_callback_query(&q.id).text("Playlist action").await;
        }
    }
    Ok(())
}
