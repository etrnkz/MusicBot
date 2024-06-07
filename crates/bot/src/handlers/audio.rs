use std::sync::Arc;

use teloxide::prelude::*;
use tracing::instrument;

use crate::handlers::media::recognize_telegram_media;
use crate::BotState;

#[instrument(skip(state, msg))]
pub async fn handle_audio(
    state: Arc<BotState>,
    msg: Message,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let user_id = msg.from.as_ref().map(|u| u.id.0 as i64).unwrap_or(0);

    let file_id = msg
        .audio()
        .map(|a| a.file.id.clone())
        .or_else(|| msg.voice().map(|v| v.file.id.clone()))
        .or_else(|| msg.video().map(|v| v.file.id.clone()))
        .or_else(|| msg.video_note().map(|v| v.file.id.clone()));

    let Some(fid) = file_id else {
        return Ok(());
    };

    let chat_id = msg.chat.id;
    let sent = state
        .teloxide_bot
        .send_message(chat_id, "🔍 Recognizing music...")
        .await?;

    tokio::spawn(async move {
        recognize_telegram_media(&state, &fid, user_id, chat_id, sent.id).await;
    });

    Ok(())
}
