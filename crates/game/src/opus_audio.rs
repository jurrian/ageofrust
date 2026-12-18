//! Ogg Opus playback: DE's music and long sounds are Opus, which Bevy does
//! not decode. Packets are decoded as they play, so a long track is never
//! held decoded in memory.
//!
//! The decoder is rusty-opus, a young crate that uses `unsafe` internally.
//! It is kept because it only reads the player's own converted files. Its
//! downsides and ways out are recorded in
//! docs/superpowers/specs/2026-12-18-m1i-all-sounds-design.md, "Decision:
//! the Opus decoder". Keep every use of it in this file so it stays easy to
//! replace.

use std::num::NonZero;
use std::sync::Arc;
use std::time::Duration;

use bevy::asset::Asset;
use bevy::audio::{Decodable, Source};
use bevy::reflect::TypePath;

/// Opus always decodes at 48 kHz.
const RATE: u32 = 48_000;
/// The largest Opus frame: 120 ms at 48 kHz.
const MAX_FRAME: usize = 5760;

/// An Ogg Opus file.
#[derive(Asset, TypePath, Clone)]
pub struct OpusAudio {
    pub bytes: Arc<[u8]>,
}

impl Decodable for OpusAudio {
    type Decoder = OpusStream;

    fn decoder(&self) -> OpusStream {
        OpusStream::new(self.bytes.clone())
    }
}

/// Samples of an Ogg Opus file, interleaved, decoded packet by packet.
pub struct OpusStream {
    bytes: Arc<[u8]>,
    /// Where the next page starts.
    page: usize,
    /// The current page's lacing values not yet read, and where its next
    /// segment starts.
    lacing: Vec<u8>,
    segment: usize,
    channels: u16,
    /// Samples (all channels) still to drop from the start.
    skip: usize,
    decoder: Option<rusty_opus::OpusDecoder>,
    decoded: Vec<f32>,
    at: usize,
}

impl OpusStream {
    pub fn new(bytes: Arc<[u8]>) -> Self {
        let mut stream = OpusStream {
            bytes,
            page: 0,
            lacing: Vec::new(),
            segment: 0,
            channels: 0,
            skip: 0,
            decoder: None,
            decoded: Vec::new(),
            at: 0,
        };
        let head = stream
            .packet()
            .filter(|h| h.len() >= 19 && h.starts_with(b"OpusHead"));
        let tags = stream.packet();
        if let (Some(head), Some(_)) = (head, tags) {
            let channels = head[9];
            if (1..=2).contains(&channels) {
                stream.channels = u16::from(channels);
                stream.skip =
                    usize::from(u16::from_le_bytes([head[10], head[11]])) * usize::from(channels);
                stream.decoder =
                    rusty_opus::OpusDecoder::new(RATE as i32, usize::from(channels)).ok();
            }
        }
        stream
    }

    /// The next packet, joined across segments and pages.
    fn packet(&mut self) -> Option<Vec<u8>> {
        let mut packet = Vec::new();
        loop {
            if self.lacing.is_empty() {
                // The next page: 27 header bytes, then its lacing values.
                let header = self.bytes.get(self.page..self.page + 27)?;
                if &header[..4] != b"OggS" {
                    return None;
                }
                let count = usize::from(header[26]);
                let lacing = self.bytes.get(self.page + 27..self.page + 27 + count)?;
                self.lacing = lacing.iter().rev().copied().collect();
                self.segment = self.page + 27 + count;
                self.page = self.segment + lacing.iter().map(|&l| usize::from(l)).sum::<usize>();
                continue;
            }
            let len = usize::from(self.lacing.pop().expect("not empty"));
            packet.extend(self.bytes.get(self.segment..self.segment + len)?);
            self.segment += len;
            if len < 255 {
                return Some(packet);
            }
        }
    }
}

impl Iterator for OpusStream {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        loop {
            if self.at < self.decoded.len() {
                self.at += 1;
                return Some(self.decoded[self.at - 1]);
            }
            let packet = self.packet()?;
            let channels = usize::from(self.channels);
            let decoder = self.decoder.as_mut()?;
            self.decoded.resize(MAX_FRAME * channels, 0.0);
            let frames = decoder.decode(&packet, MAX_FRAME, &mut self.decoded).ok()?;
            self.decoded.truncate(frames * channels);
            self.at = self.skip.min(self.decoded.len());
            self.skip -= self.at;
        }
    }
}

impl Source for OpusStream {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> NonZero<u16> {
        NonZero::new(self.channels).unwrap_or(NonZero::<u16>::MIN)
    }

    fn sample_rate(&self) -> NonZero<u32> {
        NonZero::new(RATE).expect("not zero")
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::OpusStream;

    const FRAME: usize = 960;

    /// An Ogg stream holding `packets`, one page each, after the two
    /// header packets.
    fn ogg(channels: u8, pre_skip: u16, packets: &[Vec<u8>]) -> Vec<u8> {
        let mut head = b"OpusHead".to_vec();
        head.extend([1, channels]);
        head.extend(pre_skip.to_le_bytes());
        head.extend(48_000u32.to_le_bytes());
        head.extend([0, 0, 0]);
        let tags = b"OpusTags\x04\0\0\0test\0\0\0\0".to_vec();
        let mut out = Vec::new();
        for (seq, packet) in [head, tags].iter().chain(packets).enumerate() {
            let mut lacing = vec![255u8; packet.len() / 255];
            lacing.push((packet.len() % 255) as u8);
            out.extend(b"OggS\0\0");
            out.extend([0; 8]);
            out.extend(1u32.to_le_bytes());
            out.extend((seq as u32).to_le_bytes());
            out.extend([0; 4]);
            out.push(lacing.len() as u8);
            out.extend(&lacing);
            out.extend(packet);
        }
        out
    }

    /// One second of a stereo tone, encoded.
    fn tone() -> Vec<Vec<u8>> {
        let mut encoder =
            rusty_opus::OpusEncoder::new(48_000, 2, rusty_opus::Application::Audio).unwrap();
        (0..50)
            .map(|f| {
                let pcm: Vec<f32> = (0..FRAME * 2)
                    .map(|i| {
                        let t = (f * FRAME + i / 2) as f32 / 48_000.0;
                        (t * 440.0 * std::f32::consts::TAU).sin() * 0.5
                    })
                    .collect();
                let mut packet = vec![0; 1500];
                let n = encoder.encode(&pcm, FRAME, &mut packet).unwrap();
                packet.truncate(n);
                packet
            })
            .collect()
    }

    #[test]
    fn a_stream_decodes_every_packet_after_the_pre_skip() {
        use bevy::audio::Source;

        let stream = OpusStream::new(Arc::from(ogg(2, 312, &tone())));
        assert_eq!(stream.channels().get(), 2);
        assert_eq!(stream.sample_rate().get(), 48_000);
        let samples: Vec<f32> = stream.collect();
        assert_eq!(samples.len(), (50 * FRAME - 312) * 2);
        let loudness = samples[20_000..40_000].iter().map(|s| s * s).sum::<f32>() / 20_000.0;
        assert!(loudness > 0.05, "the tone comes through: {loudness}");
    }

    #[test]
    fn broken_files_end_quietly() {
        assert_eq!(OpusStream::new(Arc::from(&b"not ogg"[..])).count(), 0);
        let mut cut = ogg(1, 0, &tone());
        cut.truncate(cut.len() - 40);
        assert!(OpusStream::new(Arc::from(cut)).count() < 50 * FRAME);
    }

    /// Every Opus file of a conversion decodes to the end, when
    /// `OAR_SOUNDS_DIR` names its `sounds` folder.
    #[test]
    fn every_converted_opus_file_decodes() {
        let Some(dir) = std::env::var_os("OAR_SOUNDS_DIR") else {
            return;
        };
        let mut files = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "opus") {
                let bytes = std::fs::read(&path).unwrap();
                let samples = OpusStream::new(Arc::from(bytes)).count();
                assert!(samples > 0, "{} decodes", path.display());
                files += 1;
            }
        }
        assert!(files > 0, "no Opus files");
        eprintln!("decoded {files} Opus files");
    }
}
