use async_trait::async_trait;
use dashmap::DashMap;
use musicbot_common::{
    AIAssistant, AssistantPersona, BotError, MoodTag, RecommendationEngine,
    TrackInfo,
};
use musicbot_database::Database;
use musicbot_recommendation::RecommendationService;
use tracing::instrument;

pub struct AssistantEngine {
    #[allow(dead_code)]
    db: Database,
    recommendations: RecommendationService,
    personas: DashMap<i64, AssistantPersona>,
    conversation_history: DashMap<i64, Vec<String>>,
}

impl AssistantEngine {
    pub fn new(db: Database, recommendations: RecommendationService) -> Self {
        Self {
            db,
            recommendations,
            personas: DashMap::new(),
            conversation_history: DashMap::new(),
        }
    }
}

#[async_trait]
impl AIAssistant for AssistantEngine {
    #[instrument(skip(self))]
    async fn chat(&self, user_id: i64, message: &str) -> Result<String, BotError> {
        let lower = message.to_lowercase();
        let persona = self.personas.get(&user_id).map(|p| p.clone()).unwrap_or(AssistantPersona::NeonDJ);
        let persona_name = persona.name();

        let mut history = self.conversation_history.entry(user_id).or_default();
        history.push(format!("User: {message}"));
        if history.len() > 20 { history.remove(0); }

        let response = if lower.contains("recommend") || lower.contains("suggest") || lower.contains("give me") {
            let tracks = self.recommendations_for_query(user_id, message, 5).await?;
            if tracks.is_empty() {
                format!("*{persona_name}* 🤖\n\nHmm, I couldn't find anything matching that. Try being more specific about the vibe, genre, or mood you're feeling!")
            } else {
                let track_list: Vec<String> = tracks.iter().enumerate().map(|(i, t)| {
                    format!("{}. *{}* by {} — {}", i+1, t.title, t.artist, t.album.as_deref().unwrap_or("Unknown"))
                }).collect();
                format!("*{persona_name}* 🤖\n\nHere's what I found for you:\n\n{}", track_list.join("\n"))
            }
        } else if lower.contains("persona") || lower.contains("change") || lower.contains("switch") {
            let available: Vec<String> = AssistantPersona::all().iter().map(|p| p.name().to_string()).collect();
            format!("*{persona_name}* 🤖\n\nCurrent persona: {persona_name}\n\nAvailable personas:\n{}\n\nUse /persona <name> to switch!", available.join("\n"))
        } else if lower.contains("hello") || lower.contains("hi ") || lower.contains("hey") {
            format!("*{persona_name}* 🤖\n\nHey there! 🎵 I'm your AI music assistant. Tell me what you're feeling — a mood, a genre, an artist, or just ask me to recommend something!")
        } else if lower.contains("vibe") || lower.contains("mood") {
            format!("*{persona_name}* 🤖\n\nI feel you! Try telling me a mood (chill, sad, euphoric, dark, romantic, cyberpunk, energetic) and I'll curate the perfect playlist for your vibe! 🎧")
        } else {
            format!("*{persona_name}* 🤖\n\nI hear you! Try:\n- \"Recommend me some chill synthwave\"\n- \"Give me sad anime vibes\"\n- \"Suggest energetic workout music\"\n- \"What's trending on TikTok?\"\n- \"/persona Neon DJ\" to change my style!")
        };

        history.push(format!("Assistant: {response}"));
        Ok(response)
    }

    #[instrument(skip(self))]
    async fn recommend_for_query(&self, user_id: i64, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        self.recommendations_for_query(user_id, query, limit).await
    }

    #[instrument(skip(self))]
    async fn set_persona(&self, user_id: i64, persona: &AssistantPersona) -> Result<(), BotError> {
        self.personas.insert(user_id, persona.clone());
        Ok(())
    }

    #[instrument(skip(self))]
    async fn get_persona(&self, user_id: i64) -> Result<AssistantPersona, BotError> {
        Ok(self.personas.get(&user_id).map(|p| p.clone()).unwrap_or(AssistantPersona::NeonDJ))
    }

    #[instrument(skip(self))]
    async fn generate_playlist_name(&self, _tracks: &[TrackInfo], vibe: &str) -> Result<String, BotError> {
        let names = [format!("Neon {vibe} Memories"),
            format!("{vibe} Drift"),
            format!("Static Heartbeats: {vibe}"),
            format!("{vibe} Waves"),
            format!("Digital {vibe}"),
            format!("{vibe} Atmosphere"),
            format!("Electric {vibe}"),
            format!("{vibe} Dreams")];
        use rand::seq::SliceRandom;
        Ok(names.choose(&mut rand::thread_rng()).cloned().unwrap_or_else(|| format!("{vibe} Mix")))
    }

    #[instrument(skip(self))]
    async fn describe_track(&self, track: &TrackInfo) -> Result<String, BotError> {
        let energy = track.genre.as_deref().map(|g| {
            let lower = g.to_lowercase();
            if lower.contains("dance") || lower.contains("electronic") || lower.contains("rock") { "high energy" }
            else if lower.contains("ambient") || lower.contains("chill") || lower.contains("classical") { "chill" }
            else { "medium energy" }
        }).unwrap_or("medium energy");
        let vibe = track.genre.as_deref().unwrap_or("unknown genre");
        Ok(format!("🎵 *{title}* by *{artist}*\n📀 {album}\n🎼 Genre: {genre}\n⚡ Energy: {energy}\n\n{title} is a {energy} track in the {vibe} space.", 
            title = track.title, artist = track.artist, album = track.album.as_deref().unwrap_or("Unknown"),
            genre = vibe, energy = energy, vibe = vibe))
    }
}

impl AssistantEngine {
    async fn recommendations_for_query(&self, _user_id: i64, query: &str, limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        let lower = query.to_lowercase();
        let mood = if lower.contains("chill") || lower.contains("lo-fi") || lower.contains("lofi") || lower.contains("ambient") {
            Some(MoodTag::Chill)
        } else if lower.contains("sad") || lower.contains("melancholy") || lower.contains("cry") || lower.contains("rain") {
            Some(MoodTag::Sad)
        } else if lower.contains("workout") || lower.contains("gym") || lower.contains("energy") || lower.contains("phonk") {
            Some(MoodTag::Workout)
        } else if lower.contains("focus") || lower.contains("study") || lower.contains("concentrate") {
            Some(MoodTag::Focus)
        } else if lower.contains("party") || lower.contains("dance") || lower.contains("club") {
            Some(MoodTag::Party)
        } else if lower.contains("happy") || lower.contains("upbeat") || lower.contains("cheerful") {
            Some(MoodTag::Happy)
        } else if lower.contains("sleep") || lower.contains("relax") || lower.contains("calm") {
            Some(MoodTag::Sleep)
        } else if lower.contains("romantic") || lower.contains("love") || lower.contains("date") {
            Some(MoodTag::Romantic)
        } else if lower.contains("cinematic") || lower.contains("epic") || lower.contains("orchestra") {
            Some(MoodTag::Cinematic)
        } else if lower.contains("anime") || lower.contains("ost") || lower.contains("japanese")
            || lower.contains("synthwave") || lower.contains("cyberpunk") || lower.contains("night") || lower.contains("neon") {
            Some(MoodTag::Electronic)
        } else {
            None
        };

        if let Some(m) = mood {
            let recs = self.recommendations.recommend_from_mood(&m, limit).await?;
            Ok(recs.into_iter().map(|r| r.track).collect())
        } else {
            Ok(vec![])
        }
    }
}
