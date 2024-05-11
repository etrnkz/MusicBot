use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DATA_URI_PREFIX: &str = "data:audio/vnd.shazam.sig;base64,";
const HEADER_MAGIC1: u32 = 0xCAFE_2580;
const HEADER_MAGIC2: u32 = 0x9411_9C00;
const CONTENTS_MAGIC: u32 = 0x4000_0000;
const BAND_BASE_ID: u32 = 0x6003_0040;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum FrequencyBand {
    Hz250_520 = 0,
    Hz520_1450 = 1,
    Hz1450_3500 = 2,
    Hz3500_5500 = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrequencyPeak {
    pub fft_pass_number: u32,
    pub peak_magnitude: u16,
    pub corrected_peak_frequency_bin: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedSignature {
    pub sample_rate_hz: u32,
    pub number_samples: u32,
    pub frequency_band_to_sound_peaks: BTreeMap<FrequencyBand, Vec<FrequencyPeak>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioSignature {
    pub raw_bytes: Vec<u8>,
    pub data_uri: String,
    pub sample_ms: u32,
    pub peak_count: usize,
}

impl DecodedSignature {
    pub fn new(sample_rate_hz: u32) -> Self {
        Self {
            sample_rate_hz,
            number_samples: 0,
            frequency_band_to_sound_peaks: BTreeMap::new(),
        }
    }

    pub fn peak_count(&self) -> usize {
        self.frequency_band_to_sound_peaks
            .values()
            .map(Vec::len)
            .sum()
    }

    pub fn sample_rate_id(&self) -> u32 {
        match self.sample_rate_hz {
            8000 => 1,
            11025 => 2,
            16000 => 3,
            32000 => 4,
            44100 => 5,
            48000 => 6,
            _ => 3,
        }
    }

    pub fn sample_ms(&self) -> u32 {
        if self.sample_rate_hz == 0 {
            return 0;
        }
        ((self.number_samples as f64 / self.sample_rate_hz as f64) * 1000.0) as u32
    }

    pub fn encode_to_binary(&self) -> Vec<u8> {
        let mut contents_buf = Vec::with_capacity(2048);
        for (band, peaks) in &self.frequency_band_to_sound_peaks {
            let mut peaks_buf = Vec::with_capacity(peaks.len() * 6);
            let mut fft_pass_number: u32 = 0;

            for peak in peaks {
                let mut peak_pass = peak.fft_pass_number;
                if peak_pass < fft_pass_number {
                    peak_pass = fft_pass_number;
                }
                if peak_pass - fft_pass_number >= 255 {
                    peaks_buf.push(0xFF);
                    peaks_buf.extend_from_slice(&peak_pass.to_le_bytes());
                    fft_pass_number = peak_pass;
                }
                peaks_buf.push((peak_pass - fft_pass_number) as u8);
                peaks_buf.extend_from_slice(&peak.peak_magnitude.to_le_bytes());
                peaks_buf.extend_from_slice(&peak.corrected_peak_frequency_bin.to_le_bytes());
                fft_pass_number = peak_pass;
            }

            contents_buf.extend_from_slice(&(BAND_BASE_ID + *band as u32).to_le_bytes());
            contents_buf.extend_from_slice(&(peaks_buf.len() as u32).to_le_bytes());
            let pad = (4 - (peaks_buf.len() % 4)) % 4;
            contents_buf.extend_from_slice(&peaks_buf);
            contents_buf.resize(contents_buf.len() + pad, 0);
        }

        let size_minus_header = (contents_buf.len() + 8) as u32;
        let shifted_sample_rate_id = self.sample_rate_id() << 27;
        let number_samples_plus_divided =
            (self.number_samples as f64 + (self.sample_rate_hz as f64) * 0.24) as u32;
        let fixed_value: u32 = (15 << 19) + 0x40000;

        let mut buf = Vec::with_capacity(48 + 8 + contents_buf.len());
        buf.extend_from_slice(&HEADER_MAGIC1.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // crc32 placeholder
        buf.extend_from_slice(&size_minus_header.to_le_bytes());
        buf.extend_from_slice(&HEADER_MAGIC2.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // void1[0]
        buf.extend_from_slice(&0u32.to_le_bytes()); // void1[1]
        buf.extend_from_slice(&0u32.to_le_bytes()); // void1[2]
        buf.extend_from_slice(&shifted_sample_rate_id.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // void2[0]
        buf.extend_from_slice(&0u32.to_le_bytes()); // void2[1]
        buf.extend_from_slice(&number_samples_plus_divided.to_le_bytes());
        buf.extend_from_slice(&fixed_value.to_le_bytes());

        buf.extend_from_slice(&CONTENTS_MAGIC.to_le_bytes());
        buf.extend_from_slice(&size_minus_header.to_le_bytes());
        buf.extend_from_slice(&contents_buf);

        let checksum = crc32_ieee(&buf[8..]);
        buf[4..8].copy_from_slice(&checksum.to_le_bytes());
        buf
    }

    pub fn encode_to_uri(&self) -> String {
        let bin = self.encode_to_binary();
        format!("{}{}", DATA_URI_PREFIX, STANDARD.encode(bin))
    }
}

impl AudioSignature {
    pub fn from_decoded(sig: &DecodedSignature) -> Self {
        let raw_bytes = sig.encode_to_binary();
        let data_uri = format!("{}{}", DATA_URI_PREFIX, STANDARD.encode(&raw_bytes));
        Self {
            raw_bytes,
            data_uri,
            sample_ms: sig.sample_ms(),
            peak_count: sig.peak_count(),
        }
    }
}

/// Standard IEEE 802.3 CRC-32 checksum used by Shazam's signature binary header.
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_shazam_header_and_crc() {
        let mut sig = DecodedSignature::new(16000);
        sig.number_samples = 32000;
        sig.frequency_band_to_sound_peaks.insert(
            FrequencyBand::Hz520_1450,
            vec![
                FrequencyPeak {
                    fft_pass_number: 10,
                    peak_magnitude: 4200,
                    corrected_peak_frequency_bin: 880,
                },
                FrequencyPeak {
                    fft_pass_number: 280,
                    peak_magnitude: 5100,
                    corrected_peak_frequency_bin: 900,
                },
            ],
        );

        let bin = sig.encode_to_binary();
        assert!(bin.len() > 56);
        assert_eq!(u32::from_le_bytes(bin[0..4].try_into().unwrap()), HEADER_MAGIC1);
        assert_eq!(
            u32::from_le_bytes(bin[4..8].try_into().unwrap()),
            crc32_ieee(&bin[8..])
        );
        assert_eq!(
            u32::from_le_bytes(bin[8..12].try_into().unwrap()) as usize,
            bin.len() - 48
        );
        assert_eq!(u32::from_le_bytes(bin[12..16].try_into().unwrap()), HEADER_MAGIC2);
        assert!(sig.encode_to_uri().starts_with(DATA_URI_PREFIX));
    }
}
