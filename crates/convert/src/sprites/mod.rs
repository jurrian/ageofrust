//! Exports the converted units' sprites as sheets with a manifest.

pub mod pack;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use oar_data::{SpriteDelta, SpriteGraphic, SpriteManifest, UnitGraphics};

use crate::dat::Dat;
use crate::map::Report;
use crate::map::units::{fixed, source};
use crate::sld::Sld;
use crate::sprites::pack::{Sheet, compose, pack};

/// The sprite files, relative to the game folder.
pub const GRAPHICS_DIR: &str = "resources/_common/drs/graphics";

/// The widest a sheet gets.
pub const MAX_SHEET_WIDTH: u32 = 4096;

/// What a unit shows, by role, as graphic ids.
fn roles(dat: &Dat, id: usize) -> [Option<usize>; 4] {
    let Some(unit) = source(dat, id) else {
        return [None; 4];
    };
    let graphic = |g: i16| {
        usize::try_from(g)
            .ok()
            .filter(|&g| dat.graphics.get(g).is_some_and(Option::is_some))
    };
    [
        graphic(unit.object.head.idle_graphic0),
        unit.moving.as_ref().and_then(|m| graphic(m.move_graphics)),
        unit.combat
            .as_ref()
            .and_then(|c| graphic(c.tail.attack_sprite_id)),
        graphic(unit.object.head.dying_graphic),
    ]
}

/// A building's annex units with their offsets in tiles.
fn annexes(dat: &Dat, id: usize) -> Vec<(usize, f32, f32)> {
    let Some(building) = source(dat, id).and_then(|u| u.building.as_ref()) else {
        return Vec::new();
    };
    building
        .building_annex
        .iter()
        .filter_map(|a| Some((usize::try_from(a.unit_id).ok()?, a.misplaced0, a.misplaced1)))
        .collect()
}

/// Screen pixels of an offset in tiles: a tile is 96 by 48 pixels.
fn tile_to_pixels(a: f32, b: f32) -> (i32, i32) {
    (
        ((a + b) * 48.0).round() as i32,
        ((b - a) * 24.0).round() as i32,
    )
}

/// The graphics to export for the units and their annexes, with deltas.
pub fn graphics_of(dat: &Dat, units: &BTreeMap<usize, String>) -> Vec<usize> {
    let annex_ids = units
        .keys()
        .flat_map(|&id| annexes(dat, id))
        .map(|(a, _, _)| a);
    let mut todo: Vec<usize> = units
        .keys()
        .copied()
        .chain(annex_ids)
        .flat_map(|id| roles(dat, id))
        .flatten()
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(g) = todo.pop() {
        if !seen.insert(g) {
            continue;
        }
        if let Some(Some(graphic)) = dat.graphics.get(g) {
            todo.extend(
                graphic
                    .deltas
                    .iter()
                    .filter_map(|d| usize::try_from(d.graphic_id).ok()),
            );
        }
    }
    seen.into_iter()
        .filter(|&g| dat.graphics.get(g).is_some_and(Option::is_some))
        .collect()
}

fn write_png(
    path: &Path,
    width: u32,
    height: u32,
    color: png::ColorType,
    data: &[u8],
) -> Result<u64, String> {
    let file = File::create(path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), width.max(1), height.max(1));
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    let channels = if color == png::ColorType::Rgba { 4 } else { 1 };
    let blank;
    let data = if width == 0 || height == 0 {
        blank = vec![0u8; channels];
        &blank[..]
    } else {
        data
    };
    writer.write_image_data(data).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

/// Decodes graphic `g` and writes its sheets; returns its manifest entry and
/// the bytes written.
pub fn export_graphic(
    dat: &Dat,
    g: usize,
    game: &Path,
    out: &Path,
) -> Result<(SpriteGraphic, u64), String> {
    let graphic = dat.graphics[g].as_ref().ok_or("absent graphic")?;
    let path = game
        .join(GRAPHICS_DIR)
        .join(format!("{}.sld", graphic.filename));
    let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let sld = Sld::read(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let angles = graphic.head.angle_count.max(1);
    let per_angle = graphic.head.frame_count.max(1);
    let wanted = usize::from(angles) * usize::from(per_angle);
    let images: Vec<_> = sld.frames.iter().take(wanted).map(compose).collect();
    let (
        Sheet {
            width,
            height,
            rgba,
            mask,
        },
        mut frames,
    ) = pack(&images, MAX_SHEET_WIDTH);
    frames.resize(wanted, Default::default());
    let mut written = write_png(
        &out.join(format!("{}.png", graphic.filename)),
        width,
        height,
        png::ColorType::Rgba,
        &rgba,
    )?;
    if let Some(mask) = &mask {
        written += write_png(
            &out.join(format!("{}_mask.png", graphic.filename)),
            width,
            height,
            png::ColorType::Grayscale,
            mask,
        )?;
    }
    let deltas = graphic
        .deltas
        .iter()
        .filter_map(|d| {
            // A delta without a graphic shifts the graphic itself.
            let other = match usize::try_from(d.graphic_id) {
                Ok(id) => dat.graphics.get(id)?.as_ref()?,
                Err(_) => graphic,
            };
            Some(SpriteDelta {
                graphic: other.filename.clone(),
                offset_x: d.offset_x.into(),
                offset_y: d.offset_y.into(),
            })
        })
        .collect();
    let entry = SpriteGraphic {
        angles,
        frames_per_angle: per_angle,
        frame_time: fixed(graphic.head.frame_rate).max(oar_core::Fixed::ZERO),
        frames,
        deltas,
        mask: mask.is_some(),
        sheet_width: width,
        sheet_height: height,
    };
    Ok((entry, written))
}

/// Exports the sprites of `units` (source id to converted name) into `out`,
/// decoding on `threads` threads; returns the manifest and bytes written.
pub fn export(
    dat: &Dat,
    units: &BTreeMap<usize, String>,
    game: &Path,
    out: &Path,
    threads: usize,
    report: &mut Report,
) -> Result<(SpriteManifest, u64), String> {
    std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let todo = graphics_of(dat, units);
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&g) = todo.get(i) else { break };
                    let result = export_graphic(dat, g, game, out);
                    results
                        .lock()
                        .expect("no thread panicked holding the lock")
                        .push((g, result));
                }
            });
        }
    });
    let mut manifest = SpriteManifest::default();
    let mut bytes = 0;
    let mut exported = BTreeSet::new();
    for (g, result) in results
        .into_inner()
        .expect("no thread panicked holding the lock")
    {
        match result {
            Ok((entry, written)) => {
                bytes += written;
                exported.insert(g);
                let name = dat.graphics[g]
                    .as_ref()
                    .expect("exported graphics exist")
                    .filename
                    .clone();
                manifest.graphics.insert(name, entry);
            }
            Err(e) if e.starts_with("cannot read") => report.note("sprite files missing"),
            Err(_) => report.note("sprite files that do not decode"),
        }
    }
    for (&id, name) in units {
        let name_of = |g: Option<usize>| {
            g.filter(|g| exported.contains(g))
                .and_then(|g| dat.graphics[g].as_ref())
                .map(|gr| gr.filename.clone())
        };
        let [idle, walk, attack, death] = roles(dat, id);
        let annexes = annexes(dat, id)
            .into_iter()
            .filter_map(|(annex, a, b)| {
                let graphic = name_of(roles(dat, annex)[0])?;
                let (offset_x, offset_y) = tile_to_pixels(a, b);
                Some(SpriteDelta {
                    graphic,
                    offset_x,
                    offset_y,
                })
            })
            .collect();
        manifest.units.insert(
            name.clone(),
            UnitGraphics {
                idle: name_of(idle),
                walk: name_of(walk),
                attack: name_of(attack),
                death: name_of(death),
                annexes,
            },
        );
    }
    Ok((manifest, bytes))
}

/// The terrain textures, relative to the game folder.
pub const TERRAIN_DIR: &str = "resources/_common/terrain/textures/2x";

/// How much terrain textures are shrunk: 2048 to 512 pixels.
const TERRAIN_SHRINK: u32 = 4;

/// Writes `terrain/<filename>.png` for each enabled terrain with a texture
/// in a supported format; returns how many were written.
pub fn export_terrains(
    dat: &Dat,
    game: &Path,
    out: &Path,
    report: &mut Report,
) -> Result<usize, String> {
    std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let mut done = BTreeSet::new();
    for terrain in dat
        .terrain_block
        .terrains
        .iter()
        .filter(|t| t.enabled != 0 && !t.filename.is_empty())
    {
        if !done.insert(terrain.filename.clone()) {
            continue;
        }
        let Ok(bytes) = std::fs::read(
            game.join(TERRAIN_DIR)
                .join(format!("{}.dds", terrain.filename)),
        ) else {
            report.note("terrain textures missing");
            continue;
        };
        match crate::dds::read(&bytes) {
            Ok((w, h, rgba)) => {
                let (w, h, rgba) = crate::dds::downscale(&rgba, w, h, TERRAIN_SHRINK);
                write_png(
                    &out.join(format!("{}.png", terrain.filename)),
                    w,
                    h,
                    png::ColorType::Rgba,
                    &rgba,
                )?;
            }
            Err(_) => report.note("terrain textures in unsupported formats"),
        }
    }
    Ok(done.len())
}
