//! The game simulation: fixed ticks, commands, timers and replays.
//!
//! The simulation is deterministic and independent of any engine, so it
//! builds and tests headless and gives identical results on every platform.

#![deny(clippy::float_arithmetic)]

pub mod command;
pub mod sim;
pub mod timer;

pub use command::{Command, CommandError, CommandPayload, PlayerId, TICKS_PER_SECOND, Tick};
pub use sim::{GameSetup, Sim};
pub use timer::TimerQueue;
pub mod map;
pub mod pathfinding;
pub mod replay;
