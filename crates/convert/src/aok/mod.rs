//! The data file of *The Age of Kings* (`GAME/DATA/EMPIRES2.DAT`, header
//! `VER 5.7`), which decides the rules of the 1.0.0 game (see
//! `docs/roadmap.md`).
//!
//! The layout follows the 1999 disc version: data version 11.5, before *The
//! Conquerors*. It is read like the DE file (`crate::dat`), field by field,
//! and every byte must belong to a record.

/// The data file, relative to the install folder.
pub const DAT_PATH: &str = "GAME/DATA/EMPIRES2.DAT";

/// Game seconds per real second at The Age of Kings' Normal speed. The game
/// offers Slow (1.0), Normal (1.5) and Fast (2.0), by the labels in its
/// language file (strings 13101 to 13103) and the values its settings code
/// compares the speed with; Normal is what a game starts at.
pub const NORMAL_SPEED: (i64, i64) = (3, 2);

/// The language file, which holds the game's text, relative to the install folder.
pub const LANGUAGE_PATH: &str = "GAME/LANGUAGE.DLL";

pub mod adapt;
pub mod art;
pub mod drs;
pub mod hotkeys;
pub mod interface;
pub mod language;
pub mod maps;
pub mod slp;
pub mod sounds;
pub mod source;
pub mod techs;
pub mod units;
pub mod world;

use crate::dat::graphics::{PlayerColor, TerrainRestriction};
use crate::dat::techs::TechTree;
use crate::dat::world::RandomMap;
use crate::reader::{ErrorKind, Reader, Result};

/// Everything in the file, in file order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AokDat {
    pub version: String,
    /// How many terrains the file has.
    pub terrain_count: u16,
    pub terrain_restrictions: Vec<TerrainRestriction>,
    pub player_colors: Vec<PlayerColor>,
    pub sounds: Vec<world::Sound>,
    /// Indexed by graphic id; `None` where absent.
    pub graphics: Vec<Option<world::Graphic>>,
    pub terrain_block: world::TerrainBlock,
    pub random_maps: Vec<RandomMap>,
    pub effect_bundles: Vec<techs::EffectBundle>,
    /// Tasks per unit id, shared by all civilisations; `None` where the unit does not exist.
    pub unit_tasks: Vec<Option<Vec<units::Task>>>,
    pub civs: Vec<units::Civ>,
    pub techs: Vec<techs::Tech>,
    pub tech_tree: TechTree,
}

impl AokDat {
    /// Reads the inflated file; every byte must belong to a record.
    pub fn read(bytes: &[u8]) -> Result<AokDat> {
        let mut r = Reader::new(bytes);
        let version = r.fixed_string(8, "version")?;
        if version != "VER 5.7" {
            return Err(r.error("version (expected VER 5.7)", ErrorKind::Invalid(0)));
        }
        let (terrain_count, terrain_restrictions) =
            crate::dat::graphics::read_terrain_restrictions(&mut r)?;
        let player_colors = crate::dat::graphics::read_player_colors(&mut r)?;
        let sounds = world::read_sounds(&mut r)?;
        let graphics = world::read_graphics(&mut r)?;
        let terrain_block = world::read_terrain_block(&mut r, usize::from(terrain_count))?;
        let random_maps = crate::dat::world::read_random_maps(&mut r)?;
        let effect_bundles = techs::read_effect_bundles(&mut r)?;
        let unit_tasks = units::read_unit_headers(&mut r)?;
        let civs = units::read_civs(&mut r)?;
        let techs = techs::read_techs(&mut r)?;
        let tech_tree = crate::dat::techs::read_tree(&mut r, false)?;
        if r.remaining() > 0 {
            let left = i64::try_from(r.remaining()).unwrap_or(i64::MAX);
            return Err(r.error("end of file", ErrorKind::Invalid(left)));
        }
        Ok(AokDat {
            version,
            terrain_count,
            terrain_restrictions,
            player_colors,
            sounds,
            graphics,
            terrain_block,
            random_maps,
            effect_bundles,
            unit_tasks,
            civs,
            techs,
            tech_tree,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{AokDat, techs, units};
    use crate::dat::bytes::Bytes;
    use crate::reader::{ErrorKind, Reader};

    #[test]
    fn only_the_age_of_kings_version_is_read() {
        for version in ["VER 8.6\0", "VER 5.8\0", "VER 9.4\0"] {
            let e = AokDat::read(version.as_bytes()).unwrap_err();
            assert_eq!(e.kind, ErrorKind::Invalid(0), "{version}");
        }
    }

    #[test]
    fn a_task_is_59_bytes_and_units_without_tasks_are_marked() {
        let bytes = Bytes::default()
            .i32(3)
            .zeros(1) // unit 0 does not exist
            .zeros(0)
            .i8(1) // unit 1 exists
            .i16(1)
            .zeros(59)
            .i8(1) // unit 2 exists with no tasks
            .i16(0);
        let mut r = Reader::new(&bytes.0);
        let headers = units::read_unit_headers(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(headers.len(), 3);
        assert!(headers[0].is_none());
        assert_eq!(headers[1].as_ref().unwrap().len(), 1);
        assert_eq!(headers[2].as_ref().unwrap().len(), 0);
    }

    #[test]
    fn effect_bundles_have_a_31_byte_name_and_five_field_commands() {
        let mut name = b"Loom".to_vec();
        name.resize(31, 0);
        let mut bytes = Bytes::default().i32(1);
        bytes.0.extend(&name);
        let bytes = bytes
            .i16(1)
            .i8(4) // type
            .i16(83)
            .i16(0)
            .i16(0)
            .f32(15.0);
        let mut r = Reader::new(&bytes.0);
        let bundles = techs::read_effect_bundles(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(bundles[0].name, "Loom");
        assert_eq!(bundles[0].effects[0].attr_d, 15.0);
    }

    #[test]
    fn a_tech_has_a_length_prefixed_name_after_its_numbers() {
        let mut bytes = Bytes::default()
            .i16(1)
            .zeros(12) // six required techs
            .i16(0)
            .i16(50)
            .i8(1) // 50 of resource 0
            .zeros(10) // two more costs
            .i16(0) // required count
            .i16(-1) // civ
            .i16(0) // full tech mode
            .i16(0) // research location
            .i16(7022)
            .i16(7122)
            .i16(25) // research time
            .i16(22) // effect
            .zeros(4) // type, icon
            .zeros(1) // button
            .zeros(12) // help, tech tree, hotkey
            .i16(5);
        bytes.0.extend(b"Loom\0");
        let mut r = Reader::new(&bytes.0);
        let t = techs::read_techs(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(
            (t[0].name.as_str(), t[0].research_time, t[0].costs[0].amount),
            ("Loom", 25, 50)
        );
    }
}

#[cfg(test)]
mod real_file {
    use super::AokDat;

    /// Reads the original game's file when `OAR_AOK_PATH` names the install folder
    /// (the one with `GAME/DATA/EMPIRES2.DAT`).
    #[test]
    fn the_installed_file_reads_completely() {
        let Some(game) = std::env::var_os("OAR_AOK_PATH") else {
            eprintln!("skipped: set OAR_AOK_PATH to the Age of Kings folder");
            return;
        };
        let path = std::path::Path::new(&game).join("GAME/DATA/EMPIRES2.DAT");
        let packed = std::fs::read(path).unwrap();
        let dat = AokDat::read(&crate::dat::inflate(&packed).unwrap()).unwrap();
        assert_eq!(dat.version, "VER 5.7");
        assert!(dat.civs.len() > 1);
    }

    /// The whole of it through the converter and the game's own loader, with
    /// the original game's text, when `OAR_AOK_PATH` names the folder.
    #[test]
    fn the_installed_game_converts_and_the_games_loader_accepts_it() {
        let Some(game) = std::env::var_os("OAR_AOK_PATH") else {
            eprintln!("skipped: set OAR_AOK_PATH to the Age of Kings folder");
            return;
        };
        let game = std::path::Path::new(&game);
        let packed = std::fs::read(game.join("GAME/DATA/EMPIRES2.DAT")).unwrap();
        let aok = AokDat::read(&crate::dat::inflate(&packed).unwrap()).unwrap();
        let strings =
            super::language::strings(&std::fs::read(game.join("GAME/LANGUAGE.DLL")).unwrap())
                .unwrap();
        let (data, _) = crate::map::convert_with(
            &super::adapt::to_dat(&aok),
            &strings,
            &[],
            &crate::shared::SharedBuildings::default(),
        );
        let names: std::collections::BTreeSet<&str> =
            data.unit_types.iter().map(|t| t.name.as_str()).collect();
        for want in [
            "villager",
            "town_center",
            "house",
            "archer",
            "militia",
            "farm",
            "forage_bush",
        ] {
            assert!(names.contains(want), "no {want}");
        }
        assert_eq!(data.civs.len(), 13);
        let villager = data
            .unit_types
            .iter()
            .find(|t| t.name == "villager")
            .unwrap();
        assert_eq!(villager.hp, 25);
        let ron = ron::ser::to_string_pretty(&data, ron::ser::PrettyConfig::default()).unwrap();
        oar_data::GameData::from_ron(&ron).expect("the game's loader accepts the data");
    }

    /// Every building a villager builds is in exactly one menu, keyed or not:
    /// walls, the gate and towers have no one-letter key but are military.
    #[test]
    fn each_building_a_villager_builds_is_in_one_menu() {
        let Some(game) = std::env::var_os("OAR_AOK_PATH") else {
            eprintln!("skipped: set OAR_AOK_PATH to the Age of Kings folder");
            return;
        };
        let game = std::path::Path::new(&game);
        let packed = std::fs::read(game.join("GAME/DATA/EMPIRES2.DAT")).unwrap();
        let aok = AokDat::read(&crate::dat::inflate(&packed).unwrap()).unwrap();
        let pe = std::fs::read(game.join("GAME/LANGUAGE.DLL")).unwrap();
        let strings = super::language::strings(&pe).unwrap();
        let text = super::language::read_strings(&pe).unwrap();
        let keys = super::hotkeys::table(&super::adapt::to_dat(&aok), &strings, &text);
        let in_menu = |menu: &str| -> Vec<&str> {
            keys.groups["villager"]
                .iter()
                .filter(|h| h.context.as_deref() == Some(menu))
                .map(|h| h.targets[0].as_str())
                .collect()
        };
        let (economic, military) = (in_menu("economic"), in_menu("military"));
        for b in ["house", "mill", "farm", "town_center", "wonder"] {
            assert!(economic.contains(&b), "{b} economic: {economic:?}");
        }
        for b in [
            "barracks",
            "castle",
            "stone_wall",
            "palisade_wall",
            "gate",
            "watch_tower",
        ] {
            assert!(military.contains(&b), "{b} military: {military:?}");
        }
        assert!(economic.iter().all(|b| !military.contains(b)));
    }
}
