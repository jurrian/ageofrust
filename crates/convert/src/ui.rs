//! The interface art: DE's buttons, panels and icons, copied as they are.
//! They are plain PNG files under `widgetui/textures`; the game finds them
//! under the same relative path in the converted data's `ui` folder.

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
            "collapse_button",
            "expand_button",
            "npanel_",
        ],
    ),
    ("ingame/staticons", &[]),
    ("ingame/icons", &["pop", "minimap_"]),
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
    use super::{TEXTURES, export, style_for};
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
