//! Save format 5, frozen: never edit this file. It is the schema as it was
//! when format 6 (a monk's faith and healing, and the tasks of converting and
//! healing) was added, with the shape of the whole file and the migration to
//! the current format.

use oar_core::Checksum;
use serde::{Deserialize, Serialize};

use super::schema as current;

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
    pub construction: Option<i64>,
    pub task: TaskSave,
    pub path: Vec<[i64; 2]>,
    pub queue: Vec<ProductionSave>,
    pub progress: i64,
    /// Ticks until it vanishes by itself, for stumps and carcasses.
    pub decay: Option<u32>,
    /// Units inside it; saves from before garrisons have none.
    #[serde(default)]
    pub garrisoned: Vec<UnitSave>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskSave {
    Idle,
    Move,
    Gather { site: u32 },
    Deliver { site: u32, dropsite: u32 },
    Attack { target: u32 },
    Build { site: u32 },
    Garrison { building: u32 },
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

/// A whole format 5 save file, as `SaveFile` was then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveFile {
    pub format: u32,
    pub version: String,
    pub name: String,
    pub saved_at: u64,
    pub tick: u64,
    pub ruleset: String,
    pub data: Checksum,
    pub state: Checksum,
    pub sim: SimSave,
    pub client: ClientSave,
}

impl SaveFile {
    /// The same game as a current save: no monk had any faith to track, and
    /// nothing was converting or healing.
    pub fn migrate(self) -> super::SaveFile {
        super::SaveFile {
            format: super::SAVE_FORMAT,
            version: self.version,
            name: self.name,
            saved_at: self.saved_at,
            tick: self.tick,
            ruleset: self.ruleset,
            data: self.data,
            state: self.state,
            sim: current::SimSave {
                tick: self.sim.tick,
                rng: self.sim.rng,
                next_id: self.sim.next_id,
                defeated: self.sim.defeated,
                stockpiles: self.sim.stockpiles,
                players: self
                    .sim
                    .players
                    .into_iter()
                    .map(|p| current::PlayerSave {
                        civ: p.civ,
                        researched: p.researched,
                    })
                    .collect(),
                map: current::MapSave {
                    width: self.sim.map.width,
                    height: self.sim.map.height,
                    terrains: self.sim.map.terrains,
                    tiles: self.sim.map.tiles,
                },
                units: self.sim.units.into_iter().map(UnitSave::migrate).collect(),
                shots: self
                    .sim
                    .shots
                    .into_iter()
                    .map(|s| current::ShotSave {
                        shooter: s.shooter,
                        target: s.target,
                        owner: s.owner,
                        unit_type: s.unit_type,
                        hunting: s.hunting,
                        phase: match s.phase {
                            ShotPhaseSave::Waiting { launch_at } => {
                                current::ShotPhaseSave::Waiting { launch_at }
                            }
                            ShotPhaseSave::Flying {
                                from,
                                aim,
                                launched,
                                arrives,
                            } => current::ShotPhaseSave::Flying {
                                from,
                                aim,
                                launched,
                                arrives,
                            },
                        },
                    })
                    .collect(),
            },
            client: current::ClientSave {
                player: self.client.player,
                ai: self.client.ai,
                start_units: self.client.start_units,
                fog: current::FogSave {
                    width: self.client.fog.width,
                    height: self.client.fog.height,
                    explored: self.client.fog.explored,
                    seen: self.client.fog.seen,
                },
                camera: self.client.camera,
                selected: self.client.selected,
            },
        }
    }
}

impl UnitSave {
    fn migrate(self) -> current::UnitSave {
        current::UnitSave {
            id: self.id,
            owner: self.owner,
            unit_type: self.unit_type,
            pos: self.pos,
            hp: self.hp,
            supply_left: self.supply_left,
            carrying: self.carrying,
            cooldown: self.cooldown,
            construction: self.construction,
            task: match self.task {
                TaskSave::Idle => current::TaskSave::Idle,
                TaskSave::Move => current::TaskSave::Move,
                TaskSave::Gather { site } => current::TaskSave::Gather { site },
                TaskSave::Deliver { site, dropsite } => {
                    current::TaskSave::Deliver { site, dropsite }
                }
                TaskSave::Attack { target } => current::TaskSave::Attack { target },
                TaskSave::Build { site } => current::TaskSave::Build { site },
                TaskSave::Garrison { building } => current::TaskSave::Garrison { building },
            },
            path: self.path,
            queue: self
                .queue
                .into_iter()
                .map(|p| match p {
                    ProductionSave::Unit(n) => current::ProductionSave::Unit(n),
                    ProductionSave::Tech(n) => current::ProductionSave::Tech(n),
                })
                .collect(),
            progress: self.progress,
            decay: self.decay,
            garrisoned: self.garrisoned.into_iter().map(UnitSave::migrate).collect(),
            faith: 0,
            heal_progress: 0,
        }
    }
}
