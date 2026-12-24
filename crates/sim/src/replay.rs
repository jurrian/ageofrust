//! Replays: a game's setup and commands, plus checksums proving the result.

use std::fmt;

use std::sync::Arc;

use oar_core::Checksum;
use oar_data::GameData;
use serde::{Deserialize, Serialize};

use crate::command::{Command, CommandError, Tick};
use crate::sim::{GameSetup, SetupError, Sim};

/// Version of the replay format; replays of another version are rejected.
pub const REPLAY_FORMAT: u32 = 12;

/// Ticks between two stored checksums.
pub const CHECKSUM_INTERVAL: Tick = 20;

/// A recorded game.
///
/// A checksum stored for tick `t` is the simulation's checksum after `t` steps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replay {
    /// Replay format version, see [`REPLAY_FORMAT`].
    pub format: u32,
    /// Checksum of the game data the game was played with.
    pub data: Checksum,
    /// How the game started.
    pub setup: GameSetup,
    /// Number of simulated ticks.
    pub ticks: Tick,
    /// Every command, in the order they were applied.
    pub commands: Vec<Command>,
    /// Checksums every [`CHECKSUM_INTERVAL`] ticks and after the last tick.
    pub checksums: Vec<(Tick, Checksum)>,
}

/// Why a replay failed to reproduce.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ReplayError {
    /// The replay uses an unsupported format version.
    Format(u32),
    /// The replay was recorded with different game data.
    DataMismatch {
        /// Checksum of the data the replay was recorded with.
        expected: Checksum,
        /// Checksum of the data given for verification.
        actual: Checksum,
    },
    /// The recorded setup cannot start a game.
    Setup(SetupError),
    /// A recorded command is invalid.
    Command(CommandError),
    /// The stored checksums do not match the ticks this replay must store.
    Malformed(String),
    /// The simulation diverged from the recording; `tick` is the first mismatch.
    Desync {
        /// First tick whose checksum differs.
        tick: Tick,
        /// Checksum stored in the replay.
        expected: Checksum,
        /// Checksum the simulation produced.
        actual: Checksum,
    },
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReplayError::Format(v) => {
                write!(f, "unsupported replay format {v}, expected {REPLAY_FORMAT}")
            }
            ReplayError::DataMismatch { expected, actual } => write!(
                f,
                "replay needs game data {:#018x}, got {:#018x}",
                expected.0, actual.0
            ),
            ReplayError::Setup(e) => write!(f, "invalid setup in replay: {e}"),
            ReplayError::Command(e) => write!(f, "invalid command in replay: {e}"),
            ReplayError::Malformed(why) => write!(f, "malformed replay: {why}"),
            ReplayError::Desync {
                tick,
                expected,
                actual,
            } => write!(
                f,
                "desync at tick {tick}: expected checksum {:#018x}, got {:#018x}",
                expected.0, actual.0
            ),
        }
    }
}

impl std::error::Error for ReplayError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ReplayError::Command(e) => Some(e),
            ReplayError::Setup(e) => Some(e),
            _ => None,
        }
    }
}

/// Runs a game for `ticks` ticks and records it.
///
/// Commands may be given in any tick order; within a tick their order is kept.
/// A command for a tick at or after `ticks` is rejected as [`CommandError::WrongTick`].
pub fn record(
    data: Arc<GameData>,
    setup: GameSetup,
    ticks: Tick,
    mut commands: Vec<Command>,
) -> Result<Replay, ReplayError> {
    // Stable sort: the order within a tick is part of the recording.
    commands.sort_by_key(|c| c.tick);
    let data_checksum = data.checksum();
    let checksums = simulate(data, &setup, ticks, &commands)?;
    Ok(Replay {
        format: REPLAY_FORMAT,
        data: data_checksum,
        setup,
        ticks,
        commands,
        checksums,
    })
}

/// Re-simulates a replay and checks every stored checksum.
pub fn verify(data: Arc<GameData>, replay: &Replay) -> Result<(), ReplayError> {
    if replay.format != REPLAY_FORMAT {
        return Err(ReplayError::Format(replay.format));
    }
    if data.checksum() != replay.data {
        return Err(ReplayError::DataMismatch {
            expected: replay.data,
            actual: data.checksum(),
        });
    }
    if !replay.commands.is_sorted_by_key(|c| c.tick) {
        return Err(ReplayError::Malformed(
            "commands are not ordered by tick".into(),
        ));
    }

    let actual = simulate(data, &replay.setup, replay.ticks, &replay.commands)?;
    let stored_ticks: Vec<Tick> = replay.checksums.iter().map(|(t, _)| *t).collect();
    let actual_ticks: Vec<Tick> = actual.iter().map(|(t, _)| *t).collect();
    if stored_ticks != actual_ticks {
        return Err(ReplayError::Malformed(format!(
            "checksums stored for ticks {stored_ticks:?}, expected {actual_ticks:?}"
        )));
    }

    for (&(tick, expected), &(_, actual)) in replay.checksums.iter().zip(&actual) {
        if expected != actual {
            return Err(ReplayError::Desync {
                tick,
                expected,
                actual,
            });
        }
    }
    Ok(())
}

/// Runs the game and returns the checksums a replay stores; `commands` must be ordered by tick.
fn simulate(
    data: Arc<GameData>,
    setup: &GameSetup,
    ticks: Tick,
    commands: &[Command],
) -> Result<Vec<(Tick, Checksum)>, ReplayError> {
    if let Some(late) = commands.iter().find(|c| c.tick >= ticks) {
        return Err(ReplayError::Command(CommandError::WrongTick {
            expected: ticks,
            got: late.tick,
        }));
    }

    let mut sim = Sim::new(data, setup).map_err(ReplayError::Setup)?;
    let mut rest = commands;
    let mut checksums = Vec::new();
    for tick in 0..ticks {
        let now = rest.partition_point(|c| c.tick == tick);
        let checksum = sim.step(&rest[..now]).map_err(ReplayError::Command)?;
        rest = &rest[now..];

        let after = tick + 1;
        if after % CHECKSUM_INTERVAL == 0 || after == ticks {
            checksums.push((after, checksum));
        }
    }
    Ok(checksums)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::{Checksum, Fixed, Tile};
    use oar_data::{CivId, TerrainId, UnitTypeId};

    use super::{CHECKSUM_INTERVAL, REPLAY_FORMAT, Replay, ReplayError, record, verify};
    use crate::command::{Command, CommandError, CommandPayload, PlayerId};
    use crate::map::Map;
    use crate::sim::tests::data;
    use crate::sim::{GameSetup, SetupError, StartUnit};
    use crate::unit::UnitId;

    fn setup() -> GameSetup {
        GameSetup {
            seed: 7,
            players: 2,
            resources: [0; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(8, 8, TerrainId(0)),
            units: vec![StartUnit {
                owner: Some(PlayerId(1)),
                unit_type: UnitTypeId(0),
                pos: Tile::new(1, 1).center(),
            }],
        }
    }

    fn sample() -> Replay {
        let walk = Command {
            tick: 30,
            player: PlayerId(1),
            payload: CommandPayload::Move {
                units: vec![UnitId(0)],
                target: Tile::new(6, 1).center(),
            },
        };
        record(data(), setup(), 50, vec![walk]).unwrap()
    }

    #[test]
    fn stores_checksums_at_interval_and_end() {
        let r = sample();
        assert_eq!(r.format, REPLAY_FORMAT);
        assert_eq!(r.data, data().checksum());
        let ticks: Vec<u64> = r.checksums.iter().map(|(t, _)| *t).collect();
        assert_eq!(ticks, vec![CHECKSUM_INTERVAL, 2 * CHECKSUM_INTERVAL, 50]);
    }

    #[test]
    fn record_then_verify_succeeds() {
        assert_eq!(verify(data(), &sample()), Ok(()));
    }

    #[test]
    fn commands_change_checksums() {
        let without = record(data(), setup(), 50, vec![]).unwrap();
        assert_eq!(sample().checksums[0], without.checksums[0]);
        assert_ne!(sample().checksums[1], without.checksums[1]);
    }

    #[test]
    fn corrupted_checksum_reports_first_desync_tick() {
        let mut r = sample();
        let real = r.checksums[1].1;
        r.checksums[1].1 = Checksum(real.0 ^ 1);
        r.checksums[2].1 = Checksum(0);
        assert_eq!(
            verify(data(), &r),
            Err(ReplayError::Desync {
                tick: 40,
                expected: Checksum(real.0 ^ 1),
                actual: real
            })
        );
    }

    #[test]
    fn changed_command_is_detected() {
        let mut r = sample();
        let CommandPayload::Move { target, .. } = &mut r.commands[0].payload else {
            unreachable!()
        };
        *target = Tile::new(1, 6).center();
        assert!(matches!(
            verify(data(), &r),
            Err(ReplayError::Desync { tick: 40, .. })
        ));
    }

    #[test]
    fn different_data_is_rejected() {
        let mut other = (*data()).clone();
        other.unit_types[0].speed = Some(Fixed::ONE);
        let other = Arc::new(other);
        assert_eq!(
            verify(other.clone(), &sample()),
            Err(ReplayError::DataMismatch {
                expected: data().checksum(),
                actual: other.checksum()
            })
        );
    }

    #[test]
    fn invalid_setup_is_reported() {
        let mut r = sample();
        r.setup.units[0].owner = Some(PlayerId(5));
        assert_eq!(
            verify(data(), &r),
            Err(ReplayError::Setup(SetupError::UnknownOwner { index: 0 }))
        );
    }

    #[test]
    fn unknown_format_is_rejected() {
        let mut r = sample();
        r.format = 99;
        assert_eq!(verify(data(), &r), Err(ReplayError::Format(99)));
    }

    #[test]
    fn missing_checksum_is_malformed() {
        let mut r = sample();
        r.checksums.pop();
        assert!(matches!(verify(data(), &r), Err(ReplayError::Malformed(_))));
    }

    #[test]
    fn command_after_last_tick_is_rejected() {
        let late = Command {
            tick: 50,
            player: PlayerId(0),
            payload: CommandPayload::Resign,
        };
        assert_eq!(
            record(data(), setup(), 50, vec![late]),
            Err(ReplayError::Command(CommandError::WrongTick {
                expected: 50,
                got: 50
            }))
        );
    }

    #[test]
    fn malformed_command_in_replay_is_reported() {
        let mut r = sample();
        r.commands[0].player = PlayerId(7);
        assert_eq!(
            verify(data(), &r),
            Err(ReplayError::Command(CommandError::UnknownPlayer(PlayerId(
                7
            ))))
        );
    }

    #[test]
    fn ron_round_trip_is_lossless() {
        let r = sample();
        let text = ron::to_string(&r).unwrap();
        assert_eq!(ron::from_str::<Replay>(&text).unwrap(), r);
    }
}
