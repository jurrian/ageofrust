//! Wwise Vorbis media (format 0xFFFF) to standard Ogg Vorbis files.
//!
//! Wwise strips Vorbis down: its setup header names codebooks from an
//! external library instead of holding them, drops fields that never vary,
//! and its audio packets leave out the window bits. This module puts all of
//! that back, following ww2ogg (BSD, see `assets/packed_codebooks.LICENSE`),
//! whose codebook library is bundled.

use super::ogg::{OggWriter, chunks};

/// The Wwise Vorbis format tag.
const WWISE_VORBIS: u16 = 0xFFFF;

/// The codebook library DE's media refer to.
const AOTUV_603: &[u8] = include_bytes!("../../assets/packed_codebooks_aoTuV_603.bin");

/// Reads bits least significant first, as Vorbis packs them.
pub struct BitReader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        BitReader { data, at: 0 }
    }

    /// The next `bits` bits (at most 32).
    pub fn read(&mut self, bits: u32) -> Result<u32, String> {
        if self.at + bits as usize > self.data.len() * 8 {
            return Err("read past the end of a packet".into());
        }
        let mut value = 0u32;
        for i in 0..bits {
            let bit = (self.data[self.at / 8] >> (self.at % 8)) & 1;
            value |= u32::from(bit) << i;
            self.at += 1;
        }
        Ok(value)
    }

    /// How many bits were read so far.
    pub fn bits_read(&self) -> usize {
        self.at
    }
}

/// Writes bits least significant first.
#[derive(Default)]
pub struct BitWriter {
    pub bytes: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    /// Appends the low `bits` bits of `value` (at most 32).
    pub fn write(&mut self, value: u32, bits: u32) {
        for i in 0..bits {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if (value >> i) & 1 == 1 {
                *self.bytes.last_mut().expect("pushed above") |= 1 << (self.bits % 8);
            }
            self.bits += 1;
        }
    }

    /// Appends whole bytes, at whatever bit position the writer is.
    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write(u32::from(b), 8);
        }
    }
}

/// A packed codebook library: codebooks by id.
pub struct Codebooks<'a> {
    data: &'a [u8],
    offsets: Vec<usize>,
}

impl Codebooks<'static> {
    /// The bundled aoTuV 6.03 library.
    pub fn aotuv() -> Self {
        Codebooks::read(AOTUV_603).expect("the bundled codebook library is valid")
    }
}

impl<'a> Codebooks<'a> {
    /// Reads a library: codebook data, then a u32 offset per codebook and a
    /// final u32 giving where the offsets start.
    pub fn read(bytes: &'a [u8]) -> Result<Self, String> {
        let word = |at: usize| {
            bytes
                .get(at..at + 4)
                .map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")) as usize)
                .ok_or("codebook library truncated")
        };
        let table = word(
            bytes
                .len()
                .checked_sub(4)
                .ok_or("codebook library truncated")?,
        )?;
        if table > bytes.len() - 4 {
            return Err("codebook offsets out of range".into());
        }
        let offsets: Vec<usize> = (table..bytes.len() - 4)
            .step_by(4)
            .map(word)
            .collect::<Result<_, _>>()?;
        if offsets.windows(2).any(|w| w[0] > w[1]) || offsets.last().is_some_and(|&o| o > table) {
            return Err("codebook offsets out of order".into());
        }
        Ok(Codebooks {
            data: &bytes[..table],
            offsets,
        })
    }

    /// How many codebooks the library holds.
    pub fn len(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }

    /// Whether the library is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The packed codebook with this id.
    pub fn get(&self, id: usize) -> Option<&'a [u8]> {
        if id >= self.len() {
            return None;
        }
        Some(&self.data[self.offsets[id]..self.offsets[id + 1]])
    }
}

/// The number of bits needed to hold `v`.
fn ilog(v: u32) -> u32 {
    u32::BITS - v.leading_zeros()
}

/// The values per dimension of a lookup type 1 codebook: the largest `n`
/// with `n^dimensions <= entries`.
fn quantvals(entries: u32, dimensions: u32) -> u32 {
    let fits = |n: u32| {
        (0..dimensions)
            .try_fold(1u64, |acc, _| acc.checked_mul(u64::from(n)))
            .is_some_and(|v| v <= u64::from(entries))
    };
    let mut n = 1;
    while fits(n + 1) {
        n += 1;
    }
    n
}

/// Expands one packed codebook into its standard Vorbis form. With a
/// non-zero `size`, checks the packed codebook used exactly that many bytes.
pub fn rebuild_codebook(
    r: &mut BitReader<'_>,
    w: &mut BitWriter,
    size: usize,
) -> Result<(), String> {
    let dimensions = r.read(4)?;
    let entries = r.read(14)?;
    w.write(0x564342, 24);
    w.write(dimensions, 16);
    w.write(entries, 24);
    let ordered = r.read(1)?;
    w.write(ordered, 1);
    if ordered == 1 {
        let initial = r.read(5)?;
        w.write(initial, 5);
        let mut current = 0;
        while current < entries {
            let bits = ilog(entries - current);
            let number = r.read(bits)?;
            w.write(number, bits);
            current += number;
        }
        if current > entries {
            return Err("ordered codebook overruns its entries".into());
        }
    } else {
        let length_bits = r.read(3)?;
        let sparse = r.read(1)?;
        if length_bits == 0 || length_bits > 5 {
            return Err("nonsense codeword length size".into());
        }
        w.write(sparse, 1);
        for _ in 0..entries {
            let present = if sparse == 1 {
                let present = r.read(1)?;
                w.write(present, 1);
                present == 1
            } else {
                true
            };
            if present {
                w.write(r.read(length_bits)?, 5);
            }
        }
    }
    let lookup = r.read(1)?;
    w.write(lookup, 4);
    if lookup == 1 {
        let min = r.read(32)?;
        let max = r.read(32)?;
        let value_bits = r.read(4)?;
        let sequence = r.read(1)?;
        w.write(min, 32);
        w.write(max, 32);
        w.write(value_bits, 4);
        w.write(sequence, 1);
        for _ in 0..quantvals(entries, dimensions) {
            w.write(r.read(value_bits + 1)?, value_bits + 1);
        }
    }
    // A packed codebook always ends with a partly used byte, so a full last
    // byte leaves one zero byte behind.
    if size != 0 && r.bits_read() / 8 + 1 != size {
        return Err(format!(
            "codebook used {} bytes of {size}",
            r.bits_read() / 8 + 1
        ));
    }
    Ok(())
}

/// Copies `bits` bits from the packed setup to the rebuilt one.
fn copy(r: &mut BitReader<'_>, w: &mut BitWriter, bits: u32) -> Result<u32, String> {
    let v = r.read(bits)?;
    w.write(v, bits);
    Ok(v)
}

/// Rebuilds the setup header's body after the codebook count; returns the
/// block flag (long window) of each mode.
fn rebuild_setup(
    r: &mut BitReader<'_>,
    w: &mut BitWriter,
    books: &Codebooks<'_>,
    channels: u32,
) -> Result<Vec<bool>, String> {
    let codebook_count = copy(r, w, 8)? + 1;
    for _ in 0..codebook_count {
        let id = r.read(10)? as usize;
        let packed = books
            .get(id)
            .ok_or_else(|| format!("codebook {id} is not in the library"))?;
        rebuild_codebook(&mut BitReader::new(packed), w, packed.len())?;
    }
    // Time domain transforms: one placeholder.
    w.write(0, 6);
    w.write(0, 16);
    let floor_count = copy(r, w, 6)? + 1;
    for _ in 0..floor_count {
        w.write(1, 16);
        let partitions = copy(r, w, 5)?;
        let mut classes = Vec::new();
        for _ in 0..partitions {
            classes.push(copy(r, w, 4)?);
        }
        let max_class = classes.iter().copied().max().unwrap_or(0);
        let mut dimensions = Vec::new();
        for _ in 0..=max_class {
            dimensions.push(copy(r, w, 3)? + 1);
            let subclasses = copy(r, w, 2)?;
            if subclasses != 0 && copy(r, w, 8)? >= codebook_count {
                return Err("invalid floor masterbook".into());
            }
            for _ in 0..1u32 << subclasses {
                let book = copy(r, w, 8)?;
                if book > codebook_count {
                    return Err("invalid floor subclass book".into());
                }
            }
        }
        copy(r, w, 2)?;
        let range_bits = copy(r, w, 4)?;
        for class in &classes {
            for _ in 0..dimensions[*class as usize] {
                copy(r, w, range_bits)?;
            }
        }
    }
    let residue_count = copy(r, w, 6)? + 1;
    for _ in 0..residue_count {
        let kind = r.read(2)?;
        if kind > 2 {
            return Err("invalid residue type".into());
        }
        w.write(kind, 16);
        copy(r, w, 24)?;
        copy(r, w, 24)?;
        copy(r, w, 24)?;
        let classifications = copy(r, w, 6)? + 1;
        if copy(r, w, 8)? >= codebook_count {
            return Err("invalid residue classbook".into());
        }
        let mut cascade = Vec::new();
        for _ in 0..classifications {
            let low = copy(r, w, 3)?;
            let high = if copy(r, w, 1)? == 1 {
                copy(r, w, 5)?
            } else {
                0
            };
            cascade.push(high * 8 + low);
        }
        for bits in cascade {
            for k in 0..8 {
                if bits & (1 << k) != 0 && copy(r, w, 8)? >= codebook_count {
                    return Err("invalid residue book".into());
                }
            }
        }
    }
    let mapping_count = copy(r, w, 6)? + 1;
    for _ in 0..mapping_count {
        w.write(0, 16);
        let submaps = if copy(r, w, 1)? == 1 {
            copy(r, w, 4)? + 1
        } else {
            1
        };
        if copy(r, w, 1)? == 1 {
            let steps = copy(r, w, 8)? + 1;
            let bits = ilog(channels - 1);
            for _ in 0..steps {
                let magnitude = copy(r, w, bits)?;
                let angle = copy(r, w, bits)?;
                if magnitude == angle || magnitude >= channels || angle >= channels {
                    return Err("invalid channel coupling".into());
                }
            }
        }
        if copy(r, w, 2)? != 0 {
            return Err("mapping reserved field is not zero".into());
        }
        if submaps > 1 {
            for _ in 0..channels {
                if copy(r, w, 4)? >= submaps {
                    return Err("invalid mapping mux".into());
                }
            }
        }
        for _ in 0..submaps {
            copy(r, w, 8)?;
            if copy(r, w, 8)? >= floor_count {
                return Err("invalid floor mapping".into());
            }
            if copy(r, w, 8)? >= residue_count {
                return Err("invalid residue mapping".into());
            }
        }
    }
    let mode_count = copy(r, w, 6)? + 1;
    let mut block_flags = Vec::new();
    for _ in 0..mode_count {
        block_flags.push(copy(r, w, 1)? == 1);
        w.write(0, 16);
        w.write(0, 16);
        if copy(r, w, 8)? >= mapping_count {
            return Err("invalid mode mapping".into());
        }
    }
    w.write(1, 1);
    Ok(block_flags)
}

/// A packet header naming its type, as all three Vorbis headers start.
fn header(kind: u8) -> BitWriter {
    let mut w = BitWriter::default();
    w.bytes(&[kind]);
    w.bytes(b"vorbis");
    w
}

/// Little-endian reads from a slice.
fn le16(b: &[u8], at: usize) -> Result<u16, String> {
    b.get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| "header truncated".to_string())
}

fn le32(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4)
        .map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")))
        .ok_or_else(|| "header truncated".to_string())
}

/// Converts a Wwise Vorbis wem into an Ogg Vorbis file.
///
/// Only the layout DE uses is read: a 0x42-byte `fmt` chunk holding the
/// Vorbis details, 2-byte packet headers and external codebooks.
pub fn wem_to_ogg(wem: &[u8], books: &Codebooks<'_>) -> Result<Vec<u8>, String> {
    let chunks = chunks(wem)?;
    let find = |id: &[u8]| chunks.iter().find(|(c, _)| *c == id).map(|(_, b)| *b);
    let fmt = find(b"fmt ").ok_or("no fmt chunk")?;
    if le16(fmt, 0)? != WWISE_VORBIS {
        return Err(format!("format {:#06x} is not Wwise Vorbis", le16(fmt, 0)?));
    }
    if fmt.len() != 0x42 || find(b"vorb").is_some() {
        return Err("this Wwise Vorbis layout is not supported".into());
    }
    let channels = u32::from(le16(fmt, 2)?);
    if channels == 0 {
        return Err("no channels".into());
    }
    let rate = le32(fmt, 4)?;
    let bytes_per_second = le32(fmt, 8)?;
    let vorb = &fmt[0x18..];
    let sample_count = u64::from(le32(vorb, 0)?);
    let mod_packets = !matches!(le32(vorb, 4)?, 0x4A | 0x4B | 0x69 | 0x70);
    let setup_at = le32(vorb, 0x10)? as usize;
    let audio_at = le32(vorb, 0x14)? as usize;
    let (small, large) = (vorb[0x28], vorb[0x29]);
    if !(6..=13).contains(&small) || !(small..=13).contains(&large) {
        return Err("invalid block sizes".into());
    }
    let data = find(b"data").ok_or("no data chunk")?;

    let mut ident = header(1);
    ident.write(0, 32);
    ident.write(channels, 8);
    ident.write(rate, 32);
    ident.write(0, 32);
    ident.write(bytes_per_second.wrapping_mul(8), 32);
    ident.write(0, 32);
    ident.write(u32::from(small), 4);
    ident.write(u32::from(large), 4);
    ident.write(1, 1);

    let vendor = b"ageofrust";
    let mut comment = header(3);
    comment.write(vendor.len() as u32, 32);
    comment.bytes(vendor);
    comment.write(0, 32);
    comment.write(1, 1);

    let setup_size = usize::from(le16(data, setup_at)?);
    let packed = data
        .get(setup_at + 2..setup_at + 2 + setup_size)
        .ok_or("setup packet runs past the data")?;
    let mut setup = header(5);
    let mut r = BitReader::new(packed);
    let block_flags = rebuild_setup(&mut r, &mut setup, books, channels)?;
    if r.bits_read().div_ceil(8) != setup_size {
        return Err("setup packet has bytes left over".into());
    }
    if setup_at + 2 + setup_size != audio_at {
        return Err("audio does not follow the setup packet".into());
    }
    let mode_bits = ilog(block_flags.len() as u32 - 1);
    let block = |flag: bool| 1u64 << if flag { large } else { small };

    // The block flag of the packet at `at`, from its mode number.
    let packet_mode = |payload: &[u8]| -> Result<u32, String> {
        let mut r = BitReader::new(payload);
        if !mod_packets {
            r.read(1)?;
        }
        let mode = r.read(mode_bits)?;
        if mode as usize >= block_flags.len() {
            return Err("invalid mode number".into());
        }
        Ok(mode)
    };
    let packet_at = |at: usize| -> Result<(&[u8], usize), String> {
        let size = usize::from(le16(data, at)?);
        let payload = data
            .get(at + 2..at + 2 + size)
            .ok_or("audio packet runs past the data")?;
        Ok((payload, at + 2 + size))
    };

    let mut audio: Vec<(Vec<u8>, u64)> = Vec::new();
    let mut granule = 0u64;
    let mut previous: Option<bool> = None;
    let mut at = audio_at;
    while at < data.len() {
        let (payload, next) = packet_at(at)?;
        at = next;
        if payload.is_empty() {
            continue;
        }
        let mode = packet_mode(payload)?;
        let long = block_flags[mode as usize];
        let packet = if mod_packets {
            let mut w = BitWriter::default();
            w.write(0, 1);
            let mut r = BitReader::new(payload);
            w.write(r.read(mode_bits)?, mode_bits);
            let rest = r.read(8 - mode_bits)?;
            if long {
                let next_long = match packet_at(next) {
                    Ok((p, _)) if !p.is_empty() => block_flags[packet_mode(p)? as usize],
                    _ => false,
                };
                w.write(u32::from(previous.unwrap_or(false)), 1);
                w.write(u32::from(next_long), 1);
            }
            w.write(rest, 8 - mode_bits);
            w.bytes(&payload[1..]);
            w.bytes
        } else {
            payload.to_vec()
        };
        if let Some(prev) = previous {
            granule += block(prev) / 4 + block(long) / 4;
        }
        previous = Some(long);
        audio.push((packet, granule));
    }
    if sample_count > 0
        && let Some(last) = audio.last_mut()
    {
        last.1 = last.1.min(sample_count);
    }

    // One page holds at most 255 segments of 255 bytes; no DE packet comes
    // close, so larger ones are refused rather than split across pages.
    let too_big = |p: &[u8]| p.len() / 255 + 1 > 255;
    if too_big(&comment.bytes) || too_big(&setup.bytes) || audio.iter().any(|(p, _)| too_big(p)) {
        return Err("a packet is too large for one Ogg page".into());
    }
    let mut ogg = OggWriter::default();
    ogg.page(&[&ident.bytes], 0, 0x02);
    ogg.page(&[&comment.bytes], 0, 0);
    ogg.page(&[&setup.bytes], 0, 0);
    let mut page: Vec<&[u8]> = Vec::new();
    let mut segments = 0;
    let mut page_granule = 0;
    for (i, (packet, granule)) in audio.iter().enumerate() {
        let needed = packet.len() / 255 + 1;
        if segments + needed > 255 && !page.is_empty() {
            ogg.page(&page, page_granule, 0);
            page.clear();
            segments = 0;
        }
        page.push(packet);
        segments += needed;
        page_granule = *granule;
        if i + 1 == audio.len() {
            ogg.page(&page, page_granule, 0x04);
        }
    }
    Ok(ogg.out)
}

#[cfg(test)]
mod tests {
    use super::{BitReader, BitWriter, Codebooks, quantvals, rebuild_codebook, wem_to_ogg};

    #[test]
    fn bits_go_least_significant_first() {
        let mut w = BitWriter::default();
        w.write(1, 1);
        w.write(0, 7);
        w.write(0b101, 3);
        w.write(0x1234_5678, 32);
        w.write(0x3ff, 10);
        assert_eq!(w.bytes[0], 0x01);
        assert_eq!(w.bytes[1] & 0b111, 0b101);
        let mut r = BitReader::new(&w.bytes);
        assert_eq!(r.read(1), Ok(1));
        assert_eq!(r.read(7), Ok(0));
        assert_eq!(r.read(3), Ok(0b101));
        assert_eq!(r.read(32), Ok(0x1234_5678));
        assert_eq!(r.read(10), Ok(0x3ff));
        assert_eq!(r.bits_read(), 53);
        assert_eq!(r.read(0), Ok(0));
        assert!(r.read(8).is_err(), "past the end");
    }

    #[test]
    fn quantvals_is_the_integer_root() {
        assert_eq!(quantvals(81, 4), 3);
        assert_eq!(quantvals(80, 4), 2);
        assert_eq!(quantvals(256, 2), 16);
        assert_eq!(quantvals(13, 1), 13);
    }

    #[test]
    fn a_library_splits_at_its_offsets() {
        let mut lib = vec![1, 2, 3, 4, 5];
        for offset in [0u32, 2, 5] {
            lib.extend(offset.to_le_bytes());
        }
        lib.extend(5u32.to_le_bytes());
        let books = Codebooks::read(&lib).unwrap();
        assert_eq!(books.len(), 2);
        assert_eq!(books.get(0), Some(&[1u8, 2][..]));
        assert_eq!(books.get(1), Some(&[3u8, 4, 5][..]));
        assert_eq!(books.get(2), None);
        assert!(Codebooks::read(&[1, 2]).is_err());
    }

    #[test]
    fn the_bundled_library_rebuilds_every_codebook() {
        let books = Codebooks::aotuv();
        assert!(books.len() > 500, "{} codebooks", books.len());
        for id in 0..books.len() {
            let packed = books.get(id).unwrap();
            let mut w = BitWriter::default();
            rebuild_codebook(&mut BitReader::new(packed), &mut w, packed.len())
                .unwrap_or_else(|e| panic!("codebook {id}: {e}"));
            assert_eq!(&w.bytes[..3], b"BCV", "codebook {id} sync pattern");
        }
    }

    #[test]
    fn a_packed_codebook_expands_to_the_standard_layout() {
        // 2 dimensions, 4 entries, unordered, 3-bit lengths, not sparse,
        // lengths 1, 2, 3, 3 (stored less one), no lookup.
        let mut packed = BitWriter::default();
        packed.write(2, 4);
        packed.write(4, 14);
        packed.write(0, 1);
        packed.write(3, 3);
        packed.write(0, 1);
        for length in [0, 1, 2, 2] {
            packed.write(length, 3);
        }
        packed.write(0, 1);
        let mut expected = BitWriter::default();
        expected.write(0x564342, 24);
        expected.write(2, 16);
        expected.write(4, 24);
        expected.write(0, 1);
        expected.write(0, 1);
        for length in [0, 1, 2, 2] {
            expected.write(length, 5);
        }
        expected.write(0, 4);
        let mut out = BitWriter::default();
        rebuild_codebook(
            &mut BitReader::new(&packed.bytes),
            &mut out,
            packed.bytes.len(),
        )
        .unwrap();
        assert_eq!(out.bytes, expected.bytes);
    }

    #[test]
    fn other_codecs_and_bad_files_are_errors() {
        let books = Codebooks::aotuv();
        assert!(wem_to_ogg(b"not riff", &books).is_err());
        let mut opus = b"RIFF\x1a\0\0\0WAVEfmt \x02\0\0\0\x41\x30".to_vec();
        opus.extend(b"data\0\0\0\0");
        assert!(wem_to_ogg(&opus, &books).is_err());
    }
}
