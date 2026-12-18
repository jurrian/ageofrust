//! Wwise Opus media (format 0x3041) to standard Ogg Opus files.

/// The Wwise Opus format tag.
const WWISE_OPUS: u16 = 0x3041;

use super::ogg::{OggWriter, chunks};

/// Converts a Wwise Opus wem into an Ogg Opus file holding the same packets.
pub fn wem_to_ogg(wem: &[u8]) -> Result<Vec<u8>, String> {
    let chunks = chunks(wem)?;
    let find = |id: &[u8]| chunks.iter().find(|(c, _)| *c == id).map(|(_, b)| *b);
    let fmt = find(b"fmt ").ok_or("no fmt chunk")?;
    let half = |at: usize| {
        fmt.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .ok_or("short fmt chunk")
    };
    if half(0)? != WWISE_OPUS {
        return Err(format!("format {:#06x} is not Wwise Opus", half(0)?));
    }
    let channels = half(2)?;
    if channels == 0 || channels > 2 {
        return Err(format!("{channels} channels are not supported"));
    }
    let frame = u64::from(half(18)?.max(1));
    let pre_skip = half(32)?;
    let sizes: Vec<usize> = find(b"seek")
        .ok_or("no seek chunk")?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| usize::from(u16::from_le_bytes(*b)))
        .collect();
    let data = find(b"data").ok_or("no data chunk")?;
    let mut packets = Vec::with_capacity(sizes.len());
    let mut at = 0;
    for size in sizes {
        packets.push(
            data.get(at..at + size)
                .ok_or("a packet runs past the data")?,
        );
        at += size;
    }
    let mut head = b"OpusHead".to_vec();
    head.push(1);
    head.push(channels as u8);
    head.extend(pre_skip.to_le_bytes());
    head.extend(48000u32.to_le_bytes());
    head.extend([0, 0, 0]);
    let vendor = b"ageofrust";
    let mut tags = b"OpusTags".to_vec();
    tags.extend((vendor.len() as u32).to_le_bytes());
    tags.extend(vendor);
    tags.extend(0u32.to_le_bytes());
    let mut ogg = OggWriter::default();
    ogg.page(&[&head], 0, 0x02);
    ogg.page(&[&tags], 0, 0);
    let mut granule = 0;
    let mut page: Vec<&[u8]> = Vec::new();
    let mut segments = 0;
    for (i, packet) in packets.iter().enumerate() {
        let needed = packet.len() / 255 + 1;
        if segments + needed > 255 && !page.is_empty() {
            ogg.page(&page, granule, 0);
            page.clear();
            segments = 0;
        }
        page.push(packet);
        segments += needed;
        granule += frame;
        if i + 1 == packets.len() {
            ogg.page(&page, granule, 0x04);
        }
    }
    Ok(ogg.out)
}

#[cfg(test)]
mod tests {
    use super::super::ogg::tests::pages;
    use super::wem_to_ogg;

    /// A Wwise Opus wem with the given packets.
    pub fn wem(channels: u16, packets: &[&[u8]]) -> Vec<u8> {
        let mut fmt = vec![0x41, 0x30];
        fmt.extend(channels.to_le_bytes());
        fmt.extend(48000u32.to_le_bytes());
        fmt.extend([0; 8]);
        fmt.extend(18u16.to_le_bytes());
        fmt.extend([0xc0, 0x03, 1, 0x41, 0, 0]);
        fmt.extend(1000u32.to_le_bytes());
        fmt.extend([0; 4]);
        fmt.extend(312u16.to_le_bytes());
        fmt.extend([1, 0]);
        let seek: Vec<u8> = packets
            .iter()
            .flat_map(|p| u16::try_from(p.len()).unwrap().to_le_bytes())
            .collect();
        let data: Vec<u8> = packets.concat();
        let mut chunks = Vec::new();
        for (id, body) in [(b"fmt ", fmt), (b"seek", seek), (b"data", data)] {
            chunks.extend(id);
            chunks.extend(u32::try_from(body.len()).unwrap().to_le_bytes());
            chunks.extend(&body);
            if body.len() % 2 == 1 {
                chunks.push(0);
            }
        }
        let mut b = b"RIFF".to_vec();
        b.extend(u32::try_from(chunks.len() + 4).unwrap().to_le_bytes());
        b.extend(b"WAVE");
        b.extend(chunks);
        b
    }

    #[test]
    fn opus_packets_move_into_ogg_unchanged() {
        let big = vec![7u8; 300];
        let ogg = wem_to_ogg(&wem(2, &[&[0x78, 1, 2], &big, &[0x78]])).unwrap();
        let pages = pages(&ogg);
        let head = &pages[0].1[0];
        assert_eq!(&head[..8], b"OpusHead");
        assert_eq!(head[9], 2, "channels");
        assert_eq!(u16::from_le_bytes([head[10], head[11]]), 312, "pre-skip");
        assert_eq!(&pages[1].1[0][..8], b"OpusTags");
        let audio: Vec<&Vec<u8>> = pages[2..].iter().flat_map(|(_, p)| p).collect();
        assert_eq!(audio, vec![&vec![0x78, 1, 2], &big, &vec![0x78]]);
        assert_eq!(
            pages.last().unwrap().0,
            3 * 960,
            "granule counts 48 kHz samples"
        );
    }

    #[test]
    fn other_codecs_and_bad_files_are_errors() {
        let mut vorbis = wem(1, &[&[1]]);
        vorbis[20] = 0xff;
        vorbis[21] = 0xff;
        assert!(wem_to_ogg(&vorbis).is_err());
        let good = wem(1, &[&[1, 2, 3]]);
        assert!(
            wem_to_ogg(&good[..good.len() - 2]).is_err(),
            "packets past the data"
        );
        assert!(wem_to_ogg(b"not riff").is_err());
    }
}
