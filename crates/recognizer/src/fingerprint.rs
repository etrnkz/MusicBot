use sha2::{Digest, Sha256};

use musicbot_common::BotError;

use crate::shazam_algo::{decode_wav_16k_mono, SignatureGenerator};
use crate::signature::AudioSignature;

const TARGET_SAMPLE_RATE: u32 = 16000;

pub struct Fingerprinter {
    sample_seconds: u32,
}

pub struct Fingerprint {
    pub hash: String,
    pub data: Vec<u8>,
}

impl Fingerprinter {
    pub fn new(sample_seconds: u32) -> Self {
        Self {
            sample_seconds: sample_seconds.max(1),
        }
    }

    /// Generate a Shazam acoustic fingerprint + SHA-256 cache key from WAV or raw s16le 16kHz PCM.
    pub fn generate_fingerprint(&self, audio_data: &[u8]) -> Result<Fingerprint, BotError> {
        if audio_data.is_empty() {
            return Err(BotError::AudioProcessing("Empty audio buffer".into()));
        }

        let mut samples = if audio_data.len() >= 44
            && &audio_data[0..4] == b"RIFF"
            && &audio_data[8..12] == b"WAVE"
        {
            decode_wav_16k_mono(audio_data)?
        } else {
            audio_data
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]))
                .collect()
        };

        let max_samples = (self.sample_seconds as usize) * (TARGET_SAMPLE_RATE as usize);
        if samples.len() > max_samples {
            samples.truncate(max_samples);
        }

        let mut gen = SignatureGenerator::new();
        gen.feed_input(&samples);
        let sig = gen.get_next_signature().ok_or_else(|| {
            BotError::AudioProcessing("Audio clip too short to fingerprint".into())
        })?;

        let raw = sig.encode_to_binary();
        let hash = hex::encode(Sha256::digest(&raw));

        Ok(Fingerprint { hash, data: raw })
    }

    pub fn generate_uri_signature(&self, samples: &[i16]) -> Option<AudioSignature> {
        let mut gen = SignatureGenerator::new();
        let max_samples = (self.sample_seconds as usize) * (TARGET_SAMPLE_RATE as usize);
        let clipped = if samples.len() > max_samples {
            &samples[..max_samples]
        } else {
            samples
        };
        gen.feed_input(clipped);
        gen.get_next_signature()
            .map(|sig| AudioSignature::from_decoded(&sig))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shazam_algo::decode_wav_16k_mono;
    use std::f64::consts::PI;

    #[test]
    fn fingerprinter_produces_deterministic_hash() {
        let samples: Vec<i16> = (0..(16000 * 3))
            .map(|i| {
                let t = i as f64 / 16000.0;
                (12000.0 * (2.0 * PI * 440.0 * t).sin()
                    + 7000.0 * (2.0 * PI * 1320.0 * t).sin()) as i16
            })
            .collect();

        let mut pcm_bytes = Vec::with_capacity(samples.len() * 2);
        for s in &samples {
            pcm_bytes.extend_from_slice(&s.to_le_bytes());
        }

        let fp = Fingerprinter::new(12);
        let a = fp.generate_fingerprint(&pcm_bytes).unwrap();
        let b = fp.generate_fingerprint(&pcm_bytes).unwrap();
        assert_eq!(a.hash, b.hash);
        assert!(!a.data.is_empty());

        let wav = crate::shazam_algo::build_test_wav(&samples, 16000);
        assert_eq!(decode_wav_16k_mono(&wav).unwrap().len(), samples.len());
    }
}
