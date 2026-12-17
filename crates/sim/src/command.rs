//! Player commands: the only input to the simulation.

use std::fmt;

use oar_core::Phys2;
use serde::{Deserialize, Serialize};

use crate::unit::UnitId;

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
    /// The units gather from the `target` site, delivering to the nearest dropsite.
    Gather {
        /// The gatherers.
        units: Vec<UnitId>,
        /// The site.
        target: UnitId,
    },
    /// The units walk to `target`; units that cannot reach it ignore the command.
    Move {
        /// The units to move.
        units: Vec<UnitId>,
        /// Where to go.
        target: Phys2,
    },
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
    /// The command names a unit that does not exist.
    UnknownUnit(UnitId),
    /// The unit cannot gather from the target: it is no gatherer, or the target has
    /// no resource it can gather.
    CannotGather {
        /// The unit.
        unit: UnitId,
    },
    /// The player does not own the unit.
    NotOwner {
        /// The player who issued the command.
        player: PlayerId,
        /// The unit they tried to control.
        unit: UnitId,
    },
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandError::WrongTick { expected, got } => {
                write!(f, "command for tick {got} given at tick {expected}")
            }
            CommandError::UnknownPlayer(p) => write!(f, "command for unknown player {}", p.0),
            CommandError::UnknownUnit(u) => write!(f, "command for unknown unit {}", u.0),
            CommandError::CannotGather { unit } => {
                write!(f, "unit {} cannot gather from that target", unit.0)
            }
            CommandError::NotOwner { player, unit } => {
                write!(f, "player {} does not own unit {}", player.0, unit.0)
            }
        }
    }
}

impl std::error::Error for CommandError {}
