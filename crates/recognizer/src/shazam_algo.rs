use std::f64::consts::PI;
use std::time::Duration;

use musicbot_common::BotError;
use tokio::process::Command;
use uuid::Uuid;

use crate::signature::{DecodedSignature, FrequencyBand, FrequencyPeak};

const FFT_SIZE: usize = 2048;
const CHUNK_SIZE: usize = 128;
const RING_SIZE: usize = 256;
const NUM_BINS: usize = FFT_SIZE / 2 + 1;
const MAX_TIME_SECONDS: f64 = 3.1;
const MAX_PEAKS: usize = 255;

pub struct SignatureGenerator {
    input_pending_processing: Vec<i16>,
    samples_processed: usize,
    ring_buffer_of_samples: Vec<i16>,
    ring_pos: usize,
    fft_outputs: Vec<Vec<f64>>,
    fft_pos: usize,
    fft_written: usize,
    spread_fft_output: Vec<Vec<f64>>,
    spread_pos: usize,
    spread_written: usize,
    hanning: Vec<f64>,
    pub next_signature: DecodedSignature,
}

impl SignatureGenerator {
    pub fn new() -> Self {
        let hanning = (0..FFT_SIZE)
            .map(|i| 0.5 * (1.0 - (2.0 * PI * (i + 1) as f64 / (FFT_SIZE + 1) as f64).cos()))
            .collect();

        Self {
            input_pending_processing: Vec::new(),
            samples_processed: 0,
            ring_buffer_of_samples: vec![0; FFT_SIZE],
            ring_pos: 0,
            fft_outputs: vec![vec![0.0; NUM_BINS]; RING_SIZE],
            fft_pos: 0,
            fft_written: 0,
            spread_fft_output: vec![vec![0.0; NUM_BINS]; RING_SIZE],
            spread_pos: 0,
            spread_written: 0,
            hanning,
            next_signature: DecodedSignature::new(16000),
        }
    }

    pub fn feed_input(&mut self, samples: &[i16]) {
        self.input_pending_processing.extend_from_slice(samples);
    }

    pub fn get_next_signature(&mut self) -> Option<DecodedSignature> {
        if self.input_pending_processing.len().saturating_sub(self.samples_processed) < CHUNK_SIZE {
            return None;
        }

        while self.input_pending_processing.len() - self.samples_processed >= CHUNK_SIZE
            && ((self.next_signature.number_samples as f64
                / self.next_signature.sample_rate_hz as f64)
                < MAX_TIME_SECONDS
                || self.next_signature.peak_count() < MAX_PEAKS)
        {
            let start = self.samples_processed;
            let end = start + CHUNK_SIZE;
            self.process_chunk(start, end);
            self.samples_processed = end;
        }

        Some(self.next_signature.clone())
    }

    fn process_chunk(&mut self, start: usize, end: usize) {
        self.next_signature.number_samples += (end - start) as u32;
        for idx in start..end {
            self.ring_buffer_of_samples[self.ring_pos] = self.input_pending_processing[idx];
            self.ring_pos = (self.ring_pos + 1) % FFT_SIZE;
        }

        let mut windowed = [0.0f64; FFT_SIZE];
        for i in 0..FFT_SIZE {
            let sample = self.ring_buffer_of_samples[(self.ring_pos + i) % FFT_SIZE] as f64;
            windowed[i] = sample * self.hanning[i];
        }

        let power = rfft_power_1025(&windowed);
        self.fft_outputs[self.fft_pos] = power;
        self.fft_pos = (self.fft_pos + 1) % RING_SIZE;
        self.fft_written += 1;

        self.do_peak_spreading();
        if self.spread_written >= 46 {
            self.do_peak_recognition();
        }
    }

    fn do_peak_spreading(&mut self) {
        let last_idx = (self.fft_pos + RING_SIZE - 1) % RING_SIZE;
        let last_fft = &self.fft_outputs[last_idx];
        let mut origin_spread = last_fft.clone();

        for k in 0..(NUM_BINS - 3) {
            origin_spread[k] = last_fft[k].max(last_fft[k + 1]).max(last_fft[k + 2]);
        }

        let i1 = (self.spread_pos + RING_SIZE - 1) % RING_SIZE;
        let i2 = (self.spread_pos + RING_SIZE - 3) % RING_SIZE;
        let i3 = (self.spread_pos + RING_SIZE - 6) % RING_SIZE;

        for k in 0..NUM_BINS {
            let v1 = origin_spread[k].max(self.spread_fft_output[i1][k]);
            let v2 = v1.max(self.spread_fft_output[i2][k]);
            let v3 = v2.max(self.spread_fft_output[i3][k]);
            self.spread_fft_output[i1][k] = v1;
            self.spread_fft_output[i2][k] = v2;
            self.spread_fft_output[i3][k] = v3;
        }

        self.spread_fft_output[self.spread_pos] = origin_spread;
        self.spread_pos = (self.spread_pos + 1) % RING_SIZE;
        self.spread_written += 1;
    }

    fn do_peak_recognition(&mut self) {
        let fft_46_idx = (self.fft_pos + RING_SIZE - 46) % RING_SIZE;
        let spread_49_idx = (self.spread_pos + RING_SIZE - 49) % RING_SIZE;
        let fft_minus_46 = &self.fft_outputs[fft_46_idx];
        let fft_minus_49 = &self.spread_fft_output[spread_49_idx];

        let neighbor_offsets: [isize; 8] = [-10, -7, -4, -3, 1, 2, 5, 8];
        let mut other_offsets: Vec<isize> = vec![-53, -45];
        for o in (165..=200).step_by(7) {
            other_offsets.push(o);
        }
        for o in (214..=249).step_by(7) {
            other_offsets.push(o);
        }

        for bin in 10..1015 {
            let center = fft_minus_46[bin];
            if center < (1.0 / 64.0) || center < fft_minus_49[bin - 1] {
                continue;
            }

            let mut max_neighbor = 0.0f64;
            for &off in &neighbor_offsets {
                let nb = (bin as isize + off) as usize;
                if fft_minus_49[nb] > max_neighbor {
                    max_neighbor = fft_minus_49[nb];
                }
            }
            if center <= max_neighbor {
                continue;
            }

            let mut max_other = max_neighbor;
            for &off in &other_offsets {
                let ridx = ((self.spread_pos as isize + off).rem_euclid(RING_SIZE as isize)) as usize;
                let v = self.spread_fft_output[ridx][bin - 1];
                if v > max_other {
                    max_other = v;
                }
            }
            if center <= max_other {
                continue;
            }

            let fft_number = (self.spread_written - 46) as u32;
            let mag = center.max(1.0 / 64.0).ln() * 1477.3 + 6144.0;
            let mag_before = fft_minus_46[bin - 1].max(1.0 / 64.0).ln() * 1477.3 + 6144.0;
            let mag_after = fft_minus_46[bin + 1].max(1.0 / 64.0).ln() * 1477.3 + 6144.0;

            let peak_var1 = mag * 2.0 - mag_before - mag_after;
            if peak_var1 <= 0.0 {
                continue;
            }
            let peak_var2 = (mag_after - mag_before) * 32.0 / peak_var1;
            let corrected_bin = (bin as f64) * 64.0 + peak_var2;
            let freq_hz = corrected_bin * (16000.0 / 2.0 / 1024.0 / 64.0);

            let band = if freq_hz > 250.0 && freq_hz < 520.0 {
                FrequencyBand::Hz250_520
            } else if freq_hz >= 520.0 && freq_hz < 1450.0 {
                FrequencyBand::Hz520_1450
            } else if freq_hz >= 1450.0 && freq_hz < 3500.0 {
                FrequencyBand::Hz1450_3500
            } else if (3500.0..=5500.0).contains(&freq_hz) {
                FrequencyBand::Hz3500_5500
            } else {
                continue;
            };

            let mag_u16 = mag.clamp(0.0, u16::MAX as f64) as u16;
            let bin_u16 = corrected_bin.clamp(0.0, u16::MAX as f64) as u16;

            self.next_signature
                .frequency_band_to_sound_peaks
                .entry(band)
                .or_default()
                .push(FrequencyPeak {
                    fft_pass_number: fft_number,
                    peak_magnitude: mag_u16,
                    corrected_peak_frequency_bin: bin_u16,
                });
        }
    }
}

impl Default for SignatureGenerator {
    fn default() -> Self {
        Self::new()
    }
}

/// Iterative in-place radix-2 Cooley-Tukey FFT on a 2048-point real input slice.
fn rfft_power_1025(input: &[f64; FFT_SIZE]) -> Vec<f64> {
    let mut re = [0.0f64; FFT_SIZE];
    let mut im = [0.0f64; FFT_SIZE];
    re.copy_from_slice(input);

    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..FFT_SIZE {
        let mut bit = FFT_SIZE >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
        }
    }

    // Butterfly stages
    let mut len = 2usize;
    while len <= FFT_SIZE {
        let half = len >> 1;
        let angle = -2.0 * PI / (len as f64);
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();

        let mut i = 0usize;
        while i < FFT_SIZE {
            let mut w_re = 1.0f64;
            let mut w_im = 0.0f64;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let idx = i + k + half;
                let v_re = re[idx] * w_re - im[idx] * w_im;
                let v_im = re[idx] * w_im + im[idx] * w_re;

                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[idx] = u_re - v_re;
                im[idx] = u_im - v_im;

                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
            i += len;
        }
        len <<= 1;
    }

    let scale = (1u64 << 17) as f64;
    (0..NUM_BINS)
        .map(|k| ((re[k] * re[k] + im[k] * im[k]) / scale).max(1e-10))
        .collect()
}

/// Normalize quiet PCM clips up toward a clean Shazam fingerprinting level.
pub fn normalize_pcm(samples: &[i16]) -> Vec<i16> {
    let peak = samples.iter().map(|s| s.saturating_abs()).max().unwrap_or(0);
    if peak <= 0 || peak >= 24000 {
        return samples.to_vec();
    }
    let gain = (28000.0 / (peak as f64)).min(16.0);
    samples
        .iter()
        .map(|&s| ((s as f64) * gain).clamp(i16::MIN as f64, i16::MAX as f64) as i16)
        .collect()
}

/// Slice 16 kHz PCM into evenly-spaced 12-second windows (start, end, midpoints) matching Python.
pub fn make_segment_signatures(samples: &[i16]) -> Vec<DecodedSignature> {
    let sr = 16000usize;
    let win = sr * 12;
    let min_samples = sr * 3;
    let mut windows: Vec<&[i16]> = Vec::new();

    if samples.len() <= win {
        if samples.len() >= 128 {
            windows.push(samples);
        }
    } else {
        windows.push(&samples[..win]);
        if samples.len() > sr * 24 {
            windows.push(&samples[samples.len() - win..]);
        }
        if samples.len() > sr * 30 {
            let remaining = 5usize.saturating_sub(windows.len());
            let step = (samples.len() - sr * 24) / (remaining + 1);
            for i in 0..remaining {
                let offset = win + (i + 1) * step;
                if offset + win <= samples.len() {
                    windows.push(&samples[offset..offset + win]);
                }
            }
        }
    }

    let mut sigs = Vec::new();
    for seg in windows {
        if seg.len() < min_samples && samples.len() >= min_samples {
            continue;
        }
        let norm = normalize_pcm(seg);
        let mut gen = SignatureGenerator::new();
        gen.feed_input(&norm);
        if let Some(sig) = gen.get_next_signature() {
            if sig.peak_count() > 0 || samples.len() < min_samples {
                sigs.push(sig);
            }
        }
    }
    sigs
}

/// Decode RIFF/WAVE PCM or fall back to ffmpeg transcoding for non-WAV inputs (OGG, MP3, MP4).
pub async fn extract_pcm_16k_mono(audio_data: &[u8]) -> Result<Vec<i16>, BotError> {
    if audio_data.is_empty() {
        return Err(BotError::AudioProcessing("Empty audio payload".into()));
    }
    if audio_data.len() >= 44 && &audio_data[0..4] == b"RIFF" && &audio_data[8..12] == b"WAVE" {
        if let Ok(pcm) = decode_wav_16k_mono(audio_data) {
            return Ok(pcm);
        }
    }

    transcode_via_ffmpeg(audio_data).await
}

async fn transcode_via_ffmpeg(audio_data: &[u8]) -> Result<Vec<i16>, BotError> {
    let tmp_dir = std::env::temp_dir();
    let id = Uuid::new_v4();
    let in_path = tmp_dir.join(format!("mb_rec_{}.bin", id));
    let out_path = tmp_dir.join(format!("mb_rec_{}.wav", id));

    tokio::fs::write(&in_path, audio_data).await?;
    let ffmpeg_bin = std::env::var("FFMPEG_PATH").unwrap_or_else(|_| "ffmpeg".to_string());
    let mut cmd = Command::new(&ffmpeg_bin);
    cmd.args(["-y", "-i"])
        .arg(&in_path)
        .args([
            "-vn", "-t", "35", "-f", "wav", "-acodec", "pcm_s16le", "-ac", "1", "-ar", "16000",
        ])
        .arg(&out_path)
        .kill_on_drop(true);

    let timed = tokio::time::timeout(Duration::from_secs(45), cmd.output()).await;
    let _ = tokio::fs::remove_file(&in_path).await;

    let output = match timed {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => {
            let _ = tokio::fs::remove_file(&out_path).await;
            return Err(BotError::Ffmpeg(format!("Failed to run ffmpeg: {}", e)));
        }
        Err(_) => {
            let _ = tokio::fs::remove_file(&out_path).await;
            return Err(BotError::Ffmpeg("ffmpeg recognition transcode timed out".into()));
        }
    };

    if !output.status.success() {
        let _ = tokio::fs::remove_file(&out_path).await;
        return Err(BotError::Ffmpeg(format!(
            "ffmpeg conversion failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    let wav_bytes = tokio::fs::read(&out_path).await?;
    let _ = tokio::fs::remove_file(&out_path).await;
    decode_wav_16k_mono(&wav_bytes)
}

pub fn decode_wav_16k_mono(wav: &[u8]) -> Result<Vec<i16>, BotError> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err(BotError::AudioProcessing("Invalid WAV header".into()));
    }

    let mut pos = 12usize;
    let mut channels = 1u16;
    let mut sample_rate = 16000u32;
    let mut bits_per_sample = 16u16;
    let mut audio_format = 1u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= wav.len() {
        let chunk_id = &wav[pos..pos + 4];
        let chunk_size = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let end = pos.saturating_add(chunk_size).min(wav.len());

        if chunk_id == b"fmt " && end - pos >= 16 {
            audio_format = u16::from_le_bytes([wav[pos], wav[pos + 1]]);
            channels = u16::from_le_bytes([wav[pos + 2], wav[pos + 3]]);
            sample_rate = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into().unwrap());
            bits_per_sample = u16::from_le_bytes([wav[pos + 14], wav[pos + 15]]);
        } else if chunk_id == b"data" {
            data_slice = Some(&wav[pos..end]);
            break;
        }
        let next_pos = end.saturating_add(chunk_size % 2);
        if next_pos <= pos {
            break;
        }
        pos = next_pos;
    }

    let data = data_slice.ok_or_else(|| BotError::AudioProcessing("Missing WAV data chunk".into()))?;
    if audio_format != 1 || bits_per_sample != 16 || channels == 0 || sample_rate == 0 {
        return Err(BotError::AudioProcessing("Unsupported WAV PCM format".into()));
    }

    let frame_bytes = (channels as usize) * 2;
    let num_frames = data.len() / frame_bytes;
    let mut mono = Vec::with_capacity(num_frames);
    for frame in data.chunks_exact(frame_bytes) {
        let mut sum: i32 = 0;
        for ch in 0..channels as usize {
            let s = i16::from_le_bytes([frame[ch * 2], frame[ch * 2 + 1]]);
            sum += i32::from(s);
        }
        mono.push((sum / i32::from(channels)) as i16);
    }

    if sample_rate == 16000 || mono.is_empty() {
        return Ok(mono);
    }

    let target_len = ((mono.len() as f64) * 16000.0 / (sample_rate as f64)).round() as usize;
    let mut resampled = Vec::with_capacity(target_len);
    for i in 0..target_len {
        let src_pos = (i as f64) * (sample_rate as f64) / 16000.0;
        let idx = (src_pos.floor() as usize).min(mono.len() - 1);
        let next = (idx + 1).min(mono.len() - 1);
        let frac = src_pos - (idx as f64);
        let val = (mono[idx] as f64) * (1.0 - frac) + (mono[next] as f64) * frac;
        resampled.push(val.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16);
    }
    Ok(resampled)
}

#[cfg(test)]
pub fn build_test_wav(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signature::DATA_URI_PREFIX;

    #[test]
    fn generates_shazam_signature_from_synthetic_chord() {
        // Modulated pulsed melody across bands so temporal peaks exceed decay envelope
        let samples: Vec<i16> = (0..(16000 * 4))
            .map(|i| {
                let t = i as f64 / 16000.0;
                let beat = (t * 2.5) % 1.0;
                let env = if beat < 0.25 { (-beat * 8.0).exp() } else { 0.02 };
                let f1 = if t < 2.0 { 440.0 } else { 660.0 };
                let v = env
                    * (14000.0 * (2.0 * PI * f1 * t).sin()
                        + 9000.0 * (2.0 * PI * (f1 * 2.0) * t).sin()
                        + 7000.0 * (2.0 * PI * 2200.0 * t).sin());
                v as i16
            })
            .collect();

        let sigs = make_segment_signatures(&samples);
        assert!(!sigs.is_empty());
        assert!(sigs[0].peak_count() > 0);
        assert!(sigs[0].encode_to_uri().starts_with(DATA_URI_PREFIX));
    }

    #[test]
    fn decodes_and_resamples_wav() {
        let mono_44k: Vec<i16> = (0..44100)
            .map(|i| (10000.0 * (2.0 * PI * 500.0 * i as f64 / 44100.0).sin()) as i16)
            .collect();
        let wav = build_test_wav(&mono_44k, 44100);
        let decoded = decode_wav_16k_mono(&wav).unwrap();
        assert!((decoded.len() as isize - 16000).abs() <= 2);
    }

    #[test]
    fn rejects_corrupt_or_zero_sample_rate_wav_without_panic() {
        assert!(decode_wav_16k_mono(b"RIFF").is_err());
        let zero_sr = build_test_wav(&[1, 2, 3, 4], 0);
        assert!(decode_wav_16k_mono(&zero_sr).is_err());
        // Crafted chunk_size = u32::MAX must not overflow
        let mut crafted = b"RIFF\x24\x00\x00\x00WAVEjunk\xff\xff\xff\xff".to_vec();
        crafted.resize(64, 0);
        assert!(decode_wav_16k_mono(&crafted).is_err());
    }
}
