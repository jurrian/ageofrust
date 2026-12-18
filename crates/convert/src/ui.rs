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
    ("ingame/icons", &["age-", "icon_overlay", "idle-villager"]),
    ("backgrounds", &["popup_menu_bg"]),
];

/// Copies the wanted interface textures from `game` to `out`, keeping their
/// paths below `TEXTURES`; returns how many files it copied.
pub fn export(game: &Path, out: &Path, report: &mut Report) -> Result<usize, String> {
    let mut copied = 0;
    for (folder, prefixes) in WANTED {
        let from = game.join(TEXTURES).join(folder);
        let Ok(entries) = std::fs::read_dir(&from) else {
            report.note("interface folders missing");
            continue;
        };
        let to = out.join(folder);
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
    use super::{TEXTURES, export};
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
        assert_eq!(copied, 5);
        assert!(
            report.count("interface folders missing") > 0,
            "the folders the fake lacks"
        );
        std::fs::remove_dir_all(&game).ok();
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
