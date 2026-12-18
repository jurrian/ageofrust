//! Decodes DDS textures, compressed with DXT1 or DXT5 as DE's terrain
//! textures are, or uncompressed with 24 or 32 bits per pixel as most of its
//! icons are.

use crate::sld::bc1;

/// Size of the DDS header, magic included.
const HEADER: usize = 128;

/// Decodes the top mip level of a DDS file into RGBA.
pub fn read(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    if bytes.len() < HEADER || &bytes[..4] != b"DDS " {
        return Err("not a DDS file".into());
    }
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
    let (h, w) = (word(12), word(16));
    if bytes[84..88] == [0; 4] {
        return plain(bytes, w, h);
    }
    let block_size = match &bytes[84..88] {
        b"DXT1" => 8,
        b"DXT5" => 16,
        other => {
            return Err(format!(
                "unsupported DDS format {:?}",
                String::from_utf8_lossy(other)
            ));
        }
    };
    if w == 0 || h == 0 || w % 4 != 0 || h % 4 != 0 {
        return Err(format!("{w}x{h} is not whole 4x4 blocks"));
    }
    let (bw, bh) = (w as usize / 4, h as usize / 4);
    let needed = bw
        .checked_mul(bh)
        .and_then(|n| n.checked_mul(block_size))
        .ok_or("too large")?;
    let data = bytes
        .get(HEADER..HEADER + needed)
        .ok_or("the DDS file is truncated")?;
    let mut rgba = vec![0u8; w as usize * h as usize * 4];
    for (i, block) in data.chunks_exact(block_size).enumerate() {
        // DXT5 blocks hold 8 bytes of alpha before the colour.
        let colour: [u8; 8] = block[block_size - 8..].try_into().expect("8 bytes");
        let (bx, by) = (i % bw * 4, i / bw * 4);
        let mut pixels = bc1(colour);
        if block_size == 16 {
            for p in &mut pixels {
                p[3] = 255;
            }
        }
        for (p, px) in pixels.iter().enumerate() {
            let at = ((by + p / 4) * w as usize + bx + p % 4) * 4;
            rgba[at..at + 4].copy_from_slice(px);
        }
    }
    Ok((w, h, rgba))
}

/// An uncompressed file: 24 or 32 bits per pixel, the channels where the
/// masks in the header say.
fn plain(bytes: &[u8], w: u32, h: u32) -> Result<(u32, u32, Vec<u8>), String> {
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
    let (flags, bits) = (word(80), word(88));
    if flags & 0x40 == 0 || (bits != 24 && bits != 32) {
        return Err(format!(
            "unsupported uncompressed DDS: {bits} bits, flags {flags:#x}"
        ));
    }
    let masks = [word(92), word(96), word(100), word(104)];
    let has_alpha = flags & 1 != 0 && masks[3] != 0;
    let step = (bits / 8) as usize;
    let count = (w as usize).checked_mul(h as usize).ok_or("too large")?;
    let data = bytes
        .get(HEADER..HEADER + count.checked_mul(step).ok_or("too large")?)
        .ok_or("the DDS file is truncated")?;
    let channel = |value: u32, mask: u32| -> u8 {
        if mask == 0 {
            255
        } else {
            ((value & mask) >> mask.trailing_zeros()) as u8
        }
    };
    let mut rgba = Vec::with_capacity(count * 4);
    for pixel in data.chunks_exact(step) {
        let mut raw = [0u8; 4];
        raw[..step].copy_from_slice(pixel);
        let value = u32::from_le_bytes(raw);
        rgba.extend([
            channel(value, masks[0]),
            channel(value, masks[1]),
            channel(value, masks[2]),
            if has_alpha {
                channel(value, masks[3])
            } else {
                255
            },
        ]);
    }
    Ok((w, h, rgba))
}

/// Shrinks an RGBA image by `factor`, averaging each `factor` x `factor` square.
pub fn downscale(rgba: &[u8], w: u32, h: u32, factor: u32) -> (u32, u32, Vec<u8>) {
    let factor = factor.max(1);
    let (nw, nh) = (w / factor, h / factor);
    let n = factor * factor;
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        for x in 0..nw {
            let mut sum = [0u32; 4];
            for dy in 0..factor {
                for dx in 0..factor {
                    let at = (((y * factor + dy) * w + x * factor + dx) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += u32::from(rgba[at + c]);
                    }
                }
            }
            out.extend(sum.map(|s| ((s + n / 2) / n) as u8));
        }
    }
    (nw, nh, out)
}

#[cfg(test)]
mod tests {
    use super::{downscale, read};

    /// A DDS file of `w` x `h` with `fourcc` and block bytes.
    fn dds(w: u32, h: u32, fourcc: &[u8; 4], blocks: &[u8]) -> Vec<u8> {
        let mut b = b"DDS ".to_vec();
        b.extend(124u32.to_le_bytes());
        b.extend(0x1007u32.to_le_bytes());
        b.extend(h.to_le_bytes());
        b.extend(w.to_le_bytes());
        b.resize(84, 0);
        b.extend(fourcc);
        b.resize(128, 0);
        b.extend(blocks);
        b
    }

    /// An opaque BC1 colour block of one RGB565 colour.
    fn solid(c: u16) -> [u8; 8] {
        let [lo, hi] = c.to_le_bytes();
        [lo, hi, 0, 0, 0, 0, 0, 0]
    }

    /// An uncompressed DDS of `w` x `h` with `bits` per pixel, the channel
    /// masks and whether it has alpha.
    fn plain(w: u32, h: u32, bits: u32, masks: [u32; 4], alpha: bool, pixels: &[u8]) -> Vec<u8> {
        let mut b = b"DDS ".to_vec();
        b.extend(124u32.to_le_bytes());
        b.extend(0x1007u32.to_le_bytes());
        b.extend(h.to_le_bytes());
        b.extend(w.to_le_bytes());
        b.resize(76, 0);
        b.extend(32u32.to_le_bytes());
        b.extend((if alpha { 0x41u32 } else { 0x40 }).to_le_bytes());
        b.extend([0; 4]);
        b.extend(bits.to_le_bytes());
        for m in masks {
            b.extend(m.to_le_bytes());
        }
        b.resize(128, 0);
        b.extend(pixels);
        b
    }

    #[test]
    fn uncompressed_bgra_textures_decode() {
        // Blue, green, red, alpha in memory; two pixels: opaque red, half-clear green.
        let masks = [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000];
        let file = plain(2, 1, 32, masks, true, &[0, 0, 255, 255, 0, 255, 0, 128]);
        let (w, h, rgba) = read(&file).unwrap();
        assert_eq!((w, h), (2, 1), "sizes need not be whole blocks");
        assert_eq!(rgba, vec![255, 0, 0, 255, 0, 255, 0, 128]);
    }

    #[test]
    fn uncompressed_files_without_alpha_are_opaque() {
        let masks = [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0];
        let file = plain(1, 1, 24, masks, false, &[10, 20, 30]);
        let (_, _, rgba) = read(&file).unwrap();
        assert_eq!(rgba, vec![30, 20, 10, 255]);
    }

    #[test]
    fn dxt1_textures_decode() {
        let blocks: Vec<u8> = [solid(0xF800), solid(0x001F)].concat();
        let (w, h, rgba) = read(&dds(8, 4, b"DXT1", &blocks)).unwrap();
        assert_eq!((w, h), (8, 4));
        assert_eq!(&rgba[0..4], &[255, 0, 0, 255]);
        assert_eq!(
            &rgba[(4) * 4..(4) * 4 + 4],
            &[0, 0, 255, 255],
            "second block starts at x 4"
        );
    }

    #[test]
    fn dxt5_textures_use_the_colour_half_of_each_block() {
        let mut block = vec![0xAA; 8];
        block.extend(solid(0x07E0));
        let (_, _, rgba) = read(&dds(4, 4, b"DXT5", &block)).unwrap();
        assert_eq!(&rgba[0..4], &[0, 255, 0, 255]);
    }

    #[test]
    fn bad_files_are_errors() {
        let good = dds(8, 4, b"DXT1", &[solid(1), solid(1)].concat());
        assert!(read(&good[..100]).is_err(), "truncated header");
        assert!(read(&good[..good.len() - 1]).is_err(), "truncated blocks");
        assert!(
            read(&dds(8, 4, b"DX10", &[0; 16])).is_err(),
            "unsupported format"
        );
        assert!(
            read(&dds(6, 4, b"DXT1", &[0; 16])).is_err(),
            "not whole blocks"
        );
        assert!(read(b"PNG not a dds file with enough bytes to pass the header length check, padded out to more than one hundred and twenty-eight bytes...").is_err());
    }

    #[test]
    fn downscaling_averages_squares() {
        // 2x2 pixels: red, red, blue, blue -> one purple pixel.
        let rgba = [
            255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 255,
        ];
        assert_eq!(downscale(&rgba, 2, 2, 2), (1, 1, vec![128, 0, 128, 255]));
    }
}
