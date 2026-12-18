//! Decodes DE2's `.sld` sprites: per frame, a colour layer and optional
//! shadow and player colour masks, stored as BC1 and BC4 blocks.

use crate::reader::{DatError, ErrorKind, Reader, Result};

/// Size of the file header; layers are padded to 4 bytes after it.
const HEADER: usize = 16;

/// A decoded layer: its place in the frame's canvas and its pixels, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer<T> {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<T>,
}

/// One frame: a canvas with a hotspot, and its layers.
#[derive(Clone, Debug, PartialEq)]
pub struct SldFrame {
    pub width: u16,
    pub height: u16,
    /// The point of the canvas that sits on the unit's position.
    pub hotspot_x: i16,
    pub hotspot_y: i16,
    /// RGBA colour.
    pub main: Option<Layer<[u8; 4]>>,
    /// Shadow darkness.
    pub shadow: Option<Layer<u8>>,
    /// Where player colour goes, and how strongly.
    pub player: Option<Layer<u8>>,
}

/// A decoded `.sld` file.
#[derive(Clone, Debug, PartialEq)]
pub struct Sld {
    pub frames: Vec<SldFrame>,
}

/// Expands a 5- or 6-bit channel to 8 bits by repeating its high bits.
fn expand(v: u16, bits: u32) -> u16 {
    (v << (8 - bits)) | (v >> (2 * bits - 8))
}

fn rgb565(c: u16) -> [u16; 3] {
    [
        expand(c >> 11, 5),
        expand((c >> 5) & 0x3f, 6),
        expand(c & 0x1f, 5),
    ]
}

/// Decodes a BC1 (DXT1) block into 16 RGBA pixels, row by row.
pub fn bc1(block: [u8; 8]) -> [[u8; 4]; 16] {
    let c0 = u16::from_le_bytes([block[0], block[1]]);
    let c1 = u16::from_le_bytes([block[2], block[3]]);
    let (a, b) = (rgb565(c0), rgb565(c1));
    let opaque = |c: [u16; 3]| [c[0] as u8, c[1] as u8, c[2] as u8, 255];
    let mix = |wa: u16, wb: u16, div: u16, round: u16| {
        opaque([0, 1, 2].map(|i| (wa * a[i] + wb * b[i] + round) / div))
    };
    let table = if c0 > c1 {
        [opaque(a), opaque(b), mix(2, 1, 3, 1), mix(1, 2, 3, 1)]
    } else {
        [opaque(a), opaque(b), mix(1, 1, 2, 0), [0, 0, 0, 0]]
    };
    let indices = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    std::array::from_fn(|i| table[((indices >> (2 * i)) & 0b11) as usize])
}

/// Decodes a BC4 block into 16 single-channel values, row by row.
pub fn bc4(block: [u8; 8]) -> [u8; 16] {
    let (a, b) = (u16::from(block[0]), u16::from(block[1]));
    let mut table = [0u16; 8];
    table[0] = a;
    table[1] = b;
    if a > b {
        for i in 1..7 {
            table[i + 1] = ((7 - i as u16) * a + i as u16 * b) / 7;
        }
    } else {
        for i in 1..5 {
            table[i + 1] = ((5 - i as u16) * a + i as u16 * b) / 5;
        }
        table[6] = 0;
        table[7] = 255;
    }
    let half =
        |bytes: &[u8]| u32::from(bytes[0]) | u32::from(bytes[1]) << 8 | u32::from(bytes[2]) << 16;
    let (lo, hi) = (half(&block[2..5]), half(&block[5..8]));
    std::array::from_fn(|i| {
        let bits = if i < 8 {
            lo >> (3 * i)
        } else {
            hi >> (3 * (i - 8))
        };
        table[(bits & 0b111) as usize] as u8
    })
}

/// A layer as 4x4 blocks, kept for the next frame to reuse.
#[derive(Clone)]
struct Blocks<T> {
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    blocks: Vec<Option<[T; 16]>>,
}

impl<T: Copy + Default> Blocks<T> {
    fn columns(&self) -> usize {
        usize::from(self.width).div_ceil(4)
    }

    /// The block of this layer at canvas position (`cx`, `cy`) in pixels.
    fn at_canvas(&self, cx: i32, cy: i32) -> Option<[T; 16]> {
        let (bx, by) = (
            (cx - i32::from(self.x)).div_euclid(4),
            (cy - i32::from(self.y)).div_euclid(4),
        );
        let rows = usize::from(self.height).div_ceil(4);
        let (bx, by) = (usize::try_from(bx).ok()?, usize::try_from(by).ok()?);
        if bx >= self.columns() || by >= rows {
            return None;
        }
        self.blocks[by * self.columns() + bx]
    }

    fn pixels(&self, empty: T) -> Layer<T> {
        let (w, h) = (usize::from(self.width), usize::from(self.height));
        let mut pixels = vec![empty; w * h];
        for (i, block) in self.blocks.iter().enumerate() {
            let Some(block) = block else { continue };
            let (bx, by) = (i % self.columns() * 4, i / self.columns() * 4);
            for (p, &value) in block.iter().enumerate() {
                let (x, y) = (bx + p % 4, by + p / 4);
                if x < w && y < h {
                    pixels[y * w + x] = value;
                }
            }
        }
        Layer {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
            pixels,
        }
    }
}

/// Reads one layer's commands and blocks into a block grid.
fn decode<T: Copy + Default>(
    r: &mut Reader<'_>,
    (x, y, width, height): (u16, u16, u16, u16),
    reuse: Option<&Blocks<T>>,
    block: impl Fn([u8; 8]) -> [T; 16],
    field: &str,
) -> Result<Blocks<T>> {
    let mut layer = Blocks {
        x,
        y,
        width,
        height,
        blocks: Vec::new(),
    };
    let total = layer.columns() * usize::from(height).div_ceil(4);
    let commands = usize::from(r.u16(field)?);
    let pairs = r.array(commands, |r| Ok((r.u8(field)?, r.u8(field)?)))?;
    layer.blocks.reserve(total);
    for (skip, draw) in pairs {
        if layer.blocks.len() + usize::from(skip) + usize::from(draw) > total {
            return Err(r.error(field, ErrorKind::Invalid(i64::from(skip) + i64::from(draw))));
        }
        for _ in 0..skip {
            let i = layer.blocks.len();
            let (cx, cy) = (
                i32::from(x) + (i % layer.columns()) as i32 * 4,
                i32::from(y) + (i / layer.columns()) as i32 * 4,
            );
            layer
                .blocks
                .push(reuse.and_then(|prev| prev.at_canvas(cx, cy)));
        }
        for _ in 0..draw {
            let bytes: [u8; 8] = r.bytes(8, field)?.try_into().expect("8 bytes were read");
            layer.blocks.push(Some(block(bytes)));
        }
    }
    layer.blocks.resize(total, None);
    Ok(layer)
}

impl Sld {
    /// Decodes a whole file.
    pub fn read(bytes: &[u8]) -> Result<Sld> {
        let mut r = Reader::new(bytes);
        if r.bytes(4, "signature")? != b"SLDX" {
            return Err(DatError {
                field: "signature".into(),
                offset: 0,
                kind: ErrorKind::Invalid(0),
            });
        }
        r.skip(2, "version")?;
        let count = usize::from(r.u16("frame count")?);
        r.skip(8, "header")?;
        let mut frames = Vec::new();
        let (mut prev_main, mut prev_shadow, mut prev_player) = (None, None, None);
        for index in 0..count {
            let field = format!("frame {index}");
            let width = r.u16(&field)?;
            let height = r.u16(&field)?;
            let hotspot_x = r.i16(&field)?;
            let hotspot_y = r.i16(&field)?;
            let kinds = r.u8(&field)?;
            r.skip(3, &field)?;
            let mut frame = SldFrame {
                width,
                height,
                hotspot_x,
                hotspot_y,
                main: None,
                shadow: None,
                player: None,
            };
            let mut area = (0, 0, 0, 0);
            for bit in 0..5 {
                if kinds & (1 << bit) == 0 {
                    continue;
                }
                let start = r.offset();
                let length = usize::try_from(r.u32(&field)?).unwrap_or(usize::MAX);
                let end = start.saturating_add(length);
                let reuse = |flags: u8| flags & 0x80 != 0 && index > 0;
                match bit {
                    0 | 1 => {
                        let (x1, y1, x2, y2) = (
                            r.u16(&field)?,
                            r.u16(&field)?,
                            r.u16(&field)?,
                            r.u16(&field)?,
                        );
                        let flags = r.u8(&field)?;
                        r.skip(1, &field)?;
                        let here = (x1, y1, x2.saturating_sub(x1), y2.saturating_sub(y1));
                        if bit == 0 {
                            area = here;
                            let prev = prev_main.as_ref().filter(|_| reuse(flags));
                            let layer = decode(&mut r, here, prev, bc1, &field)?;
                            frame.main = Some(layer.pixels([0; 4]));
                            prev_main = Some(layer);
                        } else {
                            let prev = prev_shadow.as_ref().filter(|_| reuse(flags));
                            let layer = decode(&mut r, here, prev, bc4, &field)?;
                            frame.shadow = Some(layer.pixels(0));
                            prev_shadow = Some(layer);
                        }
                    }
                    4 => {
                        let flags = r.u8(&field)?;
                        r.skip(1, &field)?;
                        let prev = prev_player.as_ref().filter(|_| reuse(flags));
                        let layer = decode(&mut r, area, prev, bc4, &field)?;
                        frame.player = Some(layer.pixels(0));
                        prev_player = Some(layer);
                    }
                    // Outline and damage layers are not used.
                    _ => {}
                }
                if end < r.offset() || end > bytes.len() {
                    return Err(r.error(
                        &field,
                        ErrorKind::Invalid(i64::try_from(length).unwrap_or(i64::MAX)),
                    ));
                }
                let padded = end + (4 - (end - HEADER) % 4) % 4;
                r.skip(padded.min(bytes.len()) - r.offset(), &field)?;
            }
            frames.push(frame);
        }
        Ok(Sld { frames })
    }
}

#[cfg(test)]
mod tests {
    use super::{Sld, bc1, bc4};

    #[test]
    fn bc1_blocks_decode_with_transparency() {
        let pixels = bc1([0x00, 0x00, 0x82, 0x10, 0xFB, 0x37, 0x17, 0x77]);
        assert_eq!(
            pixels[0][3], 0,
            "index 3 is transparent when color0 <= color1"
        );
        assert_eq!(pixels[1], [8, 8, 8, 255], "index 2 is the average");
        assert_eq!(pixels[5], [16, 16, 16, 255], "index 1 is color1");
        assert_eq!(pixels[7], [0, 0, 0, 255], "index 0 is color0");
        let white = bc1([0xFF, 0xFF, 0x00, 0x00, 0, 0, 0, 0]);
        assert_eq!(
            white[0],
            [255, 255, 255, 255],
            "bits are replicated to full range"
        );
    }

    #[test]
    fn bc4_blocks_decode_eight_levels() {
        let v = bc4([0x10, 0x82, 0x33, 0x45, 0xFB, 0x37, 0x17, 0x77]);
        assert_eq!(&v[..4], &[61, 0, 84, 38]);
        assert_eq!(v[4], 84);
        assert_eq!(v[7], 255);
    }

    /// Bytes of an SLD file built frame by frame.
    struct File(Vec<u8>);

    impl File {
        fn new(frames: u16) -> File {
            let mut b = b"SLDX".to_vec();
            b.extend(4u16.to_le_bytes());
            b.extend(frames.to_le_bytes());
            b.extend([0, 0, 0x10, 0, 0, 0, 0, 0xff]);
            File(b)
        }

        fn frame(&mut self, index: u16, layers: u8) {
            for v in [64u16, 64, 32, 40] {
                self.0.extend(v.to_le_bytes());
            }
            self.0.extend([layers, 1]);
            self.0.extend(index.to_le_bytes());
        }

        /// A main (BC1) layer at (x, y) of w x h with commands and blocks.
        fn main(
            &mut self,
            (x, y, w, h): (u16, u16, u16, u16),
            reuse: bool,
            commands: &[(u8, u8)],
            blocks: &[[u8; 8]],
        ) {
            let mut layer = Vec::new();
            for v in [x, y, x + w, y + h] {
                layer.extend(v.to_le_bytes());
            }
            layer.extend([if reuse { 0x80 } else { 0 }, 1]);
            layer.extend(u16::try_from(commands.len()).unwrap().to_le_bytes());
            for &(skip, draw) in commands {
                layer.extend([skip, draw]);
            }
            for block in blocks {
                layer.extend(block);
            }
            let len = u32::try_from(layer.len() + 4).unwrap();
            self.0.extend(len.to_le_bytes());
            self.0.extend(layer);
            while !self.0.len().is_multiple_of(4) {
                self.0.push(0);
            }
        }
    }

    /// A solid opaque block of colour `c` (RGB565).
    fn solid(c: u16) -> [u8; 8] {
        let [lo, hi] = c.to_le_bytes();
        [lo, hi, 0, 0, 0, 0, 0, 0]
    }

    #[test]
    fn commands_skip_and_draw_blocks_across_rows() {
        let mut f = File::new(1);
        f.frame(0, 0x01);
        let blocks = vec![solid(0xFFFF); 9];
        f.main((0, 0, 32, 12), false, &[(3, 1), (7, 4), (5, 4)], &blocks);
        let sld = Sld::read(&f.0).unwrap();
        let main = sld.frames[0].main.as_ref().unwrap();
        assert_eq!((main.width, main.height), (32, 12));
        let opaque = |bx: usize, by: usize| main.pixels[by * 4 * 32 + bx * 4][3] == 255;
        let drawn: Vec<(usize, usize)> = (0..3)
            .flat_map(|by| (0..8).map(move |bx| (bx, by)))
            .filter(|&(bx, by)| opaque(bx, by))
            .collect();
        assert_eq!(
            drawn,
            vec![
                (3, 0),
                (3, 1),
                (4, 1),
                (5, 1),
                (6, 1),
                (4, 2),
                (5, 2),
                (6, 2),
                (7, 2)
            ]
        );
        assert_eq!((sld.frames[0].hotspot_x, sld.frames[0].hotspot_y), (32, 40));
    }

    #[test]
    fn skipped_blocks_can_reuse_the_previous_frame() {
        let mut f = File::new(2);
        f.frame(0, 0x01);
        f.main(
            (0, 0, 8, 4),
            false,
            &[(0, 2)],
            &[solid(0xF800), solid(0x001F)],
        );
        f.frame(1, 0x01);
        // One block at canvas x 4: the previous frame's second block.
        f.main((4, 0, 4, 4), true, &[(1, 0)], &[]);
        let sld = Sld::read(&f.0).unwrap();
        let second = sld.frames[1].main.as_ref().unwrap();
        assert_eq!(
            second.pixels[0],
            [0, 0, 255, 255],
            "blue, from the previous frame's block at x 4"
        );
    }

    #[test]
    fn truncated_files_are_errors() {
        let mut f = File::new(1);
        f.frame(0, 0x01);
        f.main(
            (0, 0, 8, 4),
            false,
            &[(0, 2)],
            &[solid(0xFFFF), solid(0xFFFF)],
        );
        for cut in [3, 20, f.0.len() - 6] {
            assert!(Sld::read(&f.0[..cut]).is_err(), "cut at {cut}");
        }
        let mut too_many = File::new(1);
        too_many.frame(0, 0x01);
        too_many.main((0, 0, 4, 4), false, &[(200, 0)], &[]);
        assert!(
            Sld::read(&too_many.0).is_err(),
            "commands past the layer's blocks"
        );
    }
}
