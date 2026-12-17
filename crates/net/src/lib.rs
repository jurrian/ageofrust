//! Multiplayer: deterministic lockstep over any transport that delivers each
//! peer's messages to every other peer in order.
//!
//! Peers exchange only commands and checksums; each runs the full simulation.

#![deny(clippy::float_arithmetic)]

pub mod message;

pub use message::{Message, NetError, PROTOCOL_VERSION, TickInput, decode, encode};
