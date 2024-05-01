use std::collections::HashMap;

use reqwest::header::{HeaderMap, SET_COOKIE};
use reqwest::Client;
use serde_json::Value;

use crate::{BotError, StreamingLinks, TrackInfo};

pub const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn collect_cookies(headers: &HeaderMap) -> String {
    headers
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|s| s.split(';').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

pub fn is_short_share_url(raw_url: &str) -> bool {
    let low = raw_url.to_lowercase();
    [
        "vm.tiktok.com/",
        "vt.tiktok.com/",
        "tiktok.com/t/",
        "spotify.link/",
        "deezer.page.link/",
    ]
    .iter()
    .any(|h| low.contains(h))
}

pub fn is_tiktok_sound_url(raw_url: &str) -> bool {
    let low = raw_url.to_lowercase();
    low.contains("tiktok.com/music/") || low.contains("tiktok.com/sound/")
}

pub fn is_metadata_track_url(raw_url: &str) -> bool {
    let low = raw_url.to_lowercase();
    low.contains("spotify.com/")
        || low.contains("spotify.link/")
        || low.contains("music.apple.com/")
        || low.contains("itunes.apple.com/")
        || low.contains("deezer.com/")
}

pub fn canonicalize_url(raw_url: &str) -> String {
    let low = raw_url.to_lowercase();
    if (low.contains("tiktok.com")
        && (low.contains("/music/") || low.contains("/sound/") || low.contains("/video/")))
        || (low.contains("spotify.com") && low.contains("/track/"))
    {
        return raw_url
            .split('#')
            .next()
            .unwrap_or(raw_url)
            .split('?')
            .next()
            .unwrap_or(raw_url)
            .to_string();
    }
    raw_url.to_string()
}

pub async fn resolve_redirect_url(http: &Client, raw_url: &str) -> String {
    let mut final_url = raw_url.to_string();
    if is_short_share_url(raw_url) {
        if let Ok(resp) = http.get(raw_url).header("User-Agent", BROWSER_UA).send().await {
            final_url = resp.url().to_string();
        }
    }
    canonicalize_url(&final_url)
}

pub fn clean_tiktok_oembed_title(raw_title: &str, author: &str) -> String {
    let mut t = raw_title.trim().trim_start_matches('♬').trim().to_string();
    let clean_author = author.trim();
    if !clean_author.is_empty() {
        let suffix = format!(" - {}", clean_author);
        if let Some(stripped) = t.strip_suffix(&suffix) {
            t = stripped.trim().to_string();
        }
    }
    if t.contains('-') && !t.contains(' ') {
        t = t.replace('-', " ");
    }
    if t.is_empty() {
        "TikTok Sound".to_string()
    } else {
        t
    }
}

pub fn extract_apple_track_id(raw_url: &str) -> Option<String> {
    if let Some(q) = raw_url.split('?').nth(1) {
        for pair in q.split('&') {
            if let Some(v) = pair.strip_prefix("i=") {
                let d: String = v.chars().filter(char::is_ascii_digit).collect();
                if !d.is_empty() {
                    return Some(d);
                }
            }
        }
    }
    extract_trailing_digits(raw_url)
}

pub fn extract_trailing_digits(raw_url: &str) -> Option<String> {
    let path = raw_url.split('?').next().unwrap_or(raw_url).trim_end_matches('/');
    let seg = path.rsplit('/').next()?;
    let d: String = seg.chars().filter(char::is_ascii_digit).collect();
    if d.is_empty() { None } else { Some(d) }
}

pub fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    for quote in ['"', '\''] {
        let pat = format!("{}={}", name, quote);
        if let Some(idx) = lower.find(&pat) {
            let start = idx + pat.len();
            if let Some(end) = tag[start..].find(quote) {
                return Some(tag[start..start + end].to_string());
            }
        }
    }
    None
}

pub fn extract_html_meta_tags(html: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let lower = html.to_lowercase();
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find("<meta") {
        let start = pos + rel;
        let Some(end) = lower[start..].find('>').map(|e| start + e + 1) else {
            break;
        };
        let tag = &html[start..end];
        if let (Some(k), Some(v)) = (
            extract_attr(tag, "property").or_else(|| extract_attr(tag, "name")),
            extract_attr(tag, "content"),
        ) {
            out.insert(k.to_lowercase(), html_unescape(&v));
        }
        pos = end;
    }
    out
}

pub fn empty_links() -> StreamingLinks {
    StreamingLinks {
        shazam: None,
        spotify: None,
        apple_music: None,
        youtube: None,
        deezer: None,
    }
}

pub fn parse_deezer_tracks(body: &Value) -> Vec<TrackInfo> {
    let Some(items) = body.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let title = item.get("title").and_then(Value::as_str)?.trim();
            if title.is_empty() {
                return None;
            }
            let artist = item
                .pointer("/artist/name")
                .and_then(Value::as_str)
                .unwrap_or("Unknown")
                .trim();
            let deezer = item.get("link").and_then(Value::as_str).map(str::to_string);
            let mut links = empty_links();
            links.deezer = deezer;
            Some(TrackInfo {
                title: title.to_string(),
                artist: artist.to_string(),
                album: item.pointer("/album/title").and_then(Value::as_str).map(str::to_string),
                genre: None,
                label: None,
                release_date: None,
                duration_seconds: item.get("duration").and_then(Value::as_f64),
                cover_art_url: item
                    .pointer("/album/cover_big")
                    .or_else(|| item.pointer("/album/cover_medium"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                links,
                raw: Some(item.clone()),
            })
        })
        .collect()
}

pub fn parse_itunes_tracks(body: &Value) -> Vec<TrackInfo> {
    let Some(items) = body.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let title = item.get("trackName").and_then(Value::as_str)?.trim();
            if title.is_empty() {
                return None;
            }
            let mut links = empty_links();
            links.apple_music = item.get("trackViewUrl").and_then(Value::as_str).map(str::to_string);
            Some(TrackInfo {
                title: title.to_string(),
                artist: item.get("artistName").and_then(Value::as_str).unwrap_or("Unknown").trim().to_string(),
                album: item.get("collectionName").and_then(Value::as_str).map(str::to_string),
                genre: item.get("primaryGenreName").and_then(Value::as_str).map(str::to_string),
                label: None,
                release_date: item.get("releaseDate").and_then(Value::as_str).map(|s| s.chars().take(10).collect()),
                duration_seconds: item.get("trackTimeMillis").and_then(Value::as_f64).map(|ms| ms / 1000.0),
                cover_art_url: item.get("artworkUrl100").and_then(Value::as_str).map(|u| u.replace("100x100", "600x600")),
                links,
                raw: Some(item.clone()),
            })
        })
        .collect()
}

pub async fn resolve_track_url(http: &Client, raw_url: &str) -> Result<TrackInfo, BotError> {
    let resolved = resolve_redirect_url(http, raw_url).await;
    let low = resolved.to_lowercase();

    if low.contains("spotify.com") || low.contains("spotify.link") {
        return resolve_spotify(http, &resolved).await;
    }
    if low.contains("music.apple.com") || low.contains("itunes.apple.com") {
        let id = extract_apple_track_id(&resolved)
            .ok_or_else(|| BotError::Metadata(format!("No Apple Music track ID in {}", resolved)))?;
        let resp = http.get(format!("https://itunes.apple.com/lookup?id={}", url_encode(&id))).send().await?;
        let body: Value = resp.json().await?;
        let mut track = parse_itunes_tracks(&body)
            .into_iter()
            .next()
            .ok_or_else(|| BotError::Metadata("Apple Music lookup returned empty".into()))?;
        track.links.apple_music = Some(resolved);
        return Ok(track);
    }
    if low.contains("deezer.com") {
        let id = extract_trailing_digits(&resolved)
            .ok_or_else(|| BotError::Metadata(format!("No Deezer track ID in {}", resolved)))?;
        let d: Value = http.get(format!("https://api.deezer.com/track/{}", id)).send().await?.json().await?;
        let title = d.get("title").and_then(Value::as_str).filter(|s| !s.is_empty())
            .ok_or_else(|| BotError::Metadata("Deezer lookup failed".into()))?;
        let mut links = empty_links();
        links.deezer = Some(resolved);
        return Ok(TrackInfo {
            title: title.to_string(),
            artist: d.pointer("/artist/name").and_then(Value::as_str).unwrap_or("Unknown").to_string(),
            album: d.pointer("/album/title").and_then(Value::as_str).map(str::to_string),
            genre: None,
            label: None,
            release_date: None,
            duration_seconds: d.get("duration").and_then(Value::as_f64),
            cover_art_url: d.pointer("/album/cover_big").or_else(|| d.pointer("/album/cover_medium")).and_then(Value::as_str).map(str::to_string),
            links,
            raw: Some(d),
        });
    }
    if low.contains("tiktok.com") {
        let d: Value = http
            .get(format!("https://www.tiktok.com/oembed?url={}", url_encode(&resolved)))
            .header("User-Agent", BROWSER_UA)
            .send().await?.json().await?;
        let author = d.get("author_name").and_then(Value::as_str).unwrap_or("").trim();
        let title = clean_tiktok_oembed_title(d.get("title").and_then(Value::as_str).unwrap_or(""), author);
        return Ok(TrackInfo {
            title,
            artist: author.to_string(),
            album: None,
            genre: None,
            label: None,
            release_date: None,
            duration_seconds: None,
            cover_art_url: d.get("thumbnail_url").and_then(Value::as_str).map(str::to_string),
            links: empty_links(),
            raw: Some(d),
        });
    }
    if low.contains("youtube.com") || low.contains("youtu.be") {
        let d: Value = http
            .get(format!("https://www.youtube.com/oembed?url={}&format=json", url_encode(&resolved)))
            .send().await?.json().await?;
        let title = d.get("title").and_then(Value::as_str).unwrap_or("YouTube Track").trim().to_string();
        let artist = d.get("author_name").and_then(Value::as_str).unwrap_or("").trim().trim_end_matches(" - Topic").to_string();
        let mut links = empty_links();
        links.youtube = Some(resolved);
        return Ok(TrackInfo {
            title,
            artist,
            album: None,
            genre: None,
            label: None,
            release_date: None,
            duration_seconds: None,
            cover_art_url: d.get("thumbnail_url").and_then(Value::as_str).map(str::to_string),
            links,
            raw: Some(d),
        });
    }

    Err(BotError::Metadata(format!("Unsupported track URL: {}", resolved)))
}

async fn resolve_spotify(http: &Client, resolved: &str) -> Result<TrackInfo, BotError> {
    if let Ok(resp) = http.get(resolved).header("User-Agent", "facebookexternalhit/1.1").send().await {
        if resp.status().is_success() {
            if let Ok(html) = resp.text().await {
                let metas = extract_html_meta_tags(&html);
                if let Some(title) = metas.get("og:title").filter(|s| !s.is_empty()) {
                    let artist = metas.get("og:description").and_then(|d| d.split('·').next()).map(str::trim).unwrap_or("");
                    let mut links = empty_links();
                    links.spotify = Some(resolved.to_string());
                    return Ok(TrackInfo {
                        title: title.clone(),
                        artist: artist.to_string(),
                        album: None,
                        genre: None,
                        label: None,
                        release_date: None,
                        duration_seconds: None,
                        cover_art_url: metas.get("og:image").cloned(),
                        links,
                        raw: None,
                    });
                }
            }
        }
    }

    let data: Value = http
        .get(format!("https://open.spotify.com/oembed?url={}", url_encode(resolved)))
        .send().await?.json().await?;
    let title = data.get("title").and_then(Value::as_str).filter(|s| !s.is_empty())
        .ok_or_else(|| BotError::Metadata("Spotify oEmbed returned empty title".into()))?;
    let mut links = empty_links();
    links.spotify = Some(resolved.to_string());
    Ok(TrackInfo {
        title: title.to_string(),
        artist: String::new(),
        album: None,
        genre: None,
        label: None,
        release_date: None,
        duration_seconds: None,
        cover_art_url: data.get("thumbnail_url").and_then(Value::as_str).map(str::to_string),
        links,
        raw: Some(data),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_helpers_work_consistently() {
        assert!(is_short_share_url("https://vt.tiktok.com/ZSe123/"));
        assert!(is_tiktok_sound_url("https://m.tiktok.com/sound/123"));
        assert!(is_metadata_track_url("https://open.spotify.com/track/abc"));
        assert_eq!(
            canonicalize_url("https://www.tiktok.com/music/abc-123?_r=1#frag"),
            "https://www.tiktok.com/music/abc-123"
        );
        assert_eq!(
            clean_tiktok_oembed_title("♬ nhạc nền - Artist", "Artist"),
            "nhạc nền"
        );
        assert_eq!(
            extract_apple_track_id("https://music.apple.com/us/album/x/1?i=1054525008").as_deref(),
            Some("1054525008")
        );
    }
}
