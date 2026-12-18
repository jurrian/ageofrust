//! A small `.dat` to map in tests: a few terrains, units and technologies.

use crate::dat::Dat;
use crate::dat::graphics::TerrainRestriction;
use crate::dat::units::{Civ, ObjectHead, ObjectTail, Unit, UnitObject};
use crate::dat::world::{Terrain, TerrainBlock};
use crate::strings::Strings;

/// Unit ids in the sample.
pub const VILLAGER: usize = 83;

/// The land restriction villagers use.
pub const LAND: i16 = 1;

/// A unit of `kind` with the given id, name string and internal name.
pub fn unit(kind: i8, id: usize, lang: u32, internal: &str) -> Unit {
    let id16 = i16::try_from(id).unwrap();
    Unit {
        unit_type: kind,
        object: UnitObject {
            head: ObjectHead {
                id0: id16,
                language_dll_name: lang,
                hit_points: 10,
                radius_x: 0.5,
                terrain_restriction: LAND,
                ..Default::default()
            },
            damage_graphics: Vec::new(),
            tail: ObjectTail {
                name: internal.into(),
                id1: id16,
                id2: id16,
                ..Default::default()
            },
        },
        ..Default::default()
    }
}

fn terrain(name: &str, color: u8) -> Terrain {
    Terrain {
        enabled: 1,
        internal_name: name.into(),
        map_color_hi: color,
        ..Default::default()
    }
}

/// A palette with green at 55 and blue at 19.
pub fn palette() -> Vec<[u8; 3]> {
    let mut colors = vec![[0, 0, 0]; 256];
    colors[55] = [0, 169, 0];
    colors[19] = [48, 93, 182];
    colors
}

/// The sample file.
pub fn dat() -> Dat {
    let mut units = vec![None; 900];
    units[VILLAGER] = Some(unit(70, VILLAGER, 5121, "VMBAS"));
    Dat {
        terrain_restrictions: vec![
            TerrainRestriction::default(),
            TerrainRestriction {
                accessible: vec![1.0, 0.0],
                pass_graphics: Vec::new(),
            },
        ],
        terrain_block: TerrainBlock {
            terrains: vec![
                terrain("Grass", 55),
                terrain("Water", 19),
                Terrain::default(),
            ],
            ..Default::default()
        },
        civs: vec![
            Civ {
                name: "Gaia".into(),
                units: units.clone(),
                ..Default::default()
            },
            Civ {
                name: "British".into(),
                units,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// The sample's English strings.
pub fn strings() -> Strings {
    Strings::parse("5121 \"Villager (Male)\"\n")
}
