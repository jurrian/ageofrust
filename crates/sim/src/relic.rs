//! Relics: a monk walks to a relic and picks it up, then carries it to a
//! Monastery, where it stays. Relics in a Monastery bring gold.
//!
//! Which unit types lift, carry and take relics is in the data (the tasks
//! 132 and 136 of The Age of Kings); the gold is a stand-in, see U-RELIC-1
//! in `docs/de-unknowns.md`.

use oar_data::ResourceKind;

use crate::combat::contact;
use crate::command::{PlayerId, Rejection};
use crate::{Sim, TICKS_PER_SECOND, Task, UnitId};

/// Seconds between the gold a relic brings: one gold each.
/// Stand-in, see U-RELIC-1 in `docs/de-unknowns.md`.
const GOLD_EVERY: u64 = 2;

impl Sim {
    /// Applies a pick-up command.
    pub(crate) fn order_pickup(&mut self, player: PlayerId, units: &[UnitId], relic: UnitId) {
        let Some(r) = self.index_of(relic) else {
            self.reject(player, Rejection::UnknownUnit(relic));
            return;
        };
        let relic_type = self.type_of(&self.units[r]);
        if !relic_type.relic || self.units[r].owner.is_some() {
            self.reject(player, Rejection::CannotCarry(relic));
            return;
        }
        let name = relic_type.name.clone();
        for &id in units {
            let Some(i) = self.owned(player, id) else {
                continue;
            };
            let fits = self
                .type_of(&self.units[i])
                .lifts
                .as_ref()
                .is_some_and(|l| l.target == name);
            if !fits {
                self.reject(player, Rejection::CannotCarry(id));
                continue;
            }
            self.units[i].task = Task::PickUp { relic };
            self.units[i].path.clear();
        }
    }

    /// Applies a deposit command: monks carrying relics take them to a Monastery.
    pub(crate) fn order_deposit(&mut self, player: PlayerId, units: &[UnitId], building: UnitId) {
        let Some(b) = self.owned(player, building) else {
            return;
        };
        let name = self.type_of(&self.units[b]).name.clone();
        for &id in units {
            let Some(i) = self.owned(player, id) else {
                continue;
            };
            let fits = self
                .type_of(&self.units[i])
                .deposits
                .as_ref()
                .is_some_and(|d| d.target == name)
                && self.units[b].is_complete();
            if !fits {
                self.reject(player, Rejection::CannotCarry(id));
                continue;
            }
            self.units[i].task = Task::Deposit { building };
            self.units[i].path.clear();
        }
    }

    /// One tick of unit `i` walking to a relic and lifting it.
    pub(crate) fn pickup_tick(&mut self, i: usize, relic: UnitId) {
        let Some(r) = self
            .index_of(relic)
            .filter(|&r| self.type_of(&self.units[r]).relic)
        else {
            return self.idle(i);
        };
        if self.units[r].owner.is_some() {
            return self.idle(i);
        }
        if self.gap(i, r) > contact() {
            self.approach(i, r);
            return;
        }
        // The relic goes into the monk once the loop over units is over.
        let (monk, relic) = (self.units[i].id, self.units[r].id);
        self.lifting.push((monk, relic));
        self.units[i].task = Task::Idle;
        self.units[i].path.clear();
    }

    /// Puts the relics lifted this tick into their monks, which take the
    /// carrier's form.
    pub(crate) fn lift_relics(&mut self) {
        for (monk, relic) in std::mem::take(&mut self.lifting) {
            let (Some(i), Some(r)) = (self.index_of(monk), self.index_of(relic)) else {
                continue;
            };
            let Some(becomes) = self
                .type_of(&self.units[i])
                .lifts
                .as_ref()
                .and_then(|l| self.data.unit_type_id(&l.becomes))
            else {
                continue;
            };
            let mut relic_unit = self.units.remove(r);
            relic_unit.task = Task::Idle;
            relic_unit.owner = self
                .units
                .iter()
                .find(|u| u.id == monk)
                .and_then(|u| u.owner);
            let Some(i) = self.index_of(monk) else {
                continue;
            };
            self.units[i].garrisoned.push(relic_unit);
            self.units[i].unit_type = becomes;
        }
    }

    /// One tick of unit `i` walking to a Monastery and leaving its relic.
    pub(crate) fn deposit_tick(&mut self, i: usize, building: UnitId) {
        let Some(b) = self
            .index_of(building)
            .filter(|&b| self.units[b].owner == self.units[i].owner)
        else {
            return self.idle(i);
        };
        if self.gap(i, b) > contact() {
            self.approach(i, b);
            return;
        }
        let Some(becomes) = self
            .type_of(&self.units[i])
            .deposits
            .as_ref()
            .and_then(|d| self.data.unit_type_id(&d.becomes))
        else {
            return self.idle(i);
        };
        let Some(relic) = self.units[i].garrisoned.pop() else {
            return self.idle(i);
        };
        self.units[b].garrisoned.push(relic);
        self.units[i].unit_type = becomes;
        self.units[i].task = Task::Idle;
        self.units[i].path.clear();
    }

    /// Every two seconds each relic in a player's finished Monastery brings
    /// one gold.
    pub(crate) fn relic_income(&mut self) {
        let every = GOLD_EVERY * u64::from(TICKS_PER_SECOND);
        if self.tick == 0 || !self.tick.is_multiple_of(every) {
            return;
        }
        for u in &self.units {
            let Some(owner) = u.owner else { continue };
            if !u.is_complete() {
                continue;
            }
            let relics = u
                .garrisoned
                .iter()
                .filter(|g| self.type_of(g).relic)
                .count();
            let held = self.type_of(u).deposits.is_none() && self.type_of(u).footprint.is_some();
            if relics > 0 && held {
                let gold = &mut self.stockpiles[usize::from(owner.0)][ResourceKind::Gold.index()];
                *gold += u32::try_from(relics).unwrap_or(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, RelicHandling, ResourceKind, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, TICKS_PER_SECOND};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::UnitId;

    const P0: PlayerId = PlayerId(0);

    #[test]
    fn a_monk_lifts_a_relic_and_leaves_it_in_a_monastery_that_pays_gold() {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let name = |data: &GameData, t: usize| data.unit_types[t].name.clone();
        // The villager lifts the archer (made a relic) and becomes the scout,
        // which leaves it in the house and becomes the villager again.
        data.unit_types[10].relic = true;
        data.unit_types[0].lifts = Some(RelicHandling {
            target: name(&data, 10),
            becomes: name(&data, 2),
        });
        data.unit_types[2].deposits = Some(RelicHandling {
            target: name(&data, 8),
            becomes: name(&data, 0),
        });
        let start = |owner, t: u16, ne, se| StartUnit {
            owner,
            unit_type: UnitTypeId(t),
            pos: Tile::new(ne, se).center(),
        };
        let mut sim = Sim::new(
            Arc::new(data),
            &GameSetup {
                seed: 1,
                players: 1,
                resources: [0; 4],
                civs: vec![CivId(0)],
                map: Map::new(20, 20, TerrainId(0)),
                units: vec![
                    start(Some(P0), 0, 5, 5),
                    start(None, 10, 8, 5),
                    start(Some(P0), 8, 12, 5),
                ],
            },
        )
        .unwrap();
        let send = |sim: &mut Sim, payload| {
            let tick = sim.tick();
            sim.step(&[Command {
                player: P0,
                tick,
                payload,
            }])
            .unwrap();
        };
        send(
            &mut sim,
            CommandPayload::PickUp {
                units: vec![UnitId(0)],
                relic: UnitId(1),
            },
        );
        for _ in 0..10 * TICKS_PER_SECOND {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.unit(UnitId(0)).unwrap().unit_type,
            UnitTypeId(2),
            "carrying"
        );
        assert!(sim.unit(UnitId(1)).is_none(), "the relic is in the monk");
        send(
            &mut sim,
            CommandPayload::Deposit {
                units: vec![UnitId(0)],
                building: UnitId(2),
            },
        );
        for _ in 0..10 * TICKS_PER_SECOND {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.unit(UnitId(0)).unwrap().unit_type,
            UnitTypeId(0),
            "free again"
        );
        assert_eq!(sim.unit(UnitId(2)).unwrap().garrisoned().len(), 1);
        let before = sim.stockpile(P0)[ResourceKind::Gold.index()];
        for _ in 0..20 * TICKS_PER_SECOND {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.stockpile(P0)[ResourceKind::Gold.index()] - before,
            10,
            "1 gold every 2 s"
        );
    }
}
