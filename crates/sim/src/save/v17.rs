//! Save format 17, frozen: never edit this file. It is the schema as it was
//! before format 18 added the computer player's difficulty.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimSave {
    pub tick: u64,
    pub rng: [u64; 4],
    pub next_id: u32,
    pub defeated: Vec<bool>,
    pub stockpiles: Vec<[u32; 4]>,
    pub players: Vec<PlayerSave>,
    pub map: MapSave,
    pub units: Vec<UnitSave>,
    /// Arrows waiting to leave and arrows in the air.
    pub shots: Vec<ShotSave>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShotSave {
    pub shooter: u32,
    pub target: u32,
    pub owner: Option<u8>,
    pub unit_type: String,
    pub hunting: bool,
    /// Whether it is one of a volley's extra projectiles.
    #[serde(default)]
    pub extra: bool,
    /// Whether it was aimed off: AoK's shot then hurts others on its way.
    #[serde(default)]
    pub missed: bool,
    pub phase: ShotPhaseSave,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShotPhaseSave {
    Waiting {
        launch_at: u64,
    },
    Flying {
        /// `[ne, se]`, raw fixed-point.
        from: [i64; 2],
        aim: [i64; 2],
        launched: u64,
        arrives: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSave {
    pub civ: String,
    /// Techs in the order researched.
    pub researched: Vec<String>,
    /// The Market's prices (raw fixed-point; food, wood, stone) and what has
    /// been bought minus sold of each; absent when nothing has been traded.
    #[serde(default)]
    pub market: Option<([i64; 3], [i32; 3])>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapSave {
    pub width: u16,
    pub height: u16,
    pub terrains: Vec<String>,
    /// Indices into `terrains`, row-major.
    pub tiles: Vec<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitSave {
    pub id: u32,
    pub owner: Option<u8>,
    pub unit_type: String,
    /// `[ne, se]`, raw fixed-point.
    pub pos: [i64; 2],
    pub hp: u32,
    pub supply_left: Option<u32>,
    /// Resource index 0 to 3 and the raw amount.
    pub carrying: Option<(u8, i64)>,
    pub cooldown: u32,
    /// A melee attacker's swing and where its blow is.
    #[serde(default)]
    pub swing: u32,
    #[serde(default)]
    pub stroke: u8,
    pub construction: Option<i64>,
    pub task: TaskSave,
    pub path: Vec<[i64; 2]>,
    pub queue: Vec<ProductionSave>,
    pub progress: i64,
    /// Ticks until it vanishes by itself, for stumps and carcasses.
    pub decay: Option<u32>,
    /// A monk's faith (raw fixed-point, 0 to 100).
    pub faith: i64,
    /// The part of a hit point a monk has healed it so far (raw fixed-point).
    pub heal_progress: i64,
    /// The building a trader last traded at.
    #[serde(default)]
    pub trade_home: Option<u32>,
    /// A building's gather point, raw fixed-point `[ne, se]`.
    #[serde(default)]
    pub gather_point: Option<[i64; 2]>,
    /// A siege weapon that is unpacked, and the ticks it still packs.
    #[serde(default)]
    pub unpacked: bool,
    #[serde(default)]
    pub packing: u32,
    /// The hits it took in the last minute: tick and attacker category.
    #[serde(default)]
    pub attacked: Vec<(u64, i8)>,
    /// Its stance (0 aggressive ... 3 no attack), whether it fights a target
    /// it picked itself, and where it stood then (raw fixed-point).
    #[serde(default)]
    pub stance: u8,
    #[serde(default)]
    pub auto_target: bool,
    #[serde(default)]
    pub home: Option<[i64; 2]>,
    /// What a villager that went into a building was doing: the target and
    /// where (raw fixed-point `[ne, se]`).
    #[serde(default)]
    pub work: Option<(Option<u32>, [i64; 2])>,
    /// Whether the Town Center's bell has called into this building.
    #[serde(default)]
    pub bell: bool,
    /// Units inside it; saves from before garrisons have none.
    #[serde(default)]
    pub garrisoned: Vec<UnitSave>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskSave {
    Idle,
    Move,
    Gather {
        site: u32,
    },
    Deliver {
        site: u32,
        dropsite: u32,
    },
    Attack {
        target: u32,
    },
    Build {
        site: u32,
    },
    Garrison {
        building: u32,
    },
    /// Chanting at an enemy; times are raw fixed-point seconds.
    Convert {
        target: u32,
        elapsed: i64,
        remaining: i64,
    },
    Heal {
        target: u32,
    },
    Repair {
        target: u32,
    },
    Trade {
        target: u32,
    },
    PickUp {
        relic: u32,
    },
    Deposit {
        building: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProductionSave {
    Unit(String),
    Tech(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClientSave {
    pub player: u8,
    pub ai: Vec<u8>,
    pub start_units: u32,
    pub fog: FogSave,
    /// x, y, zoom.
    pub camera: [f32; 3],
    pub selected: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FogSave {
    pub width: u16,
    pub height: u16,
    /// Hex bits, see `pack_bits`.
    pub explored: String,
    pub seen: Vec<u32>,
}

/// A whole format 17 save file, as `SaveFile` was then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveFile {
    pub format: u32,
    pub version: String,
    pub name: String,
    pub saved_at: u64,
    pub tick: u64,
    pub ruleset: String,
    pub data: oar_core::Checksum,
    pub state: oar_core::Checksum,
    pub sim: SimSave,
    pub client: ClientSave,
}

impl SaveFile {
    /// The same game as a current save: no level for the computer, which so
    /// plays at Moderate.
    pub fn migrate(self) -> super::SaveFile {
        let mut file: super::SaveFile =
            ron::from_str(&ron::to_string(&self).expect("saves serialize")).expect("a superset");
        file.format = super::SAVE_FORMAT;
        file
    }
}
