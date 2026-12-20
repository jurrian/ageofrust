//! The Age of Kings' sprites: SLP version 2.0N, palette-indexed frames of
//! row commands, and its JASC palettes.

use crate::sprites::pack::Image;

/// The palette index of the first player colour shade: player 1's colours
/// are 16 to 23 (the AoK palette has eight players' eight shades from 16).
pub const PLAYER_BASE: u8 = 16;

/// The alpha of a shadow pixel.
const SHADOW_ALPHA: u8 = 128;

/// A palette: 256 colours.
pub type Palette = [[u8; 3]; 256];

/// Reads a JASC palette (`JASC-PAL`, `0100`, a count, then one `r g b` a line).
pub fn palette(text: &[u8]) -> Result<Palette, String> {
    let text = String::from_utf8_lossy(text);
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    if lines.next() != Some("JASC-PAL") {
        return Err("not a JASC palette".into());
    }
    lines.next();
    lines.next();
    let mut out = [[0u8; 3]; 256];
    for (slot, line) in out.iter_mut().zip(lines) {
        let rgb: Vec<u8> = line
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        if let [r, g, b] = rgb[..] {
            *slot = [r, g, b];
        }
    }
    Ok(out)
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn i32_at(b: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The frames of an SLP, in its order, drawn with `palette`. Player colour
/// pixels are drawn in player 1's shades and marked in the mask, which the
/// game tints with each player's colour. Empty frames are `None`.
pub fn frames(slp: &[u8], palette: &Palette) -> Result<Vec<Option<Image>>, String> {
    let bad = || "the SLP is cut short".to_string();
    let count = usize::try_from(i32_at(slp, 4).ok_or_else(bad)?).map_err(|_| bad())?;
    (0..count)
        .map(|f| {
            let at = 32 + 32 * f;
            let commands = u32_at(slp, at).ok_or_else(bad)? as usize;
            let outlines = u32_at(slp, at + 4).ok_or_else(bad)? as usize;
            let width = i32_at(slp, at + 16).ok_or_else(bad)?;
            let height = i32_at(slp, at + 20).ok_or_else(bad)?;
            let hotspot_x = i32_at(slp, at + 24).ok_or_else(bad)?;
            let hotspot_y = i32_at(slp, at + 28).ok_or_else(bad)?;
            frame(slp, commands, outlines, width, height, palette)
                .map(|f| {
                    f.map(|(rgba, mask)| Image {
                        width: width as u32,
                        height: height as u32,
                        rgba,
                        mask: mask.iter().any(|&m| m > 0).then_some(mask),
                        anchor_x: hotspot_x,
                        anchor_y: hotspot_y,
                    })
                })
                .ok_or_else(bad)
        })
        .collect()
}

/// One frame's pixels and player colour mask; `None` inside means empty,
/// `None` outside means the data ran short.
#[allow(clippy::type_complexity)]
fn frame(
    slp: &[u8],
    commands: usize,
    outlines: usize,
    width: i32,
    height: i32,
    palette: &Palette,
) -> Option<Option<(Vec<u8>, Vec<u8>)>> {
    if width <= 0 || height <= 0 || width > 4096 || height > 4096 {
        return Some(None);
    }
    let (w, h) = (width as usize, height as usize);
    let mut rgba = vec![0u8; w * h * 4];
    let mut mask = vec![0u8; w * h];
    let mut any = false;
    for y in 0..h {
        let left = u16_at(slp, outlines + 4 * y)?;
        let right = u16_at(slp, outlines + 4 * y + 2)?;
        if left == 0x8000 || right == 0x8000 {
            continue;
        }
        let mut x = usize::from(left);
        let mut at = u32_at(slp, commands + 4 * y)? as usize;
        let mut put = |x: &mut usize, rgb: [u8; 3], alpha: u8, player: bool| {
            if *x < w {
                let p = y * w + *x;
                rgba[p * 4..p * 4 + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
                if player {
                    mask[p] = 255;
                }
                any = true;
            }
            *x += 1;
        };
        loop {
            let cmd = *slp.get(at)?;
            at += 1;
            // A count in the high bits, or in the next byte when they are 0.
            let mut long = |shift: u8| -> Option<usize> {
                let n = usize::from(cmd >> shift);
                if n > 0 {
                    return Some(n);
                }
                let n = usize::from(*slp.get(at)?);
                at += 1;
                Some(n)
            };
            match cmd & 0x0f {
                0x0f => break,
                0x00 | 0x04 | 0x08 | 0x0c => {
                    for _ in 0..usize::from(cmd >> 2) {
                        let c = *slp.get(at)?;
                        at += 1;
                        put(&mut x, palette[usize::from(c)], 255, false);
                    }
                }
                0x01 | 0x05 | 0x09 | 0x0d => x += usize::from(cmd >> 2),
                0x02 => {
                    let n = (usize::from(cmd & 0xf0) << 4) + usize::from(*slp.get(at)?);
                    at += 1;
                    for _ in 0..n {
                        let c = *slp.get(at)?;
                        at += 1;
                        put(&mut x, palette[usize::from(c)], 255, false);
                    }
                }
                0x03 => {
                    let n = (usize::from(cmd & 0xf0) << 4) + usize::from(*slp.get(at)?);
                    at += 1;
                    x += n;
                }
                0x06 => {
                    for _ in 0..long(4)? {
                        let c = *slp.get(at)?;
                        at += 1;
                        let index = c.wrapping_add(PLAYER_BASE);
                        put(&mut x, palette[usize::from(index)], 255, true);
                    }
                }
                0x07 => {
                    let n = long(4)?;
                    let c = *slp.get(at)?;
                    at += 1;
                    for _ in 0..n {
                        put(&mut x, palette[usize::from(c)], 255, false);
                    }
                }
                0x0a => {
                    let n = long(4)?;
                    let c = *slp.get(at)?;
                    at += 1;
                    let index = c.wrapping_add(PLAYER_BASE);
                    for _ in 0..n {
                        put(&mut x, palette[usize::from(index)], 255, true);
                    }
                }
                0x0b => {
                    for _ in 0..long(4)? {
                        put(&mut x, [0, 0, 0], SHADOW_ALPHA, false);
                    }
                }
                0x0e => match cmd {
                    // Outlines drawn when a unit is behind a building: left out.
                    0x4e | 0x6e => x += 1,
                    0x5e | 0x7e => {
                        x += usize::from(*slp.get(at)?);
                        at += 1;
                    }
                    // Flip and colour-table switches: nothing to draw.
                    _ => {}
                },
                _ => return None,
            }
        }
    }
    Some(any.then_some((rgba, mask)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An SLP of one 3x2 frame: row 0 is a colour pixel, a skip and a player
    /// pixel; row 1 is empty.
    fn sample() -> Vec<u8> {
        let mut b = b"2.0N".to_vec();
        b.extend(1i32.to_le_bytes());
        b.extend([0u8; 24]);
        let outlines = 64u32;
        let commands = outlines + 8;
        let rows = commands + 8;
        for v in [commands, outlines, 0, 0] {
            b.extend(v.to_le_bytes());
        }
        for v in [3i32, 2, 1, 1] {
            b.extend(v.to_le_bytes());
        }
        b.extend([0, 0, 0, 0, 0x00, 0x80, 0x00, 0x80]);
        b.extend(rows.to_le_bytes());
        b.extend((rows + 6).to_le_bytes());
        // Row 0: one colour pixel (index 1), skip 1, one player pixel (shade 2).
        b.extend([0x04, 1, 0x05, 0x16, 2, 0x0f]);
        b
    }

    #[test]
    fn colour_skip_and_player_pixels_are_drawn() {
        let mut pal = [[0u8; 3]; 256];
        pal[1] = [10, 20, 30];
        pal[18] = [0, 0, 200];
        let frames = frames(&sample(), &pal).unwrap();
        let img = frames[0].as_ref().unwrap();
        assert_eq!((img.width, img.height, img.anchor_x), (3, 2, 1));
        assert_eq!(&img.rgba[0..4], &[10, 20, 30, 255]);
        assert_eq!(img.rgba[7], 0, "the skipped pixel stays clear");
        assert_eq!(&img.rgba[8..12], &[0, 0, 200, 255]);
        assert_eq!(img.mask.as_ref().unwrap()[..3], [0, 0, 255]);
    }
}
