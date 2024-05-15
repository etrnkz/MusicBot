use async_trait::async_trait;
use musicbot_common::{
    BotError, EnergyLevel, MoodClassifier, MoodTag, TrackInfo,
};
use tracing::instrument;

pub struct MoodEngine;

impl MoodEngine {
    pub fn new() -> Self {
        Self
    }

    fn analyze_text_for_mood(text: &str) -> (MoodTag, f64) {
        let lower = text.to_lowercase();
        let mut scores: Vec<(MoodTag, f64)> = vec![
            (MoodTag::Chill, 0.0), (MoodTag::Workout, 0.0), (MoodTag::Focus, 0.0),
            (MoodTag::Sleep, 0.0), (MoodTag::Sad, 0.0), (MoodTag::Happy, 0.0),
            (MoodTag::Party, 0.0), (MoodTag::Cinematic, 0.0), (MoodTag::LoFi, 0.0),
            (MoodTag::Jazz, 0.0), (MoodTag::Electronic, 0.0), (MoodTag::Romantic, 0.0),
        ];

        let keywords: Vec<(&str, Vec<&str>, f64)> = vec![
            ("chill", vec!["chill", "relax", "calm", "peaceful", "ambient", "downtempo"], 10.0),
            ("workout", vec!["workout", "gym", "exercise", "energy", "pump", "beast"], 10.0),
            ("focus", vec!["focus", "study", "concentrate", "deep", "productivity"], 10.0),
            ("sleep", vec!["sleep", "dream", "lullaby", "peaceful", "night"], 10.0),
            ("sad", vec!["sad", "melancholy", "cry", "emotional", "heartbreak", "lonely"], 10.0),
            ("happy", vec!["happy", "joy", "upbeat", "cheerful", "positive", "smile"], 10.0),
            ("party", vec!["party", "dance", "club", "festival", "celebration"], 10.0),
            ("cinematic", vec!["cinematic", "epic", "orchestral", "soundtrack", "film"], 10.0),
            ("lofi", vec!["lo-fi", "lofi", "chillhop", "beats", "studying"], 10.0),
            ("jazz", vec!["jazz", "smooth", "lounge", "swing", "bebop"], 10.0),
            ("electronic", vec!["electronic", "techno", "house", "synth", "beat"], 10.0),
            ("romantic", vec!["romantic", "love", "couple", "date", "passion"], 10.0),
        ];

        for (tag_name, kws, weight) in &keywords {
            for kw in kws {
                if lower.contains(kw) {
                    if let Some(entry) = scores.iter_mut().find(|(t, _)| {
                        format!("{t:?}").to_lowercase() == *tag_name
                    }) {
                        entry.1 += weight;
                    }
                }
            }
        }

        let genre_keywords = vec![
            ("lo-fi", vec!["lo-fi", "lofi", "chillhop", "beats"], MoodTag::LoFi, 8.0),
            ("jazz", vec!["jazz", "swing", "bebop", "fusion"], MoodTag::Jazz, 8.0),
            ("electronic", vec!["techno", "house", "dubstep", "trance"], MoodTag::Electronic, 8.0),
            ("ambient", vec!["ambient", "atmospheric", "drone"], MoodTag::Chill, 8.0),
            ("metal", vec!["metal", "heavy", "thrash"], MoodTag::Workout, 5.0),
            ("classical", vec!["classical", "orchestra", "symphony"], MoodTag::Focus, 5.0),
        ];

        for (_name, kws, tag, weight) in &genre_keywords {
            for kw in kws {
                if lower.contains(kw) {
                    if let Some(entry) = scores.iter_mut().find(|(t, _)| {
                        std::mem::discriminant(t) == std::mem::discriminant(tag)
                    }) {
                        entry.1 += weight;
                    }
                }
            }
        }

        scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scores.into_iter().next().unwrap_or((MoodTag::Chill, 0.0))
    }

    #[allow(dead_code)]
    fn tempo_to_energy(bpm: Option<f64>) -> EnergyLevel {
        match bpm {
            Some(b) if b < 70.0 => EnergyLevel::VeryLow,
            Some(b) if b < 90.0 => EnergyLevel::Low,
            Some(b) if b < 120.0 => EnergyLevel::Medium,
            Some(b) if b < 150.0 => EnergyLevel::High,
            Some(_) => EnergyLevel::VeryHigh,
            None => EnergyLevel::Medium,
        }
    }
}

#[async_trait]
impl MoodClassifier for MoodEngine {
    #[instrument(skip(self))]
    async fn classify_track(&self, track: &TrackInfo) -> Result<MoodTag, BotError> {
        let combined = format!("{} {} {:?}", track.title, track.artist, track.genre.as_deref().unwrap_or(""));
        let (mood, _) = Self::analyze_text_for_mood(&combined);
        Ok(mood)
    }

    #[instrument(skip(self))]
    async fn estimate_energy(&self, track: &TrackInfo) -> Result<EnergyLevel, BotError> {
        let combined = format!("{} {} {:?}", track.title, track.artist, track.genre.as_deref().unwrap_or(""));
        let lower = combined.to_lowercase();
        let high_energy = ["workout", "dance", "electronic", "metal", "rock", "party", "upbeat", "dubstep", "techno", "drum"];
        let low_energy = ["ambient", "sleep", "chill", "lofi", "calm", "peaceful", "acoustic", "piano", "classical"];

        let high_count = high_energy.iter().filter(|&k| lower.contains(k)).count();
        let low_count = low_energy.iter().filter(|&k| lower.contains(k)).count();

        if high_count > low_count { Ok(EnergyLevel::High) }
        else if low_count > high_count { Ok(EnergyLevel::Low) }
        else { Ok(EnergyLevel::Medium) }
    }

    #[instrument(skip(self))]
    async fn suggest_mood_playlist(&self, mood: &MoodTag, _limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        Err(BotError::Internal("Use recommendation crate for mood-based playlist suggestions".into()))
    }
}

impl Default for MoodEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyzes_mood_keywords() {
        let (mood, score) = MoodEngine::analyze_text_for_mood("Late Night Lofi Chill Beats");
        assert!(score > 0.0);
        assert!(matches!(mood, MoodTag::Chill | MoodTag::LoFi | MoodTag::LateNight));
    }
}
