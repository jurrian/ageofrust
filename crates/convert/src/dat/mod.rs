//! The records of `empires2_x2_p1.dat`.

pub mod graphics;
pub mod techs;
pub mod units;
pub mod world;

use crate::reader::{ErrorKind, Reader, Result};

/// Everything in the file, in file order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dat {
    pub version: String,
    pub terrain_restrictions: Vec<graphics::TerrainRestriction>,
    pub player_colors: Vec<graphics::PlayerColor>,
    pub sounds: Vec<graphics::Sound>,
    /// Indexed by graphic id; `None` where absent.
    pub graphics: Vec<Option<graphics::Graphic>>,
    pub terrain_block: world::TerrainBlock,
    pub random_maps: Vec<world::RandomMap>,
    pub effect_bundles: Vec<world::EffectBundle>,
    /// Tasks per unit id; `None` where the unit does not exist.
    pub unit_tasks: Vec<Option<Vec<units::UnitCommand>>>,
    pub civs: Vec<units::Civ>,
    pub techs: Vec<techs::Tech>,
    pub tech_tree: techs::TechTree,
}

impl Dat {
    /// Reads the inflated file; every byte must belong to a record.
    pub fn read(bytes: &[u8]) -> Result<Dat> {
        let mut r = Reader::new(bytes);
        let version = r.fixed_string(8, "version")?;
        if check_version(&version).is_err() {
            return Err(r.error("version (expected VER 8.x)", ErrorKind::Invalid(0)));
        }
        let (_, terrain_restrictions) = graphics::read_terrain_restrictions(&mut r)?;
        let dat = Dat {
            version,
            terrain_restrictions,
            player_colors: graphics::read_player_colors(&mut r)?,
            sounds: graphics::read_sounds(&mut r)?,
            graphics: graphics::read_graphics(&mut r)?,
            terrain_block: world::read_terrain_block(&mut r)?,
            random_maps: world::read_random_maps(&mut r)?,
            effect_bundles: world::read_effect_bundles(&mut r)?,
            unit_tasks: units::read_unit_headers(&mut r)?,
            civs: units::read_civs(&mut r)?,
            techs: techs::read_techs(&mut r)?,
            tech_tree: techs::read_tech_tree(&mut r)?,
        };
        if r.remaining() > 0 {
            let left = i64::try_from(r.remaining()).unwrap_or(i64::MAX);
            return Err(r.error("end of file", ErrorKind::Invalid(left)));
        }
        Ok(dat)
    }
}

/// Inflates the raw-deflate `.dat` file.
pub fn inflate(packed: &[u8]) -> std::result::Result<Vec<u8>, String> {
    miniz_oxide::inflate::decompress_to_vec(packed)
        .map_err(|e| format!("the .dat file does not inflate: {e}"))
}

/// Accepts DE2's versions, `VER 8.x`.
pub fn check_version(version: &str) -> std::result::Result<(), String> {
    if version.starts_with("VER 8.") {
        Ok(())
    } else {
        Err(format!(
            "unsupported .dat version {version:?}, expected VER 8.x"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{check_version, inflate};

    #[test]
    fn files_are_raw_deflate() {
        let packed = miniz_oxide::deflate::compress_to_vec(b"VER 8.9\0rest", 6);
        assert_eq!(inflate(&packed).unwrap(), b"VER 8.9\0rest");
        assert!(inflate(b"not deflate at all").is_err());
    }

    #[test]
    fn only_de2_versions_are_read() {
        assert_eq!(check_version("VER 8.9"), Ok(()));
        assert_eq!(
            check_version("VER 7.8"),
            Err("unsupported .dat version \"VER 7.8\", expected VER 8.x".into())
        );
    }
}

#[cfg(test)]
pub(crate) mod bytes {
    /// Little-endian bytes built field by field.
    #[derive(Default)]
    pub struct Bytes(pub Vec<u8>);

    impl Bytes {
        pub fn i8(mut self, v: i8) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn i16(mut self, v: i16) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn i32(mut self, v: i32) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn f32(mut self, v: f32) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn zeros(mut self, n: usize) -> Self {
            self.0.extend(std::iter::repeat_n(0, n));
            self
        }
        pub fn string(mut self, s: &str) -> Self {
            self.0.extend(0x0A60u16.to_le_bytes());
            self.0.extend(u16::try_from(s.len()).unwrap().to_le_bytes());
            self.0.extend(s.as_bytes());
            self
        }
    }
}

#[cfg(test)]
mod real_file {
    use super::Dat;

    /// Reads the installed game's file when `OAR_DE2_PATH` names the game folder.
    #[test]
    fn the_installed_file_reads_completely() {
        let Some(game) = std::env::var_os("OAR_DE2_PATH") else {
            eprintln!("skipped: set OAR_DE2_PATH to the AoE2 DE folder");
            return;
        };
        let packed =
            std::fs::read(std::path::Path::new(&game).join(crate::game::DAT_PATH)).unwrap();
        let dat = Dat::read(&super::inflate(&packed).unwrap()).unwrap();
        assert_eq!(dat.civs[1].name, "British");
        let villager = dat.civs[1].units[83].as_ref().unwrap();
        assert_eq!(
            (
                villager.object.tail.name.as_str(),
                villager.object.head.hit_points
            ),
            ("VMBAS", 25)
        );
        assert_eq!(dat.techs[22].name, "Loom");
    }
}
