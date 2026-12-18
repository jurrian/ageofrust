//! The icons of units, buildings and technologies, for the interface's
//! buttons. DE keeps them as DDS files numbered by the `.dat`'s icon id, in
//! three folders of the interface textures; they are written as PNG under
//! the converted name of what they show.

use std::path::{Path, PathBuf};

use crate::map::Report;
use crate::ui::TEXTURES;

/// Which of DE's icon folders an icon is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Unit,
    Building,
    Tech,
}

impl Kind {
    /// The folder of DE's interface textures.
    fn source(self) -> &'static str {
        match self {
            Kind::Unit => "ingame/units",
            Kind::Building => "ingame/buildings",
            Kind::Tech => "ingame/tech",
        }
    }

    /// The folder of the converted icons: buildings sit with the units.
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Unit | Kind::Building => "units",
            Kind::Tech => "techs",
        }
    }
}

/// An icon to export: the converted name of what it shows, the `.dat`'s
/// icon id and where DE keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub name: String,
    pub icon: i16,
    pub kind: Kind,
}

/// The file of icon `icon` in `dir`: the one whose name starts with the
/// number, such as `015_50730.DDS` or `002_barracks_1.DDS`.
pub fn find(dir: &Path, icon: i16) -> Option<PathBuf> {
    if icon < 0 {
        return None;
    }
    let prefix = format!("{icon:03}_");
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            name.starts_with(&prefix) && name.ends_with(".dds")
        })
        .map(|e| e.path())
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Writes the wanted icons from `game` as `<out>/<folder>/<name>.png`;
/// returns how many it wrote.
pub fn export(
    game: &Path,
    out: &Path,
    wanted: &[Wanted],
    report: &mut Report,
) -> Result<usize, String> {
    let mut written = 0;
    for w in wanted {
        let Some(path) = find(&game.join(TEXTURES).join(w.kind.source()), w.icon) else {
            report.note("icons without a file");
            continue;
        };
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let Ok((width, height, rgba)) = crate::dds::read(&bytes) else {
            report.note("icons in unsupported formats");
            continue;
        };
        let dir = out.join(w.kind.folder());
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        crate::sprites::write_png(
            &dir.join(format!("{}.png", w.name)),
            width,
            height,
            png::ColorType::Rgba,
            &rgba,
        )?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::{Kind, Wanted, export, find};
    use crate::map::Report;
    use crate::ui::TEXTURES;

    /// A 4x4 DXT1 DDS of one red block.
    fn red_dds() -> Vec<u8> {
        let mut b = b"DDS ".to_vec();
        b.extend(124u32.to_le_bytes());
        b.extend(0x1007u32.to_le_bytes());
        b.extend(4u32.to_le_bytes());
        b.extend(4u32.to_le_bytes());
        b.resize(84, 0);
        b.extend(b"DXT1");
        b.resize(128, 0);
        b.extend([0x00, 0xF8, 0, 0, 0, 0, 0, 0]);
        b
    }

    fn game(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("oar-icons-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for file in [
            "ingame/units/015_50730.DDS",
            "ingame/buildings/002_barracks_1.DDS",
            "ingame/tech/006_loom.DDS",
        ] {
            let path = dir.join(TEXTURES).join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, red_dds()).unwrap();
        }
        dir
    }

    #[test]
    fn an_icon_is_found_by_its_number_whatever_follows() {
        let game = game("find");
        let units = game.join(TEXTURES).join("ingame/units");
        let buildings = game.join(TEXTURES).join("ingame/buildings");
        assert!(find(&units, 15).unwrap().ends_with("015_50730.DDS"));
        assert!(find(&buildings, 2).unwrap().ends_with("002_barracks_1.DDS"));
        assert_eq!(find(&units, 16), None, "no such icon");
        assert_eq!(find(&units, -1), None, "no icon at all");
        std::fs::remove_dir_all(&game).ok();
    }

    #[test]
    fn icons_are_written_under_the_name_of_what_they_show() {
        let game = game("export");
        let out = game.join("out");
        let wanted = [
            Wanted {
                name: "villager".into(),
                icon: 15,
                kind: Kind::Unit,
            },
            Wanted {
                name: "barracks".into(),
                icon: 2,
                kind: Kind::Building,
            },
            Wanted {
                name: "loom".into(),
                icon: 6,
                kind: Kind::Tech,
            },
            Wanted {
                name: "ghost".into(),
                icon: 99,
                kind: Kind::Unit,
            },
        ];
        let mut report = Report::default();
        assert_eq!(export(&game, &out, &wanted, &mut report).unwrap(), 3);
        assert!(out.join("units/villager.png").is_file());
        assert!(
            out.join("units/barracks.png").is_file(),
            "buildings sit with units"
        );
        assert!(out.join("techs/loom.png").is_file());
        assert!(!out.join("units/ghost.png").exists());
        assert_eq!(report.count("icons without a file"), 1);
        std::fs::remove_dir_all(&game).ok();
    }
}
