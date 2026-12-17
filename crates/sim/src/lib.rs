//! The game simulation: fixed ticks, commands, timers and replays.
//!
//! The simulation is deterministic and independent of any engine, so it
//! builds and tests headless and gives identical results on every platform.

#![deny(clippy::float_arithmetic)]
