//! The interface of the Age of Kings ruleset, made from The Age of Kings'
//! own art alone: the unit, building and technology icons and the resource
//! icons come from `interfac.drs`; AoK draws its panels as whole backgrounds
//! per screen size, which the game's layout cannot use, so the frames,
//! buttons and panels are drawn here in plain bevelled colours under the
//! file names the game's skin loads (`U-HUD-2`).

use std::path::Path;

use super::{drs, slp};
use crate::icons::{Kind, Wanted};
use crate::map::Report;
use crate::sprites::write_png;

/// The palette's resource id in `interfac.drs`.
const PALETTE_ID: i32 = 50500;

/// Unit icons (a frame per `icon_id`), technology icons and building icons.
const UNIT_ICONS: i32 = 50730;
const TECH_ICONS: i32 = 50729;
const BUILDING_ICONS: i32 = 50706;
/// The resource icons: wood, stone, food and gold, the first four frames.
const RESOURCE_ICONS: i32 = 50731;
/// The command buttons' icons, and the frames of those the game shows by name.
const COMMAND_ICONS: i32 = 50721;
const COMMANDS: [(usize, &str); 3] = [
    (49, "town_bell"),
    (61, "town_bell_back"),
    (64, "back_to_work"),
];

/// A picture of RGBA pixels, drawn on in code.
#[derive(Clone)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

type Color = [u8; 4];

const FILL: Color = [74, 52, 30, 255];
const LIGHT: Color = [176, 142, 86, 255];
const DARK: Color = [22, 14, 8, 255];
const GOLD: Color = [222, 184, 84, 255];

fn shade(c: Color, by: i32) -> Color {
    let f = |v: u8| (i32::from(v) + by).clamp(0, 255) as u8;
    [f(c[0]), f(c[1]), f(c[2]), c[3]]
}

impl Canvas {
    pub fn new(width: u32, height: u32, color: Color) -> Canvas {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            rgba.extend(color);
        }
        Canvas {
            width,
            height,
            rgba,
        }
    }

    pub fn put(&mut self, x: i32, y: i32, c: Color) {
        if x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height {
            let at = ((y as u32 * self.width + x as u32) * 4) as usize;
            self.rgba[at..at + 4].copy_from_slice(&c);
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        for j in y..y + h {
            for i in x..x + w {
                self.put(i, j, c);
            }
        }
    }

    /// A raised (or sunken) bevel of `edge` pixels around the whole canvas.
    pub fn bevel(&mut self, edge: i32, light: Color, dark: Color) {
        let (w, h) = (self.width as i32, self.height as i32);
        for e in 0..edge {
            for i in e..w - e {
                self.put(i, e, light);
                self.put(i, h - 1 - e, dark);
            }
            for j in e..h - e {
                self.put(e, j, light);
                self.put(w - 1 - e, j, dark);
            }
        }
    }

    /// A diamond of half-size `r` at the centre.
    pub fn diamond(&mut self, r: i32, c: Color) {
        let (cx, cy) = (self.width as i32 / 2, self.height as i32 / 2);
        for j in -r..=r {
            for i in -(r - j.abs())..=(r - j.abs()) {
                self.put(cx + i, cy + j, c);
            }
        }
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        write_png(
            path,
            self.width,
            self.height,
            png::ColorType::Rgba,
            &self.rgba,
        )
        .map(|_| ())
    }

    /// A rectangle of `part` pixels cut out.
    fn cut(&self, x: u32, y: u32, w: u32, h: u32) -> Canvas {
        let mut out = Canvas::new(w, h, [0; 4]);
        for j in 0..h {
            for i in 0..w {
                let from = (((y + j) * self.width + x + i) * 4) as usize;
                let to = ((j * w + i) * 4) as usize;
                out.rgba[to..to + 4].copy_from_slice(&self.rgba[from..from + 4]);
            }
        }
        out
    }
}

/// A flat panel with a raised frame.
pub fn panel(w: u32, h: u32, fill: Color) -> Canvas {
    let mut c = Canvas::new(w, h, fill);
    c.bevel(3, LIGHT, DARK);
    c
}

/// A button in one of its states, with a diamond of `mark` colour on it.
fn button(w: u32, h: u32, state: &str, mark: Option<Color>) -> Canvas {
    let (fill, light, dark) = match state {
        "hover" => (shade(FILL, 26), shade(LIGHT, 30), DARK),
        "active" => (shade(FILL, -16), DARK, LIGHT),
        "disabled" => ([60, 56, 52, 255], [100, 96, 90, 255], [30, 28, 26, 255]),
        _ => (FILL, LIGHT, DARK),
    };
    let mut c = Canvas::new(w, h, fill);
    c.bevel(3, light, dark);
    if let Some(m) = mark {
        let m = if state == "disabled" {
            shade(m, -90)
        } else {
            m
        };
        c.diamond((h as i32 / 4).max(3), m);
    }
    c
}

/// The four states of a button as `<dir>/<prefix>_<state>.png`.
fn states(
    dir: &Path,
    prefix: &str,
    list: &[&str],
    size: (u32, u32),
    mark: Option<Color>,
) -> Result<usize, String> {
    for s in list {
        button(size.0, size.1, s, mark).save(&dir.join(format!("{prefix}_{s}.png")))?;
    }
    Ok(list.len())
}

const ALL: [&str; 4] = ["normal", "hover", "active", "disabled"];
const THREE: [&str; 3] = ["normal", "hover", "active"];

/// A frame of a SLP, from the archives read once.
struct Interfac {
    files: std::collections::BTreeMap<i32, Vec<u8>>,
    palette: slp::Palette,
}

impl Interfac {
    fn frames(&self, id: i32) -> Option<Vec<Option<crate::sprites::pack::Image>>> {
        slp::frames(self.files.get(&id)?, &self.palette).ok()
    }
}

/// Writes the whole interface of the Age of Kings ruleset into `ui`: the
/// icons of `wanted` from the archives, everything else drawn. Returns how
/// many icons of units, buildings and technologies were written.
pub fn export(
    aok: &Path,
    ui: &Path,
    wanted: &[Wanted],
    civs: &[(String, i8)],
    report: &mut Report,
) -> Result<usize, String> {
    let files = drs::files(&drs::read(aok, "interfac.drs")?)?;
    let palette = slp::palette(
        files
            .get(&PALETTE_ID)
            .ok_or("interfac.drs has no palette")?,
    )?;
    let art = Interfac { files, palette };
    let icons = write_icons(&art, ui, wanted, report)?;
    write_resource_icons(&art, ui, report)?;
    write_command_icons(&art, ui, report)?;
    draw(ui)?;
    write_hud(&art, ui, civs, report)?;
    Ok(icons)
}

fn write_icons(
    art: &Interfac,
    ui: &Path,
    wanted: &[Wanted],
    report: &mut Report,
) -> Result<usize, String> {
    let units = art.frames(UNIT_ICONS).unwrap_or_default();
    let techs = art.frames(TECH_ICONS).unwrap_or_default();
    let buildings = art.frames(BUILDING_ICONS).unwrap_or_default();
    let mut written = 0;
    for w in wanted {
        let frames = match w.kind {
            Kind::Unit => &units,
            Kind::Building => &buildings,
            Kind::Tech => &techs,
        };
        let Some(Some(f)) = usize::try_from(w.icon).ok().and_then(|i| frames.get(i)) else {
            report.note("icons without a frame");
            continue;
        };
        let dir = ui.join("icons").join(w.kind.folder());
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        write_png(
            &dir.join(format!("{}.png", w.name)),
            f.width,
            f.height,
            png::ColorType::Rgba,
            &opaque(&f.rgba),
        )?;
        written += 1;
    }
    Ok(written)
}

fn write_command_icons(art: &Interfac, ui: &Path, report: &mut Report) -> Result<(), String> {
    let frames = art.frames(COMMAND_ICONS).unwrap_or_default();
    let dir = ui.join("icons").join(Kind::Unit.folder());
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (frame, name) in COMMANDS {
        let Some(Some(f)) = frames.get(frame) else {
            report.note("command icons missing");
            continue;
        };
        write_png(
            &dir.join(format!("{name}.png")),
            f.width,
            f.height,
            png::ColorType::Rgba,
            &opaque(&f.rgba),
        )?;
    }
    Ok(())
}

/// AoK's icons have a black background in the palette's index 0; the
/// frames keep it transparent, and the button frame wants a solid square.
fn opaque(rgba: &[u8]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for p in out.as_chunks_mut::<4>().0.iter_mut() {
        if p[3] == 0 {
            *p = [0, 0, 0, 255];
        }
    }
    out
}

fn write_resource_icons(art: &Interfac, ui: &Path, report: &mut Report) -> Result<(), String> {
    let frames = art.frames(RESOURCE_ICONS).unwrap_or_default();
    let dir = ui.join("ingame/staticons");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // Wood, stone, food and gold are the first four frames.
    for (n, name) in ["wood", "stone", "food", "gold"].into_iter().enumerate() {
        match frames.get(n) {
            Some(Some(f)) => write_png(
                &dir.join(format!("{name}.png")),
                f.width,
                f.height,
                png::ColorType::Rgba,
                &f.rgba,
            )
            .map(|_| ())?,
            _ => {
                report.note("resource icons missing");
                let mut c = Canvas::new(24, 24, FILL);
                c.bevel(2, LIGHT, DARK);
                c.save(&dir.join(format!("{name}.png")))?;
            }
        }
    }
    Ok(())
}

/// Everything the skin loads that AoK has no loose picture of, drawn.
fn draw(ui: &Path) -> Result<(), String> {
    let buttons = ui.join("menu/buttons");
    for s in ALL {
        button(96, 48, s, None).save(&buttons.join(format!("button_small_{s}.png")))?;
    }
    button(48, 48, "normal", Some(GOLD)).save(&buttons.join("button_right_normal.png"))?;
    // The grey frame of dialogs: a 66 pixel square cut into its nine pieces.
    let panels = ui.join("ingame/panels");
    let frame = panel(66, 66, FILL);
    for (n, name) in ["tl", "tc", "tr", "cl", "c", "cr", "bl", "bc", "br"]
        .into_iter()
        .enumerate()
    {
        frame
            .cut((n as u32 % 3) * 22, (n as u32 / 3) * 22, 22, 22)
            .save(&panels.join(format!("npanel_{name}_4k.png")))?;
    }
    let black = |s: &str| {
        let mut c = button(48, 48, s, None);
        c.rect(5, 5, 38, 38, DARK);
        c
    };
    black("normal").save(&panels.join("blank_icon.png"))?;
    black("hover").save(&panels.join("blank_icon_hover.png"))?;
    black("active").save(&panels.join("blank_icon_clicked.png"))?;
    states(&panels, "ctrlgrp_add", &THREE, (40, 40), Some(GOLD))?;
    // The stat icons: a coloured diamond each.
    let stats = ui.join("ingame/staticons");
    for (name, color) in [
        ("hp", [200, 50, 50, 255]),
        ("damage", [220, 140, 40, 255]),
        ("armor", [120, 140, 200, 255]),
        ("range", [90, 180, 90, 255]),
    ] {
        button(24, 24, "normal", Some(color)).save(&stats.join(format!("{name}.png")))?;
    }
    let icons = ui.join("ingame/icons");
    states(&icons, "idle-villager", &ALL, (48, 48), Some(GOLD))?;
    button(24, 24, "normal", Some(GOLD)).save(&icons.join("pop.png"))?;
    for (prefix, color) in [
        ("minimap_flare", [230, 90, 70, 255]),
        ("minimap_playerstats", [90, 150, 230, 255]),
        ("minimap_mode_color", [120, 200, 120, 255]),
        ("minimap_filter_all", [200, 200, 200, 255]),
        ("menu_menu", GOLD),
        ("menu_settings", [170, 170, 190, 255]),
        ("menu_diplomacy", [90, 150, 230, 255]),
        ("menu_chat", [120, 200, 120, 255]),
        ("menu_objectives", [230, 120, 70, 255]),
    ] {
        states(&icons, prefix, &ALL, (48, 48), Some(color))?;
    }
    states(&icons, "menu_techtree", &THREE, (48, 48), Some(GOLD))?;
    Ok(())
}

/// The whole-screen interface pictures, by screen size: 800 x 600 from
/// resource 51101, 1024 x 768 from 51121 and 1280 x 1024 from 51141, one per
/// civilisation in the data file's order (the first civilisation is 51101,
/// 51121 and 51141). Each is a picture of the screen with the top strip and
/// the bottom panel drawn and the rest transparent.
/// The sizes: width, height, resource of the first civilisation, height of
/// the top strip, first row of the bottom panel and the two columns where
/// the bottom panel is cut into its left, middle and right parts.
pub const HUD_SIZES: [(u32, u32, i32, u32, u32, u32, u32); 3] = [
    (800, 600, 51101, 25, 455, 214, 508),
    (1024, 768, 51121, 25, 593, 277, 680),
    (1280, 1024, 51141, 32, 806, 337, 850),
];
/// The width of the top strip's resource boxes, and of the slice of the
/// strip beside them that is stretched across the rest of the screen.
pub const TOP_BOXES: u32 = 388;
const TOP_FILL: (u32, u32) = (400, 16);

/// Writes `aokhud/<width>/<civ>_<piece>.png` for every size and civilisation
/// and the civilisations' picture numbers in `civ_styles.ron`.
fn write_hud(
    art: &Interfac,
    ui: &Path,
    civs: &[(String, i8)],
    report: &mut Report,
) -> Result<(), String> {
    for (n, _) in civs.iter().enumerate() {
        for (width, height, first, top, y0, cut_l, cut_r) in HUD_SIZES {
            let id = first + i32::try_from(n).unwrap_or(0);
            let Some(Some(f)) = art.frames(id).and_then(|f| f.into_iter().next()) else {
                report.note("interface pictures missing");
                continue;
            };
            if (f.width, f.height) != (width, height) {
                report.note("interface pictures of an unexpected size");
                continue;
            }
            let screen = Canvas {
                width,
                height,
                rgba: f.rgba.clone(),
            };
            let dir = ui.join("aokhud").join(width.to_string());
            let name = |piece: &str| dir.join(format!("{}_{piece}.png", n + 1));
            screen.cut(0, 0, TOP_BOXES, top).save(&name("top_left"))?;
            screen
                .cut(TOP_FILL.0, 0, TOP_FILL.1, top)
                .save(&name("top_fill"))?;
            let bottom = height - y0;
            screen
                .cut(0, y0, cut_l, bottom)
                .save(&name("bottom_left"))?;
            screen
                .cut(cut_l, y0, cut_r - cut_l, bottom)
                .save(&name("bottom_mid"))?;
            screen
                .cut(cut_r, y0, width - cut_r, bottom)
                .save(&name("bottom_right"))?;
        }
    }
    let styles: std::collections::BTreeMap<&String, String> = civs
        .iter()
        .enumerate()
        .map(|(n, (name, _))| (name, (n + 1).to_string()))
        .collect();
    std::fs::write(
        ui.join("civ_styles.ron"),
        ron::ser::to_string(&styles).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawn_interface_has_every_file_the_skin_loads() {
        let dir = std::env::temp_dir().join(format!("oar-aok-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        draw(&dir).unwrap();
        for file in [
            "menu/buttons/button_small_disabled.png",
            "ingame/panels/npanel_br_4k.png",
            "ingame/panels/blank_icon_clicked.png",
            "ingame/icons/menu_objectives_hover.png",
            "ingame/icons/menu_techtree_active.png",
            "ingame/staticons/range.png",
        ] {
            assert!(dir.join(file).is_file(), "{file}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
