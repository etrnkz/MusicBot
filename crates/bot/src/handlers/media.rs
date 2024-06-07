use std::path::PathBuf;
use std::sync::Arc;

use musicbot_common::{
    AudioFormat, AudioQuality, Downloader, MoodTag, PersonalizationProvider,
    RecommendationEngine, Recognizer, TrackInfo, VisionAnalyzer,
};
use teloxide::net::Download;
use teloxide::prelude::*;
use teloxide::types::{ChatId, InputFile, MessageId, User};
use uuid::Uuid;

use crate::keyboards;
use crate::BotState;

pub async fn load_audio_prefs(state: &BotState, user_id: i64) -> (AudioFormat, AudioQuality) {
    if user_id <= 0 {
        return (AudioFormat::Mp3, AudioQuality::Medium);
    }
    if let Ok(Some(p)) = state.database.preferences().get(user_id).await {
        let fmt = match p.audio_format.to_lowercase().as_str() {
            "flac" => AudioFormat::Flac,
            "wav" => AudioFormat::Wav,
            "ogg" => AudioFormat::Ogg,
            "aac" => AudioFormat::Aac,
            _ => AudioFormat::Mp3,
        };
        let qual = match p.audio_quality.to_lowercase().as_str() {
            "low" => AudioQuality::Low,
            "high" => AudioQuality::High,
            "lossless" => AudioQuality::Lossless,
            _ => AudioQuality::Medium,
        };
        return (fmt, qual);
    }
    (AudioFormat::Mp3, AudioQuality::Medium)
}

pub async fn ensure_user_exists(state: &BotState, user_id: i64, user: Option<&User>) {
    if user_id <= 0 {
        return;
    }
    if let Some(u) = user {
        let _ = state
            .database
            .users()
            .get_or_create(
                user_id,
                u.username.as_deref(),
                &u.first_name,
                u.last_name.as_deref(),
                u.language_code.as_deref(),
            )
            .await;
    } else {
        let _ = sqlx::query(
            "INSERT INTO users (id, first_name) VALUES ($1, '') ON CONFLICT (id) DO NOTHING",
        )
        .bind(user_id)
        .execute(state.database.pool())
        .await;
    }
}

pub fn clip_text_utf8(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut keep_idx = 0usize;
    for (count, (idx, _)) in text.char_indices().enumerate() {
        if count == max_chars.saturating_sub(1) {
            keep_idx = idx;
        }
        if count >= max_chars {
            if max_chars == 1 {
                return "…".to_string();
            }
            let mut s = text[..keep_idx].to_string();
            s.push('…');
            return s;
        }
    }
    text.to_string()
}

pub fn split_message_chunks(text: &str, max_chars: usize) -> Vec<String> {
    if text.chars().count() <= max_chars {
        return vec![text.to_string()];
    }
    let mut chunks = Vec::new();
    let mut cur = String::new();
    for line in text.lines() {
        let line_len = line.chars().count();
        if line_len > max_chars {
            if !cur.is_empty() {
                chunks.push(std::mem::take(&mut cur));
            }
            let chars: Vec<char> = line.chars().collect();
            for part in chars.chunks(max_chars) {
                chunks.push(part.iter().collect());
            }
            continue;
        }
        let added = if cur.is_empty() { line_len } else { cur.chars().count() + 1 + line_len };
        if added > max_chars {
            chunks.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push('\n');
        }
        cur.push_str(line);
    }
    if !cur.is_empty() {
        chunks.push(cur);
    }
    if chunks.is_empty() {
        chunks.push(String::new());
    }
    chunks
}

pub async fn send_chunked_text(bot: &Bot, chat_id: ChatId, text: &str) {
    for chunk in split_message_chunks(text, 3800) {
        if !chunk.trim().is_empty() {
            let _ = bot.send_message(chat_id, chunk).await;
        }
    }
}

/// Download raw media bytes for a Telegram file_id via Bot API `get_file` + `download_file`.
pub async fn fetch_telegram_file_bytes(
    state: &BotState,
    file_id: &str,
) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
    let tg_file = state.teloxide_bot.get_file(file_id).await?;
    let mut buf = Vec::with_capacity(tg_file.size as usize);
    state.teloxide_bot.download_file(&tg_file.path, &mut buf).await?;
    Ok(buf)
}

pub async fn handle_photo_message(
    state: &Arc<BotState>,
    msg: &Message,
    photos: &[teloxide::types::PhotoSize],
    user_id: i64,
) {
    let Some(largest) = photos.iter().max_by_key(|p| p.width * p.height) else {
        return;
    };
    let chat_id = msg.chat.id;
    let Ok(sent) = state
        .teloxide_bot
        .send_message(chat_id, "🔍 Analyzing image vibe...")
        .await
    else {
        return;
    };

    let fid = largest.file.id.clone();
    let st = Arc::clone(state);
    tokio::spawn(async move {
        let bytes = match fetch_telegram_file_bytes(&st, &fid).await {
            Ok(b) if !b.is_empty() => b,
            _ => {
                let _ = st
                    .teloxide_bot
                    .edit_message_text(chat_id, sent.id, "❌ Could not download image from Telegram.")
                    .await;
                return;
            }
        };

        match st.vision.music_from_image(&bytes, 6).await {
            Ok(analysis) => {
                let mood = analysis
                    .suggested_moods
                    .first()
                    .cloned()
                    .unwrap_or(MoodTag::Chill);
                let recs = st
                    .recommendations
                    .recommend_from_mood(&mood, 6)
                    .await
                    .unwrap_or_default();

                if recs.is_empty() {
                    let _ = st
                        .teloxide_bot
                        .edit_message_text(
                            chat_id,
                            sent.id,
                            format!(
                                "🎨 Visual Vibe: {} ({})\nSuggested mood: {} {:?}",
                                analysis.analysis.detected_scene.as_deref().unwrap_or("Scene"),
                                analysis.analysis.color_temperature,
                                mood.emoji(),
                                mood
                            ),
                        )
                        .await;
                    return;
                }

                let mut pairs = Vec::with_capacity(recs.len());
                for r in recs {
                    let key = st.store_track(&r.track).await;
                    pairs.push((key, r.track));
                }
                let kb = keyboards::search_track_results_keyboard(&pairs);
                let header = format!(
                    "🎨 Vibe Match ({} {:?}, {} tone)\nPick a track to download:",
                    mood.emoji(),
                    mood,
                    analysis.analysis.color_temperature
                );
                let _ = st.teloxide_bot.edit_message_text(chat_id, sent.id, header).await;
                let _ = st
                    .teloxide_bot
                    .edit_message_reply_markup(chat_id, sent.id)
                    .reply_markup(kb)
                    .await;
                if let Some((_, first)) = pairs.first() {
                    ensure_user_exists(&st, user_id, None).await;
                    let _ = st.personalization.record_listen(user_id, first, Some(mood)).await;
                }
            }
            Err(e) => {
                let _ = st
                    .teloxide_bot
                    .edit_message_text(chat_id, sent.id, format!("❌ Image analysis failed: {e}"))
                    .await;
            }
        }
    });
}

/// Normalize arbitrary Telegram media bytes into 16kHz WAV via AudioProcessor or pass raw bytes.
pub async fn recognize_telegram_media(
    state: &Arc<BotState>,
    file_id: &str,
    user_id: i64,
    chat_id: ChatId,
    status_msg_id: MessageId,
) {
    ensure_user_exists(state, user_id, None).await;
    let bytes = match fetch_telegram_file_bytes(state, file_id).await {
        Ok(b) if !b.is_empty() => b,
        Ok(_) => {
            let _ = state
                .teloxide_bot
                .edit_message_text(chat_id, status_msg_id, "❌ Empty media file received.")
                .await;
            return;
        }
        Err(e) => {
            let _ = state
                .teloxide_bot
                .edit_message_text(
                    chat_id,
                    status_msg_id,
                    format!("❌ Failed to fetch media from Telegram: {e}"),
                )
                .await;
            return;
        }
    };

    let tmp_path = state
        .config
        .download
        .dir
        .join(format!("tg_in_{}.bin", Uuid::new_v4()));
    let mut recognition_input = bytes;
    if tokio::fs::create_dir_all(&state.config.download.dir)
        .await
        .is_ok()
        && tokio::fs::write(&tmp_path, &recognition_input)
            .await
            .is_ok()
    {
        if let Ok(wav_path) = state.audio_processor.normalize(&tmp_path).await {
            if let Ok(wav_bytes) = tokio::fs::read(&wav_path).await {
                if !wav_bytes.is_empty() {
                    recognition_input = wav_bytes;
                }
            }
            let _ = tokio::fs::remove_file(&wav_path).await;
        }
        let _ = tokio::fs::remove_file(&tmp_path).await;
    }

    match state
        .recognizer
        .recognize_from_audio(&recognition_input)
        .await
    {
        Ok(result) => {
            if let Some(track) = result.track {
                let key = state.store_track(&track).await;
                let text = format_track_summary(&track);
                let keyboard = keyboards::track_action_keyboard(&key);
                let _ = state
                    .teloxide_bot
                    .edit_message_text(chat_id, status_msg_id, text)
                    .await;
                let _ = state
                    .teloxide_bot
                    .edit_message_reply_markup(chat_id, status_msg_id)
                    .reply_markup(keyboard)
                    .await;
                let _ = state.personalization.record_listen(user_id, &track, None).await;
            } else {
                let _ = state
                    .teloxide_bot
                    .edit_message_text(chat_id, status_msg_id, "❌ Could not identify this track.")
                    .await;
            }
        }
        Err(e) => {
            let _ = state
                .teloxide_bot
                .edit_message_text(
                    chat_id,
                    status_msg_id,
                    format!("❌ Recognition failed: {e}"),
                )
                .await;
        }
    }
}

/// Download a TrackInfo using user's preferred format/quality and upload to Telegram chat.
pub async fn download_and_send_track(
    state: &Arc<BotState>,
    track: &TrackInfo,
    track_key: &str,
    user_id: i64,
    chat_id: ChatId,
    status_msg_id: Option<MessageId>,
) {
    ensure_user_exists(state, user_id, None).await;
    let (fmt, qual) = load_audio_prefs(state, user_id).await;
    let dl_result = state
        .downloader
        .download_track(track, fmt, qual)
        .await;

    match dl_result {
        Ok(res) => {
            let path = PathBuf::from(&res.file_path);
            let keyboard = keyboards::track_action_keyboard(track_key);
            let caption = clip_text_utf8(
                &format!("🎵 {} — {}\n\n📥 Downloaded via MusicBot", track.title, track.artist),
                1000,
            );
            let req = state
                .teloxide_bot
                .send_audio(chat_id, InputFile::file(&path))
                .title(clip_text_utf8(&track.title, 128))
                .performer(clip_text_utf8(&track.artist, 128))
                .caption(caption)
                .reply_markup(keyboard);

            match req.await {
                Ok(_) => {
                    if let Some(mid) = status_msg_id {
                        let _ = state.teloxide_bot.delete_message(chat_id, mid).await;
                    }
                    if user_id > 0 {
                        let _ = state.personalization.record_listen(user_id, track, None).await;
                        let _ = state.database.users().increment_downloads(user_id).await;
                    }
                }
                Err(e) => {
                    if let Some(mid) = status_msg_id {
                        let _ = state
                            .teloxide_bot
                            .edit_message_text(
                                chat_id,
                                mid,
                                format!("❌ Failed to upload audio: {e}"),
                            )
                            .await;
                    }
                }
            }
            let _ = tokio::fs::remove_file(&path).await;
        }
        Err(e) => {
            let err_msg = format!("❌ Download failed: {e}");
            if let Some(mid) = status_msg_id {
                let _ = state
                    .teloxide_bot
                    .edit_message_text(chat_id, mid, err_msg)
                    .await;
            } else {
                let _ = state.teloxide_bot.send_message(chat_id, err_msg).await;
            }
        }
    }
}

pub fn format_track_summary(track: &TrackInfo) -> String {
    let duration = track
        .duration_seconds
        .map(|d| format!("\n⏱ {:.0}s", d))
        .unwrap_or_default();
    let album = track.album.as_deref().unwrap_or("Single");
    let genre = track.genre.as_deref().unwrap_or("Music");
    format!(
        "✅ Track Identified\n\n🎵 {}\n👤 {}\n💿 {}\n🏷 {}{}",
        track.title, track.artist, album, genre, duration
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunking_and_clipping_handle_utf8_and_long_lyrics() {
        let emoji_title = "🎵".repeat(200);
        let clipped = clip_text_utf8(&emoji_title, 40);
        assert!(clipped.chars().count() <= 40);

        let long_lyrics = (0..300)
            .map(|i| format!("Line {i}: ла-ла-ла ♪"))
            .collect::<Vec<_>>()
            .join("\n");
        let chunks = split_message_chunks(&long_lyrics, 3800);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| c.chars().count() <= 3800));
    }
}
