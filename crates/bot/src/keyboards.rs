use musicbot_common::{GenreTag, MoodTag, Playlist, TabId, TrackAction};
use teloxide::types::{InlineKeyboardButton, InlineKeyboardMarkup};

pub fn track_action_keyboard(track_title: &str) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![
            InlineKeyboardButton::callback("🎵 Lyrics", pack_action(TrackAction::Lyrics, track_title)),
            InlineKeyboardButton::callback("🎤 Karaoke", pack_action(TrackAction::Karaoke, track_title)),
        ],
        vec![
            InlineKeyboardButton::callback("🎼 Instrumental", pack_action(TrackAction::Instrumental, track_title)),
            InlineKeyboardButton::callback("💿 Album", pack_action(TrackAction::Album, track_title)),
        ],
        vec![
            InlineKeyboardButton::callback("🎧 Similar", pack_action(TrackAction::SimilarSongs, track_title)),
            InlineKeyboardButton::callback("🔥 Trending", pack_action(TrackAction::Trending, track_title)),
        ],
        vec![
            InlineKeyboardButton::callback("💾 Download", pack_action(TrackAction::Download, track_title)),
            InlineKeyboardButton::callback("➕ Playlist", pack_action(TrackAction::AddToPlaylist, track_title)),
        ],
        vec![
            InlineKeyboardButton::callback("🌐 Translate", pack_action(TrackAction::TranslateLyrics, track_title)),
            InlineKeyboardButton::callback("🎯 More", pack_action(TrackAction::RecommendMore, track_title)),
        ],
        vec![
            InlineKeyboardButton::callback("✨ Continue Vibe", pack_action(TrackAction::ContinueVibe, track_title)),
            InlineKeyboardButton::callback("📤 Share", pack_action(TrackAction::ShareTrack, track_title)),
        ],
        vec![
            InlineKeyboardButton::callback("❤️ Like", pack_action(TrackAction::Like, track_title)),
            InlineKeyboardButton::callback("👎 Dislike", pack_action(TrackAction::Dislike, track_title)),
        ],
    ])
}

pub fn tab_navigation_keyboard(active_tab: &TabId) -> InlineKeyboardMarkup {
    let mut rows: Vec<Vec<InlineKeyboardButton>> = Vec::new();
    let all_tabs = TabId::all();

    for chunk in all_tabs.chunks(3) {
        let row: Vec<InlineKeyboardButton> = chunk.iter().map(|tab| {
            let emoji = tab.emoji();
            let text_lbl = tab.label();
            let is_active = std::mem::discriminant(tab) == std::mem::discriminant(active_tab);
            let label = if is_active {
                format!("📌 {emoji} {text_lbl}")
            } else {
                format!("{emoji} {text_lbl}")
            };
            InlineKeyboardButton::callback(label, format!("tab:{}", tab.i18n_key()))
        }).collect();
        rows.push(row);
    }

    rows.push(vec![
        InlineKeyboardButton::callback("❌ Close", "tab:close"),
    ]);

    InlineKeyboardMarkup::new(rows)
}

pub fn mood_selection_keyboard() -> InlineKeyboardMarkup {
    let moods = MoodTag::all_builtin();
    let mut rows: Vec<Vec<InlineKeyboardButton>> = Vec::new();

    for chunk in moods.chunks(3) {
        let row: Vec<InlineKeyboardButton> = chunk.iter().map(|mood| {
            let key = format!("mood:{}", format!("{:?}", mood).to_lowercase());
            InlineKeyboardButton::callback(format!("{} {:?}", mood.emoji(), mood), key)
        }).collect();
        rows.push(row);
    }

    rows.push(vec![
        InlineKeyboardButton::callback("❌ Clear Mood", "mood:clear"),
        InlineKeyboardButton::callback("🔙 Back", "mood:back"),
    ]);

    InlineKeyboardMarkup::new(rows)
}

pub fn playlist_pick_for_track_keyboard(playlists: &[Playlist], track_key: &str) -> InlineKeyboardMarkup {
    let short_key = if track_key.chars().all(|c| c.is_ascii_hexdigit()) && track_key.len() >= 8 {
        track_key.chars().take(8).collect::<String>()
    } else {
        simple_hash(track_key).chars().take(8).collect::<String>()
    };
    let mut rows: Vec<Vec<InlineKeyboardButton>> = playlists
        .iter()
        .map(|p| {
            vec![InlineKeyboardButton::callback(
                format!("➕ {} ({} tracks)", p.name, p.track_count),
                format!("playlist:add:{}:{}", p.id, short_key),
            )]
        })
        .collect();
    rows.push(vec![InlineKeyboardButton::callback("❌ Close", "close")]);
    InlineKeyboardMarkup::new(rows)
}

pub fn genre_selection_keyboard() -> InlineKeyboardMarkup {
    let genres = GenreTag::all_builtin();
    let mut rows: Vec<Vec<InlineKeyboardButton>> = Vec::new();

    for chunk in genres.chunks(4) {
        let row: Vec<InlineKeyboardButton> = chunk.iter().map(|genre| {
            let key = format!("genre:{}", format!("{:?}", genre).to_lowercase());
            InlineKeyboardButton::callback(genre.emoji(), key)
        }).collect();
        rows.push(row);
    }

    rows.push(vec![
        InlineKeyboardButton::callback("🔙 Back", "genre:back"),
    ]);

    InlineKeyboardMarkup::new(rows)
}

pub fn playlist_selection_keyboard(playlists: &[Playlist]) -> InlineKeyboardMarkup {
    let mut rows: Vec<Vec<InlineKeyboardButton>> = Vec::new();

    for playlist in playlists {
        let label = format!("📂 {} ({} tracks)", playlist.name, playlist.track_count);
        rows.push(vec![
            InlineKeyboardButton::callback(label, format!("playlist:view:{}", playlist.id)),
        ]);
    }

    rows.push(vec![
        InlineKeyboardButton::callback("➕ New Playlist", "playlist:create"),
        InlineKeyboardButton::callback("🔙 Back", "playlist:back"),
    ]);

    InlineKeyboardMarkup::new(rows)
}

pub fn playlist_action_keyboard(playlist_id: uuid::Uuid) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![
            InlineKeyboardButton::callback("▶️ Play", format!("playlist:play:{}", playlist_id)),
            InlineKeyboardButton::callback("✏️ Rename", format!("playlist:rename:{}", playlist_id)),
        ],
        vec![
            InlineKeyboardButton::callback("🔀 Reorder", format!("playlist:reorder:{}", playlist_id)),
            InlineKeyboardButton::callback("📤 Export", format!("playlist:export:{}", playlist_id)),
        ],
        vec![
            InlineKeyboardButton::callback("🗑 Delete", format!("playlist:delete:{}", playlist_id)),
            InlineKeyboardButton::callback("🔙 Back", "playlist:back"),
        ],
    ])
}

pub fn settings_keyboard() -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![
            InlineKeyboardButton::callback("🌐 Language", "settings:language"),
            InlineKeyboardButton::callback("🎵 Format", "settings:format"),
        ],
        vec![
            InlineKeyboardButton::callback("📊 Quality", "settings:quality"),
            InlineKeyboardButton::callback("🎯 Style", "settings:style"),
        ],
        vec![
            InlineKeyboardButton::callback("😊 Mood", "settings:mood"),
            InlineKeyboardButton::callback("🚫 Explicit", "settings:explicit"),
        ],
        vec![
            InlineKeyboardButton::callback("🔙 Back", "settings:back"),
        ],
    ])
}

pub fn language_selection_keyboard() -> InlineKeyboardMarkup {
    let languages = vec![
        ("🇬🇧 English", "en"), ("🇪🇸 Español", "es"), ("🇫🇷 Français", "fr"),
        ("🇩🇪 Deutsch", "de"), ("🇵🇹 Português", "pt"), ("🇷🇺 Русский", "ru"),
        ("🇯🇵 日本語", "ja"), ("🇰🇷 한국어", "ko"), ("🇨🇳 中文", "zh"),
        ("🇸🇦 العربية", "ar"), ("🇮🇳 हिन्दी", "hi"),
    ];
    let mut rows: Vec<Vec<InlineKeyboardButton>> = languages.chunks(2).map(|chunk| {
        chunk.iter().map(|(label, code)| {
            InlineKeyboardButton::callback(*label, format!("lang:{}", code))
        }).collect()
    }).collect();

    rows.push(vec![
        InlineKeyboardButton::callback("🔙 Back", "settings:back"),
    ]);

    InlineKeyboardMarkup::new(rows)
}

pub fn confirmation_keyboard(action: &str) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![
            InlineKeyboardButton::callback("✅ Confirm", format!("confirm:{}", action)),
            InlineKeyboardButton::callback("❌ Cancel", format!("cancel:{}", action)),
        ],
    ])
}

pub fn simple_keyboard(buttons: Vec<(&str, &str)>) -> InlineKeyboardMarkup {
    let rows: Vec<Vec<InlineKeyboardButton>> = buttons.chunks(2).map(|chunk| {
        chunk.iter().map(|(label, data)| {
            InlineKeyboardButton::callback(*label, data.to_string())
        }).collect()
    }).collect();
    InlineKeyboardMarkup::new(rows)
}

pub fn close_keyboard() -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![InlineKeyboardButton::callback("❌ Close", "close")],
    ])
}

pub fn search_track_results_keyboard(results: &[(String, musicbot_common::TrackInfo)]) -> InlineKeyboardMarkup {
    let mut rows: Vec<Vec<InlineKeyboardButton>> = results
        .iter()
        .enumerate()
        .map(|(i, (key, t))| {
            let label = format!("{}. {} — {}", i + 1, t.title, t.artist);
            vec![InlineKeyboardButton::callback(
                label,
                format!("search:select:{}", key),
            )]
        })
        .collect();
    rows.push(vec![InlineKeyboardButton::callback("❌ Close", "close")]);
    InlineKeyboardMarkup::new(rows)
}

pub fn pagination_keyboard(prefix: &str, page: u32, has_more: bool) -> InlineKeyboardMarkup {
    let mut row = Vec::new();
    if page > 0 {
        row.push(InlineKeyboardButton::callback("◀️ Prev", format!("{}:page:{}", prefix, page - 1)));
    }
    if has_more {
        row.push(InlineKeyboardButton::callback("▶️ Next", format!("{}:page:{}", prefix, page + 1)));
    }
    row.push(InlineKeyboardButton::callback("❌ Close", "close"));
    InlineKeyboardMarkup::new(vec![row])
}

fn pack_action(action: TrackAction, track_key: &str) -> String {
    let action_str = format!("{:?}", action).to_lowercase();
    let hash = if track_key.chars().all(|c| c.is_ascii_hexdigit()) && track_key.len() >= 8 {
        track_key.to_string()
    } else {
        simple_hash(track_key)
    };
    format!("act:{}:{}", action_str, hash)
}

pub fn simple_hash(s: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_action_preserves_prehashed_key() {
        let hashed = simple_hash("Adele - Hello");
        assert!(hashed.len() >= 8);
        let packed = pack_action(TrackAction::Download, &hashed);
        assert_eq!(packed, format!("act:download:{}", hashed));
    }

    #[test]
    fn keyboards_have_labels_and_valid_callback_lengths() {
        let tabs_kb = tab_navigation_keyboard(&TabId::Trending);
        let first_text = &tabs_kb.inline_keyboard[0][0].text;
        assert!(first_text.contains("For You"));

        let pl = Playlist {
            id: uuid::Uuid::new_v4(),
            user_id: 1,
            name: "Gym".into(),
            description: None,
            cover_art_url: None,
            is_public: false,
            track_count: 1,
            total_duration_seconds: 120.0,
            tracks: vec![],
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };
        let pkb = playlist_pick_for_track_keyboard(&[pl], "abcdef12");
        if let teloxide::types::InlineKeyboardButtonKind::CallbackData(cb) = &pkb.inline_keyboard[0][0].kind {
            assert!(cb.len() <= 64);
            assert!(cb.starts_with("playlist:add:"));
        } else {
            panic!("Expected callback button");
        }
    }
}
