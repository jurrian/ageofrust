//! Garrisons: units go inside a building that holds them, and come out again.
//!
//! A unit inside is out of the world (see [`Unit::garrisoned`]). What a
//! building holds comes from its type's [`oar_data::Garrison`]. Units in a
//! garrison still count towards the population.

use crate::command::{PlayerId, Rejection};
use crate::sim::Sim;
use crate::unit::{Task, Unit, UnitId};

impl Sim {
    /// Whether the building at index `b` can take one more unit of type `unit_type`.
    fn has_room_for(&self, b: usize, unit_type: oar_data::UnitTypeId) -> bool {
        let building = &self.units[b];
        building.is_complete()
            && self.type_of(building).garrison.as_ref().is_some_and(|g| {
                g.takes(unit_type) && building.garrisoned.len() < usize::from(g.capacity)
            })
    }

    /// Sends `units` to go inside `building`.
    pub(crate) fn order_garrison(&mut self, player: PlayerId, units: &[UnitId], building: UnitId) {
        let Some(b) = self.owned(player, building) else {
            return;
        };
        if self.type_of(&self.units[b]).garrison.is_none() {
            self.reject(player, Rejection::CannotGarrison(building));
            return;
        }
        for &id in units {
            let Some(i) = self.owned(player, id) else {
                continue;
            };
            let accepted = self
                .type_of(&self.units[b])
                .garrison
                .as_ref()
                .is_some_and(|g| g.takes(self.units[i].unit_type));
            if !accepted || self.type_of(&self.units[i]).speed.is_none() {
                self.reject(player, Rejection::CannotGarrison(id));
                continue;
            }
            self.garrison_memory(i, b);
            match self.path_next_to_unit(self.units[i].pos, building, i) {
                Some(path) => {
                    self.units[i].task = Task::Garrison { building };
                    self.units[i].path = path;
                }
                None => {
                    self.units[i].task = Task::Idle;
                    self.units[i].path.clear();
                }
            }
        }
    }

    /// Lets everything inside `building` out.
    pub(crate) fn order_ungarrison(&mut self, player: PlayerId, building: UnitId) {
        let Some(b) = self.owned(player, building) else {
            return;
        };
        // Who is unloaded by hand forgets the work it left.
        for unit in &mut self.units[b].garrisoned {
            unit.work = None;
        }
        self.eject_all(b);
    }

    /// Puts the units inside the building at index `b` back into the world,
    /// each on its own free tile around it; those that find no room stay in.
    pub(crate) fn eject_all(&mut self, b: usize) {
        self.eject(b, |_| true);
    }

    /// As [`Sim::eject_all`], for the units inside that `leaves` picks.
    pub(crate) fn eject(&mut self, b: usize, leaves: impl Fn(&Unit) -> bool) {
        let (mut inside, mut stayed): (Vec<Unit>, Vec<Unit>) =
            std::mem::take(&mut self.units[b].garrisoned)
                .into_iter()
                .partition(|u| leaves(u));
        let building = self.units[b].id;
        for mut unit in inside.drain(..) {
            // The building may have been found at another index by now.
            let Some(b) = self.index_of(building) else {
                break;
            };
            match self.free_tile_around(b, self.type_of(&unit).naval) {
                Some(tile) => {
                    unit.pos = tile.center();
                    // A relic let out lies free again, for any monk to lift.
                    if self.type_of(&unit).relic {
                        unit.owner = None;
                    }
                    unit.task = Task::Idle;
                    unit.path.clear();
                    let at = self
                        .units
                        .binary_search_by_key(&unit.id, |u| u.id)
                        .unwrap_or_else(|at| at);
                    self.units.insert(at, unit);
                }
                None => stayed.push(unit),
            }
        }
        if let Some(b) = self.index_of(building) {
            self.units[b].garrisoned = stayed;
        }
    }

    /// The building the unit `id` is inside, if it is inside one.
    pub fn garrisoned_in(&self, id: UnitId) -> Option<UnitId> {
        self.units
            .iter()
            .find(|b| b.garrisoned.iter().any(|g| g.id == id))
            .map(|b| b.id)
    }

    /// Moves the units that arrived at a building this tick inside, where
    /// there is room.
    pub(crate) fn enter_buildings(&mut self) {
        let entering = std::mem::take(&mut self.entering);
        for (unit, building) in entering {
            let (Some(i), Some(b)) = (self.index_of(unit), self.index_of(building)) else {
                continue;
            };
            let same_owner = self.units[i].owner == self.units[b].owner;
            if !same_owner || !self.has_room_for(b, self.units[i].unit_type) {
                continue;
            }
            let mut unit = self.units.remove(i);
            unit.path.clear();
            unit.task = Task::Idle;
            let b = self
                .index_of(building)
                .expect("the building is still there");
            self.units[b].garrisoned.push(unit);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::{Phys2, Tile};
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, Rejected, Rejection};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Task, UnitId};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const TOWN_CENTER: UnitTypeId = UnitTypeId(7);
    const HOUSE: UnitTypeId = UnitTypeId(8);
    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);

    fn c(ne: i32, se: i32) -> Phys2 {
        Tile::new(ne, se).center()
    }

    fn unit(owner: Option<PlayerId>, unit_type: UnitTypeId, ne: i32, se: i32) -> StartUnit {
        StartUnit {
            owner,
            unit_type,
            pos: c(ne, se),
        }
    }

    /// Unit 0: town centre of P0 at (8, 8) holding five; 1 to 7: villagers
    /// of P0; 8: militia of P0; 9: a house of P0; 10: a town centre of P1.
    fn sim() -> Sim {
        // The town centre holds five villagers, militia or archers.
        let text = include_str!("../../../assets/sandbox.ron").replace(
            "cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8,",
            "cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8, garrison: (capacity: 5, accepts: [\"villager\", \"militia\", \"archer\"]),",
        );
        let data = Arc::new(GameData::from_ron(&text).unwrap());
        assert!(
            data.unit_type(TOWN_CENTER).garrison.is_some(),
            "the replacement applied"
        );
        let mut units = vec![unit(Some(P0), TOWN_CENTER, 8, 8)];
        for i in 0..7 {
            units.push(unit(Some(P0), VILLAGER, 3 + i, 4));
        }
        units.push(unit(Some(P0), MILITIA, 3, 12));
        units.push(unit(Some(P0), HOUSE, 14, 3));
        units.push(unit(Some(P1), TOWN_CENTER, 20, 20));
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [500; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(32, 32, TerrainId(0)),
            units,
        };
        Sim::new(data, &setup).unwrap()
    }

    fn order(sim: &mut Sim, player: PlayerId, payload: CommandPayload) {
        let tick = sim.tick();
        sim.step(&[Command {
            tick,
            player,
            payload,
        }])
        .unwrap();
    }

    fn garrison(sim: &mut Sim, units: &[u32], building: u32) {
        order(
            sim,
            P0,
            CommandPayload::Garrison {
                units: units.iter().map(|&u| UnitId(u)).collect(),
                building: UnitId(building),
            },
        );
    }

    fn run(sim: &mut Sim, ticks: u32) {
        for _ in 0..ticks {
            sim.step(&[]).unwrap();
        }
    }

    fn inside(sim: &Sim, building: u32) -> usize {
        sim.unit(UnitId(building)).unwrap().garrisoned().len()
    }

    #[test]
    fn a_unit_walks_to_the_building_and_goes_inside() {
        let mut sim = sim();
        garrison(&mut sim, &[1], 0);
        assert!(sim.rejections().is_empty(), "{:?}", sim.rejections());
        assert!(matches!(
            sim.unit(UnitId(1)).unwrap().task(),
            Task::Garrison { .. }
        ));
        run(&mut sim, 400);
        assert_eq!(inside(&sim, 0), 1);
        assert!(
            sim.unit(UnitId(1)).is_none(),
            "out of the world while inside"
        );
        assert_eq!(sim.unit(UnitId(0)).unwrap().garrisoned()[0].id, UnitId(1));
    }

    #[test]
    fn the_game_can_ask_where_a_unit_that_vanished_went() {
        let mut sim = sim();
        assert_eq!(sim.garrisoned_in(UnitId(1)), None);
        garrison(&mut sim, &[1], 0);
        run(&mut sim, 400);
        assert_eq!(sim.garrisoned_in(UnitId(1)), Some(UnitId(0)));
        assert_eq!(sim.garrisoned_in(UnitId(2)), None, "that one is outside");
        assert_eq!(sim.garrisoned_in(UnitId(99)), None, "and nobody at all");
    }

    #[test]
    fn a_full_building_keeps_the_rest_out() {
        let mut sim = sim();
        garrison(&mut sim, &[1, 2, 3, 4, 5, 6, 7], 0);
        run(&mut sim, 600);
        assert_eq!(inside(&sim, 0), 5, "the sandbox town centre holds five");
        let outside = (1..=7).filter(|&u| sim.unit(UnitId(u)).is_some()).count();
        assert_eq!(outside, 2);
        for u in (1..=7).filter_map(|u| sim.unit(UnitId(u))) {
            assert_eq!(u.task(), Task::Idle, "the ones left out stop and wait");
        }
    }

    #[test]
    fn only_the_types_a_building_accepts_go_in() {
        let mut sim = sim();
        garrison(&mut sim, &[9], 0); // a house is not a unit
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotGarrison(UnitId(9))
            }]
        );
        garrison(&mut sim, &[1], 9); // a house holds nothing
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotGarrison(UnitId(9))
            }]
        );
        garrison(&mut sim, &[1], 10); // the enemy's town centre
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::NotOwner(UnitId(10))
            }]
        );
        garrison(&mut sim, &[1], 99);
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::UnknownUnit(UnitId(99))
            }]
        );
    }

    #[test]
    fn units_come_out_next_to_the_building_when_told() {
        let mut sim = sim();
        garrison(&mut sim, &[1, 2], 0);
        run(&mut sim, 400);
        assert_eq!(inside(&sim, 0), 2);
        order(
            &mut sim,
            P0,
            CommandPayload::Ungarrison {
                building: UnitId(0),
            },
        );
        assert_eq!(inside(&sim, 0), 0);
        for id in [1, 2] {
            let u = sim.unit(UnitId(id)).expect("back in the world");
            let t = u.pos.tile();
            let (ne, se) = (t.ne - 8, t.se - 8);
            assert!(
                (-1..=4).contains(&ne)
                    && (-1..=4).contains(&se)
                    && !(0..4).contains(&ne) | !(0..4).contains(&se),
                "unit {id} at {t:?} is next to the 4x4 town centre at (8, 8)"
            );
        }
        let (a, b) = (
            sim.unit(UnitId(1)).unwrap().pos,
            sim.unit(UnitId(2)).unwrap().pos,
        );
        assert_ne!(a.tile(), b.tile(), "not on one tile");
        assert!(sim.rejections().is_empty());
    }

    #[test]
    fn units_inside_count_towards_the_population() {
        let mut sim = sim();
        let before = sim.population(P0).0;
        garrison(&mut sim, &[1, 2], 0);
        run(&mut sim, 400);
        assert_eq!(inside(&sim, 0), 2);
        assert_eq!(sim.population(P0).0, before, "still part of the population");
    }

    #[test]
    fn a_building_that_falls_lets_its_units_out() {
        let mut sim = sim();
        garrison(&mut sim, &[1, 2], 0);
        run(&mut sim, 400);
        // Bring the town centre down.
        let mut crippled = sim.clone();
        crippled.units[0].hp = 0;
        run(&mut crippled, 1);
        assert!(crippled.unit(UnitId(0)).is_none(), "the building is gone");
        for id in [1, 2] {
            assert!(
                crippled.unit(UnitId(id)).is_some(),
                "unit {id} is out again"
            );
        }
    }

    #[test]
    fn who_is_inside_changes_the_checksum() {
        let mut a = sim();
        let mut b = sim();
        garrison(&mut a, &[1], 0);
        run(&mut a, 400);
        run(&mut b, 400);
        assert_ne!(a.checksum(), b.checksum());
    }

    #[test]
    fn ordering_a_unit_that_went_inside_is_refused_politely() {
        let mut sim = sim();
        garrison(&mut sim, &[1], 0);
        run(&mut sim, 400);
        order(
            &mut sim,
            P0,
            CommandPayload::Move {
                units: vec![UnitId(1)],
                target: c(5, 5),
            },
        );
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::UnknownUnit(UnitId(1))
            }]
        );
    }
}

#[cfg(test)]
mod ship_tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, Garrison, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, TICKS_PER_SECOND};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::UnitId;

    const P0: PlayerId = PlayerId(0);

    /// Land on the west, a lake on the east (columns 8 to 15). Unit 0: a
    /// ship (the scout made to sail) in the lake; 1: a villager ashore.
    fn game() -> Sim {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        data.terrains[4].sea = Some(1);
        data.unit_types[2].naval = true;
        data.unit_types[2].garrison = Some(Garrison {
            capacity: 5,
            accepts: vec![data.unit_types[0].name.clone()],
            heal: oar_core::Fixed::ZERO,
            accepts_ids: vec![UnitTypeId(0)],
        });
        let mut map = Map::new(16, 16, TerrainId(0));
        for ne in 8..16 {
            for se in 0..16 {
                map.set(Tile::new(ne, se), TerrainId(4));
            }
        }
        let at = |t: u16, ne, se| StartUnit {
            owner: Some(P0),
            unit_type: UnitTypeId(t),
            pos: Tile::new(ne, se).center(),
        };
        Sim::new(
            Arc::new(data),
            &GameSetup {
                seed: 1,
                players: 1,
                resources: [0; 4],
                civs: vec![CivId(0)],
                map,
                units: vec![at(2, 12, 8), at(0, 5, 8)],
            },
        )
        .unwrap()
    }

    fn send(sim: &mut Sim, payload: CommandPayload) {
        let tick = sim.tick();
        sim.step(&[Command {
            player: P0,
            tick,
            payload,
        }])
        .unwrap();
    }

    fn run(sim: &mut Sim, seconds: u32) {
        for _ in 0..seconds * TICKS_PER_SECOND {
            sim.step(&[]).unwrap();
        }
    }

    #[test]
    fn a_ship_sails_on_water_only_and_carries_a_unit_ashore() {
        let mut sim = game();
        // Sailing to a land tile does nothing; to a water tile it works.
        send(
            &mut sim,
            CommandPayload::Move {
                units: vec![UnitId(0)],
                target: Tile::new(2, 2).center(),
            },
        );
        assert!(
            sim.unit(UnitId(0)).unwrap().path.is_empty(),
            "no way onto land"
        );
        send(
            &mut sim,
            CommandPayload::Move {
                units: vec![UnitId(0)],
                target: Tile::new(8, 8).center(),
            },
        );
        run(&mut sim, 20);
        assert_eq!(sim.unit(UnitId(0)).unwrap().pos.tile(), Tile::new(8, 8));
        // The villager walks to the ship at the shore and goes aboard.
        send(
            &mut sim,
            CommandPayload::Garrison {
                units: vec![UnitId(1)],
                building: UnitId(0),
            },
        );
        run(&mut sim, 30);
        assert_eq!(sim.unit(UnitId(0)).unwrap().garrisoned().len(), 1);
        // Unloaded, it stands on land.
        send(
            &mut sim,
            CommandPayload::Ungarrison {
                building: UnitId(0),
            },
        );
        let out = sim.unit(UnitId(1)).expect("it came out");
        assert!(
            out.pos.tile().ne < 8,
            "ashore, not in the water: {:?}",
            out.pos
        );
    }
}

#[cfg(test)]
mod gate_tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::UnitId;

    #[test]
    fn a_gate_lets_its_owner_through_and_nobody_else() {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        data.unit_types[8].gate = true;
        data.unit_types[8].footprint = Some(1);
        // A wall of water down column 8 with a gap that the gate fills.
        let mut map = Map::new(16, 16, TerrainId(0));
        for se in 0..16 {
            if se != 8 {
                map.set(Tile::new(8, se), TerrainId(4));
            }
        }
        let at = |owner, t: u16, ne, se| StartUnit {
            owner: Some(PlayerId(owner)),
            unit_type: UnitTypeId(t),
            pos: Tile::new(ne, se).center(),
        };
        let mut sim = Sim::new(
            Arc::new(data),
            &GameSetup {
                seed: 1,
                players: 2,
                resources: [0; 4],
                civs: vec![CivId(0); 2],
                map,
                units: vec![at(0, 8, 8, 8), at(0, 0, 3, 8), at(1, 0, 3, 9)],
            },
        )
        .unwrap();
        let go = |sim: &mut Sim, player, unit| {
            let tick = sim.tick();
            sim.step(&[Command {
                player: PlayerId(player),
                tick,
                payload: CommandPayload::Move {
                    units: vec![UnitId(unit)],
                    target: Tile::new(12, 8).center(),
                },
            }])
            .unwrap();
        };
        go(&mut sim, 0, 1);
        assert!(
            !sim.unit(UnitId(1)).unwrap().path.is_empty(),
            "the owner passes"
        );
        go(&mut sim, 1, 2);
        assert!(
            sim.unit(UnitId(2)).unwrap().path.is_empty(),
            "the other player cannot"
        );
    }
}
