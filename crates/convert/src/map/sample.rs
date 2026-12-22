//! A small `.dat` to map in tests: a few terrains, units and technologies.

use crate::dat::Dat;
use crate::dat::graphics::TerrainRestriction;
use crate::dat::techs::{
    BuildingNode, ResearchLocation, ResearchNode, Tech, TechHead, TechResourceCost, TechTree,
    UnitNode,
};
use crate::dat::units::{
    ActionHead, ActionPart, Civ, CombatPart, CombatTail, CreatableHead, CreatablePart, HitType,
    ObjectHead, ObjectTail, ResourceCost, ResourceStorage, TrainLocation, Unit, UnitObject,
};
use crate::dat::world::{Effect, EffectBundle};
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

/// Technology ids in the sample.
pub const LOOM: i16 = 22;
pub const FORGING: i16 = 67;
pub const FEUDAL: i16 = 101;
pub const CASTLE: i16 = 102;
pub const COINAGE: i16 = 23;
/// Required by Castle Age with Feudal Age, either of them enough.
pub const OTHER: i16 = 150;
/// The upgrade to man-at-arms, reached through the tech tree's unit entry.
pub const MAA_UPGRADE: i16 = 222;
/// A hidden technology that makes the archer available once Feudal Age is in.
pub const ARCHER_AVAILABLE: i16 = 151;
pub const MAN_AT_ARMS: usize = 75;
/// The barracks as it looks in the Feudal Age, with more hit points.
pub const BARRACKS_2: usize = 498;
pub const ARCHER: usize = 4;
/// A free British technology, applied at the start as a bonus.
pub const BRITISH_BONUS: i16 = 140;

fn tech(
    name_id: u32,
    location: usize,
    effect: i16,
    cost: &[(i16, i16)],
    requires: &[i16],
    needed: i16,
) -> Tech {
    let mut head = TechHead {
        language_dll_name: name_id,
        tech_effect_id: effect,
        required_tech_count: needed,
        ..Default::default()
    };
    head.required_techs = [-1; 6];
    for (slot, &r) in requires.iter().enumerate() {
        head.required_techs[slot] = r;
    }
    for (slot, &(kind, amount)) in cost.iter().enumerate() {
        head.research_costs[slot] = TechResourceCost {
            kind,
            amount,
            enabled: 1,
        };
    }
    Tech {
        head,
        name: String::new(),
        repeatable: 0,
        location: ResearchLocation {
            research_location_id: location as i16,
            research_time: 25,
            ..Default::default()
        },
        extra_locations: Vec::new(),
    }
}

fn techs() -> Vec<Tech> {
    let mut techs = vec![Tech::default(); 230];
    techs[LOOM as usize] = tech(7022, TOWN_CENTER, 0, &[(3, 50)], &[], 0);
    techs[FORGING as usize] = tech(7035, TOWN_CENTER, 1, &[(0, 150)], &[FEUDAL], 1);
    techs[FEUDAL as usize] = tech(7101, TOWN_CENTER, 7, &[(0, 500)], &[], 0);
    techs[CASTLE as usize] = tech(
        7102,
        TOWN_CENTER,
        -1,
        &[(0, 800), (3, 200)],
        &[FEUDAL, OTHER],
        1,
    );
    techs[COINAGE as usize] = tech(7023, TOWN_CENTER, 2, &[(0, 1)], &[], 0);
    techs[MAA_UPGRADE as usize] = tech(7222, BARRACKS, 6, &[(0, 100), (3, 40)], &[FEUDAL], 1);
    techs[ARCHER_AVAILABLE as usize] = tech(0, 9999, -1, &[], &[FEUDAL], 1);
    let mut bonus = tech(0, 9999, 5, &[], &[], 0);
    bonus.head.civilization_id = 1;
    techs[BRITISH_BONUS as usize] = bonus;
    techs
}

fn effect(type_id: u8, a: i16, b: i16, c: i16, d: f32) -> Effect {
    Effect {
        type_id,
        attr_a: a,
        attr_b: b,
        attr_c: c,
        attr_d: d,
    }
}

fn effects() -> Vec<EffectBundle> {
    vec![
        EffectBundle {
            name: "Loom".into(),
            effects: vec![
                effect(4, VILLAGER as i16, -1, 0, 15.0),
                effect(4, VILLAGER as i16, -1, 8, (4 * 256 + 1) as f32),
                effect(4, VILLAGER as i16, -1, 8, (3 * 256 + 2) as f32),
            ],
        },
        EffectBundle {
            name: "Forging".into(),
            effects: vec![effect(4, -1, 6, 9, (4 * 256 + 1) as f32)],
        },
        EffectBundle {
            name: "Coinage".into(),
            effects: vec![
                effect(1, 3, 0, -1, 10.0),
                effect(5, LUMBERJACK as i16, -1, 13, 1.1),
            ],
        },
        EffectBundle {
            name: "British tech tree".into(),
            effects: vec![
                effect(102, -1, -1, -1, FORGING as f32),
                effect(2, ARCHER as i16, 0, -1, 0.0),
            ],
        },
        EffectBundle {
            name: "British team bonus".into(),
            effects: vec![effect(4, ARCHER as i16, -1, 12, 1.0)],
        },
        EffectBundle {
            name: "British bonus".into(),
            effects: vec![effect(5, VILLAGER as i16, -1, 0, 1.2)],
        },
        EffectBundle {
            name: "Man-at-Arms".into(),
            effects: vec![effect(3, MILITIA as i16, MAN_AT_ARMS as i16, -1, 0.0)],
        },
        EffectBundle {
            name: "Feudal Age".into(),
            effects: vec![effect(3, BARRACKS as i16, BARRACKS_2 as i16, -1, 0.0)],
        },
    ]
}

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
    villager.object.head.unit_class = 4;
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
    barracks.object.head.hit_points = 1200;
    barracks.creatable = Some(creatable(BUILDER, 50, &[(1, 175)]));
    let mut barracks_2 = barracks.clone();
    barracks_2.object.head.hit_points = 1500;
    units[BARRACKS_2] = Some(barracks_2);
    units[BARRACKS] = Some(barracks);
    let mut militia = acting(unit(70, MILITIA, 5079, "MILITIA"), 0.0, &[]);
    militia.object.head.unit_class = 6;
    militia.object.head.hit_points = 40;
    militia.object.head.resource_storage[0] = ResourceStorage {
        kind: 11,
        amount: 1.0,
        used_mode: 2,
    };
    militia.speed = Some(0.9);
    militia.combat = Some(CombatPart {
        default_armor: 10000,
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
    });
    militia.creatable = Some(creatable(BARRACKS, 21, &[(0, 60), (3, 20)]));
    let mut man_at_arms = militia.clone();
    man_at_arms.object.head.language_dll_name = 5080;
    units[MAN_AT_ARMS] = Some(man_at_arms);
    let mut archer = militia.clone();
    archer.object.head.language_dll_name = 5083;
    archer.object.head.unit_class = 0;
    units[ARCHER] = Some(archer);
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
                tech_tree_id: 3,
                team_bonus_id: 4,
                units,
                ..Default::default()
            },
        ],
        techs: techs(),
        effect_bundles: effects(),
        tech_tree: TechTree {
            units: [
                (MILITIA, FEUDAL, -1),
                (VILLAGER, -1, -1),
                (MAN_AT_ARMS, -1, MAA_UPGRADE),
                (ARCHER, ARCHER_AVAILABLE, -1),
            ]
            .iter()
            .map(|&(id, enabling, required)| UnitNode {
                id: id as i32,
                enabling_research: i32::from(enabling),
                required_research: i32::from(required),
                ..Default::default()
            })
            .collect(),
            researches: [LOOM, FORGING, CASTLE, COINAGE]
                .iter()
                .map(|&id| ResearchNode {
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
        train_location_count: 1,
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
        train_locations: vec![TrainLocation {
            train_time: time,
            building_id: location as i16,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The sample's English strings.
pub fn strings() -> Strings {
    Strings::parse(
        "5501 \"Sheep\"\n5502 \"Farm\"\n7222 \"Man-at-Arms\"\n5080 \"Man-at-Arms\"\n5083 \"Archer\"\n7022 \"Loom\"\n7035 \"Forging\"\n7101 \"Feudal Age\"\n7102 \"Castle Age\"\n7023 \"Coinage\"\n5121 \"Villager (Male)\"\n5164 \"Town Center\"\n5135 \"Barracks\"\n5079 \"Militia\"\n5401 \"Tree\"\n",
    )
}
