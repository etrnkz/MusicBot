use musicbot_common::web::{
    clean_tiktok_oembed_title, collect_cookies, extract_attr, html_unescape, url_encode, BROWSER_UA,
};
use musicbot_common::BotError;
use reqwest::Client;
use serde_json::Value;

const SSSTIK_BASE: &str = "https://ssstik.io";

pub fn extract_ssstik_token(body: &str) -> Option<String> {
    for pat in ["s_tt", "tt:"] {
        let mut search_from = 0usize;
        while let Some(rel) = body[search_from..].find(pat) {
            let after = search_from + rel + pat.len();
            let window = &body[after..(after + 64).min(body.len())];
            if let Some(val) = extract_quoted_value(window) {
                if !val.is_empty() {
                    return Some(val);
                }
            }
            search_from = after;
        }
    }
    None
}

fn extract_quoted_value(s: &str) -> Option<String> {
    for (idx, ch) in s.char_indices() {
        if ch == '\'' || ch == '"' {
            if let Some(end) = s[idx + 1..].find(ch) {
                return Some(s[idx + 1..idx + 1 + end].to_string());
            }
        }
    }
    None
}

pub fn extract_ssstik_audio_links(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    let lower = body.to_lowercase();

    while let Some(rel) = lower[pos..].find("<a") {
        let start = pos + rel;
        let Some(end) = lower[start..].find('>').map(|e| start + e + 1) else {
            break;
        };
        let tag = &body[start..end];
        let tag_low = tag.to_lowercase();
        if tag_low.contains("music") && tag_low.contains("download_link") {
            if let Some(href) = extract_attr(tag, "href") {
                let clean = html_unescape(href.trim());
                if clean.starts_with("http") && !out.contains(&clean) {
                    out.push(clean);
                }
            }
        }
        pos = end;
    }

    for prefix in ["https://tikcdn.io/ssstik/m/", "http://tikcdn.io/ssstik/m/"] {
        let mut s = 0usize;
        while let Some(rel) = body[s..].find(prefix) {
            let start = s + rel;
            let end = body[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>'))
                .map(|off| start + off)
                .unwrap_or(body.len());
            let clean = html_unescape(body[start..end].trim());
            if !out.contains(&clean) {
                out.push(clean);
            }
            s = end;
        }
    }

    out
}

pub async fn fetch_tiktok_oembed(http: &Client, raw_url: &str) -> Option<(String, String)> {
    let resp = http
        .get(format!("https://www.tiktok.com/oembed?url={}", url_encode(raw_url)))
        .header("User-Agent", BROWSER_UA)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let v: Value = resp.json().await.ok()?;
    let author = v.get("author_name").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let title = clean_tiktok_oembed_title(v.get("title").and_then(Value::as_str).unwrap_or(""), &author);
    Some((title, author))
}

pub async fn download_tiktok_sound(
    http: &Client,
    target_url: &str,
) -> Result<(Vec<u8>, Option<(String, String)>), BotError> {
    let oembed_fut = fetch_tiktok_oembed(http, target_url);

    let home_resp = http
        .get(format!("{}/", SSSTIK_BASE))
        .header("User-Agent", BROWSER_UA)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .send()
        .await?;

    let cookie_header = collect_cookies(home_resp.headers());
    let home_html = home_resp.text().await?;
    let token = extract_ssstik_token(&home_html)
        .ok_or_else(|| BotError::Download("ssstik token not found".into()))?;

    let mut post = http
        .post(format!("{}/abc?url=dl", SSSTIK_BASE))
        .header("User-Agent", BROWSER_UA)
        .header("HX-Request", "true")
        .header("Origin", SSSTIK_BASE)
        .header("Referer", format!("{}/", SSSTIK_BASE))
        .form(&[("id", target_url), ("locale", "en"), ("tt", token.as_str())]);
    if !cookie_header.is_empty() {
        post = post.header("Cookie", cookie_header.as_str());
    }

    let post_html = post.send().await?.text().await?;
    let links = extract_ssstik_audio_links(&post_html);
    if links.is_empty() {
        return Err(BotError::Download("ssstik returned no audio links".into()));
    }

    let mut last_err = "no valid download response".to_string();
    for dl_url in links {
        let mut req = http
            .get(&dl_url)
            .header("User-Agent", BROWSER_UA)
            .header("Referer", format!("{}/", SSSTIK_BASE));
        if !cookie_header.is_empty() {
            req = req.header("Cookie", cookie_header.as_str());
        }
        if let Ok(resp) = req.send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    if bytes.len() >= 2048 {
                        return Ok((bytes.to_vec(), oembed_fut.await));
                    }
                    last_err = format!("truncated audio ({} bytes)", bytes.len());
                }
            } else {
                last_err = format!("status {}", resp.status());
            }
        }
    }

    Err(BotError::Download(format!("ssstik fetch failed: {}", last_err)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssstik_token_and_audio_links() {
        assert_eq!(extract_ssstik_token("<script>var s_tt = 'abc123_XYZ';</script>").as_deref(), Some("abc123_XYZ"));
        assert_eq!(extract_ssstik_token("<script>hx.post('/abc', {tt:'tok_99'})</script>").as_deref(), Some("tok_99"));

        let html = r#"
            <a href="https://tikcdn.io/ssstik/m/test123?a=1&amp;b=2" class="pure-button download_link music_direct">MP3</a>
            <a class="download_link music" href="https://sf16.tiktokcdn.com/obj/audio/track.mp3">MP3</a>
        "#;
        assert_eq!(
            extract_ssstik_audio_links(html),
            vec!["https://tikcdn.io/ssstik/m/test123?a=1&b=2", "https://sf16.tiktokcdn.com/obj/audio/track.mp3"]
        );
    }
}
