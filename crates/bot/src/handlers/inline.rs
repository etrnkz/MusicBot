use std::sync::Arc;

use musicbot_common::Recognizer;
use teloxide::prelude::*;
use teloxide::types::{InlineQueryResult, InlineQueryResultArticle, InputMessageContent, InputMessageContentText};
use tracing::instrument;

use crate::BotState;

fn clip_chars(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars && max_chars > 1 {
        out.pop();
        out.push('…');
    }
    out
}

pub fn format_inline_article_text(track: &musicbot_common::TrackInfo) -> String {
    format!(
        "🎵 {} — {}\n💿 {}\n🏷 {}",
        clip_chars(&track.title, 120),
        clip_chars(if track.artist.is_empty() { "Unknown Artist" } else { &track.artist }, 80),
        clip_chars(track.album.as_deref().unwrap_or("Single"), 80),
        clip_chars(track.genre.as_deref().unwrap_or("Music"), 40),
    )
}

#[instrument(skip(state, q))]
pub async fn handle_inline(state: Arc<BotState>, q: InlineQuery) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let query = q.query.trim().to_string();
    if query.is_empty() {
        let _ = state.teloxide_bot.answer_inline_query(q.id, Vec::<InlineQueryResult>::new()).await;
        return Ok(());
    }

    let tracks = match state.recognizer.search_track(&query, 10).await {
        Ok(list) => list,
        Err(_) => {
            let _ = state.teloxide_bot.answer_inline_query(q.id, Vec::<InlineQueryResult>::new()).await;
            return Ok(());
        }
    };

    let results: Vec<InlineQueryResult> = tracks.into_iter().map(|track| {
        let text = format_inline_article_text(&track);
        let id = uuid::Uuid::new_v4().to_string();
        let artist_disp = if track.artist.is_empty() { "Unknown Artist" } else { track.artist.as_str() };
        let desc = match track.album.as_deref() {
            Some(alb) if !alb.is_empty() => format!("{} — {}", artist_disp, alb),
            _ => artist_disp.to_string(),
        };

        let mut article = InlineQueryResultArticle::new(
            id,
            clip_chars(&track.title, 100),
            InputMessageContent::Text(InputMessageContentText {
                message_text: text,
                parse_mode: None,
                link_preview_options: None,
                entities: None,
            }),
        )
        .description(clip_chars(&desc, 120));

        if let Some(ref cover_url) = track.cover_art_url {
            if let Ok(url) = reqwest::Url::parse(cover_url) {
                article = article.thumbnail_url(url);
            }
        }

        InlineQueryResult::Article(article)
    }).collect();

    state.teloxide_bot.answer_inline_query(q.id, results).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use musicbot_common::web::empty_links;

    #[test]
    fn inline_article_handles_special_chars_and_long_titles_safely() {
        let t = musicbot_common::TrackInfo {
            title: format!("{} - (Remix) [Explicit]!!_test", "🎵".repeat(60)),
            artist: "A_B *C* (Feat. D)".into(),
            album: Some("Vol. 1 [Deluxe]".into()),
            genre: Some("Pop/Rock".into()),
            label: None,
            release_date: None,
            duration_seconds: Some(180.0),
            cover_art_url: None,
            links: empty_links(),
            raw: None,
        };
        let txt = format_inline_article_text(&t);
        assert!(txt.contains("Vol. 1 [Deluxe]"));
        assert!(clip_chars(&t.title, 50).chars().count() <= 50);
    }
}
