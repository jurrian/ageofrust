//! The simulation state and its tick loop.

use oar_core::{Checksum, Hasher, Rng, StateHash};
use serde::{Deserialize, Serialize};

use crate::command::{Command, CommandError, CommandPayload, PlayerId, Tick};

/// Everything needed to start a game; with the commands it fully determines the game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSetup {
    /// Seed of the game's random number generator.
    pub seed: u64,
    /// Number of players.
    pub players: u8,
}

/// A running game simulation.
#[derive(Clone, Debug)]
pub struct Sim {
    tick: Tick,
    rng: Rng,
    defeated: Vec<bool>,
}

impl Sim {
    /// Starts a game at tick 0.
    pub fn new(setup: &GameSetup) -> Sim {
        Sim {
            tick: 0,
            rng: Rng::new(setup.seed),
            defeated: vec![false; usize::from(setup.players)],
        }
    }

    /// The tick that the next `step` simulates.
    pub fn tick(&self) -> Tick {
        self.tick
    }

    /// Whether a player has been defeated.
    ///
    /// # Panics
    /// If the player is not in the game.
    pub fn is_defeated(&self, player: PlayerId) -> bool {
        self.defeated[usize::from(player.0)]
    }

    /// Applies the commands for the current tick, advances one tick and returns the new checksum.
    ///
    /// Commands apply ordered by player, then in the given order. If any command
    /// is invalid, none is applied and the tick does not advance.
    pub fn step(&mut self, commands: &[Command]) -> Result<Checksum, CommandError> {
        for c in commands {
            if c.tick != self.tick {
                return Err(CommandError::WrongTick {
                    expected: self.tick,
                    got: c.tick,
                });
            }
            if usize::from(c.player.0) >= self.defeated.len() {
                return Err(CommandError::UnknownPlayer(c.player));
            }
        }

        let mut ordered: Vec<&Command> = commands.iter().collect();
        ordered.sort_by_key(|c| c.player);
        for c in ordered {
            match c.payload {
                CommandPayload::Resign => self.defeated[usize::from(c.player.0)] = true,
            }
        }

        // Stands in for the systems that will consume randomness every tick,
        // so checksums already cover the generator's state.
        self.rng.next_u64();
        self.tick += 1;
        Ok(self.checksum())
    }

    /// Checksum of the complete simulation state.
    pub fn checksum(&self) -> Checksum {
        let mut h = Hasher::new();
        self.tick.hash_state(&mut h);
        self.rng.hash_state(&mut h);
        self.defeated.hash_state(&mut h);
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::{GameSetup, Sim};
    use crate::command::{Command, CommandError, CommandPayload, PlayerId};

    fn setup(seed: u64) -> GameSetup {
        GameSetup { seed, players: 2 }
    }

    fn resign(tick: u64, player: u8) -> Command {
        Command {
            tick,
            player: PlayerId(player),
            payload: CommandPayload::Resign,
        }
    }

    #[test]
    fn same_setup_same_checksums() {
        let mut a = Sim::new(&setup(1));
        let mut b = Sim::new(&setup(1));
        for _ in 0..100 {
            assert_eq!(a.step(&[]).unwrap(), b.step(&[]).unwrap());
        }
        assert_eq!(a.tick(), 100);
    }

    #[test]
    fn different_seeds_diverge() {
        let mut a = Sim::new(&setup(1));
        let mut b = Sim::new(&setup(2));
        assert_ne!(a.step(&[]).unwrap(), b.step(&[]).unwrap());
    }

    #[test]
    fn resign_defeats_player_and_changes_checksum() {
        let mut a = Sim::new(&setup(1));
        let mut b = Sim::new(&setup(1));
        let with = a.step(&[resign(0, 1)]).unwrap();
        let without = b.step(&[]).unwrap();
        assert!(a.is_defeated(PlayerId(1)));
        assert!(!a.is_defeated(PlayerId(0)));
        assert_ne!(with, without);
    }

    #[test]
    fn command_for_wrong_tick_is_rejected() {
        let mut sim = Sim::new(&setup(1));
        let before = sim.checksum();
        assert_eq!(
            sim.step(&[resign(5, 1)]),
            Err(CommandError::WrongTick {
                expected: 0,
                got: 5
            })
        );
        assert_eq!(sim.tick(), 0);
        assert_eq!(sim.checksum(), before);
    }

    #[test]
    fn command_for_unknown_player_is_rejected_and_nothing_applies() {
        let mut sim = Sim::new(&setup(1));
        assert_eq!(
            sim.step(&[resign(0, 0), resign(0, 9)]),
            Err(CommandError::UnknownPlayer(PlayerId(9)))
        );
        assert!(!sim.is_defeated(PlayerId(0)));
        assert_eq!(sim.tick(), 0);
    }

    #[test]
    fn command_order_within_a_tick_does_not_matter() {
        let mut a = Sim::new(&setup(1));
        let mut b = Sim::new(&setup(1));
        assert_eq!(
            a.step(&[resign(0, 0), resign(0, 1)]).unwrap(),
            b.step(&[resign(0, 1), resign(0, 0)]).unwrap()
        );
    }
}
