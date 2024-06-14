## MusicBot

Telegram music recognition, search, and download bot written in Rust with Teloxide, Postgres, Redis, FFmpeg, and yt-dlp.

Includes 16 kHz PCM Shazam fingerprinting, Deezer/iTunes search, URL resolution (YouTube, TikTok, Spotify, Apple Music, Deezer), audio downloads, lyrics, and a background worker crate.

### Run

```bash
cp .env.example .env
cargo run -p musicbot-bot
cargo run -p musicbot-worker
```

Needs `BOT_TOKEN`, `DATABASE_URL`, `REDIS_URL`, `ffmpeg`, and `yt-dlp`.

### Check & Test

```bash
cargo check --workspace
cargo test --workspace
```
