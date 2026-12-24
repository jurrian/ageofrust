//! The game simulation: fixed ticks, commands, timers and replays.
//!
//! The simulation is deterministic and independent of any engine, so it
//! builds and tests headless and gives identical results on every platform.

#![deny(clippy::float_arithmetic)]

mod bell;
mod buckets;
pub mod build;
pub mod civ;
mod collision;
pub mod combat;
pub mod command;
pub mod computer;
mod flee;
pub mod garrison;
pub mod gather;
pub mod grid;
mod hunting;
mod livestock;
pub mod map;
mod market;
mod monk;
pub mod pathfinding;
mod relic;
mod repair;
pub mod replay;
pub mod research;
pub mod save;
pub mod shots;
pub mod sim;
mod tasks;
pub mod timer;
pub mod train;
pub mod unit;

pub use combat::{AttackAnimation, damage};
pub use command::{
    Cheat, Command, CommandError, CommandPayload, PlayerId, Rejected, Rejection, TICKS_PER_SECOND,
    Tick,
};
pub use computer::Difficulty;
pub use map::Map;
pub use market::{LOT, TRADED};
pub use sim::{GameSetup, SetupError, Sim, StartUnit};
pub use timer::TimerQueue;
pub use unit::{Production, Task, Unit, UnitId};
