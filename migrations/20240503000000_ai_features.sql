-- AI-Powered Music Companion: Song Memories, Audio Aura, Assistant History

CREATE TABLE IF NOT EXISTS song_memories (
    id TEXT PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    track_id TEXT NOT NULL,
    emotion TEXT NOT NULL,
    location TEXT,
    moment TEXT NOT NULL,
    tags JSONB DEFAULT '[]'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_song_memories_user_id ON song_memories(user_id);
CREATE INDEX idx_song_memories_emotion ON song_memories(emotion);
CREATE INDEX idx_song_memories_tags ON song_memories USING gin(tags);

CREATE TABLE IF NOT EXISTS assistant_conversations (
    id TEXT PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    persona TEXT NOT NULL DEFAULT 'NeonDJ',
    messages JSONB DEFAULT '[]'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_assistant_conversations_user_id ON assistant_conversations(user_id);

CREATE TABLE IF NOT EXISTS user_audio_aura (
    user_id BIGINT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    personality TEXT NOT NULL DEFAULT 'EclecticExplorer',
    mood_heatmap JSONB DEFAULT '{}'::jsonb,
    total_listens BIGINT NOT NULL DEFAULT 0,
    energy_preference TEXT NOT NULL DEFAULT 'Medium',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS vibe_sessions (
    id TEXT PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    seed_track_id TEXT,
    current_position INTEGER NOT NULL DEFAULT 0,
    tracks JSONB DEFAULT '[]'::jsonb,
    atmosphere TEXT,
    is_active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_vibe_sessions_user_id ON vibe_sessions(user_id);

CREATE TABLE IF NOT EXISTS user_image_analyses (
    id TEXT PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    image_hash TEXT,
    dominant_colors JSONB DEFAULT '[]'::jsonb,
    detected_scene TEXT,
    suggested_moods JSONB DEFAULT '[]'::jsonb,
    suggested_genres JSONB DEFAULT '[]'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_user_image_analyses_user_id ON user_image_analyses(user_id);
