use async_trait::async_trait;
use musicbot_common::{
    Atmosphere, BotError, GenreTag, ImageAnalysis, MoodTag, MusicFromImage,
    VisionAnalyzer,
};
use tracing::instrument;

pub struct VisionService;

impl Default for VisionService {
    fn default() -> Self {
        Self::new()
    }
}

impl VisionService {
    pub fn new() -> Self {
        Self
    }

    fn analyze_image_stats(image_data: &[u8]) -> (Vec<String>, f64, &'static str, Vec<String>) {
        if image_data.is_empty() {
            return (vec!["#2C3E50".into()], 0.3, "cool", vec!["minimal".into(), "calm".into()]);
        }

        // Sample RGB triplets across byte payload (skipping file header region on a 3-byte boundary)
        let start = if image_data.len() > 64 { 33 } else { 0 };
        let body = &image_data[start..];
        let step = (body.len() / 300).max(1);
        let mut r_sum: u64 = 0;
        let mut g_sum: u64 = 0;
        let mut b_sum: u64 = 0;
        let mut count: u64 = 0;

        let mut i = 0usize;
        while i + 2 < body.len() {
            r_sum += body[i] as u64;
            g_sum += body[i + 1] as u64;
            b_sum += body[i + 2] as u64;
            count += 1;
            i += 3 * step;
        }
        if count == 0 {
            let v = body.first().copied().unwrap_or(128) as u64;
            r_sum = v;
            g_sum = v;
            b_sum = v;
            count = 1;
        }

        let avg_r = (r_sum / count) as u8;
        let avg_g = (g_sum / count) as u8;
        let avg_b = (b_sum / count) as u8;
        let brightness = ((0.299 * avg_r as f64) + (0.587 * avg_g as f64) + (0.114 * avg_b as f64)) / 255.0;

        let temp = if avg_r > avg_b.saturating_add(16) {
            "warm"
        } else if avg_b > avg_r.saturating_add(16) {
            "cool"
        } else {
            "neutral"
        };

        let mut palette = vec![format!("#{:02X}{:02X}{:02X}", avg_r, avg_g, avg_b)];
        if brightness < 0.38 {
            palette.push("#2C3E50".into());
        } else if brightness > 0.72 {
            palette.push("#F39C12".into());
        }
        match temp {
            "warm" => palette.push("#E74C3C".into()),
            "cool" => palette.push("#3498DB".into()),
            _ => palette.push("#1ABC9C".into()),
        }

        let mut tags = vec![temp.to_string()];
        tags.push(if brightness > 0.6 { "bright" } else if brightness < 0.35 { "dark" } else { "balanced" }.to_string());
        tags.push("visual".into());
        (palette, brightness, temp, tags)
    }

    fn classify_atmosphere(colors: &[String], brightness: f64, temp: &str) -> (Vec<MoodTag>, Vec<Atmosphere>, Vec<GenreTag>) {
        let has_warm = temp == "warm" || colors.iter().any(|c| matches!(c.as_str(), "#E74C3C" | "#F39C12"));
        let has_cool = temp == "cool" || colors.iter().any(|c| matches!(c.as_str(), "#3498DB" | "#2C3E50"));
        let has_dark = brightness < 0.38;
        let has_bright = brightness > 0.68;

        let mut moods = vec![];
        let mut atmospheres = vec![];
        let mut genres = vec![];

        if has_dark {
            moods.push(MoodTag::Cinematic);
            atmospheres.push(Atmosphere::Dark);
            genres.push(GenreTag::Electronic);
        }
        if has_warm {
            moods.push(MoodTag::Happy);
            atmospheres.push(Atmosphere::Romantic);
            genres.push(GenreTag::Pop);
        }
        if has_cool {
            moods.push(MoodTag::Chill);
            atmospheres.push(Atmosphere::Ambient);
            genres.push(GenreTag::Ambient);
        }
        if has_bright {
            moods.push(MoodTag::Party);
            atmospheres.push(Atmosphere::Energetic);
            genres.push(GenreTag::Pop);
        }

        if moods.is_empty() { moods.push(MoodTag::Chill); }
        if atmospheres.is_empty() { atmospheres.push(Atmosphere::Chill); }
        if genres.is_empty() { genres.push(GenreTag::Pop); }

        (moods, atmospheres, genres)
    }
}

#[async_trait]
impl VisionAnalyzer for VisionService {
    #[instrument(skip(self))]
    async fn analyze_image(&self, image_data: &[u8]) -> Result<ImageAnalysis, BotError> {
        let (colors, brightness, temp, tags) = Self::analyze_image_stats(image_data);
        Ok(ImageAnalysis {
            dominant_colors: colors,
            detected_scene: Some(format!("{temp} visual scene")),
            overall_brightness: brightness,
            color_temperature: temp.into(),
            aesthetic_tags: tags,
        })
    }

    #[instrument(skip(self))]
    async fn music_from_image(&self, image_data: &[u8], _limit: u32) -> Result<MusicFromImage, BotError> {
        let analysis = self.analyze_image(image_data).await?;
        let (moods, atmospheres, genres) = Self::classify_atmosphere(
            &analysis.dominant_colors,
            analysis.overall_brightness,
            &analysis.color_temperature,
        );
        Ok(MusicFromImage {
            analysis,
            suggested_moods: moods,
            suggested_atmospheres: atmospheres,
            suggested_genres: genres,
            recommended_tracks: vec![],
        })
    }

    #[instrument(skip(self))]
    async fn detect_scene(&self, image_data: &[u8]) -> Result<String, BotError> {
        let (_, brightness, temp, _) = Self::analyze_image_stats(image_data);
        Ok(format!("{} {} scene", if brightness > 0.6 { "bright" } else if brightness < 0.35 { "moody" } else { "balanced" }, temp))
    }

    #[instrument(skip(self))]
    async fn extract_colors(&self, image_data: &[u8]) -> Result<Vec<String>, BotError> {
        Ok(Self::analyze_image_stats(image_data).0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_warm_bright_and_dark_cool_payloads() {
        let warm: Vec<u8> = [240u8, 180, 40].repeat(400);
        let dark: Vec<u8> = [20u8, 30, 90].repeat(400);
        let (w_colors, w_bright, w_temp, _) = VisionService::analyze_image_stats(&warm);
        let (d_colors, d_bright, d_temp, _) = VisionService::analyze_image_stats(&dark);
        assert_eq!(w_temp, "warm");
        assert_eq!(d_temp, "cool");
        assert!(w_bright > d_bright);
        let (w_moods, _, _) = VisionService::classify_atmosphere(&w_colors, w_bright, w_temp);
        let (d_moods, _, _) = VisionService::classify_atmosphere(&d_colors, d_bright, d_temp);
        assert!(w_moods.iter().any(|m| matches!(m, MoodTag::Happy | MoodTag::Party)));
        assert!(d_moods.iter().any(|m| matches!(m, MoodTag::Chill | MoodTag::Cinematic)));
        let (empty_colors, _, empty_temp, _) = VisionService::analyze_image_stats(&[]);
        assert!(!empty_colors.is_empty());
        assert_eq!(empty_temp, "cool");
    }
}
