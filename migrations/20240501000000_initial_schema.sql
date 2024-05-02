CREATE EXTENSION IF NOT EXISTS "uuid-ossp";

CREATE TYPE media_source_type AS ENUM (
    'audio', 'voice', 'video', 'url'
);

CREATE TYPE recognition_status AS ENUM (
    'pending', 'processing', 'completed', 'failed'
);

CREATE TYPE download_status AS ENUM (
    'queued', 'downloading', 'completed', 'failed', 'expired'
);

CREATE TABLE users (
    id BIGINT PRIMARY KEY,
    username TEXT,
    first_name TEXT NOT NULL DEFAULT '',
    last_name TEXT,
    language_code TEXT DEFAULT 'en',
    is_premium BOOLEAN DEFAULT FALSE,
    is_banned BOOLEAN DEFAULT FALSE,
    total_recognitions BIGINT NOT NULL DEFAULT 0,
    total_downloads BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE recognition_history (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    media_source media_source_type NOT NULL,
    source_identifier TEXT,
    status recognition_status NOT NULL DEFAULT 'pending',
    title TEXT,
    artist TEXT,
    album TEXT,
    genre TEXT,
    label TEXT,
    release_date TEXT,
    duration_seconds DOUBLE PRECISION,
    cover_art_url TEXT,
    shazam_url TEXT,
    spotify_url TEXT,
    apple_music_url TEXT,
    youtube_url TEXT,
    deezer_url TEXT,
    confidence DOUBLE PRECISION,
    fingerprint_hash TEXT,
    raw_response JSONB,
    error_message TEXT,
    processing_time_ms INTEGER,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE download_history (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    recognition_id UUID REFERENCES recognition_history(id) ON DELETE SET NULL,
    track_title TEXT NOT NULL,
    track_artist TEXT,
    file_format TEXT NOT NULL DEFAULT 'mp3',
    file_size_bytes BIGINT,
    file_path TEXT,
    status download_status NOT NULL DEFAULT 'queued',
    error_message TEXT,
    is_album BOOLEAN DEFAULT FALSE,
    album_title TEXT,
    zip_path TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL DEFAULT NOW() + INTERVAL '24 hours'
);

CREATE TABLE user_preferences (
    user_id BIGINT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    audio_format TEXT NOT NULL DEFAULT 'mp3',
    audio_quality TEXT NOT NULL DEFAULT 'high',
    auto_download BOOLEAN DEFAULT FALSE,
    send_cover_art BOOLEAN DEFAULT TRUE,
    preferred_metadata_source TEXT DEFAULT 'spotify',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_recognition_user_id ON recognition_history(user_id);
CREATE INDEX idx_recognition_created_at ON recognition_history(created_at DESC);
CREATE INDEX idx_recognition_fingerprint ON recognition_history(fingerprint_hash);
CREATE INDEX idx_download_user_id ON download_history(user_id);
CREATE INDEX idx_download_expires ON download_history(expires_at) WHERE status = 'completed';
