-- Extended features: playlists, lyrics, user preferences, recommendations

CREATE TABLE IF NOT EXISTS playlists (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT,
    cover_art_url TEXT,
    is_public BOOLEAN DEFAULT FALSE,
    track_count INTEGER NOT NULL DEFAULT 0,
    total_duration_seconds DOUBLE PRECISION DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(user_id, name)
);

CREATE TABLE IF NOT EXISTS playlist_tracks (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    playlist_id UUID NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    recognition_id UUID REFERENCES recognition_history(id) ON DELETE SET NULL,
    track_title TEXT NOT NULL,
    track_artist TEXT,
    track_album TEXT,
    track_duration_seconds DOUBLE PRECISION,
    cover_art_url TEXT,
    spotify_url TEXT,
    youtube_url TEXT,
    position INTEGER NOT NULL,
    added_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(playlist_id, position)
);

CREATE TABLE IF NOT EXISTS lyrics (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    track_title TEXT NOT NULL,
    track_artist TEXT,
    source TEXT NOT NULL DEFAULT 'genius',
    plain_lyrics TEXT,
    synced_lyrics JSONB,
    translated_lyrics JSONB,
    language TEXT DEFAULT 'en',
    is_instrumental BOOLEAN DEFAULT FALSE,
    is_explicit BOOLEAN DEFAULT FALSE,
    spotify_track_id TEXT,
    musicbrainz_recording_id TEXT,
    last_fetched_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(track_title, track_artist, source)
);

CREATE TABLE IF NOT EXISTS user_languages (
    user_id BIGINT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    bot_language TEXT NOT NULL DEFAULT 'en',
    preferred_lyrics_language TEXT DEFAULT 'en',
    content_language_filter TEXT[] DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS extended_preferences (
    user_id BIGINT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    preferred_recommendation_style TEXT DEFAULT 'balanced',
    explicit_content_filter BOOLEAN DEFAULT TRUE,
    recommendation_mood TEXT,
    favorite_genres TEXT[] DEFAULT '{}',
    recently_played_genres JSONB DEFAULT '[]',
    listening_energy_level TEXT DEFAULT 'medium',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS user_moods (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    mood_tag TEXT NOT NULL,
    weight DOUBLE PRECISION DEFAULT 1.0,
    context TEXT,
    last_used_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(user_id, mood_tag, context)
);

CREATE TABLE IF NOT EXISTS recommendation_cache (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    seed_track TEXT NOT NULL,
    recommendations JSONB NOT NULL,
    context TEXT,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS user_listening_history (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    recognition_id UUID REFERENCES recognition_history(id) ON DELETE SET NULL,
    track_title TEXT NOT NULL,
    track_artist TEXT,
    genre TEXT,
    mood_tag TEXT,
    energy_level TEXT,
    listened_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_playlists_user_id ON playlists(user_id);
CREATE INDEX idx_playlist_tracks_playlist_id ON playlist_tracks(playlist_id);
CREATE INDEX idx_lyrics_track ON lyrics(track_title, track_artist);
CREATE INDEX idx_lyrics_spotify ON lyrics(spotify_track_id);
CREATE INDEX idx_user_moods_user ON user_moods(user_id);
CREATE INDEX idx_user_listening_history_user ON user_listening_history(user_id);
CREATE INDEX idx_user_listening_history_time ON user_listening_history(listened_at DESC);
CREATE INDEX idx_recommendation_cache_user ON recommendation_cache(user_id, seed_track);
