use musicbot_common::web::{collect_cookies, url_encode, BROWSER_UA};
use musicbot_common::BotError;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

const ONEFORALL_BASE: &str = "https://oneforalldownloader.com";
const SPOTSAVER_BASE: &str = "https://spotsaver.net";

pub fn looks_like_mp3(data: &[u8]) -> bool {
    if data.len() < 128 {
        return false;
    }
    if &data[..3] == b"ID3" {
        return true;
    }
    data[0] == 0xFF && (data[1] & 0xE0) == 0xE0
}

pub fn extract_youtube_id(raw_url: &str) -> Option<String> {
    let low = raw_url.to_lowercase();
    if low.contains("youtu.be/") {
        let after = raw_url.split("youtu.be/").nth(1)?;
        let id: String = after
            .split(['?', '&', '/'])
            .next()?
            .chars()
            .take(11)
            .collect();
        if id.len() == 11 {
            return Some(id);
        }
    }
    if low.contains("youtube.com") || low.contains("music.youtube.com") {
        if let Some(after_shorts) = raw_url.split("/shorts/").nth(1) {
            let id: String = after_shorts
                .split(['?', '&', '/'])
                .next()?
                .chars()
                .take(11)
                .collect();
            if id.len() == 11 {
                return Some(id);
            }
        }
        if let Some(q) = raw_url.split('?').nth(1) {
            for pair in q.split('&') {
                if let Some(v) = pair.strip_prefix("v=") {
                    let id: String = v.split('&').next()?.chars().take(11).collect();
                    if id.len() == 11 {
                        return Some(id);
                    }
                }
            }
        }
    }
    None
}

pub async fn download_via_oneforall(
    http: &Client,
    target_url: &str,
    quality: &str,
) -> Result<Vec<u8>, BotError> {
    let prev_resp = http
        .post(format!("{}/preview", ONEFORALL_BASE))
        .header("User-Agent", BROWSER_UA)
        .header("Origin", ONEFORALL_BASE)
        .header("Referer", format!("{}/youtube-to-mp3", ONEFORALL_BASE))
        .json(&json!({ "url": target_url }))
        .send()
        .await?;

    let cookie_header = collect_cookies(prev_resp.headers());
    if !prev_resp.status().is_success() {
        return Err(BotError::Download(format!(
            "OneForAll preview failed with {}",
            prev_resp.status()
        )));
    }
    let prev: Value = prev_resp.json().await?;
    let uuid = prev
        .get("uuid")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| BotError::Download("OneForAll preview missing uuid".into()))?
        .to_string();

    // Connect Engine.IO v4 polling session concurrently before /add
    let sid = connect_socketio(http).await.ok();

    let mut add_req = http
        .post(format!("{}/add", ONEFORALL_BASE))
        .header("User-Agent", BROWSER_UA)
        .header("Origin", ONEFORALL_BASE)
        .header("Referer", format!("{}/youtube-to-mp3", ONEFORALL_BASE))
        .json(&json!({
            "url": target_url,
            "quality": quality,
            "format": "mp3",
            "uuid": uuid,
        }));
    if !cookie_header.is_empty() {
        add_req = add_req.header("Cookie", cookie_header.as_str());
    }
    let add_resp = add_req.send().await?;
    if !add_resp.status().is_success() {
        return Err(BotError::Download(format!(
            "OneForAll add failed with {}",
            add_resp.status()
        )));
    }
    let add_v: Value = add_resp.json().await?;
    if add_v.get("status").and_then(Value::as_str) != Some("ok") {
        return Err(BotError::Download("OneForAll add status not ok".into()));
    }

    let sid = match sid {
        Some(s) => s,
        None => connect_socketio(http).await?,
    };

    emit_socketio(http, &sid, &format!("42[\"resync\",null]\x1e42[\"subscribe\",{{\"uuid\":\"{}\"}}]", uuid)).await?;

    let filename = poll_socketio_completion(http, &sid, &uuid, Duration::from_secs(25)).await?;
    let trimmed = filename
        .trim_start_matches('/')
        .trim_start_matches("audio_download/")
        .trim_start_matches("download/");

    for prefix in ["audio_download", "download"] {
        let dl_url = format!(
            "{}/{}/{}",
            ONEFORALL_BASE,
            prefix,
            url_encode(trimmed).replace("%2F", "/")
        );
        let mut req = http
            .get(&dl_url)
            .header("User-Agent", BROWSER_UA)
            .header("Origin", ONEFORALL_BASE)
            .header("Referer", format!("{}/youtube-to-mp3", ONEFORALL_BASE));
        if !cookie_header.is_empty() {
            req = req.header("Cookie", cookie_header.as_str());
        }
        if let Ok(resp) = req.send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    if looks_like_mp3(&bytes) || bytes.len() >= 16_384 {
                        return Ok(bytes.to_vec());
                    }
                }
            }
        }
    }

    Err(BotError::Download("OneForAll fetch audio failed".into()))
}

async fn connect_socketio(http: &Client) -> Result<String, BotError> {
    let resp = http
        .get(format!("{}/socket.io/?EIO=4&transport=polling", ONEFORALL_BASE))
        .header("User-Agent", BROWSER_UA)
        .header("Origin", ONEFORALL_BASE)
        .send()
        .await?;
    let body = resp.text().await?;
    let idx = body
        .find('{')
        .ok_or_else(|| BotError::Download("Invalid Socket.IO handshake".into()))?;
    let v: Value = serde_json::from_str(&body[idx..])?;
    let sid = v
        .get("sid")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| BotError::Download("Socket.IO handshake missing sid".into()))?
        .to_string();
    let _ = emit_socketio(http, &sid, "40").await;
    Ok(sid)
}

async fn emit_socketio(http: &Client, sid: &str, packet: &str) -> Result<(), BotError> {
    let _ = http
        .post(format!(
            "{}/socket.io/?EIO=4&transport=polling&sid={}",
            ONEFORALL_BASE, sid
        ))
        .header("User-Agent", BROWSER_UA)
        .header("Origin", ONEFORALL_BASE)
        .header("Content-Type", "text/plain;charset=UTF-8")
        .body(packet.to_string())
        .send()
        .await?;
    Ok(())
}

async fn poll_socketio_completion(
    http: &Client,
    sid: &str,
    target_uuid: &str,
    max_wait: Duration,
) -> Result<String, BotError> {
    let deadline = tokio::time::Instant::now() + max_wait;
    while tokio::time::Instant::now() < deadline {
        if let Ok(resp) = http
            .get(format!(
                "{}/socket.io/?EIO=4&transport=polling&sid={}",
                ONEFORALL_BASE, sid
            ))
            .header("User-Agent", BROWSER_UA)
            .header("Origin", ONEFORALL_BASE)
            .send()
            .await
        {
            if let Ok(body) = resp.text().await {
                if body.trim() == "2" || body.contains("\x1e2") {
                    let _ = emit_socketio(http, sid, "3").await;
                }
                if let Some(res) = parse_socketio_packets(&body, target_uuid) {
                    return res;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    Err(BotError::Download("OneForAll timed out waiting for conversion".into()))
}

pub fn parse_socketio_packets(body: &str, target_uuid: &str) -> Option<Result<String, BotError>> {
    for pkt in body.split('\x1e') {
        let json_arr = match pkt.strip_prefix("42") {
            Some(rest) => rest,
            None => continue,
        };
        let arr: Vec<Value> = serde_json::from_str(json_arr).ok()?;
        if arr.len() < 2 {
            continue;
        }
        let event = arr[0].as_str().unwrap_or("");
        let data = match &arr[1] {
            Value::Object(_) => arr[1].clone(),
            Value::String(s) => match serde_json::from_str::<Value>(s) {
                Ok(v) if v.is_object() => v,
                _ => continue,
            },
            _ => continue,
        };
        if data.get("uuid").and_then(Value::as_str) != Some(target_uuid) {
            continue;
        }
        let status = data.get("status").and_then(Value::as_str).unwrap_or("");
        if event == "completed" || status == "finished" {
            if let Some(f) = data.get("filename").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                return Some(Ok(f.to_string()));
            }
            if let Some(err) = data.get("error").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                return Some(Err(BotError::Download(err.to_string())));
            }
        }
        if status == "error" {
            let err = data.get("error").and_then(Value::as_str).unwrap_or("conversion error");
            return Some(Err(BotError::Download(err.to_string())));
        }
    }
    None
}

pub async fn download_via_spotsaver(
    http: &Client,
    video_id: Option<&str>,
    title: &str,
    artist: &str,
) -> Result<Vec<u8>, BotError> {
    let (vid, candidates) = if let Some(id) = video_id.filter(|s| !s.is_empty()) {
        (id.to_string(), Vec::<String>::new())
    } else {
        let resp = http
            .post(format!("{}/api/get-id/", SPOTSAVER_BASE))
            .header("User-Agent", BROWSER_UA)
            .header("Accept", "application/json")
            .header("Origin", SPOTSAVER_BASE)
            .header("Referer", format!("{}/results/", SPOTSAVER_BASE))
            .json(&json!({ "title": title, "artist": artist }))
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(BotError::Download(format!(
                "Spotsaver get-id returned {}",
                resp.status()
            )));
        }
        let v: Value = resp.json().await?;
        if !v.get("success").and_then(Value::as_bool).unwrap_or(false) {
            return Err(BotError::Download("Spotsaver get-id failed".into()));
        }
        let resolved_id = v
            .get("videoId")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| BotError::Download("Spotsaver returned empty videoId".into()))?
            .to_string();
        let cand = v
            .get("candidateIds")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        (resolved_id, cand)
    };

    let mut dl_url = None;
    for _attempt in 0..3 {
        let resp = http
            .post(format!("{}/api/download/", SPOTSAVER_BASE))
            .header("User-Agent", BROWSER_UA)
            .header("Accept", "application/json")
            .header("Origin", SPOTSAVER_BASE)
            .header("Referer", format!("{}/results/", SPOTSAVER_BASE))
            .json(&json!({
                "videoId": vid,
                "candidateIds": candidates,
                "format": "mp3",
                "title": title,
            }))
            .send()
            .await?;

        if resp.status().as_u16() == 429 {
            return Err(BotError::RateLimited(5));
        }
        if let Ok(v) = resp.json::<Value>().await {
            for k in ["downloadUrl", "url", "fileUrl", "mediaUrl"] {
                if let Some(u) = v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    dl_url = Some(u.to_string());
                    break;
                }
            }
            if dl_url.is_some() {
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    let url = dl_url.ok_or_else(|| BotError::Download("Spotsaver returned no download URL".into()))?;
    let file_resp = http
        .get(&url)
        .header("User-Agent", BROWSER_UA)
        .header("Referer", format!("{}/results/", SPOTSAVER_BASE))
        .send()
        .await?;

    if !file_resp.status().is_success() {
        return Err(BotError::Download(format!(
            "Spotsaver file fetch returned {}",
            file_resp.status()
        )));
    }
    let bytes = file_resp.bytes().await?;
    if !looks_like_mp3(&bytes) && bytes.len() < 32_768 {
        return Err(BotError::Download("Spotsaver returned invalid MP3 payload".into()));
    }
    Ok(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_youtube_ids_cleanly() {
        assert_eq!(
            extract_youtube_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=xyz").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_id("https://youtu.be/dQw4w9WgXcQ?t=4").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_id("https://youtube.com/shorts/abcdefghijk").as_deref(),
            Some("abcdefghijk")
        );
        assert_eq!(extract_youtube_id("https://open.spotify.com/track/123"), None);
    }

    #[test]
    fn parses_socketio_completion_packet() {
        let pkt = r#"242["completed",{"uuid":"u-1","status":"finished","filename":"Dir/song.mp3"}]"#;
        // Simulate \x1e delimiter cleanly
        let framed = pkt.replacen("42", "\x1e42", 1);
        let parsed = parse_socketio_packets(&framed, "u-1").unwrap().unwrap();
        assert_eq!(parsed, "Dir/song.mp3");
    }
}
