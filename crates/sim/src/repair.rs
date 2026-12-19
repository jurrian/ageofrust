//! Repair, by the rules of The Age of Kings (read from its executable: the
//! action's update at `00548bc0`, the building's repair at `0052dc20`).
//!
//! A builder adds hit points to a finished building at the repair task's
//! rate. Each hit point costs, of every resource in the building's price,
//! `price / (2 × maximum hit points)`: a full repair costs half the price.
//! When the player cannot pay the next hit point the repair stops.

use oar_core::Fixed;

use crate::combat::contact;
use crate::command::Rejection;
use crate::{PlayerId, Sim, TICKS_PER_SECOND, Task, UnitId};

/// Hit points a builder repairs in a second: the repair task's value in the
/// data (1.0), times the unit's work rate, which is 1 for villagers.
const RATE: i32 = 1;

impl Sim {
    /// Whether unit `j` is a finished building of `player`'s with hit points missing.
    fn can_be_repaired(&self, player: PlayerId, j: usize) -> bool {
        let u = &self.units[j];
        let t = self.type_of(u);
        u.owner == Some(player) && t.footprint.is_some() && u.is_complete() && u.hp < t.hp
    }

    /// Applies a repair command.
    pub(crate) fn order_repair(&mut self, player: PlayerId, units: &[UnitId], target: UnitId) {
        // An unfinished building of the player's is helped to be built instead.
        if self.index_of(target).is_some_and(|j| {
            self.units[j].owner == Some(player) && self.units[j].construction.is_some()
        }) {
            return self.order_help_build(player, units, target);
        }
        if !self
            .index_of(target)
            .is_some_and(|j| self.can_be_repaired(player, j))
        {
            self.reject(player, Rejection::CannotRepair(target));
            return;
        }
        for &id in units {
            let Some(i) = self.owned(player, id) else {
                continue;
            };
            if self.type_of(&self.units[i]).build_ids.is_empty() {
                self.reject(player, Rejection::CannotRepair(id));
                continue;
            }
            self.units[i].task = Task::Repair { target };
            self.units[i].path.clear();
        }
    }

    /// One tick of unit `i` repairing, or walking to, building `target`.
    pub(crate) fn repair_tick(&mut self, i: usize, target: UnitId) {
        let Some(owner) = self.units[i].owner else {
            return self.idle(i);
        };
        let Some(j) = self
            .index_of(target)
            .filter(|&j| self.can_be_repaired(owner, j))
        else {
            return self.idle(i);
        };
        if self.gap(i, j) > contact() {
            self.approach(i, j);
            return;
        }
        self.units[i].path.clear();
        let ticks = Fixed::from_int(i32::try_from(TICKS_PER_SECOND).expect("small constant"));
        let progress = self.units[j].heal_progress
            + Fixed::from_int(RATE) * self.type_of(&self.units[i]).work_rate / ticks;
        let max = self.type_of(&self.units[j]).hp;
        let price = self.type_of(&self.units[j]).cost;
        let mut hp = self.units[j].hp;
        let mut progress = progress;
        while progress >= Fixed::ONE && hp < max {
            // What the next hit point costs, kept whole by paying the
            // difference of the totals: the sum over a repair is exact.
            let owed = |h: u32, c: u32| u64::from(c) * u64::from(h) / (2 * u64::from(max));
            let pay = [price.food, price.wood, price.gold, price.stone]
                .map(|c| u32::try_from(owed(hp + 1, c) - owed(hp, c)).unwrap_or(u32::MAX));
            let stock = &mut self.stockpiles[usize::from(owner.0)];
            if stock.iter().zip(pay).any(|(s, p)| *s < p) {
                self.units[i].task = Task::Idle;
                break;
            }
            for (s, p) in stock.iter_mut().zip(pay) {
                *s -= p;
            }
            hp += 1;
            progress -= Fixed::ONE;
        }
        self.units[j].hp = hp;
        self.units[j].heal_progress = progress;
        if hp >= max {
            self.idle(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, TICKS_PER_SECOND};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::UnitId;

    #[test]
    fn repair_adds_hit_points_and_costs_half_the_price_in_all() {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        let house = UnitTypeId(8);
        let at = |t, ne, se| StartUnit {
            owner: Some(PlayerId(0)),
            unit_type: t,
            pos: Tile::new(ne, se).center(),
        };
        let setup = GameSetup {
            seed: 1,
            players: 1,
            resources: [1000; 4],
            civs: vec![CivId(0)],
            map: Map::new(20, 20, TerrainId(0)),
            units: vec![at(UnitTypeId(0), 5, 5), at(house, 7, 5)],
        };
        let mut sim = Sim::new(data, &setup).unwrap();
        let max = sim.type_of(sim.unit(UnitId(1)).unwrap()).hp;
        let price = sim.type_of(sim.unit(UnitId(1)).unwrap()).cost;
        sim.units[1].hp = max - 10;
        let tick = sim.tick();
        sim.step(&[Command {
            player: PlayerId(0),
            tick,
            payload: CommandPayload::Repair {
                units: vec![UnitId(0)],
                target: UnitId(1),
            },
        }])
        .unwrap();
        for _ in 0..30 * TICKS_PER_SECOND {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.unit(UnitId(1)).unwrap().hp, max, "fully repaired");
        let spent = 1000 - sim.stockpile(PlayerId(0))[1];
        assert_eq!(
            u64::from(spent),
            u64::from(price.wood) * 10 / (2 * u64::from(max))
        );
    }
}
