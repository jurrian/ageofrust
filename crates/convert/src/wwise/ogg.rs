//! Pieces shared by the Wwise codecs: RIFF chunks and Ogg pages.

/// Ogg's CRC-32: polynomial 0x04C11DB7, no reflection, initial value 0.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &byte in data {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// A RIFF chunk: its id and body.
pub type Chunk<'a> = (&'a [u8], &'a [u8]);

/// The chunks of a RIFF file by id.
pub fn chunks(wem: &[u8]) -> Result<Vec<Chunk<'_>>, String> {
    if wem.get(..4) != Some(b"RIFF") || wem.get(8..12) != Some(b"WAVE") {
        return Err("not a RIFF WAVE file".into());
    }
    let mut out = Vec::new();
    let mut p = 12;
    while p + 8 <= wem.len() {
        let id = &wem[p..p + 4];
        let len = u32::from_le_bytes(wem[p + 4..p + 8].try_into().expect("4 bytes")) as usize;
        let body = wem
            .get(p + 8..p + 8 + len)
            .ok_or("a chunk runs past the end")?;
        out.push((id, body));
        p += 8 + len + (len & 1);
    }
    Ok(out)
}

/// Writes Ogg pages: header packets each on their own page, audio packets
/// grouped up to 255 segments per page.
#[derive(Default)]
pub struct OggWriter {
    pub out: Vec<u8>,
    sequence: u32,
}

impl OggWriter {
    pub fn page(&mut self, packets: &[&[u8]], granule: u64, flags: u8) {
        let mut lacing = Vec::new();
        for packet in packets {
            lacing.extend(std::iter::repeat_n(255u8, packet.len() / 255));
            lacing.push((packet.len() % 255) as u8);
        }
        let start = self.out.len();
        self.out.extend(b"OggS");
        self.out.extend([0, flags]);
        self.out.extend(granule.to_le_bytes());
        self.out.extend(1u32.to_le_bytes());
        self.out.extend(self.sequence.to_le_bytes());
        self.out.extend([0; 4]);
        self.out.push(lacing.len() as u8);
        self.out.extend(&lacing);
        for packet in packets {
            self.out.extend(*packet);
        }
        let crc = crc32(&self.out[start..]);
        self.out[start + 22..start + 26].copy_from_slice(&crc.to_le_bytes());
        self.sequence += 1;
    }
}

#[cfg(test)]
pub mod tests {
    use super::crc32;

    /// Splits an Ogg stream into (granule, packets) per page, checking CRCs.
    pub fn pages(ogg: &[u8]) -> Vec<(u64, Vec<Vec<u8>>)> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < ogg.len() {
            assert_eq!(&ogg[at..at + 4], b"OggS");
            let granule = u64::from_le_bytes(ogg[at + 6..at + 14].try_into().unwrap());
            let segments = usize::from(ogg[at + 26]);
            let lacing = &ogg[at + 27..at + 27 + segments];
            let len: usize = lacing.iter().map(|&l| usize::from(l)).sum();
            let end = at + 27 + segments + len;
            let mut page = ogg[at..end].to_vec();
            let stored = u32::from_le_bytes(page[22..26].try_into().unwrap());
            page[22..26].fill(0);
            assert_eq!(crc32(&page), stored, "page CRC");
            let mut packets = Vec::new();
            let mut packet = Vec::new();
            let mut p = at + 27 + segments;
            for &l in lacing {
                packet.extend(&ogg[p..p + usize::from(l)]);
                p += usize::from(l);
                if l < 255 {
                    packets.push(std::mem::take(&mut packet));
                }
            }
            out.push((granule, packets));
            at = end;
        }
        out
    }

    #[test]
    fn crc_matches_ogg() {
        // The CRC of "OggS" with Ogg's polynomial, no reflection.
        assert_eq!(crc32(b"OggS"), 0x5FB0A94F);
    }
}
