use async_trait::async_trait;
use musicbot_common::{BotError, GenreClassifier, GenreTag, TrackInfo};

pub struct GenreEngine;

impl GenreEngine {
    pub fn new() -> Self {
        Self
    }

    fn classify_by_text(text: &str) -> GenreTag {
        let lower = text.to_lowercase();
        let pairs = vec![
            (vec!["pop", "top 40", "mainstream"], GenreTag::Pop),
            (vec!["rock", "alt", "indie rock", "classic rock", "guitar"], GenreTag::Rock),
            (vec!["hip hop", "rap", "trap", "hiphop", "drill"], GenreTag::HipHop),
            (vec!["r&b", "rnb", "soul r&b", "rhythm and blues"], GenreTag::RB),
            (vec!["electronic", "edm", "dance", "club"], GenreTag::Electronic),
            (vec!["house", "deep house", "progressive house", "tech house"], GenreTag::House),
            (vec!["techno", "minimal", "industrial"], GenreTag::Techno),
            (vec!["trance", "progressive trance", "uplifting"], GenreTag::Trance),
            (vec!["dubstep", "brostep", "riddim"], GenreTag::Dubstep),
            (vec!["drum and bass", "dnb", "jungle"], GenreTag::DrumAndBass),
            (vec!["jazz", "swing", "bebop", "smooth jazz", "fusion"], GenreTag::Jazz),
            (vec!["classical", "orchestra", "symphony", "chamber", "baroque"], GenreTag::Classical),
            (vec!["blues", "delta blues", "chicago blues"], GenreTag::Blues),
            (vec!["country", "americana", "bluegrass"], GenreTag::Country),
            (vec!["folk", "singer-songwriter", "indie folk"], GenreTag::Folk),
            (vec!["metal", "heavy metal", "death metal", "black metal"], GenreTag::Metal),
            (vec!["punk", "hardcore", "post-punk"], GenreTag::Punk),
            (vec!["reggae", "ska", "dancehall", "dub"], GenreTag::Reggae),
            (vec!["soul", "motown", "neo soul"], GenreTag::Soul),
            (vec!["funk", "disco", "groove"], GenreTag::Funk),
            (vec!["indie", "indie pop", "indie rock", "alternative"], GenreTag::Indie),
            (vec!["alternative", "alt rock", "grunge"], GenreTag::Alternative),
            (vec!["lo-fi", "lofi", "chillhop", "beats to relax"], GenreTag::LoFi),
            (vec!["ambient", "atmospheric", "drone", "soundscape"], GenreTag::Ambient),
            (vec!["cinematic", "epic", "orchestral", "film score", "soundtrack"], GenreTag::Cinematic),
            (vec!["synthwave", "retrowave", "outrun"], GenreTag::Synthwave),
            (vec!["k-pop", "kpop", "korean pop"], GenreTag::KPop),
            (vec!["j-pop", "jpop", "japanese pop"], GenreTag::JPop),
            (vec!["latin", "latino", "reggaeton", "salsa", "bachata"], GenreTag::Latin),
            (vec!["afrobeat", "afrobeats", "african"], GenreTag::Afrobeat),
            (vec!["reggaeton", "dembow"], GenreTag::Reggaeton),
            (vec!["acoustic", "unplugged", "stripped"], GenreTag::Acoustic),
            (vec!["instrumental", "no vocals"], GenreTag::Instrumental),
            (vec!["soundtrack", "theme", "score"], GenreTag::Soundtrack),
        ];

        for (keywords, genre) in &pairs {
            for kw in keywords {
                if lower.contains(kw) {
                    return genre.clone();
                }
            }
        }

        GenreTag::Other("unclassified".into())
    }
}

#[async_trait]
impl GenreClassifier for GenreEngine {
    async fn classify_track(&self, track: &TrackInfo) -> Result<GenreTag, BotError> {
        let text = format!("{} {} {}", track.title, track.artist, track.genre.as_deref().unwrap_or(""));
        Ok(Self::classify_by_text(&text))
    }

    async fn subgenres(&self, genre: &GenreTag) -> Vec<GenreTag> {
        match genre {
            GenreTag::Rock => vec![
                GenreTag::Other("classic rock".into()),
                GenreTag::Other("progressive rock".into()),
                GenreTag::Other("alternative rock".into()),
            ],
            GenreTag::Electronic => vec![
                GenreTag::House, GenreTag::Techno, GenreTag::Trance,
                GenreTag::Dubstep, GenreTag::DrumAndBass,
            ],
            GenreTag::Jazz => vec![
                GenreTag::Other("bebop".into()),
                GenreTag::Other("smooth jazz".into()),
                GenreTag::Other("fusion".into()),
            ],
            _ => vec![],
        }
    }

    async fn suggest_genre_playlist(&self, _genre: &GenreTag, _limit: u32) -> Result<Vec<TrackInfo>, BotError> {
        Err(BotError::Internal("Use recommendation crate for genre-based playlist suggestions".into()))
    }
}

impl Default for GenreEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_genre_keywords() {
        assert_eq!(GenreEngine::classify_by_text("Deep House Mix"), GenreTag::House);
        assert_eq!(GenreEngine::classify_by_text("Tokyo Jazz Quartet"), GenreTag::Jazz);
    }
}
