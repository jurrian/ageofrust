//! The Age of Kings' own art: sprites from `graphics.drs`, terrain from
//! `terrain.drs`, drawn with the palette in `interfac.drs`.

use std::collections::BTreeMap;
use std::path::Path;

use super::{drs, slp};
use crate::dat::Dat;
use crate::map::Report;

/// The palette's resource id in `interfac.drs`.
const PALETTE_ID: i32 = 50500;

/// The pixels of one tile's side in a terrain texture.
const CELL: u32 = 48;

/// The archives the art comes from, read once.
pub struct Art {
    pub graphics: BTreeMap<i32, Vec<u8>>,
    pub terrain: BTreeMap<i32, Vec<u8>>,
    pub palette: slp::Palette,
}

impl Art {
    /// Reads the archives from the install or CD at `aok`.
    pub fn read(aok: &Path) -> Result<Art, String> {
        let interfac = drs::files(&drs::read(aok, "interfac.drs")?)?;
        let palette = slp::palette(
            interfac
                .get(&PALETTE_ID)
                .ok_or("interfac.drs has no palette")?,
        )?;
        Ok(Art {
            graphics: drs::files(&drs::read(aok, "graphics.drs")?)?,
            terrain: drs::files(&drs::read(aok, "terrain.drs")?)?,
            palette,
        })
    }
}

/// The square texture of a terrain's diamond tiles, an n by n pattern (n²
/// frames: 10 for most, 6 for farms, 8 for ice, 3 for farms being built):
/// tile (ne, se) of the pattern is frame `ne + n se` (`U-ART-1`), and each
/// texel takes the pixel of the diamond the game's projection puts it on.
/// Gives the side in pixels, the tiles it covers and the pixels.
pub fn terrain_texture(
    frames: &[Option<crate::sprites::pack::Image>],
) -> Option<(u32, u32, Vec<u8>)> {
    let n = (frames.len() as f64).sqrt() as u32;
    if n == 0 || (n * n) as usize != frames.len() {
        return None;
    }
    let side = n * CELL;
    let mut rgba = vec![0u8; (side * side * 4) as usize];
    for v in 0..side {
        for u in 0..side {
            let (ne, se) = (u / CELL, v / CELL);
            let frame = frames.get((ne + n * se) as usize)?.as_ref()?;
            let (a, b) = (
                ((u % CELL) as f32 + 0.5) / CELL as f32,
                ((v % CELL) as f32 + 0.5) / CELL as f32,
            );
            // The game's projection (`view::phys_to_screen`), y down, with
            // the tile's corner at the diamond's left point.
            let half_w = (frame.width as f32 - 1.0) / 2.0;
            let half_h = (frame.height as f32 - 1.0) / 2.0;
            let px = ((a + b) * half_w).round() as u32;
            let py = (half_h - (a - b) * half_h).round() as u32;
            let (mut px, py) = (px.min(frame.width - 1), py.min(frame.height - 1));
            // On the diamond's clear edge, step towards its middle.
            let centre = frame.width / 2;
            let clear = |px: u32| frame.rgba[((py * frame.width + px) * 4 + 3) as usize] == 0;
            while clear(px) && px != centre {
                px = if px < centre { px + 1 } else { px - 1 };
            }
            let from = ((py * frame.width + px) * 4) as usize;
            let to = ((v * side + u) * 4) as usize;
            rgba[to..to + 4].copy_from_slice(&frame.rgba[from..from + 4]);
            rgba[to + 3] = 255;
        }
    }
    Some((side, n, rgba))
}

/// Writes `terrain/<filename>.png` for each enabled terrain from its SLP,
/// and `terrain/textures.ron` with how many tiles each covers; returns how
/// many were written.
pub fn export_terrains(
    dat: &Dat,
    art: &Art,
    out: &Path,
    report: &mut Report,
) -> Result<usize, String> {
    std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let mut tiles = BTreeMap::new();
    for terrain in dat
        .terrain_block
        .terrains
        .iter()
        .filter(|t| t.enabled != 0 && !t.filename.is_empty())
    {
        if tiles.contains_key(&terrain.filename) {
            continue;
        }
        let Some(bytes) = art.terrain.get(&terrain.slp_id) else {
            report.note("terrain textures missing");
            continue;
        };
        let frames = slp::frames(bytes, &art.palette)?;
        let Some((side, n, rgba)) = terrain_texture(&frames) else {
            report.note("terrain textures that are not a square pattern");
            continue;
        };
        crate::sprites::write_png(
            &out.join(format!("{}.png", terrain.filename)),
            side,
            side,
            png::ColorType::Rgba,
            &rgba,
        )?;
        tiles.insert(terrain.filename.clone(), n);
    }
    let ron = ron::ser::to_string(&tiles).map_err(|e| e.to_string())?;
    std::fs::write(out.join("textures.ron"), ron).map_err(|e| e.to_string())?;
    Ok(tiles.len())
}
