//! A small `.dat` to map in tests: a few terrains, units and technologies.

use crate::dat::Dat;
use crate::dat::graphics::TerrainRestriction;
use crate::dat::techs::{BuildingNode, TechTree, UnitNode};
use crate::dat::units::{
    ActionHead, ActionPart, Civ, CombatPart, CombatTail, CreatableHead, CreatablePart, HitType,
    ObjectHead, ObjectTail, ResourceCost, ResourceStorage, Unit, UnitObject,
};
use crate::dat::world::{Terrain, TerrainBlock};
use crate::strings::Strings;

/// Unit ids in the sample.
pub const VILLAGER: usize = 83;
pub const TOWN_CENTER: usize = 109;
pub const BARRACKS: usize = 12;
pub const MILITIA: usize = 74;
pub const TREE: usize = 411;
pub const LUMBERJACK: usize = 123;
/// The builder variant of the villager, the train location of buildings.
pub const BUILDER: usize = 118;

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
    units[VILLAGER] = Some(acting(unit(70, VILLAGER, 5121, "VMBAS"), 0.0, &[]));
    for (id, rate) in [(120, 0.31), (LUMBERJACK, 0.39), (579, 0.38), (124, 0.36)] {
        units[id] = Some(acting(
            unit(70, id, 5121, "VILLAGER_TASK"),
            rate,
            &[TOWN_CENTER],
        ));
    }
    let villager = units[VILLAGER].as_mut().unwrap();
    villager.object.head.hit_points = 25;
    villager.object.head.resource_capacity = 10;
    villager.speed = Some(0.8);
    villager.creatable = Some(creatable(TOWN_CENTER, 25, &[(0, 50)]));
    let mut town_center = unit(80, TOWN_CENTER, 5164, "RTWC");
    town_center.object.head.hit_points = 2400;
    town_center.object.head.radius_x = 2.0;
    town_center.object.head.resource_storage[0] = ResourceStorage {
        kind: 4,
        amount: 5.0,
        used_mode: 4,
    };
    town_center.creatable = Some(creatable(BUILDER, 150, &[(1, 275), (2, 100)]));
    units[TOWN_CENTER] = Some(town_center);
    let mut barracks = unit(80, BARRACKS, 5135, "BRKS");
    barracks.object.head.radius_x = 1.5;
    barracks.creatable = Some(creatable(BUILDER, 50, &[(1, 175)]));
    units[BARRACKS] = Some(barracks);
    let mut militia = acting(unit(70, MILITIA, 5079, "MILITIA"), 0.0, &[]);
    militia.object.head.hit_points = 40;
    militia.object.head.resource_storage[0] = ResourceStorage {
        kind: 11,
        amount: 1.0,
        used_mode: 2,
    };
    militia.speed = Some(0.9);
    militia.combat = Some(CombatPart {
        attacks: vec![
            HitType {
                class: 4,
                amount: 4,
            },
            HitType {
                class: 21,
                amount: 2,
            },
        ],
        armors: vec![
            HitType {
                class: 4,
                amount: 0,
            },
            HitType {
                class: 3,
                amount: 1,
            },
        ],
        tail: CombatTail {
            attack_speed: 2.0,
            projectile_id0: -1,
            ..Default::default()
        },
        ..Default::default()
    });
    militia.creatable = Some(creatable(BARRACKS, 21, &[(0, 60), (3, 20)]));
    units[MILITIA] = Some(militia);
    let mut gaia = vec![None; 900];
    let mut tree = unit(10, TREE, 5401, "TREE");
    tree.object.head.unit_class = 15;
    tree.object.head.resource_storage[0] = ResourceStorage {
        kind: 1,
        amount: 100.0,
        used_mode: 2,
    };
    gaia[TREE] = Some(tree);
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
                units: gaia,
                ..Default::default()
            },
            Civ {
                name: "British".into(),
                units,
                ..Default::default()
            },
        ],
        tech_tree: TechTree {
            units: [MILITIA, VILLAGER]
                .iter()
                .map(|&id| UnitNode {
                    id: id as i32,
                    ..Default::default()
                })
                .collect(),
            buildings: [TOWN_CENTER, BARRACKS]
                .iter()
                .map(|&id| BuildingNode {
                    id: id as i32,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Gives a unit tasks: a work rate and drop sites.
fn acting(mut unit: Unit, work_rate: f32, drop_sites: &[usize]) -> Unit {
    unit.speed = Some(0.8);
    unit.action = Some(ActionPart {
        head: ActionHead {
            work_rate,
            ..Default::default()
        },
        drop_sites: drop_sites.iter().map(|&d| d as i16).collect(),
        ..Default::default()
    });
    unit
}

/// Makes a unit trainable at `location` in `time` seconds for `cost`.
fn creatable(location: usize, time: i16, cost: &[(i16, i16)]) -> CreatablePart {
    let mut head = CreatableHead {
        train_location_id: location as i16,
        creation_time: time,
        ..Default::default()
    };
    for (slot, &(kind, amount)) in cost.iter().enumerate() {
        head.resource_cost[slot] = ResourceCost {
            kind,
            amount,
            enabled: 1,
        };
    }
    CreatablePart {
        head,
        ..Default::default()
    }
}

/// The sample's English strings.
pub fn strings() -> Strings {
    Strings::parse(
        "5121 \"Villager (Male)\"\n5164 \"Town Center\"\n5135 \"Barracks\"\n5079 \"Militia\"\n5401 \"Tree\"\n",
    )
}
