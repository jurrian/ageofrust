//! Multiplayer: deterministic lockstep over any transport that delivers each
//! peer's messages to every other peer in order.
//!
//! Peers exchange only commands and checksums; each runs the full simulation.

#![deny(clippy::float_arithmetic)]

pub mod desync;
pub mod lobby;
pub mod lockstep;
pub mod message;
pub mod session;
pub mod transport;

pub use desync::{DesyncReport, read_report, write_report};
pub use lobby::{Host, client_hello};
pub use lockstep::Lockstep;
pub use message::{Message, NetError, PROTOCOL_VERSION, TickInput, decode, encode};
pub use session::{ClientLobby, HostLobby, Saved, Session};
pub use transport::{Link, Listener, connect};
