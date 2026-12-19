//! The interface art: DE's buttons, panels and icons, copied as they are.
//! They are plain PNG files under `widgetui/textures`; the game finds them
//! under the same relative path in the converted data's `ui` folder.

use std::collections::BTreeSet;
use std::path::Path;

use crate::map::Report;

/// Where DE keeps its interface textures, under the game folder.
pub const TEXTURES: &str = "widgetui/textures";

/// What to copy: folders of `TEXTURES`, and the file name prefixes taken
/// from each (none: every PNG directly in the folder).
pub const WANTED: &[(&str, &[&str])] = &[
    ("menu/buttons", &["button_"]),
    (
        "ingame/panels",
        &[
            "blank_icon",
            "bottom-bar",
            "top-bar",
            "resource-panel",
            "single-selection-panel",
            "command-panel",
            "map-panel",
            "menu-panel",
            "menu_bg",
            "frame_",
            "ctrlgrp_",
            "collapse_button",
            "expand_button",
            "npanel_",
        ],
    ),
    ("ingame/staticons", &[]),
    ("ingame/icons", &["pop", "minimap_", "menu_"]),
    ("ingame/icons", &["age-", "icon_overlay", "idle-villager"]),
    ("backgrounds", &["popup_menu_bg"]),
];

/// The panel style folder of a civ with this `icon_set` of the `.dat`.
///
/// 3 is confirmed by DE (Vietnamese players have the red East Asian panels,
/// and DE names them `CivAsia...`); the rest follow DE's architecture sets
/// by name and are not verified, 4, 7 and 11 least of all. Unknown sets get
/// the Western panels.
pub fn style_for(icon_set: i8) -> &'static str {
    match icon_set {
        3 => "ASIA",
        4 | 7 => "ORIE",
        5 => "MESO",
        6 => "MEDI",
        8 => "SLAV",
        9 => "AFRI",
        10 => "SEAS",
        11 => "NOMAD",
        12 => "ANDE",
        13 => "NORD",
        _ => "WEST",
    }
}

/// Where DE keeps its fonts, under the game folder, and the ones the
/// interface uses: Century in regular and bold.
pub const FONTS: &str = "resources/_common/fonts";
pub const WANTED_FONTS: [&str; 2] = ["centrg_.ttf", "centbd_.ttf"];

/// Copies the interface fonts from `game` to `<out>/fonts`; returns how many.
pub fn export_fonts(game: &Path, out: &Path, report: &mut Report) -> Result<usize, String> {
    let mut copied = 0;
    for name in WANTED_FONTS {
        let from = game.join(FONTS).join(name);
        if !from.is_file() {
            report.note("interface fonts missing");
            continue;
        }
        let to = out.join("fonts");
        std::fs::create_dir_all(&to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
        std::fs::copy(&from, to.join(name))
            .map_err(|e| format!("cannot copy {}: {e}", from.display()))?;
        copied += 1;
    }
    Ok(copied)
}

/// Where DE keeps the tech tree button of each civ, under `TEXTURES`.
const CRESTS: &str = "ingame/icons/civ_techtree_buttons";

/// The file stem of the crest of the civ `civ` among the stems DE has, which
/// are named a little differently (`britons` for `british`).
pub fn crest_stem(civ: &str, stems: &BTreeSet<String>) -> Option<String> {
    let alias = match civ {
        "british" => "britons",
        "french" => "franks",
        "hindustanis" => "indians",
        other => other,
    };
    let plural = format!("{civ}s");
    let singular = civ.strip_suffix('s').unwrap_or(civ).to_string();
    [civ, alias, plural.as_str(), singular.as_str()]
        .into_iter()
        .find(|c| stems.contains(*c))
        .map(str::to_string)
}

/// Copies each civ's tech tree button, in its three states, to
/// `<out>/crests/<civ>.png`, `_hover.png` and `_pressed.png`; returns how
/// many civs have one. Each civ is its name in the data and the name the
/// game's art knows it by (they differ for the Germans of The Age of Kings,
/// DE's Teutons).
pub fn export_crests(
    game: &Path,
    out: &Path,
    civs: &[(String, String)],
    report: &mut Report,
) -> Result<usize, String> {
    let from = game.join(TEXTURES).join(CRESTS);
    let stems: BTreeSet<String> = std::fs::read_dir(&from)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".png")?.strip_prefix("menu_techtree_")?;
            (!stem.ends_with("_hover") && !stem.ends_with("_pressed")).then(|| stem.to_string())
        })
        .collect();
    let to = out.join("crests");
    let mut found = 0;
    for (civ, lookup) in civs {
        let Some(stem) = crest_stem(lookup, &stems) else {
            report.note("civilisations without a tech tree button");
            continue;
        };
        std::fs::create_dir_all(&to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
        for suffix in ["", "_hover", "_pressed"] {
            let source = from.join(format!("menu_techtree_{stem}{suffix}.png"));
            if source.is_file() {
                std::fs::copy(&source, to.join(format!("{civ}{suffix}.png")))
                    .map_err(|e| format!("cannot copy {}: {e}", source.display()))?;
            }
        }
        found += 1;
    }
    Ok(found)
}

/// Copies the wanted interface textures from `game` to `out`, keeping their
/// paths below `TEXTURES`; returns how many files it copied.
pub fn export(game: &Path, out: &Path, report: &mut Report) -> Result<usize, String> {
    let mut copied = 0;
    // Every civ style has its own folder of panels under `ingame/panels`.
    let panels = game.join(TEXTURES).join("ingame/panels");
    let styles: Vec<String> = std::fs::read_dir(&panels)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.chars().all(|c| c.is_ascii_uppercase()))
        .collect();
    let style_folders: Vec<String> = styles
        .iter()
        .map(|s| format!("ingame/panels/{s}"))
        .collect();
    let folders = WANTED
        .iter()
        .map(|(f, p)| ((*f).to_string(), *p))
        .chain(style_folders.into_iter().map(|f| (f, &[][..])));
    for (folder, prefixes) in folders {
        let from = game.join(TEXTURES).join(&folder);
        let Ok(entries) = std::fs::read_dir(&from) else {
            report.note("interface folders missing");
            continue;
        };
        let to = out.join(&folder);
        std::fs::create_dir_all(&to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let wanted = name.ends_with(".png")
                && (prefixes.is_empty() || prefixes.iter().any(|p| name.starts_with(p)));
            if !wanted || !entry.path().is_file() {
                continue;
            }
            std::fs::copy(entry.path(), to.join(&name))
                .map_err(|e| format!("cannot copy {}: {e}", entry.path().display()))?;
            copied += 1;
        }
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{
        CRESTS, FONTS, TEXTURES, crest_stem, export, export_crests, export_fonts, style_for,
    };
    use crate::map::Report;

    fn game(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("oar-ui-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let textures = dir.join(TEXTURES);
        for file in [
            "menu/buttons/button_big_normal.png",
            "menu/buttons/button_big_hover.png",
            "menu/buttons/add_iron_4k_normal.png",
            "ingame/panels/blank_icon.png",
            "ingame/panels/player_banner_red.png",
            "ingame/staticons/food.png",
            "ingame/icons/age-2.png",
            "ingame/icons/connect_good.png",
            "ingame/icons/minimap_flare_normal.png",
        ] {
            let path = textures.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"png").unwrap();
        }
        dir
    }

    #[test]
    fn the_wanted_textures_are_copied_under_their_own_paths_and_the_rest_left() {
        let game = game("copy");
        let out = game.join("out");
        let mut report = Report::default();
        let copied = export(&game, &out, &mut report).unwrap();
        for wanted in [
            "menu/buttons/button_big_normal.png",
            "menu/buttons/button_big_hover.png",
            "ingame/panels/blank_icon.png",
            "ingame/staticons/food.png",
            "ingame/icons/age-2.png",
            "ingame/icons/minimap_flare_normal.png",
        ] {
            assert!(out.join(wanted).is_file(), "{wanted}");
        }
        for left in [
            "menu/buttons/add_iron_4k_normal.png",
            "ingame/panels/player_banner_red.png",
            "ingame/icons/connect_good.png",
        ] {
            assert!(!out.join(left).exists(), "{left} is not wanted");
        }
        assert_eq!(copied, 6);
        assert!(
            report.count("interface folders missing") > 0,
            "the folders the fake lacks"
        );
        std::fs::remove_dir_all(&game).ok();
    }

    #[test]
    fn civ_style_folders_are_copied_whole() {
        let game = game("styles");
        for file in [
            "ingame/panels/WEST/topbar.png",
            "ingame/panels/ASIA/resource-panel.png",
            "ingame/panels/ASIA/shield_dark_age_asia_normal.png",
            "ingame/panels/ASIA/notes.txt",
        ] {
            let path = game.join(TEXTURES).join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"png").unwrap();
        }
        let out = game.join("out");
        export(&game, &out, &mut Report::default()).unwrap();
        assert!(out.join("ingame/panels/WEST/topbar.png").is_file());
        assert!(out.join("ingame/panels/ASIA/resource-panel.png").is_file());
        assert!(
            out.join("ingame/panels/ASIA/shield_dark_age_asia_normal.png")
                .is_file()
        );
        assert!(
            !out.join("ingame/panels/ASIA/notes.txt").exists(),
            "only PNG files"
        );
        std::fs::remove_dir_all(&game).ok();
    }

    #[test]
    fn crests_are_found_under_the_names_de_gives_them() {
        let stems: BTreeSet<String> = [
            "britons",
            "franks",
            "berber",
            "byzantines",
            "inca",
            "indians",
            "mayans",
            "aztecs",
            "turks",
        ]
        .map(String::from)
        .into();
        let find = |civ: &str| crest_stem(civ, &stems);
        assert_eq!(find("aztecs").as_deref(), Some("aztecs"));
        assert_eq!(find("british").as_deref(), Some("britons"));
        assert_eq!(find("french").as_deref(), Some("franks"));
        assert_eq!(find("berbers").as_deref(), Some("berber"), "DE drops the s");
        assert_eq!(
            find("byzantine").as_deref(),
            Some("byzantines"),
            "DE adds the s"
        );
        assert_eq!(find("incas").as_deref(), Some("inca"));
        assert_eq!(find("hindustanis").as_deref(), Some("indians"));
        assert_eq!(find("mayan").as_deref(), Some("mayans"));
        assert_eq!(find("martians"), None);
    }

    #[test]
    fn each_civ_gets_its_crest_in_three_states_under_its_own_name() {
        let game = game("crests");
        for file in [
            "menu_techtree_britons.png",
            "menu_techtree_britons_hover.png",
            "menu_techtree_britons_pressed.png",
        ] {
            let path = game.join(TEXTURES).join(CRESTS).join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"png").unwrap();
        }
        let out = game.join("out");
        let mut report = Report::default();
        let same = |c: &str| (c.to_string(), c.to_string());
        let civs = [same("british"), same("martians")];
        assert_eq!(export_crests(&game, &out, &civs, &mut report).unwrap(), 1);
        for name in ["british.png", "british_hover.png", "british_pressed.png"] {
            assert!(out.join("crests").join(name).is_file(), "{name}");
        }
        assert_eq!(report.count("civilisations without a tech tree button"), 1);
        std::fs::remove_dir_all(&game).ok();
    }

    #[test]
    fn a_civ_is_found_by_the_name_the_art_knows_it_by() {
        let game = game("crest-names");
        let path = game
            .join(TEXTURES)
            .join(CRESTS)
            .join("menu_techtree_teutons.png");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"png").unwrap();
        let out = game.join("out");
        let mut report = Report::default();
        let civs = [("germans".to_string(), "teutons".to_string())];
        assert_eq!(export_crests(&game, &out, &civs, &mut report).unwrap(), 1);
        assert!(
            out.join("crests/germans.png").is_file(),
            "written under the data's name"
        );
        std::fs::remove_dir_all(&game).ok();
    }

    #[test]
    fn the_interface_fonts_are_copied_and_a_missing_one_is_noted() {
        let game = game("fonts");
        let dir = game.join(FONTS);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("centrg_.ttf"), b"font").unwrap();
        std::fs::write(dir.join("centit_.ttf"), b"italic").unwrap();
        let out = game.join("out");
        let mut report = Report::default();
        assert_eq!(export_fonts(&game, &out, &mut report).unwrap(), 1);
        assert!(out.join("fonts/centrg_.ttf").is_file());
        assert!(
            !out.join("fonts/centit_.ttf").exists(),
            "only the wanted ones"
        );
        assert_eq!(report.count("interface fonts missing"), 1, "the bold one");
        std::fs::remove_dir_all(&game).ok();
    }

    #[test]
    fn a_civ_s_icon_set_picks_its_panel_style() {
        assert_eq!(style_for(3), "ASIA", "Vietnamese, as DE shows them");
        assert_eq!(style_for(2), "WEST");
        assert_eq!(style_for(10), "SEAS");
        assert_eq!(style_for(0), "WEST", "unknown sets get the Western panels");
        assert_eq!(style_for(99), "WEST");
    }

    #[test]
    fn a_game_without_interface_art_copies_nothing_and_says_so() {
        let dir = std::env::temp_dir().join(format!("oar-ui-none-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut report = Report::default();
        assert_eq!(export(&dir, &dir.join("out"), &mut report).unwrap(), 0);
        assert!(report.count("interface folders missing") > 0);
        std::fs::remove_dir_all(&dir).ok();
    }
}
