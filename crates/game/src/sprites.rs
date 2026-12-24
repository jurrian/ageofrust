//! Drawing converted sprites: frames, facing, player colour and building
//! parts. Shared by the game and the viewer.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::tasks::futures_lite::future;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on};
use oar_data::{SpriteGraphic, SpriteManifest, UnitGraphics};

/// Player colours 1 to 8, as sprites show them.
pub const PLAYER_RGB: [[u8; 3]; 8] = [
    [45, 98, 255],
    [237, 28, 36],
    [0, 186, 0],
    [255, 222, 0],
    [0, 222, 222],
    [200, 50, 230],
    [140, 140, 140],
    [255, 130, 20],
];

/// What a unit is shown doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Idle,
    Walk,
    /// Attacking, gathering or building: the attack animation.
    Work,
}

/// The role of a unit that is moving and/or busy with a target.
pub fn role(moving: bool, working: bool) -> Role {
    match (moving, working) {
        (true, _) => Role::Walk,
        (false, true) => Role::Work,
        (false, false) => Role::Idle,
    }
}

/// What a unit is shown doing, given whether it is a building. A building
/// always shows its standing graphic: its attack graphic is only an overlay
/// of the arrows and fire, so showing it alone makes the building vanish
/// whenever it shoots.
pub fn role_of(building: bool, moving: bool, working: bool) -> Role {
    if building {
        Role::Idle
    } else {
        role(moving, working)
    }
}

/// The graphic a unit shows in `role` while doing `job`, carrying a load or
/// not; missing job graphics fall back to the unit's own, and those to idle.
pub fn graphic_for<'a>(
    unit: &'a UnitGraphics,
    role: Role,
    job: Option<&str>,
    carrying: bool,
) -> Option<&'a String> {
    let own = match role {
        Role::Idle => &unit.idle,
        Role::Walk => &unit.walk,
        Role::Work => &unit.attack,
    };
    let Some(j) = job.and_then(|j| unit.jobs.get(j)) else {
        return own.as_ref().or(unit.idle.as_ref());
    };
    // A job's own graphics; its work never falls back to the unit's
    // fighting one, which would show a gatherer fighting.
    let chosen = match role {
        Role::Idle => j.idle.as_ref(),
        Role::Walk if carrying => j.carry.as_ref().or(j.walk.as_ref()),
        Role::Walk => j.walk.as_ref(),
        Role::Work => j.work.as_ref().or(j.idle.as_ref()),
    };
    chosen
        .or(match role {
            Role::Work => None,
            _ => own.as_ref(),
        })
        .or(unit.idle.as_ref())
}

/// The angle index facing screen direction (`dx`, `dy`), y up: angles run
/// clockwise on screen from east.
pub fn facing(dx: f32, dy: f32, angles: u16) -> u16 {
    let angles = angles.max(1);
    let degrees = (-dy).atan2(dx).to_degrees().rem_euclid(360.0);
    let step = 360.0 / f32::from(angles);
    ((degrees / step).round() as u16) % angles
}

/// The angle of an object that was never turned: the one facing south, or,
/// if its graphic's angles are variants (`random`), one picked by the
/// object's `id`, so that it keeps it. AoK picks it at random when it makes
/// the object (`EMPIRES2.EXE`, the static object's setup:
/// `rand * angles / 0x7fff`).
pub fn resting_angle(angles: u16, random: bool, id: u32) -> u16 {
    if !random {
        return angles / 4;
    }
    // Every bit of the id mixed into every bit (MurmurHash3's finaliser):
    // the trees of a forest have consecutive ids, and a plain multiplication
    // would draw stripes of like trees through it.
    let mut mixed = id;
    mixed = (mixed ^ (mixed >> 16)).wrapping_mul(0x85EB_CA6B);
    mixed = (mixed ^ (mixed >> 13)).wrapping_mul(0xC2B2_AE35);
    mixed ^= mixed >> 16;
    (mixed % u32::from(angles.max(1))) as u16
}

/// The frame of `graphic` to show at `angle` after `elapsed` seconds.
pub fn frame_index(graphic: &SpriteGraphic, angle: u16, elapsed: f32) -> usize {
    let per_angle = usize::from(graphic.frames_per_angle.max(1));
    let frame_time = graphic.frame_time.to_f32();
    let frame = if frame_time > 0.0 {
        (elapsed / frame_time) as usize % per_angle
    } else {
        0
    };
    usize::from(angle % graphic.angles.max(1)) * per_angle + frame
}

/// Whether a unit that disappears leaves its death graphic playing: a
/// player's unit that died or a wild animal that was killed (`leaves_one`).
/// A mine or a bush that ran dry just goes; a felled tree's trunk is drawn
/// with its stump instead.
pub fn leaves_corpse(has_death_graphic: bool, owned: bool, leaves_one: bool) -> bool {
    has_death_graphic && (owned || leaves_one)
}

/// Seconds a corpse with a still death graphic (a felled tree) lies before
/// it fades.
pub const STILL_CORPSE_HOLD: f32 = 5.0;

/// Seconds a corpse takes to fade after its death animation.
pub const CORPSE_FADE: f32 = 2.0;

/// The frame of a death `graphic` at `angle` after `elapsed` seconds: played
/// once, then held on the last frame.
pub fn death_frame(graphic: &SpriteGraphic, angle: u16, elapsed: f32) -> usize {
    let per_angle = usize::from(graphic.frames_per_angle.max(1));
    let frame_time = graphic.frame_time.to_f32();
    let frame = if frame_time > 0.0 {
        ((elapsed / frame_time) as usize).min(per_angle - 1)
    } else {
        per_angle - 1
    };
    usize::from(angle % graphic.angles.max(1)) * per_angle + frame
}

/// A corpse's opacity `elapsed` seconds after death, for an animation of
/// `length` seconds; `None` once it has faded away.
pub fn corpse_alpha(elapsed: f32, length: f32) -> Option<f32> {
    let fading = elapsed - length;
    if fading <= 0.0 {
        Some(1.0)
    } else if fading < CORPSE_FADE {
        Some(1.0 - fading / CORPSE_FADE)
    } else {
        None
    }
}

/// Colours the masked pixels of `rgba` in `color`, keeping their shading.
pub fn tint(rgba: &[u8], mask: &[u8], color: [u8; 3]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for (px, &m) in out.as_chunks_mut::<4>().0.iter_mut().zip(mask) {
        if m == 0 {
            continue;
        }
        let a = f32::from(m) / 255.0;
        let luma = (0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2]))
            / 255.0;
        let shade = (luma * 1.8).min(1.2);
        for c in 0..3 {
            let target = (f32::from(color[c]) * shade).min(255.0);
            px[c] = (f32::from(px[c]) * (1.0 - a) + target * a).round() as u8;
        }
    }
    out
}

/// The graphics to draw for a unit in `role`, with pixel offsets: its
/// graphic, its annexes when idle, and their deltas. A delta naming its own
/// graphic replaces that graphic's unshifted drawing.
pub fn parts(
    manifest: &SpriteManifest,
    unit: &UnitGraphics,
    role: Role,
    job: Option<&str>,
    carrying: bool,
) -> Vec<(String, i32, i32)> {
    let Some(main) = graphic_for(unit, role, job, carrying) else {
        return Vec::new();
    };
    let mut bases = vec![(main.clone(), 0, 0)];
    if role == Role::Idle {
        bases.extend(
            unit.annexes
                .iter()
                .map(|a| (a.graphic.clone(), a.offset_x, a.offset_y)),
        );
    }
    let mut layers = Vec::new();
    for (name, bx, by) in bases {
        let deltas = manifest
            .graphics
            .get(&name)
            .map(|g| g.deltas.as_slice())
            .unwrap_or_default();
        if !deltas.iter().any(|d| d.graphic == name) {
            layers.push((name.clone(), bx, by));
        }
        layers.extend(
            deltas
                .iter()
                .map(|d| (d.graphic.clone(), bx + d.offset_x, by + d.offset_y)),
        );
    }
    layers
}

/// The flags a building shows for what is inside it: a relic gets the relic
/// flag, other garrisoned units the garrison flag, at the offsets of the
/// building's garrison graphic.
pub fn garrison_flags(
    manifest: &SpriteManifest,
    unit: &UnitGraphics,
    units_inside: bool,
    relic_inside: bool,
) -> Vec<(String, i32, i32)> {
    if !units_inside && !relic_inside {
        return Vec::new();
    }
    unit.garrison_flags
        .iter()
        .filter_map(|d| {
            let name = if relic_inside {
                manifest.relic_flag.as_ref()?
            } else {
                &d.graphic
            };
            Some((name.clone(), d.offset_x, d.offset_y))
        })
        .collect()
}

pub fn load_png(path: &Path) -> Option<Image> {
    let bytes = std::fs::read(path).ok()?;
    Image::from_buffer(
        &bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::nearest(),
        RenderAssetUsages::default(),
    )
    .ok()
}

/// A sheet as loaded, with its player colour mask.
type BaseSheet = (Image, Option<Vec<u8>>);

/// A ground texture that repeats across tiles.
pub fn load_texture(path: &Path) -> Option<Image> {
    use bevy::image::{ImageAddressMode, ImageSamplerDescriptor};
    let mut image = load_png(path)?;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    Some(image)
}

/// Sheets read from disk and tinted once per player, on background
/// threads: a sheet is nothing until it is ready, and no frame waits for one.
#[derive(Resource, Default)]
pub struct SheetCache {
    reading: BTreeMap<String, Task<Option<Arc<BaseSheet>>>>,
    base: BTreeMap<String, Option<Arc<BaseSheet>>>,
    tinting: BTreeMap<(String, usize), Task<Option<Image>>>,
    tinted: BTreeMap<(String, usize), Option<Handle<Image>>>,
}

/// The result of a task if it has finished, without waiting.
fn finished<T>(task: &mut Task<T>) -> Option<T> {
    block_on(future::poll_once(task))
}

impl SheetCache {
    /// Whether the sheet's fate is known: loaded, or failed to load.
    pub fn is_settled(&self, name: &str, player: usize) -> bool {
        self.tinted.contains_key(&(name.to_string(), player))
    }

    /// Sheet `name` from `dir` in `player`'s colour, once it is ready; asking
    /// again each frame is how a sheet that is still loading is picked up.
    pub fn get(
        &mut self,
        dir: &Path,
        name: &str,
        player: usize,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        let key = (name.to_string(), player);
        if let Some(handle) = self.tinted.get(&key) {
            return handle.clone();
        }
        if let Some(task) = self.tinting.get_mut(&key) {
            let done = finished(task)?;
            self.tinting.remove(&key);
            let handle = done.map(|image| images.add(image));
            self.tinted.insert(key, handle.clone());
            return handle;
        }
        if let Some(task) = self.reading.get_mut(name) {
            let done = finished(task)?;
            self.reading.remove(name);
            self.base.insert(name.to_string(), done);
        }
        match self.base.get(name) {
            None if !self.reading.contains_key(name) => {
                let (png, mask) = (
                    dir.join(format!("{name}.png")),
                    dir.join(format!("{name}_mask.png")),
                );
                let task =
                    AsyncComputeTaskPool::get().spawn(async move { read_sheet(&png, &mask) });
                self.reading.insert(name.to_string(), task);
            }
            None => {}
            Some(None) => {
                self.tinted.insert(key, None);
            }
            Some(Some(base)) => {
                let base = base.clone();
                let color = PLAYER_RGB[player % PLAYER_RGB.len()];
                let task = AsyncComputeTaskPool::get().spawn(async move {
                    let mut image = base.0.clone();
                    if let (Some(mask), Some(data)) = (&base.1, &image.data) {
                        image.data = Some(tint(data, mask, color));
                    }
                    Some(image)
                });
                self.tinting.insert(key, task);
            }
        }
        None
    }
}

/// Reads a sheet and its player colour mask.
fn read_sheet(png: &Path, mask: &Path) -> Option<Arc<BaseSheet>> {
    let image = load_png(png)?;
    let len = image.data.as_ref().map_or(0, Vec::len);
    // Bevy expands greyscale images to RGBA: keep one channel.
    let mask = load_png(mask).and_then(|m| m.data).map(|m| {
        if m.len() == len {
            m.as_chunks::<4>().0.iter().map(|p| p[0]).collect()
        } else {
            m
        }
    });
    Some(Arc::new((image, mask)))
}

/// Where a frame's sprite goes so that its anchor sits at the origin,
/// shifted by a part's offset; y is up.
pub fn frame_offset(frame: &oar_data::SpriteFrame, dx: i32, dy: i32) -> Vec2 {
    Vec2::new(
        frame.w as f32 / 2.0 - frame.anchor_x as f32 + dx as f32,
        frame.anchor_y as f32 - frame.h as f32 / 2.0 - dy as f32,
    )
}

#[cfg(test)]
mod tests {
    use oar_core::Fixed;
    use oar_data::{
        JobGraphics, SpriteDelta, SpriteFrame, SpriteGraphic, SpriteManifest, UnitGraphics,
    };

    use super::{
        PLAYER_RGB, Role, SheetCache, corpse_alpha, death_frame, facing, frame_index,
        garrison_flags, graphic_for, parts, resting_angle, role, role_of, tint,
    };

    fn graphic(
        angles: u16,
        per_angle: u16,
        frame_time: Fixed,
        deltas: Vec<SpriteDelta>,
    ) -> SpriteGraphic {
        SpriteGraphic {
            angles,
            frames_per_angle: per_angle,
            frame_time,
            random_facet: false,
            frames: vec![SpriteFrame::default(); usize::from(angles * per_angle)],
            deltas,
            mask: false,
            sheet_width: 0,
            sheet_height: 0,
        }
    }

    #[test]
    fn frames_advance_with_time_within_the_angle() {
        let g = graphic(16, 10, Fixed::from_ratio(1, 10), Vec::new());
        assert_eq!(frame_index(&g, 0, 0.0), 0);
        assert_eq!(frame_index(&g, 0, 0.35), 3);
        assert_eq!(frame_index(&g, 2, 0.35), 23);
        assert_eq!(frame_index(&g, 2, 1.05), 20, "loops");
        assert_eq!(frame_index(&g, 17, 0.0), 10, "angles wrap");
        assert_eq!(
            frame_index(&graphic(1, 1, Fixed::ZERO, Vec::new()), 3, 5.0),
            0
        );
    }

    #[test]
    fn facing_runs_clockwise_on_screen_from_east() {
        assert_eq!(facing(1.0, 0.0, 16), 0, "right");
        assert_eq!(facing(0.0, -1.0, 16), 4, "towards the viewer (down)");
        assert_eq!(facing(-1.0, 0.0, 16), 8, "left");
        assert_eq!(facing(0.0, 1.0, 16), 12, "away (up)");
        assert_eq!(facing(1.0, -1.0, 16), 2, "down-right");
        assert_eq!(facing(1.0, 0.0, 8), 0);
        assert_eq!(facing(0.0, 1.0, 8), 6);
        assert_eq!(facing(1.0, 0.0, 1), 0);
    }

    #[test]
    fn roles_follow_what_the_unit_does() {
        assert_eq!(role(true, false), Role::Walk);
        assert_eq!(role(true, true), Role::Walk, "moving wins");
        assert_eq!(role(false, true), Role::Work);
        assert_eq!(role(false, false), Role::Idle);
    }

    #[test]
    fn villagers_show_their_job() {
        let job = |name: &str| JobGraphics {
            idle: Some(format!("{name}_idle")),
            walk: Some(format!("{name}_walk")),
            work: Some(format!("{name}_work")),
            carry: Some(format!("{name}_carry")),
        };
        let mut unit = UnitGraphics {
            idle: Some("idle".into()),
            walk: Some("walk".into()),
            ..Default::default()
        };
        unit.jobs.insert("wood".into(), job("wood"));
        unit.jobs.insert(
            "build".into(),
            JobGraphics {
                idle: None,
                walk: None,
                work: Some("hammer".into()),
                carry: None,
            },
        );
        let shown = |role, job, carrying| graphic_for(&unit, role, job, carrying).cloned();
        assert_eq!(
            shown(Role::Work, Some("wood"), false).as_deref(),
            Some("wood_work")
        );
        assert_eq!(
            shown(Role::Walk, Some("wood"), true).as_deref(),
            Some("wood_carry")
        );
        assert_eq!(
            shown(Role::Walk, Some("wood"), false).as_deref(),
            Some("wood_walk")
        );
        assert_eq!(
            shown(Role::Idle, Some("wood"), false).as_deref(),
            Some("wood_idle")
        );
        assert_eq!(
            shown(Role::Walk, Some("build"), false).as_deref(),
            Some("walk"),
            "missing job graphics fall back"
        );
        assert_eq!(
            shown(Role::Work, Some("build"), false).as_deref(),
            Some("hammer")
        );
        assert_eq!(
            shown(Role::Walk, Some("gold"), false).as_deref(),
            Some("walk"),
            "unknown jobs fall back"
        );
        assert_eq!(shown(Role::Idle, None, false).as_deref(), Some("idle"));
    }

    #[test]
    fn garrisoned_buildings_fly_a_flag_and_relics_their_own() {
        let manifest = SpriteManifest {
            relic_flag: Some("relic".into()),
            gather_flag: None,
            ..Default::default()
        };
        let unit = UnitGraphics {
            garrison_flags: vec![SpriteDelta {
                graphic: "flag".into(),
                offset_x: -72,
                offset_y: -225,
            }],
            ..Default::default()
        };
        assert!(garrison_flags(&manifest, &unit, false, false).is_empty());
        assert_eq!(
            garrison_flags(&manifest, &unit, true, false),
            vec![("flag".to_string(), -72, -225)]
        );
        assert_eq!(
            garrison_flags(&manifest, &unit, true, true),
            vec![("relic".to_string(), -72, -225)]
        );
    }

    #[test]
    fn the_trees_of_a_forest_show_different_variants() {
        assert_eq!(resting_angle(14, false, 7), 3, "a direction: south");
        let shown: std::collections::BTreeSet<u16> =
            (100..200).map(|id| resting_angle(14, true, id)).collect();
        assert_eq!(shown.len(), 14, "all of them: {shown:?}");
    }

    #[test]
    fn deaths_play_once_then_fade() {
        let g = graphic(16, 10, Fixed::from_ratio(1, 10), Vec::new());
        assert_eq!(death_frame(&g, 2, 0.0), 20);
        assert_eq!(death_frame(&g, 2, 0.55), 25);
        assert_eq!(death_frame(&g, 2, 5.0), 29, "stays on the last frame");
        // One second of animation, then two of fading.
        assert_eq!(corpse_alpha(0.5, 1.0), Some(1.0));
        assert_eq!(corpse_alpha(2.0, 1.0), Some(0.5));
        assert_eq!(corpse_alpha(3.5, 1.0), None, "gone");
    }

    #[test]
    fn tinting_changes_only_masked_pixels() {
        let rgba = [200, 200, 200, 255, 200, 200, 200, 255];
        let out = tint(&rgba, &[0, 255], [255, 0, 0]);
        assert_eq!(&out[..4], &rgba[..4]);
        assert!(out[4] > 200 && out[5] < 50 && out[6] < 50, "{out:?}");
    }

    #[test]
    fn buildings_draw_their_annexes_and_shifted_parts() {
        let mut manifest = SpriteManifest::default();
        let delta = |graphic: &str, x, y| SpriteDelta {
            graphic: graphic.into(),
            offset_x: x,
            offset_y: y,
        };
        manifest.graphics.insert(
            "back".into(),
            graphic(1, 1, Fixed::ZERO, vec![delta("back", 0, 0)]),
        );
        manifest.graphics.insert(
            "front".into(),
            graphic(
                1,
                1,
                Fixed::ZERO,
                vec![delta("front", 0, -48), delta("flag", 0, 50)],
            ),
        );
        manifest
            .graphics
            .insert("flag".into(), graphic(1, 1, Fixed::ZERO, Vec::new()));
        let unit = UnitGraphics {
            idle: Some("back".into()),
            annexes: vec![delta("front", 0, 48)],
            ..Default::default()
        };
        assert_eq!(
            parts(&manifest, &unit, Role::Idle, None, false),
            vec![
                ("back".to_string(), 0, 0),
                ("front".to_string(), 0, 0),
                ("flag".to_string(), 0, 98)
            ]
        );
        assert_eq!(
            parts(&manifest, &unit, Role::Walk, None, false),
            vec![("back".to_string(), 0, 0)],
            "annexes only when idle"
        );
    }

    #[test]
    fn a_dead_unit_and_a_killed_animal_leave_their_death_graphic() {
        use super::leaves_corpse;
        assert!(
            leaves_corpse(true, true, false),
            "a player's unit that died"
        );
        assert!(leaves_corpse(true, false, true), "a wild animal killed");
        assert!(!leaves_corpse(true, false, false), "a mine that ran dry");
        assert!(!leaves_corpse(false, true, true), "nothing to show");
    }

    #[test]
    fn a_building_that_attacks_keeps_its_standing_graphic() {
        assert_eq!(
            role_of(true, false, true),
            Role::Idle,
            "a town centre shooting"
        );
        assert_eq!(role_of(true, false, false), Role::Idle);
        // Units still show what they do.
        assert_eq!(role_of(false, false, true), Role::Work);
        assert_eq!(role_of(false, true, false), Role::Walk);
        assert_eq!(role_of(false, false, false), Role::Idle);
    }

    /// Writes a 2x1 grey PNG with the first pixel masked, in a fresh folder.
    fn sheet_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("oar-sheets-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, color: png::ColorType, data: &[u8]| {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut encoder = png::Encoder::new(file, 2, 1);
            encoder.set_color(color);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(data)
                .unwrap();
        };
        write(
            "unit.png",
            png::ColorType::Rgba,
            &[128, 128, 128, 255, 10, 20, 30, 255],
        );
        write("unit_mask.png", png::ColorType::Grayscale, &[255, 0]);
        dir
    }

    fn wait_for(
        cache: &mut SheetCache,
        dir: &std::path::Path,
        name: &str,
        player: usize,
        images: &mut bevy::prelude::Assets<bevy::prelude::Image>,
    ) -> Option<bevy::prelude::Handle<bevy::prelude::Image>> {
        for _ in 0..500 {
            if let Some(handle) = cache.get(dir, name, player, images) {
                return Some(handle);
            }
            if cache.is_settled(name, player) {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the sheet never arrived");
    }

    #[test]
    fn a_sheet_loads_in_the_background_and_arrives_tinted() {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let dir = sheet_dir("tint");
        let mut images = bevy::prelude::Assets::<bevy::prelude::Image>::default();
        let mut cache = SheetCache::default();
        assert!(
            cache.get(&dir, "unit", 1, &mut images).is_none(),
            "not ready on the first ask: the frame does not wait for the disk"
        );
        let handle = wait_for(&mut cache, &dir, "unit", 1, &mut images).expect("the sheet loads");
        let image = images.get(&handle).unwrap();
        let data = image.data.as_ref().unwrap();
        let masked: [u8; 3] = data[0..3].try_into().unwrap();
        let unmasked: [u8; 4] = data[4..8].try_into().unwrap();
        assert_ne!(
            masked,
            [128, 128, 128],
            "the masked pixel took the player's colour"
        );
        assert!(
            masked[0] > masked[1] && PLAYER_RGB[1][0] > PLAYER_RGB[1][1],
            "red player, red pixel: {masked:?}"
        );
        assert_eq!(
            unmasked,
            [10, 20, 30, 255],
            "the unmasked pixel is as it was"
        );
        let other = wait_for(&mut cache, &dir, "unit", 0, &mut images).unwrap();
        assert_ne!(
            images.get(&other).unwrap().data.as_ref().unwrap()[0..3],
            masked,
            "each player has their own colours"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_missing_sheet_settles_as_nothing() {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let dir = sheet_dir("missing");
        let mut images = bevy::prelude::Assets::<bevy::prelude::Image>::default();
        let mut cache = SheetCache::default();
        assert!(wait_for(&mut cache, &dir, "nothing", 0, &mut images).is_none());
        assert!(cache.get(&dir, "nothing", 0, &mut images).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }
}
