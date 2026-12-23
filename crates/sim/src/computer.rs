//! Computer players: the difficulty level each plays at, and what The Age of
//! Kings gives the computer at the hardest one.

use oar_core::Hasher;
use serde::{Deserialize, Serialize};

use crate::command::{PlayerId, TICKS_PER_SECOND, Tick};
use crate::sim::Sim;

/// The Age of Kings' difficulty levels, easiest first; their names are the
/// game's own (`LANGUAGE.DLL` strings 11216 to 11220).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum Difficulty {
    Easiest,
    Easy,
    #[default]
    Moderate,
    Hard,
    Hardest,
}

impl Difficulty {
    /// Every level, easiest first.
    pub const ALL: [Difficulty; 5] = [
        Difficulty::Easiest,
        Difficulty::Easy,
        Difficulty::Moderate,
        Difficulty::Hard,
        Difficulty::Hardest,
    ];

    /// The level's name in The Age of Kings.
    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Easiest => "Easiest",
            Difficulty::Easy => "Easy",
            Difficulty::Moderate => "Moderate",
            Difficulty::Hard => "Hard",
            Difficulty::Hardest => "Hardest",
        }
    }
}

/// A player the computer plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Computer {
    pub(crate) difficulty: Difficulty,
    /// When the next timed gift of resources comes; only for Hardest, once in
    /// the Imperial Age.
    pub(crate) bonus_at: Option<Tick>,
}

/// What a Hardest computer is given of each resource: on reaching the Feudal,
/// Castle and Imperial Ages (`EMPIRES2.EXE` `005904dd`, techs 101 to 103),
/// and by the AI script over and over in the Imperial Age (`cc-add-resource`
/// in the "petersen" rules).
const GIFT: u32 = 500;
/// Game time from reaching the Imperial Age to the first timed gift
/// (`t-chatmore 1800`), and between two gifts (`t-chatmore 1200`).
const FIRST_GIFT_SECONDS: u64 = 1800;
const NEXT_GIFT_SECONDS: u64 = 1200;

const fn ticks(seconds: u64) -> Tick {
    seconds * TICKS_PER_SECOND as u64
}

impl Sim {
    /// The level `player` plays at, Moderate for a player no level was set for.
    pub fn difficulty(&self, player: PlayerId) -> Difficulty {
        self.players
            .get(usize::from(player.0))
            .and_then(|p| p.computer)
            .map_or_else(Difficulty::default, |c| c.difficulty)
    }

    /// Whether a difficulty level was set for `player`, which only a computer
    /// player has.
    pub fn is_computer(&self, player: PlayerId) -> bool {
        self.players
            .get(usize::from(player.0))
            .is_some_and(|p| p.computer.is_some())
    }

    /// Forgets every player's level: all are people from now on.
    pub fn forget_computers(&mut self) {
        for p in &mut self.players {
            p.computer = None;
        }
    }

    /// Sets the level of a computer player. Only before the game's first tick.
    pub(crate) fn set_computer(&mut self, player: PlayerId, difficulty: Difficulty) {
        if self.tick == 0 {
            self.players[usize::from(player.0)].computer = Some(Computer {
                difficulty,
                bonus_at: None,
            });
        }
    }

    fn hardest(&self, player: usize) -> bool {
        self.players[player]
            .computer
            .is_some_and(|c| c.difficulty == Difficulty::Hardest)
    }

    fn gift(&mut self, player: usize) {
        for stock in &mut self.stockpiles[player] {
            *stock = stock.saturating_add(GIFT);
        }
    }

    /// The gift a Hardest computer gets for reaching the age `tech`.
    pub(crate) fn age_gift(&mut self, player: PlayerId, tech: &str) {
        let p = usize::from(player.0);
        if !self.hardest(p) || !["feudal_age", "castle_age", "imperial_age"].contains(&tech) {
            return;
        }
        self.gift(p);
        if tech == "imperial_age"
            && let Some(c) = &mut self.players[p].computer
        {
            c.bonus_at = Some(self.tick + ticks(FIRST_GIFT_SECONDS));
        }
    }

    /// The timed gifts that are due now.
    pub(crate) fn timed_gifts(&mut self) {
        for p in 0..self.players.len() {
            let Some(at) = self.players[p].computer.and_then(|c| c.bonus_at) else {
                continue;
            };
            if at > self.tick || self.defeated[p] {
                continue;
            }
            self.gift(p);
            if let Some(c) = &mut self.players[p].computer {
                c.bonus_at = Some(at + ticks(NEXT_GIFT_SECONDS));
            }
        }
    }

    /// Adds the computer players to a checksum; nothing when there are none,
    /// so games without them hash as before.
    pub(crate) fn hash_computers(&self, h: &mut Hasher) {
        use oar_core::StateHash as _;
        for (i, p) in self.players.iter().enumerate() {
            if let Some(c) = p.computer {
                (0xC0DEu16, i as u64).hash_state(h);
                (c.difficulty as u8).hash_state(h);
                (c.bonus_at.is_some(), c.bonus_at.unwrap_or(0)).hash_state(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData};

    use super::{Difficulty, FIRST_GIFT_SECONDS, NEXT_GIFT_SECONDS, ticks};
    use crate::command::{Command, CommandPayload, PlayerId};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};

    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);

    /// Two villagers on a small map; the data has the three ages.
    fn sim() -> Sim {
        let mut data =
            GameData::from_ron(include_str!("../../../assets/sandbox.ron")).expect("sandbox");
        let feudal = data.tech_id("feudal_age").expect("a feudal age");
        for name in ["castle_age", "imperial_age"] {
            if data.tech_id(name).is_none() {
                let mut tech = data.tech(feudal).clone();
                tech.name = name.into();
                data.techs.push(tech);
            }
        }
        let data = Arc::new(data);
        let villager = data.unit_type_id("villager").expect("a villager");
        let setup = GameSetup {
            seed: 1,
            players: 2,
            resources: [100; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(16, 16, data.terrain_id("grass").expect("grass")),
            units: [(P0, 2), (P1, 12)]
                .map(|(p, at)| StartUnit {
                    owner: Some(p),
                    unit_type: villager,
                    pos: Tile::new(at, at).center(),
                })
                .to_vec(),
        };
        Sim::new(data, &setup).expect("a valid setup")
    }

    fn set(sim: &mut Sim, player: PlayerId, difficulty: Difficulty) {
        sim.step(&[Command {
            tick: sim.tick(),
            player,
            payload: CommandPayload::SetComputer { difficulty },
        }])
        .expect("a valid command");
    }

    fn reach(sim: &mut Sim, player: PlayerId, age: &str) {
        let tech = sim.data().tech_id(age).expect("an age");
        sim.complete_research(player, tech);
    }

    #[test]
    fn a_level_is_set_at_the_start_only() {
        let mut sim = sim();
        assert_eq!(sim.difficulty(P1), Difficulty::Moderate);
        assert!(!sim.is_computer(P1));
        let plain = sim.checksum();
        set(&mut sim, P1, Difficulty::Hard);
        assert_eq!(
            (sim.difficulty(P1), sim.is_computer(P1)),
            (Difficulty::Hard, true)
        );
        assert_ne!(sim.checksum(), plain);
        set(&mut sim, P0, Difficulty::Hardest);
        assert!(!sim.is_computer(P0), "too late in the game");
    }

    #[test]
    fn only_a_hardest_computer_is_given_resources_at_each_age() {
        let mut sim = sim();
        sim.set_computer(P0, Difficulty::Hardest);
        sim.set_computer(P1, Difficulty::Hard);
        for p in [P0, P1] {
            reach(&mut sim, p, "feudal_age");
        }
        assert_eq!(sim.stockpile(P0), [600; 4]);
        assert_eq!(sim.stockpile(P1), [100; 4]);
    }

    #[test]
    fn a_hardest_computer_is_given_more_again_and_again_in_the_imperial_age() {
        let mut sim = sim();
        sim.set_computer(P0, Difficulty::Hardest);
        reach(&mut sim, P0, "imperial_age");
        let mut got = Vec::new();
        let mut had = sim.stockpile(P0)[0];
        for _ in 0..ticks(FIRST_GIFT_SECONDS + NEXT_GIFT_SECONDS) + 2 {
            sim.step(&[]).expect("a step");
            let has = sim.stockpile(P0)[0];
            if has != had {
                got.push((sim.tick(), has - had));
                had = has;
            }
        }
        assert_eq!(
            got,
            [
                (ticks(FIRST_GIFT_SECONDS) + 1, 500),
                (ticks(FIRST_GIFT_SECONDS + NEXT_GIFT_SECONDS) + 1, 500)
            ]
        );
    }

    #[test]
    fn a_save_keeps_the_level() {
        let mut sim = sim();
        set(&mut sim, P1, Difficulty::Easiest);
        let again = Sim::from_save(sim.data.clone(), &sim.to_save()).expect("loads");
        assert_eq!(again.difficulty(P1), Difficulty::Easiest);
        assert_eq!(again.checksum(), sim.checksum());
    }
}
