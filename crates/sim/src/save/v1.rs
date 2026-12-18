//! Save format 1, frozen: never edit this file. It is the schema as it was
//! when format 2 (units inside buildings) was added, with the shape of the
//! whole file and the migration to the current format.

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
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskSave {
    Idle,
    Move,
    Gather { site: u32 },
    Deliver { site: u32, dropsite: u32 },
    Attack { target: u32 },
    Build { site: u32 },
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

/// A whole format 1 save file, as `SaveFile` was then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveFile {
    pub format: u32,
    pub version: String,
    pub name: String,
    pub saved_at: u64,
    pub tick: u64,
    pub data: Checksum,
    pub state: Checksum,
    pub sim: SimSave,
    pub client: ClientSave,
}

impl SaveFile {
    /// The same game as a current save: nothing was ever inside a building.
    pub fn migrate(self) -> super::SaveFile {
        super::SaveFile {
            format: super::SAVE_FORMAT,
            version: self.version,
            name: self.name,
            saved_at: self.saved_at,
            tick: self.tick,
            data: self.data,
            state: self.state,
            sim: self.sim.migrate(),
            client: self.client.migrate(),
        }
    }
}

impl SimSave {
    fn migrate(self) -> current::SimSave {
        current::SimSave {
            tick: self.tick,
            rng: self.rng,
            next_id: self.next_id,
            defeated: self.defeated,
            stockpiles: self.stockpiles,
            players: self
                .players
                .into_iter()
                .map(|p| current::PlayerSave {
                    civ: p.civ,
                    researched: p.researched,
                })
                .collect(),
            map: current::MapSave {
                width: self.map.width,
                height: self.map.height,
                terrains: self.map.terrains,
                tiles: self.map.tiles,
            },
            units: self.units.into_iter().map(UnitSave::migrate).collect(),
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
            garrisoned: Vec::new(),
        }
    }
}

impl ClientSave {
    fn migrate(self) -> current::ClientSave {
        current::ClientSave {
            player: self.player,
            ai: self.ai,
            start_units: self.start_units,
            fog: current::FogSave {
                width: self.fog.width,
                height: self.fog.height,
                explored: self.fog.explored,
                seen: self.fog.seen,
            },
            camera: self.camera,
            selected: self.selected,
        }
    }
}
