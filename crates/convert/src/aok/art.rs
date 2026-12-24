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

/// The text of the palette of `interfac.drs`, which also gives the terrains'
/// colours on the minimap.
pub fn palette_text(aok: &Path) -> Result<String, String> {
    let interfac = drs::files(&drs::read(aok, "interfac.drs")?)?;
    let bytes = interfac
        .get(&PALETTE_ID)
        .ok_or("interfac.drs has no palette")?;
    Ok(String::from_utf8_lossy(bytes).into_owned())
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

/// The resource id of the command buttons' icons in `interfac.drs`.
const COMMAND_ICONS_ID: i32 = 50721;

/// The command buttons the panel names, with their frame in
/// [`COMMAND_ICONS_ID`] (`U-HUD-1`: frames matched by looking at them).
const COMMAND_ICONS: [(&str, usize); 17] = [
    ("economic", 30),
    ("military", 31),
    ("back", 0),
    ("unload", 2),
    ("town_bell", 49),
    ("town_bell_back", 61),
    ("back_to_work", 64),
    ("Aggressive stance", 11),
    ("Defensive stance", 10),
    ("Stand ground stance", 9),
    ("No attack stance", 50),
    // The Market's, as its executable picks them (the same three to sell and
    // to buy).
    ("Sell 100 wood", 18),
    ("Sell 100 food", 19),
    ("Sell 100 stone", 21),
    ("Buy 100 wood", 18),
    ("Buy 100 food", 19),
    ("Buy 100 stone", 21),
];

/// Writes the command buttons' icons as `<out>/units/<name>.png`, where the
/// panel looks for the icon of a button by its name; returns how many.
pub fn export_command_icons(aok: &Path, out: &Path, report: &mut Report) -> Result<usize, String> {
    let interfac = drs::files(&drs::read(aok, "interfac.drs")?)?;
    let palette = slp::palette(
        interfac
            .get(&PALETTE_ID)
            .ok_or("interfac.drs has no palette")?,
    )?;
    let frames = slp::frames(
        interfac
            .get(&COMMAND_ICONS_ID)
            .ok_or("interfac.drs has no command icons")?,
        &palette,
    )?;
    let dir = out.join("units");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let mut written = 0;
    for (name, frame) in COMMAND_ICONS {
        let Some(Some(f)) = frames.get(frame) else {
            report.note("command icons missing");
            continue;
        };
        crate::sprites::write_png(
            &dir.join(format!("{name}.png")),
            f.width,
            f.height,
            png::ColorType::Rgba,
            &f.rgba,
        )?;
        written += 1;
    }
    Ok(written)
}

/// The mouse cursors of `interfac.drs` (`cursors.slp`, 51000) the game
/// shows, by the frame of the SLP: its pointer, sword (attack), hand
/// (gather), hammer (build and repair) and the stairs down (garrison).
pub const CURSORS: [(&str, usize); 5] = [
    ("pointer", 0),
    ("attack", 4),
    ("gather", 3),
    ("build", 7),
    ("garrison", 15),
];

/// Writes each of [`CURSORS`] to `<out>/<name>.png`, and their hotspots (the
/// frame's anchor) to `<out>/hotspots.txt`, a line `name x y` each; returns
/// how many.
pub fn export_cursors(aok: &Path, out: &Path, report: &mut Report) -> Result<usize, String> {
    let interfac = drs::files(&drs::read(aok, "interfac.drs")?)?;
    let palette = slp::palette(
        interfac
            .get(&PALETTE_ID)
            .ok_or("interfac.drs has no palette")?,
    )?;
    let frames = slp::frames(
        interfac.get(&51000).ok_or("interfac.drs has no cursors")?,
        &palette,
    )?;
    std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let mut hotspots = String::new();
    let mut written = 0;
    for (name, frame) in CURSORS {
        let Some(Some(f)) = frames.get(frame) else {
            report.note("mouse cursors missing");
            continue;
        };
        crate::sprites::write_png(
            &out.join(format!("{name}.png")),
            f.width,
            f.height,
            png::ColorType::Rgba,
            &f.rgba,
        )?;
        hotspots.push_str(&format!(
            "{name} {} {}\n",
            f.anchor_x.max(0),
            f.anchor_y.max(0)
        ));
        written += 1;
    }
    std::fs::write(out.join("hotspots.txt"), hotspots)
        .map_err(|e| format!("cannot write the cursor hotspots: {e}"))?;
    Ok(written)
}
