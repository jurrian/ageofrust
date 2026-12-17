//! Player commands: the only input to the simulation.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A simulation tick number, counted from 0.
pub type Tick = u64;

/// Simulation ticks per second of game time.
pub const TICKS_PER_SECOND: u32 = 20;

/// A player slot in a game, counted from 0.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct PlayerId(pub u8);

/// A command a player issued for a specific tick.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Command {
    /// The tick the command executes on.
    pub tick: Tick,
    /// The player who issued it.
    pub player: PlayerId,
    /// What to do.
    pub payload: CommandPayload,
}

/// What a command does.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum CommandPayload {
    /// The player gives up and is defeated.
    Resign,
}

/// Why the simulation rejected a set of commands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CommandError {
    /// The command was for a different tick than the one being simulated.
    WrongTick {
        /// The tick being simulated.
        expected: Tick,
        /// The tick named by the command.
        got: Tick,
    },
    /// The command names a player that is not in the game.
    UnknownPlayer(PlayerId),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandError::WrongTick { expected, got } => {
                write!(f, "command for tick {got} given at tick {expected}")
            }
            CommandError::UnknownPlayer(p) => write!(f, "command for unknown player {}", p.0),
        }
    }
}

impl std::error::Error for CommandError {}
