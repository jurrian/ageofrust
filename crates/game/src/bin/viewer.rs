//! `oar-viewer`: browse the converted units' sprites.
//!
//! ←/→ unit, ↑/↓ animation, Q/E angle, 1–8 player colour, mouse wheel zoom.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use oar_data::{SpriteGraphic, SpriteManifest};

/// Player colours 1 to 8.
const PLAYER_COLORS: [[u8; 3]; 8] = [
    [45, 98, 255],
    [237, 28, 36],
    [0, 186, 0],
    [255, 222, 0],
    [0, 222, 222],
    [200, 50, 230],
    [140, 140, 140],
    [255, 130, 20],
];

const ROLES: [&str; 4] = ["idle", "walk", "attack", "death"];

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

/// Where `oar-convert convert` writes by default.
fn default_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var(k).ok();
    let base = match std::env::consts::OS {
        "windows" => PathBuf::from(env("APPDATA")?),
        "macos" => PathBuf::from(env("HOME")?).join("Library/Application Support"),
        _ => env("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(env("HOME")?).join(".local/share")))?,
    };
    Some(base.join("ageofrust").join("de2"))
}

struct Options {
    dir: PathBuf,
    unit: Option<String>,
    role: Option<String>,
    angle: u16,
    screenshot: Option<PathBuf>,
}

fn options() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let mut o = Options {
        dir: PathBuf::new(),
        unit: None,
        role: None,
        angle: 4,
        screenshot: None,
    };
    let mut dir = None;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--data" => dir = Some(PathBuf::from(value()?)),
            "--unit" => o.unit = Some(value()?),
            "--role" => o.role = Some(value()?),
            "--angle" => o.angle = value()?.parse().map_err(|_| "bad angle")?,
            "--screenshot" => o.screenshot = Some(PathBuf::from(value()?)),
            _ => return Err(format!("unknown option {arg:?}")),
        }
    }
    o.dir = dir
        .or_else(default_dir)
        .ok_or("no data folder; give one with --data DIR")?;
    Ok(o)
}

const USAGE: &str = "usage: oar-viewer [--data DIR] [--unit NAME] [--role idle|walk|attack|death] [--angle N] [--screenshot PATH.png]";

fn main() -> AppExit {
    let o = match options() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return AppExit::error();
        }
    };
    let manifest_path = o.dir.join("sprites.ron");
    let manifest: SpriteManifest = match std::fs::read_to_string(&manifest_path)
        .map_err(|e| e.to_string())
        .and_then(|t| ron::from_str(&t).map_err(|e| e.to_string()))
    {
        Ok(m) => m,
        Err(e) => {
            eprintln!(
                "cannot read {}: {e}\nconvert the game first: oar-convert convert",
                manifest_path.display()
            );
            return AppExit::error();
        }
    };
    let units: Vec<String> = manifest
        .units
        .iter()
        .filter(|(_, g)| g.idle.is_some())
        .map(|(n, _)| n.clone())
        .collect();
    if units.is_empty() {
        eprintln!("no units with sprites in {}", manifest_path.display());
        return AppExit::error();
    }
    let unit = o
        .unit
        .as_ref()
        .and_then(|u| units.iter().position(|n| n == u))
        .unwrap_or_else(|| units.iter().position(|n| n == "villager").unwrap_or(0));
    let role = o
        .role
        .as_ref()
        .and_then(|r| ROLES.iter().position(|x| x == r))
        .unwrap_or(0);
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "ageofrust viewer".into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb(0.32, 0.45, 0.22)))
        .insert_resource(Viewer {
            dir: o.dir.join("sprites"),
            manifest,
            units,
            unit,
            role,
            angle: o.angle,
            player: 0,
            elapsed: 0.0,
            sheets: BTreeMap::new(),
            screenshot: o.screenshot,
            shot_at: None,
        })
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((
                Camera2d,
                Projection::Orthographic(OrthographicProjection {
                    scale: 0.5,
                    ..OrthographicProjection::default_2d()
                }),
            ));
        })
        .add_systems(Update, (controls, draw, screenshot).chain())
        .run()
}

/// A loaded sheet: its CPU pixels for tinting and the texture shown.
struct LoadedSheet {
    rgba: Vec<u8>,
    mask: Option<Vec<u8>>,
    tinted_for: Option<usize>,
    texture: Handle<Image>,
}

#[derive(Resource)]
struct Viewer {
    dir: PathBuf,
    manifest: SpriteManifest,
    units: Vec<String>,
    unit: usize,
    role: usize,
    angle: u16,
    player: usize,
    elapsed: f32,
    sheets: BTreeMap<String, Option<LoadedSheet>>,
    screenshot: Option<PathBuf>,
    shot_at: Option<f32>,
}

impl Viewer {
    /// The graphic of the current unit and role, falling back to idle.
    fn graphic(&self) -> Option<String> {
        let g = &self.manifest.units[&self.units[self.unit]];
        let roles = [&g.idle, &g.walk, &g.attack, &g.death];
        roles[self.role].clone().or_else(|| g.idle.clone())
    }
}

fn load_png(path: &Path) -> Option<Image> {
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

/// Loads sheet `name` once, tinted for the current player.
fn sheet(viewer: &mut Viewer, images: &mut Assets<Image>, name: &str) -> Option<Handle<Image>> {
    let dir = viewer.dir.clone();
    let player = viewer.player;
    let entry = viewer.sheets.entry(name.to_string()).or_insert_with(|| {
        let image = load_png(&dir.join(format!("{name}.png")))?;
        let rgba_len = image.data.as_ref().map_or(0, Vec::len);
        // Bevy expands greyscale images to RGBA: keep one channel.
        let mask = load_png(&dir.join(format!("{name}_mask.png")))
            .and_then(|m| m.data)
            .map(|m| {
                if m.len() == rgba_len {
                    m.as_chunks::<4>().0.iter().map(|p| p[0]).collect()
                } else {
                    m
                }
            });
        let rgba = image.data.clone()?;
        Some(LoadedSheet {
            rgba,
            mask,
            tinted_for: None,
            texture: images.add(image),
        })
    });
    let loaded = entry.as_mut()?;
    if let Some(mask) = &loaded.mask
        && loaded.tinted_for != Some(player)
    {
        if let Some(mut image) = images.get_mut(&loaded.texture) {
            image.data = Some(tint(&loaded.rgba, mask, PLAYER_COLORS[player]));
        }
        loaded.tinted_for = Some(player);
    }
    Some(loaded.texture.clone())
}

fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    mut wheel: MessageReader<MouseWheel>,
    time: Res<Time>,
    mut viewer: ResMut<Viewer>,
    mut camera: Single<&mut Projection, With<Camera2d>>,
) {
    let v = &mut *viewer;
    v.elapsed += time.delta_secs();
    let n = v.units.len();
    if keys.just_pressed(KeyCode::ArrowRight) {
        v.unit = (v.unit + 1) % n;
    }
    if keys.just_pressed(KeyCode::ArrowLeft) {
        v.unit = (v.unit + n - 1) % n;
    }
    if keys.just_pressed(KeyCode::ArrowDown) {
        v.role = (v.role + 1) % ROLES.len();
    }
    if keys.just_pressed(KeyCode::ArrowUp) {
        v.role = (v.role + ROLES.len() - 1) % ROLES.len();
    }
    if keys.just_pressed(KeyCode::KeyE) {
        v.angle = v.angle.wrapping_add(1);
    }
    if keys.just_pressed(KeyCode::KeyQ) {
        v.angle = v.angle.wrapping_sub(1);
    }
    for (i, key) in [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
    ]
    .into_iter()
    .enumerate()
    {
        if keys.just_pressed(key) {
            v.player = i;
        }
    }
    if let Projection::Orthographic(o) = &mut **camera {
        for event in wheel.read() {
            o.scale = (o.scale * if event.y > 0.0 { 0.8 } else { 1.25 }).clamp(0.1, 8.0);
        }
    }
}

/// A sprite of the current unit, one per drawn graphic part.
#[derive(Component)]
struct Part;

fn draw(
    mut commands: Commands,
    mut viewer: ResMut<Viewer>,
    mut images: ResMut<Assets<Image>>,
    parts: Query<Entity, With<Part>>,
    mut window: Single<&mut Window>,
) {
    for part in &parts {
        commands.entity(part).despawn();
    }
    let Some(main) = viewer.graphic() else { return };
    // The graphic and its parts: deltas of the graphic, and for an idle
    // building its annexes with their deltas. A delta naming its own graphic
    // replaces that graphic's unshifted drawing.
    let mut bases = vec![(main.clone(), 0, 0)];
    let unit = &viewer.manifest.units[&viewer.units[viewer.unit]];
    if viewer.role == 0 {
        bases.extend(
            unit.annexes
                .iter()
                .map(|a| (a.graphic.clone(), a.offset_x, a.offset_y)),
        );
    }
    let mut layers = Vec::new();
    for (name, bx, by) in bases {
        let deltas = viewer
            .manifest
            .graphics
            .get(&name)
            .map(|g| g.deltas.clone())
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
    let mut shown = String::new();
    for (z, (name, dx, dy)) in layers.into_iter().enumerate() {
        let Some(graphic) = viewer.manifest.graphics.get(&name).cloned() else {
            continue;
        };
        let index = frame_index(&graphic, viewer.angle, viewer.elapsed);
        let frame = graphic.frames[index];
        if z == 0 {
            shown = format!(
                "angle {}/{} frame {}",
                viewer.angle % graphic.angles.max(1),
                graphic.angles,
                index % usize::from(graphic.frames_per_angle.max(1))
            );
        }
        if frame.w == 0 || frame.h == 0 {
            continue;
        }
        let Some(texture) = sheet(&mut viewer, &mut images, &name) else {
            continue;
        };
        let rect = Rect::new(
            frame.x as f32,
            frame.y as f32,
            (frame.x + frame.w) as f32,
            (frame.y + frame.h) as f32,
        );
        // Place the frame so its anchor sits at the origin, plus the delta's offset.
        let x = frame.w as f32 / 2.0 - frame.anchor_x as f32 + dx as f32;
        let y = frame.anchor_y as f32 - frame.h as f32 / 2.0 - dy as f32;
        commands.spawn((
            Part,
            Sprite {
                image: texture,
                rect: Some(rect),
                ..default()
            },
            Transform::from_xyz(x, y, z as f32 * 0.01),
        ));
    }
    let role = ROLES[viewer.role];
    window.title = format!(
        "{} ({}/{}) | {role} | {shown} | player {} | ←→ unit ↑↓ animation Q/E angle 1-8 colour",
        viewer.units[viewer.unit],
        viewer.unit + 1,
        viewer.units.len(),
        viewer.player + 1
    );
}

fn screenshot(
    mut commands: Commands,
    mut viewer: ResMut<Viewer>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(path) = viewer.screenshot.clone() else {
        return;
    };
    let elapsed = viewer.elapsed;
    match viewer.shot_at {
        None if elapsed > 1.0 => {
            commands
                .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
                .observe(bevy::render::view::screenshot::save_to_disk(path));
            viewer.shot_at = Some(elapsed);
        }
        Some(at) if elapsed - at > 1.0 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use oar_core::Fixed;
    use oar_data::{SpriteFrame, SpriteGraphic};

    use super::{frame_index, tint};

    fn graphic(angles: u16, per_angle: u16, frame_time: Fixed) -> SpriteGraphic {
        SpriteGraphic {
            angles,
            frames_per_angle: per_angle,
            frame_time,
            frames: vec![SpriteFrame::default(); usize::from(angles * per_angle)],
            deltas: Vec::new(),
            mask: false,
            sheet_width: 0,
            sheet_height: 0,
        }
    }

    #[test]
    fn frames_advance_with_time_within_the_angle() {
        let g = graphic(16, 10, Fixed::from_ratio(1, 10));
        assert_eq!(frame_index(&g, 0, 0.0), 0);
        assert_eq!(frame_index(&g, 0, 0.35), 3);
        assert_eq!(frame_index(&g, 2, 0.35), 23);
        assert_eq!(frame_index(&g, 2, 1.05), 20, "loops");
        assert_eq!(frame_index(&g, 17, 0.0), 10, "angles wrap");
        let still = graphic(1, 1, Fixed::ZERO);
        assert_eq!(frame_index(&still, 3, 5.0), 0);
    }

    #[test]
    fn tinting_changes_only_masked_pixels() {
        let rgba = [200, 200, 200, 255, 200, 200, 200, 255];
        let out = tint(&rgba, &[0, 255], [255, 0, 0]);
        assert_eq!(&out[..4], &rgba[..4]);
        assert!(out[4] > 200 && out[5] < 50 && out[6] < 50, "{out:?}");
    }
}
