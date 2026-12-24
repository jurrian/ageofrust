//! Exports the converted units' sprites as sheets with a manifest.

pub mod pack;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use oar_data::{JobGraphics, SpriteDelta, SpriteGraphic, SpriteManifest, UnitGraphics};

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

/// The villager's job variants: forager, farmer, lumberjack, gold miner,
/// stone miner, builder, repairer, and the hunter, twice: shooting (`hunt`,
/// whose work is its attack animation) and butchering a carcass
/// (`butcher`). The last value is whether the work is the attack animation.
const JOBS: [(&str, usize, bool); 9] = [
    ("food", 120, false),
    ("farm", 259, false),
    ("wood", 123, false),
    ("gold", 579, false),
    ("stone", 124, false),
    ("build", 118, false),
    ("repair", 156, false),
    ("hunt", 122, true),
    ("butcher", 122, false),
];

/// Task types whose own graphics are the carcass-butchering ones: AoK's
/// hunt task (110) names its working graphic, the other tasks (gather 5,
/// build 101, repair 106) show their work in the proceeding graphic.
const HUNT_TASK: i16 = 110;

/// Per job, the graphic ids of its idle, walk, work and carry-walk: from
/// the variant, its gather command's sprites, and its attack graphic when
/// the command has no work sprite.
pub fn villager_jobs(dat: &Dat) -> BTreeMap<String, [Option<usize>; 4]> {
    let graphic = |g: i16| {
        usize::try_from(g)
            .ok()
            .filter(|&g| dat.graphics.get(g).is_some_and(Option::is_some))
    };
    JOBS.iter()
        .filter_map(|&(job, id, shoots)| {
            let unit = dat.civs.get(1)?.units.get(id)?.as_ref()?;
            let commands = dat
                .unit_tasks
                .get(id)
                .and_then(Option::as_ref)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let attack = unit
                .combat
                .as_ref()
                .and_then(|c| graphic(c.tail.attack_sprite_id));
            // A task shows its work in its proceeding graphic, a hunt task in
            // its working one; a graphic is never the unit's fighting one
            // unless the job is shooting.
            let work = attack.filter(|_| shoots).or_else(|| {
                commands.iter().find_map(|c| {
                    let (first, second) = if c.kind == HUNT_TASK {
                        (c.work_sprite_id, c.proceed_sprite_id)
                    } else {
                        (c.proceed_sprite_id, c.work_sprite_id)
                    };
                    graphic(first).or_else(|| graphic(second))
                })
            });
            let carry = commands.iter().find_map(|c| graphic(c.carry_sprite_id));
            let ids = [
                graphic(unit.object.head.idle_graphic0),
                unit.moving.as_ref().and_then(|m| graphic(m.move_graphics)),
                work,
                carry,
            ];
            Some((job.to_string(), ids))
        })
        .collect()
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

/// The garrison graphic of a unit, if it has one.
fn garrison_graphic(dat: &Dat, id: usize) -> Option<&crate::dat::graphics::Graphic> {
    let g = source(dat, id)?
        .creatable
        .as_ref()
        .map(|c| c.tail.garrison_graphic)?;
    dat.graphics.get(usize::try_from(g).ok()?)?.as_ref()
}

/// The graphic of the flag a monastery shows with a relic inside: the
/// standing graphic of The Age of Kings' unit 720 ("FLAGM").
const RELIC_FLAG_UNIT: usize = 720;

/// The graphic of the flag at a gather point ("WAYPT_NN"): The Age of Kings'
/// executable makes it from graphic 2962 (`0xb92`).
const GATHER_FLAG_GRAPHIC: usize = 2962;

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
    for &id in units.keys() {
        if let Some(g) = garrison_graphic(dat, id) {
            todo.extend(
                g.deltas
                    .iter()
                    .filter_map(|d| usize::try_from(d.graphic_id).ok()),
            );
        }
    }
    todo.extend(roles(dat, RELIC_FLAG_UNIT)[0]);
    todo.push(GATHER_FLAG_GRAPHIC);
    if units.contains_key(&crate::map::VILLAGER) {
        todo.extend(villager_jobs(dat).values().flatten().flatten());
    }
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

pub fn write_png(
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
    encoder.set_compression(png::Compression::Balanced);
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
/// Where the sprites come from.
#[derive(Clone, Copy)]
pub enum Art<'a> {
    /// DE's `.sld` files in the game folder.
    De(&'a Path),
    /// The Age of Kings' SLPs, by id from `graphics.drs`, with its palette.
    Aok(&'a BTreeMap<i32, Vec<u8>>, &'a crate::aok::slp::Palette),
}

impl Art<'_> {
    /// The frames of `graphic`, every angle: AoK stores only the first half
    /// and one (angles 0 to n/2) and the game mirrors the rest.
    fn frames(
        self,
        graphic: &crate::dat::graphics::Graphic,
        angles: u16,
        per_angle: u16,
    ) -> Result<Vec<Option<pack::Image>>, String> {
        let wanted = usize::from(angles) * usize::from(per_angle);
        match self {
            Art::De(game) => {
                let path = game
                    .join(GRAPHICS_DIR)
                    .join(format!("{}.sld", graphic.filename));
                let bytes = std::fs::read(&path)
                    .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
                let sld = Sld::read(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
                Ok(sld.frames.iter().take(wanted).map(compose).collect())
            }
            Art::Aok(files, palette) => {
                // A graphic made only of its deltas (a building and its
                // animated parts) may name an SLP that is not there.
                let Some(bytes) = files.get(&graphic.head.slp_id) else {
                    if graphic.deltas.is_empty() {
                        return Err(format!("cannot read SLP {}", graphic.head.slp_id));
                    }
                    return Ok(vec![None; wanted]);
                };
                let stored = crate::aok::slp::frames(bytes, palette)?;
                // Mirroring mode 0 (trees' variants) stores every "angle".
                if graphic.head.mirroring_mode == 0 {
                    return Ok(stored.into_iter().take(wanted).collect());
                }
                Ok(east_first(
                    all_angles(stored, angles, per_angle),
                    angles,
                    per_angle,
                ))
            }
        }
    }
}

/// The frames of every angle from the stored ones: with more than one
/// angle, AoK stores angles 0 to n/2 and angle k past those is angle n - k
/// mirrored. The arrow stores one short of that (angles 0 to n/2 - 1, no
/// north): the one before north stands in for it.
fn all_angles(
    stored: Vec<Option<pack::Image>>,
    angles: u16,
    per_angle: u16,
) -> Vec<Option<pack::Image>> {
    let (n, per) = (usize::from(angles), usize::from(per_angle));
    let kept = if n > 1 { n / 2 + 1 } else { n };
    if n <= 1 || stored.len() < (kept - 1) * per {
        return stored.into_iter().take(n * per).collect();
    }
    let mut out = stored[..stored.len().min(kept * per)].to_vec();
    if out.len() < kept * per {
        let last = out[out.len() - per..].to_vec();
        out.extend(last);
    }
    for k in kept..n {
        let from = n - k;
        for f in 0..per {
            out.push(stored[from * per + f].as_ref().map(mirror));
        }
    }
    out
}

/// AoK counts angles from south, clockwise on screen; the game counts from
/// east, clockwise (DE's order). Output angle o is AoK's angle (o + 3n/4)
/// mod n, for n divisible by 4.
fn east_first(
    all: Vec<Option<pack::Image>>,
    angles: u16,
    per_angle: u16,
) -> Vec<Option<pack::Image>> {
    let (n, per) = (usize::from(angles), usize::from(per_angle));
    if n <= 1 || n % 4 != 0 || all.len() < n * per {
        return all;
    }
    (0..n * per)
        .map(|i| all[((i / per + 3 * n / 4) % n) * per + i % per].clone())
        .collect()
}

/// `image` flipped left to right, its anchor with it.
fn mirror(image: &pack::Image) -> pack::Image {
    let (w, h) = (image.width as usize, image.height as usize);
    let mut rgba = vec![0u8; w * h * 4];
    let mut mask = image.mask.as_ref().map(|_| vec![0u8; w * h]);
    for y in 0..h {
        for x in 0..w {
            let (from, to) = (y * w + x, y * w + (w - 1 - x));
            rgba[to * 4..to * 4 + 4].copy_from_slice(&image.rgba[from * 4..from * 4 + 4]);
            if let (Some(m), Some(src)) = (mask.as_mut(), image.mask.as_ref()) {
                m[to] = src[from];
            }
        }
    }
    pack::Image {
        rgba,
        mask,
        anchor_x: image.width as i32 - image.anchor_x,
        ..image.clone()
    }
}

pub fn export_graphic(
    dat: &Dat,
    g: usize,
    art: Art<'_>,
    out: &Path,
) -> Result<(SpriteGraphic, u64), String> {
    let graphic = dat.graphics[g].as_ref().ok_or("absent graphic")?;
    let angles = graphic.head.angle_count.max(1);
    let per_angle = graphic.head.frame_count.max(1);
    let wanted = usize::from(angles) * usize::from(per_angle);
    let images = art.frames(graphic, angles, per_angle)?;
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
        random_facet: angles > 1 && graphic.head.sequence_type & 4 != 0,
        deltas,
        mask: mask.is_some(),
        sheet_width: width,
        sheet_height: height,
    };
    Ok((entry, written))
}

/// Makes each of the art's animations last as long as the rules' graphic of
/// the same id: the art's frames are played over the time the rules give, so
/// that a swing looks as long as it counts.
pub fn retime(manifest: &mut oar_data::SpriteManifest, art: &Dat, rules: &Dat) {
    for (id, graphic) in art.graphics.iter().enumerate() {
        let (Some(art), Some(rule)) = (graphic, rules.graphics.get(id).and_then(Option::as_ref))
        else {
            continue;
        };
        let length = fixed(rule.head.frame_rate)
            * oar_core::Fixed::from_int(i32::from(rule.head.frame_count));
        let Some(entry) = manifest.graphics.get_mut(&art.filename) else {
            continue;
        };
        if length > oar_core::Fixed::ZERO && art.head.frame_count > 0 {
            entry.frame_time = length / oar_core::Fixed::from_int(i32::from(art.head.frame_count));
        }
    }
}

/// Exports the sprites of `units` (source id to converted name) into `out`,
/// decoding on `threads` threads; returns the manifest and bytes written.
pub fn export(
    dat: &Dat,
    units: &BTreeMap<usize, String>,
    art: Art<'_>,
    out: &Path,
    threads: usize,
    progress: &(dyn Fn(usize, usize) + Sync),
    report: &mut Report,
) -> Result<(SpriteManifest, u64), String> {
    std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    // The projectiles the units shoot are drawn too: arrows, stones, bolts.
    let mut with_missiles = units.clone();
    for &id in units.keys() {
        let Some(unit) = source(dat, id) else {
            continue;
        };
        let shots = [
            unit.combat
                .as_ref()
                .map(|c| i32::from(c.tail.projectile_id0)),
            unit.creatable.as_ref().map(|c| c.tail.projectile_id1),
        ];
        // And the puffs they leave behind.
        let trails = shots.map(|m| {
            let m = usize::try_from(m?).ok()?;
            Some(i32::from(source(dat, m)?.moving.as_ref()?.trail_unit_id))
        });
        for m in shots.into_iter().chain(trails).flatten() {
            if let Ok(m) = usize::try_from(m)
                && let Ok(small) = u16::try_from(m)
                && source(dat, m).is_some()
            {
                with_missiles
                    .entry(m)
                    .or_insert_with(|| oar_data::missile_name(small));
            }
        }
    }
    let units = &with_missiles;
    let todo = graphics_of(dat, units);
    progress(0, todo.len());
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&g) = todo.get(i) else { break };
                    let result = export_graphic(dat, g, art, out);
                    let mut done = results.lock().expect("no thread panicked holding the lock");
                    done.push((g, result));
                    progress(done.len(), todo.len());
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
        let garrison_flags = garrison_graphic(dat, id)
            .map(|g| {
                g.deltas
                    .iter()
                    .filter_map(|d| {
                        let flag = dat
                            .graphics
                            .get(usize::try_from(d.graphic_id).ok()?)?
                            .as_ref()?;
                        exported
                            .contains(&usize::try_from(d.graphic_id).ok()?)
                            .then(|| SpriteDelta {
                                graphic: flag.filename.clone(),
                                offset_x: d.offset_x.into(),
                                offset_y: d.offset_y.into(),
                            })
                    })
                    .collect()
            })
            .unwrap_or_default();
        manifest.units.insert(
            name.clone(),
            UnitGraphics {
                garrison_flags,
                idle: name_of(idle),
                walk: name_of(walk),
                attack: name_of(attack),
                death: name_of(death),
                annexes,
                jobs: if id == crate::map::VILLAGER {
                    villager_jobs(dat)
                        .into_iter()
                        .map(|(job, [idle, walk, work, carry])| {
                            let graphics = JobGraphics {
                                idle: name_of(idle),
                                walk: name_of(walk),
                                work: name_of(work),
                                carry: name_of(carry),
                            };
                            (job, graphics)
                        })
                        .collect()
                } else {
                    BTreeMap::new()
                },
            },
        );
    }
    manifest.relic_flag = roles(dat, RELIC_FLAG_UNIT)[0]
        .filter(|g| exported.contains(g))
        .and_then(|g| dat.graphics[g].as_ref())
        .map(|gr| gr.filename.clone());
    manifest.gather_flag = Some(GATHER_FLAG_GRAPHIC)
        .filter(|g| exported.contains(g))
        .and_then(|g| dat.graphics[g].as_ref())
        .map(|gr| gr.filename.clone());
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

#[cfg(test)]
mod tests {
    use crate::dat::graphics::{Graphic, GraphicHead};
    use crate::dat::units::{CombatPart, CombatTail, UnitCommand};
    use crate::map::sample;

    use super::{all_angles, villager_jobs};

    #[test]
    fn a_graphic_without_its_north_angle_is_still_mirrored() {
        let image = |width: u32| {
            Some(crate::sprites::pack::Image {
                width,
                height: 1,
                rgba: vec![0; width as usize * 4],
                mask: None,
                anchor_x: 0,
                anchor_y: 0,
            })
        };
        // 8 angles with 4 stored: north stands in from the one before, and
        // the eastern three mirror the western ones.
        let all = all_angles((1..=4).map(image).collect(), 8, 1);
        let widths: Vec<u32> = all.iter().map(|i| i.as_ref().unwrap().width).collect();
        assert_eq!(widths, [1, 2, 3, 4, 4, 4, 3, 2]);
    }

    #[test]
    fn villager_jobs_come_from_the_variants() {
        let mut dat = sample::dat();
        dat.graphics = (0..20)
            .map(|i| {
                Some(Graphic {
                    name: format!("g{i}"),
                    filename: format!("g{i}"),
                    head: GraphicHead::default(),
                    deltas: Vec::new(),
                    attack_sounds: Vec::new(),
                })
            })
            .collect();
        let lumberjack = dat.civs[1].units[sample::LUMBERJACK].as_mut().unwrap();
        lumberjack.object.head.idle_graphic0 = 1;
        lumberjack.moving.get_or_insert_default().move_graphics = 2;
        let forager = dat.civs[1].units[120].as_mut().unwrap();
        forager.object.head.idle_graphic0 = 5;
        forager.combat = Some(CombatPart {
            tail: CombatTail {
                attack_sprite_id: 6,
                ..Default::default()
            },
            ..Default::default()
        });
        dat.unit_tasks = vec![None; 900];
        dat.unit_tasks[sample::LUMBERJACK] = Some(vec![UnitCommand {
            proceed_sprite_id: 3,
            work_sprite_id: -1,
            carry_sprite_id: 4,
            ..Default::default()
        }]);
        dat.unit_tasks[120] = Some(vec![UnitCommand {
            proceed_sprite_id: -1,
            work_sprite_id: -1,
            carry_sprite_id: 7,
            ..Default::default()
        }]);
        let jobs = villager_jobs(&dat);
        assert_eq!(jobs["wood"], [Some(1), Some(2), Some(3), Some(4)]);
        assert_eq!(
            jobs["food"],
            [Some(5), None, None, Some(7)],
            "a job never works in the unit's fighting graphic"
        );
        assert!(
            !jobs.contains_key("build"),
            "the builder is not in the sample"
        );
    }
}
