//! Deterministic building blocks shared by the simulation and its tools:
//! fixed-point numbers, random numbers and state checksums.
//!
//! Everything here must produce bit-identical results on every platform,
//! so floating-point arithmetic is forbidden.

#![deny(clippy::float_arithmetic)]
pub mod fixed;
pub use fixed::Fixed;
pub mod rng;
pub use rng::Rng;
pub mod checksum;
pub use checksum::{Checksum, Hasher, StateHash};
pub mod geometry;
pub use geometry::{Phys2, Tile};
