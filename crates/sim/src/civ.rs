//! Civilizations: each player's bonuses and unavailable techs and units.
//!
//! Bonuses are applied to a player's unit types when the game starts
//! ([`crate::sim::Sim::new`]); this module answers what a civilization lacks.

use oar_data::{CivId, TechId, UnitTypeId};

use crate::command::PlayerId;
use crate::sim::Sim;

impl Sim {
    /// A player's civilization.
    pub fn civ(&self, player: PlayerId) -> CivId {
        self.players[usize::from(player.0)].civ
    }

    /// Whether a player's civilization can have a unit type at all.
    pub fn is_available(&self, player: PlayerId, unit_type: UnitTypeId) -> bool {
        !self
            .data
            .civ(self.civ(player))
            .disabled_units
            .contains(&unit_type)
    }

    /// Whether a player's civilization can have a tech at all.
    pub fn is_tech_available(&self, player: PlayerId, tech: TechId) -> bool {
        !self
            .data
            .civ(self.civ(player))
            .disabled_techs
            .contains(&tech)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, Rejected, Rejection};
    use crate::map::Map;
    use crate::sim::tests::data;
    use crate::sim::{GameSetup, SetupError, Sim, StartUnit};
    use crate::unit::UnitId;

    const SCOUT: UnitTypeId = UnitTypeId(2);
    const ARCHER: UnitTypeId = UnitTypeId(10);
    const ARCHERY_RANGE: UnitTypeId = UnitTypeId(11);
    const BLACKSMITH: UnitTypeId = UnitTypeId(12);
    const GENERIC: CivId = CivId(0);
    const BRITONS: CivId = CivId(1);
    const FRANKS: CivId = CivId(2);
    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);

    fn unit(owner: PlayerId, unit_type: UnitTypeId, ne: i32, se: i32) -> StartUnit {
        StartUnit {
            owner: Some(owner),
            unit_type,
            pos: Tile::new(ne, se).center(),
        }
    }

    /// Each player: a scout (0, 1), an archery range (2, 3) and a blacksmith (4, 5).
    fn setup(civs: Vec<CivId>) -> GameSetup {
        GameSetup {
            seed: 23,
            players: 2,
            resources: [1000; 4],
            civs,
            map: Map::new(24, 24, TerrainId(0)),
            units: vec![
                unit(P0, SCOUT, 2, 2),
                unit(P1, SCOUT, 20, 20),
                unit(P0, ARCHERY_RANGE, 2, 6),
                unit(P1, ARCHERY_RANGE, 18, 14),
                unit(P0, BLACKSMITH, 6, 2),
                unit(P1, BLACKSMITH, 14, 18),
            ],
        }
    }

    fn sim_of(data: Arc<GameData>, civs: Vec<CivId>) -> Sim {
        Sim::new(data, &setup(civs)).unwrap()
    }

    fn sim(civs: Vec<CivId>) -> Sim {
        sim_of(data(), civs)
    }

    fn feudal(sim: &mut Sim, player: PlayerId) {
        let feudal = sim.data().tech_id("feudal_age").unwrap();
        sim.complete_research(player, feudal);
    }

    #[test]
    fn bonuses_apply_to_start_units() {
        let sim = sim(vec![BRITONS, FRANKS]);
        assert_eq!(sim.civ(P1), FRANKS);
        assert_eq!(
            sim.unit(UnitId(1)).unwrap().hp,
            54,
            "franks scouts: 45 × 1.2"
        );
        assert_eq!(sim.unit(UnitId(0)).unwrap().hp, 45);
        assert_eq!(sim.unit_type(Some(P1), SCOUT).hp, 54);
    }

    #[test]
    fn bonuses_and_research_stack() {
        let mut sim = sim(vec![BRITONS, GENERIC]);
        let range = |sim: &Sim, p| {
            sim.unit_type(Some(p), ARCHER)
                .attack
                .as_ref()
                .unwrap()
                .range
                .raw()
                >> 16
        };
        assert_eq!((range(&sim, P0), range(&sim, P1)), (5, 4));
        feudal(&mut sim, P0);
        let fletching = sim.data().tech_id("fletching").unwrap();
        sim.complete_research(P0, fletching);
        assert_eq!(range(&sim, P0), 6);
    }

    #[test]
    fn disabled_techs_cannot_be_researched() {
        let mut sim = sim(vec![GENERIC, FRANKS]);
        feudal(&mut sim, P0);
        feudal(&mut sim, P1);
        let fletching = sim.data().tech_id("fletching").unwrap();
        assert!(sim.can_research(P0, UnitId(4), fletching));
        assert!(!sim.can_research(P1, UnitId(5), fletching));
        let order = Command {
            tick: 0,
            player: P1,
            payload: CommandPayload::Research {
                building: UnitId(5),
                tech: fletching,
            },
        };
        sim.step(&[order]).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P1,
                reason: Rejection::CannotResearch
            }]
        );
    }

    #[test]
    fn disabled_units_cannot_be_trained_or_built() {
        let mut data = (*data()).clone();
        let no_archers = data.civs.len();
        let mut civ = data.civs[0].clone();
        civ.name = "no_archers".into();
        civ.disabled_units = vec![ARCHER, ARCHERY_RANGE];
        data.civs.push(civ);
        let mut sim = sim_of(
            Arc::new(data),
            vec![CivId(u16::try_from(no_archers).unwrap()), GENERIC],
        );
        feudal(&mut sim, P0);
        assert!(!sim.is_available(P0, ARCHER));
        assert!(sim.is_available(P1, ARCHER));
        let train = CommandPayload::Train {
            building: UnitId(2),
            unit_type: ARCHER,
        };
        sim.step(&[Command {
            tick: 0,
            player: P0,
            payload: train,
        }])
        .unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::NotAvailable
            }]
        );
    }

    #[test]
    fn players_of_the_same_civ_stay_independent() {
        let mut sim = sim(vec![BRITONS, BRITONS]);
        let loom = sim.data().tech_id("loom").unwrap();
        sim.complete_research(P0, loom);
        assert_eq!(sim.unit_type(Some(P0), UnitTypeId(0)).hp, 40);
        assert_eq!(sim.unit_type(Some(P1), UnitTypeId(0)).hp, 25);
    }

    #[test]
    fn setups_need_one_known_civ_per_player() {
        assert_eq!(
            Sim::new(data(), &setup(vec![GENERIC])).err(),
            Some(SetupError::Civs)
        );
        assert_eq!(
            Sim::new(data(), &setup(vec![GENERIC, CivId(9)])).err(),
            Some(SetupError::Civs)
        );
    }

    #[test]
    fn civs_change_checksums() {
        assert_ne!(
            sim(vec![GENERIC, GENERIC]).checksum(),
            sim(vec![GENERIC, BRITONS]).checksum()
        );
    }
}
