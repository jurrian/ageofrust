//! AoE2 random map scripts: parsing them and generating maps from them,
//! deterministically from a seed.

#![deny(clippy::float_arithmetic)]

pub mod generate;
pub mod ids;
pub mod script;

pub use ids::MapIds;
