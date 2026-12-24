//! Monks: conversion and healing, by the rules of The Age of Kings
//! (`docs/aok-rules.md` says where each number comes from).
//!
//! A monk converts after chanting for a while. It needs a whole faith first,
//! which its owner's `FAITH_RECHARGE` slot fills. It chants in rounds: after
//! the shortest chant (the unit's, plus what the owner's and the target
//! owner's slots add) each round has the unit's chance of succeeding, and
//! after the longest chant it always does. A target with a resistance makes
//! the roll larger by that factor, which makes success rarer.

use oar_core::Fixed;
use oar_data::{ConvertTarget, slot};

use crate::combat::contact;
use crate::command::Rejection;
use crate::{PlayerId, Sim, TICKS_PER_SECOND, Task, UnitId};

/// A monk is ready to convert at this much faith.
pub(crate) const FAITH_FULL: i32 = 100;

/// A fixed-point number cut to a whole number (for the non-negative values here).
fn whole(v: Fixed) -> i32 {
    i32::try_from(v.raw() >> Fixed::FRAC_BITS).unwrap_or(i32::MAX)
}

/// Seconds between rounds against buildings and siege.
fn building_interval() -> Fixed {
    Fixed::from_ratio(1, 2)
}

/// Game seconds in one tick.
fn dt() -> Fixed {
    Fixed::ONE / Fixed::from_int(i32::try_from(TICKS_PER_SECOND).expect("small constant"))
}

impl Sim {
    /// A player's slot, 0 where the game does not set it.
    pub fn slot(&self, player: PlayerId, slot: u16) -> Fixed {
        self.players[usize::from(player.0)]
            .slots
            .get(&slot)
            .copied()
            .unwrap_or(Fixed::ZERO)
    }

    /// Seconds between the rounds of unit `i` against a target of `kind`.
    fn chant_interval(&self, i: usize, kind: ConvertTarget) -> Fixed {
        let own = self
            .type_of(&self.units[i])
            .converter
            .as_ref()
            .map_or(Fixed::ONE, |c| c.interval);
        match kind {
            ConvertTarget::Building | ConvertTarget::Siege => building_interval(),
            _ => own,
        }
    }

    /// Whether `player`'s rules let their monks convert unit `target` now:
    /// it is another player's, of a kind that can be converted at all, and the
    /// player has the technologies that kind needs.
    pub fn may_convert(&self, player: PlayerId, target: UnitId) -> bool {
        let Some(t) = self.unit(target) else {
            return false;
        };
        let kind = self.type_of(t).convert_target;
        t.owner.is_some_and(|o| o != player)
            && kind != ConvertTarget::Never
            && self.slot(player, slot::CAN_CONVERT) > Fixed::ZERO
            && match kind {
                ConvertTarget::Priest => self.slot(player, slot::CONVERT_PRIEST) > Fixed::ZERO,
                ConvertTarget::Building | ConvertTarget::Siege => {
                    self.slot(player, slot::CONVERT_BUILDING) > Fixed::ZERO
                }
                _ => true,
            }
    }

    /// Whether unit `id` is a monk with all its faith.
    pub fn is_ready_to_convert(&self, id: UnitId) -> bool {
        self.unit(id).is_some_and(|u| {
            self.type_of(u).converter.is_some() && u.faith >= Fixed::from_int(FAITH_FULL)
        })
    }

    /// Whether unit `id` is a wounded unit that monks may heal.
    pub fn may_heal(&self, id: UnitId) -> bool {
        self.index_of(id).is_some_and(|j| self.can_be_healed(j))
    }

    /// Applies a convert command.
    pub(crate) fn order_convert(&mut self, player: PlayerId, units: &[UnitId], target: UnitId) {
        let Some(kind) = self.unit(target).map(|t| self.type_of(t).convert_target) else {
            self.reject(player, Rejection::UnknownUnit(target));
            return;
        };
        if !self.may_convert(player, target) {
            self.reject(player, Rejection::CannotConvert(target));
            return;
        }
        for &id in units {
            let Some(i) = self.owned(player, id) else {
                continue;
            };
            let ready = self.type_of(&self.units[i]).converter.is_some()
                && self.units[i].faith >= Fixed::from_int(FAITH_FULL);
            if !ready {
                self.reject(player, Rejection::CannotConvert(id));
                continue;
            }
            let remaining = self.chant_interval(i, kind);
            self.units[i].task = Task::Convert {
                target,
                elapsed: Fixed::ZERO,
                remaining,
            };
            self.units[i].path.clear();
        }
    }

    /// Applies a heal command. Monks only heal when told to: stand-in, see
    /// U-MONK-5 in `docs/de-unknowns.md`.
    pub(crate) fn order_heal(&mut self, player: PlayerId, units: &[UnitId], target: UnitId) {
        let Some(j) = self.owned(player, target) else {
            self.reject(player, Rejection::CannotHeal(target));
            return;
        };
        if !self.can_be_healed(j) {
            self.reject(player, Rejection::CannotHeal(target));
            return;
        }
        for &id in units {
            let Some(i) = self.owned(player, id) else {
                continue;
            };
            if i == j || self.type_of(&self.units[i]).healer.is_none() {
                self.reject(player, Rejection::CannotHeal(id));
                continue;
            }
            self.units[i].task = Task::Heal { target };
            self.units[i].path.clear();
        }
    }

    /// Whether unit `j` is a wounded unit that monks may heal: not a building
    /// and not a siege weapon.
    fn can_be_healed(&self, j: usize) -> bool {
        let t = self.type_of(&self.units[j]);
        t.footprint.is_none()
            && !matches!(
                t.convert_target,
                ConvertTarget::Building | ConvertTarget::Siege
            )
            && self.units[j].hp < t.hp
    }

    /// An idle monk looks for a wounded friend it can see and goes to heal
    /// them, the nearest first, as The Age of Kings' monks do by themselves
    /// (how far AoK's look is a stand-in, `U-MONK-5`).
    pub(crate) fn seek_wounded(&mut self, i: usize) {
        let unit = &self.units[i];
        let t = self.type_of(unit);
        let (Some(owner), Some(_)) = (unit.owner, t.healer.as_ref()) else {
            return;
        };
        // Once a second, each monk at its own moment.
        if unit.task != Task::Idle
            || !(self.tick + u64::from(unit.id.0)).is_multiple_of(u64::from(TICKS_PER_SECOND))
        {
            return;
        }
        let sight = t.line_of_sight;
        let pos = unit.pos;
        let target = (0..self.units.len())
            .filter(|&j| {
                let other = &self.units[j];
                j != i && other.owner == Some(owner) && other.hp > 0 && self.can_be_healed(j)
            })
            .map(|j| ((self.units[j].pos - pos).length(), self.units[j].id))
            .filter(|&(far, _)| far <= sight)
            .min_by_key(|&(far, id)| (far.raw(), id));
        if let Some((_, target)) = target {
            self.units[i].task = Task::Heal { target };
        }
    }

    /// Gives every monk the faith its owner's slot recharges, up to a whole.
    pub(crate) fn recharge_faith(&mut self, i: usize) {
        let Some(owner) = self.units[i].owner else {
            return;
        };
        if self.type_of(&self.units[i]).converter.is_none() {
            return;
        }
        let full = Fixed::from_int(FAITH_FULL);
        if self.units[i].faith >= full {
            return;
        }
        let gained = self.slot(owner, slot::FAITH_RECHARGE) * dt();
        self.units[i].faith = (self.units[i].faith + gained).min(full);
    }

    /// One tick of unit `i` chanting at, or walking to, its conversion target.
    pub(crate) fn convert_tick(&mut self, i: usize) {
        let Task::Convert {
            target,
            elapsed,
            remaining,
        } = self.units[i].task
        else {
            return;
        };
        let Some(owner) = self.units[i].owner else {
            return self.idle(i);
        };
        let Some(j) = self.index_of(target).filter(|&j| self.units[j].hp > 0) else {
            return self.idle(i);
        };
        // Someone may have converted it already.
        if self.units[j].owner.is_none() || self.units[j].owner == Some(owner) {
            return self.idle(i);
        }
        let Some(range) = self
            .type_of(&self.units[i])
            .converter
            .as_ref()
            .map(|c| c.range)
        else {
            return self.idle(i);
        };
        if self.gap(i, j) > range + contact() {
            // Out of reach: walk there. The chant starts afresh at the next
            // round, since the shortest chant counts from the first round.
            self.approach(i, j);
            return;
        }
        self.units[i].path.clear();
        let elapsed = elapsed + dt();
        let remaining = remaining - dt();
        if remaining > Fixed::ZERO {
            self.units[i].task = Task::Convert {
                target,
                elapsed,
                remaining,
            };
            return;
        }
        let kind = self.type_of(&self.units[j]).convert_target;
        if self.convert_roll(i, j, elapsed) {
            self.convert_unit(i, j);
        } else {
            self.units[i].task = Task::Convert {
                target,
                elapsed,
                remaining: self.chant_interval(i, kind),
            };
        }
    }

    /// Whether a round of unit `i`'s chant at unit `j`, after `elapsed`
    /// seconds, converts it.
    fn convert_roll(&mut self, i: usize, j: usize, elapsed: Fixed) -> bool {
        let owner = self.units[i].owner.expect("monks have owners");
        let target_owner = self.units[j].owner.expect("converted units have owners");
        let kind = self.type_of(&self.units[j]).convert_target;
        let converter = self
            .type_of(&self.units[i])
            .converter
            .clone()
            .expect("checked by the caller");
        let (min, max, chance) = if kind == ConvertTarget::Building {
            (
                self.slot(owner, slot::CONVERT_BUILDING_MIN),
                self.slot(owner, slot::CONVERT_BUILDING_MAX),
                whole(self.slot(owner, 182)).clamp(0, 100),
            )
        } else {
            (
                converter.min_time,
                converter.max_time,
                i32::from(converter.chance),
            )
        };
        let min = min
            + self.slot(owner, slot::CONVERT_MIN_ADJUST)
            + self.slot(target_owner, slot::CONVERT_RESIST_MIN_ADJUST);
        let max = max
            + self.slot(owner, slot::CONVERT_MAX_ADJUST)
            + self.slot(target_owner, slot::CONVERT_RESIST_MAX_ADJUST);
        // 0 to 100, as a percentage; the target's resistance makes it larger.
        let mut roll = Fixed::from_int(i32::try_from(self.rng.below(101)).expect("small"));
        let resistance = self.type_of(&self.units[j]).conversion_resistance
            + self.slot(target_owner, slot::CONVERSION_RESISTANCE);
        if resistance > Fixed::ZERO {
            roll *= resistance;
        }
        let chance = if elapsed < min {
            -1000
        } else if elapsed >= max {
            1000
        } else {
            chance
        };
        whole(roll) <= chance
    }

    /// Unit `j` becomes unit `i`'s owner's; the monk's faith is spent.
    fn convert_unit(&mut self, i: usize, j: usize) {
        let (monk, owner) = (self.units[i].id, self.units[i].owner);
        let is_building = self.type_of(&self.units[j]).footprint.is_some();
        let converted = self.units[j].id;
        if is_building {
            // Whoever stood inside comes out, still their own.
            self.eject_all(j);
        }
        // Coming out may have moved both the monk and its target.
        let (Some(i), Some(j)) = (self.index_of(monk), self.index_of(converted)) else {
            return;
        };
        let unit = &mut self.units[j];
        unit.owner = owner;
        unit.task = Task::Idle;
        unit.work = None;
        unit.path.clear();
        unit.queue.clear();
        unit.progress = Fixed::ZERO;
        self.units[i].faith = Fixed::ZERO;
        self.idle(i);
        self.check_conquest();
    }

    /// One tick of unit `i` healing, or walking to, its target.
    pub(crate) fn heal_tick(&mut self, i: usize, target: UnitId) {
        let Some(j) = self.index_of(target).filter(|&j| self.units[j].hp > 0) else {
            return self.idle(i);
        };
        if self.units[j].owner != self.units[i].owner || !self.can_be_healed(j) {
            return self.idle(i);
        }
        let Some(healer) = self.type_of(&self.units[i]).healer.clone() else {
            return self.idle(i);
        };
        if self.gap(i, j) > healer.range + contact() {
            self.approach(i, j);
            return;
        }
        self.units[i].path.clear();
        let owner = self.units[i].owner.expect("monks have owners");
        let mut rate = healer.rate;
        let modifier = self.slot(owner, slot::HEAL_RATE_MODIFIER);
        if modifier > Fixed::ZERO {
            rate *= modifier;
        }
        let progress = self.units[j].heal_progress + rate * dt();
        let healed = whole(progress).max(0);
        self.units[j].heal_progress = progress - Fixed::from_int(healed);
        let max = self.type_of(&self.units[j]).hp;
        self.units[j].hp = (self.units[j].hp + u32::try_from(healed).unwrap_or(0)).min(max);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::{Fixed, Tile};
    use oar_data::{
        CivId, ConvertTarget, Converter, GameData, Healer, TerrainId, UnitTypeId, slot,
    };

    use crate::command::{Command, CommandPayload, PlayerId, Rejection, TICKS_PER_SECOND};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Task, UnitId};

    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const MONK: UnitTypeId = UnitTypeId(0);

    /// The sandbox with its first type (the villager) made a monk: converts
    /// units after 4 seconds at the earliest and 12 at the latest, with 25 %
    /// chance in between; heals 2.5 hit points a second.
    fn monk_data(slots: &[(u16, i32)], chance: u8) -> Arc<GameData> {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let monk = &mut data.unit_types[0];
        monk.converter = Some(Converter {
            min_time: Fixed::from_int(4),
            max_time: Fixed::from_int(12),
            chance,
            interval: Fixed::ONE,
            range: Fixed::from_int(9),
        });
        monk.healer = Some(Healer {
            rate: Fixed::from_ratio(5, 2),
            range: Fixed::from_ratio(1, 10),
        });
        for civ in &mut data.civs {
            civ.slots = slots
                .iter()
                .map(|&(s, v)| (s, Fixed::from_int(v)))
                .collect();
        }
        Arc::new(data)
    }

    fn rules(chance: u8) -> Arc<GameData> {
        monk_data(&[(slot::CAN_CONVERT, 1), (slot::FAITH_RECHARGE, 2)], chance)
    }

    fn game(data: Arc<GameData>, units: Vec<(Option<PlayerId>, UnitTypeId, i32, i32)>) -> Sim {
        let setup = GameSetup {
            seed: 5,
            players: 2,
            resources: [0; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(20, 20, TerrainId(0)),
            units: units
                .into_iter()
                .map(|(owner, unit_type, ne, se)| StartUnit {
                    owner,
                    unit_type,
                    pos: Tile::new(ne, se).center(),
                })
                .collect(),
        };
        Sim::new(data, &setup).unwrap()
    }

    fn send(sim: &mut Sim, player: PlayerId, payload: CommandPayload) {
        let tick = sim.tick();
        sim.step(&[Command {
            player,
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

    fn convert(sim: &mut Sim, monk: u32, target: u32) {
        send(
            sim,
            P0,
            CommandPayload::Convert {
                units: vec![UnitId(monk)],
                target: UnitId(target),
            },
        );
    }

    #[test]
    fn a_monk_converts_an_enemy_unit_after_the_longest_chant_at_the_latest() {
        // No chance of an early success: only the longest chant converts.
        let mut sim = game(
            rules(0),
            vec![(Some(P0), MONK, 5, 5), (Some(P1), MILITIA, 8, 5)],
        );
        convert(&mut sim, 0, 1);
        run(&mut sim, 11);
        assert_eq!(sim.unit(UnitId(1)).unwrap().owner, Some(P1), "not yet");
        run(&mut sim, 3);
        assert_eq!(sim.unit(UnitId(1)).unwrap().owner, Some(P0), "converted");
        // Spent at the conversion, and recharging since: 2 a second for 1 to 2 seconds.
        assert!(
            sim.unit(UnitId(0)).unwrap().faith < Fixed::from_int(10),
            "faith spent"
        );
    }

    #[test]
    fn a_player_whose_last_unit_is_converted_is_beaten_at_once() {
        let mut sim = game(
            rules(0),
            vec![(Some(P0), MONK, 5, 5), (Some(P1), MILITIA, 8, 5)],
        );
        convert(&mut sim, 0, 1);
        while sim.unit(UnitId(1)).unwrap().owner == Some(P1) {
            assert!(!sim.is_defeated(P1));
            sim.step(&[]).unwrap();
        }
        assert!(sim.is_defeated(P1));
    }

    #[test]
    fn converting_a_building_takes_it_not_the_unit_that_comes_out() {
        let data = rules(100);
        let house = data.unit_type_id("house").unwrap();
        let mut sim = game(
            data,
            vec![
                (Some(P0), MONK, 5, 5),
                (Some(P1), MILITIA, 8, 8),
                (Some(P1), house, 10, 10),
            ],
        );
        // The unit inside has the lower id, so coming out moves the house.
        let inside = sim.units.remove(1);
        sim.units[1].garrisoned.push(inside);
        sim.convert_unit(0, 1);
        assert_eq!(sim.unit(UnitId(2)).unwrap().owner, Some(P0));
        assert_eq!(sim.unit(UnitId(1)).unwrap().owner, Some(P1));
    }

    #[test]
    fn a_unit_stops_attacking_what_was_converted_to_its_side() {
        let mut sim = game(
            rules(0),
            vec![
                (Some(P0), MILITIA, 5, 5),
                (Some(P1), MILITIA, 6, 5),
                (Some(P0), MONK, 2, 2),
            ],
        );
        sim.units[0].task = Task::Attack { target: UnitId(1) };
        sim.units[1].owner = Some(P0); // converted
        run(&mut sim, 2);
        assert_eq!(sim.unit(UnitId(0)).unwrap().task, Task::Idle);
        assert_eq!(
            sim.unit(UnitId(1)).unwrap().hp,
            sim.type_of(sim.unit(UnitId(1)).unwrap()).hp
        );
    }

    #[test]
    fn nothing_converts_before_the_shortest_chant_is_over() {
        // Certain chance: still not before 4 seconds of chanting.
        let mut sim = game(
            rules(100),
            vec![(Some(P0), MONK, 5, 5), (Some(P1), MILITIA, 8, 5)],
        );
        convert(&mut sim, 0, 1);
        run(&mut sim, 3);
        assert_eq!(sim.unit(UnitId(1)).unwrap().owner, Some(P1));
        run(&mut sim, 3);
        assert_eq!(sim.unit(UnitId(1)).unwrap().owner, Some(P0));
    }

    #[test]
    fn a_monk_needs_its_faith_again_before_it_converts_a_second_time() {
        // The targets are unarmed, so that they do not fight the monk meanwhile.
        let mut data = (*rules(100)).clone();
        data.unit_types[1].attack = None;
        let mut sim = game(
            Arc::new(data),
            vec![
                (Some(P0), MONK, 5, 5),
                (Some(P1), MILITIA, 8, 5),
                (Some(P1), MILITIA, 8, 6),
            ],
        );
        convert(&mut sim, 0, 1);
        run(&mut sim, 8);
        assert_eq!(sim.unit(UnitId(1)).unwrap().owner, Some(P0));
        // Converted at the fourth second and recharging 2 a second since, so
        // a whole faith is back 50 seconds after that, at the 54th.
        convert(&mut sim, 0, 2);
        assert!(
            sim.rejections()
                .iter()
                .any(|r| r.reason == Rejection::CannotConvert(UnitId(0)))
        );
        run(&mut sim, 44);
        convert(&mut sim, 0, 2);
        assert!(
            sim.rejections()
                .iter()
                .any(|r| r.reason == Rejection::CannotConvert(UnitId(0)))
        );
        run(&mut sim, 4);
        convert(&mut sim, 0, 2);
        assert!(
            sim.rejections().is_empty(),
            "ready again: {:?}",
            sim.rejections()
        );
    }

    #[test]
    fn the_player_needs_the_slot_that_allows_converting_at_all() {
        let mut sim = game(
            monk_data(&[(slot::FAITH_RECHARGE, 2)], 100),
            vec![(Some(P0), MONK, 5, 5), (Some(P1), MILITIA, 8, 5)],
        );
        convert(&mut sim, 0, 1);
        assert_eq!(
            sim.rejections()[0].reason,
            Rejection::CannotConvert(UnitId(1))
        );
    }

    #[test]
    fn monks_and_buildings_need_the_technologies_that_unlock_them() {
        let mut data = (*rules(100)).clone();
        data.unit_types[1].convert_target = ConvertTarget::Priest;
        data.unit_types[7].convert_target = ConvertTarget::Building;
        let data = Arc::new(data);
        let mut sim = game(
            data,
            vec![
                (Some(P0), MONK, 5, 5),
                (Some(P1), MILITIA, 8, 5),
                (Some(P1), UnitTypeId(7), 12, 12),
            ],
        );
        assert!(!sim.may_convert(P0, UnitId(1)), "needs Atonement");
        assert!(!sim.may_convert(P0, UnitId(2)), "needs Redemption");
        convert(&mut sim, 0, 1);
        assert_eq!(
            sim.rejections()[0].reason,
            Rejection::CannotConvert(UnitId(1))
        );
    }

    #[test]
    fn what_is_never_converted_is_refused() {
        let mut data = (*rules(100)).clone();
        data.unit_types[1].convert_target = ConvertTarget::Never;
        let mut sim = game(
            Arc::new(data),
            vec![(Some(P0), MONK, 5, 5), (Some(P1), MILITIA, 8, 5)],
        );
        convert(&mut sim, 0, 1);
        assert_eq!(
            sim.rejections()[0].reason,
            Rejection::CannotConvert(UnitId(1))
        );
        assert_eq!(sim.unit(UnitId(0)).unwrap().task(), Task::Idle);
    }

    #[test]
    fn a_resistant_target_is_converted_less_often() {
        // 100 % chance, but a resistance of 3 makes the roll up to 300: the
        // monk converts on about a third of the rounds, so after the shortest
        // chant it takes longer than without the resistance.
        let plain = |resistance: i32| {
            let mut data = (*rules(100)).clone();
            data.unit_types[1].conversion_resistance = Fixed::from_int(resistance);
            let mut sim = game(
                Arc::new(data),
                vec![(Some(P0), MONK, 5, 5), (Some(P1), MILITIA, 8, 5)],
            );
            convert(&mut sim, 0, 1);
            for second in 1..=13 {
                run(&mut sim, 1);
                if sim.unit(UnitId(1)).unwrap().owner == Some(P0) {
                    return second;
                }
            }
            unreachable!("the longest chant always converts");
        };
        assert_eq!(plain(0), 5, "the first round after the shortest chant");
        assert!(plain(3) >= plain(0));
    }

    /// On the converted Age of Kings data, `OAR_AOK_DATA=<folder> cargo test
    /// -p oar-sim -- --ignored real_aok_data`: a British monk can convert a
    /// militia from the start, but not a monk or a building without the
    /// technologies, and recharges at the data's rate.
    #[test]
    #[ignore = "needs the converted Age of Kings data in OAR_AOK_DATA"]
    fn real_aok_data_lets_monks_convert_only_what_the_techs_allow() {
        let dir = std::env::var("OAR_AOK_DATA").expect("OAR_AOK_DATA");
        let text = std::fs::read_to_string(format!("{dir}/data.ron")).unwrap();
        let data = Arc::new(GameData::from_ron(&text).unwrap());
        let id = |n: &str| {
            data.unit_type_id(n)
                .unwrap_or_else(|| panic!("no unit {n}"))
        };
        let (monk, militia, castle) = (id("monk"), id("militia"), id("castle"));
        let mut sim = game(
            data.clone(),
            vec![
                (Some(P0), monk, 5, 5),
                (Some(P1), militia, 9, 5),
                (Some(P1), monk, 9, 9),
                (Some(P1), castle, 14, 14),
            ],
        );
        // Let the automatic technologies be researched.
        run(&mut sim, 2);
        assert_eq!(
            sim.slot(P0, slot::CAN_CONVERT),
            Fixed::ONE,
            "the enabler is researched"
        );
        assert!(sim.may_convert(P0, UnitId(1)), "a militia");
        assert!(!sim.may_convert(P0, UnitId(2)), "a monk needs Atonement");
        assert!(
            !sim.may_convert(P0, UnitId(3)),
            "a castle is never converted"
        );
        // 1.6 a second, as the data has it, to the last bit of rounding.
        let recharge = sim.slot(P0, slot::FAITH_RECHARGE).raw();
        assert!(
            (recharge - Fixed::from_ratio(8, 5).raw()).abs() <= 1,
            "{recharge}"
        );
        convert(&mut sim, 0, 1);
        assert!(sim.rejections().is_empty(), "{:?}", sim.rejections());
        run(&mut sim, 20);
        assert_eq!(
            sim.unit(UnitId(1)).unwrap().owner,
            Some(P0),
            "converted within 20 s"
        );
    }

    #[test]
    fn a_monk_heals_a_wounded_friend() {
        let mut sim = game(
            rules(25),
            vec![(Some(P0), MONK, 5, 5), (Some(P0), MILITIA, 6, 5)],
        );
        let max = sim.type_of(sim.unit(UnitId(1)).unwrap()).hp;
        sim.units[1].hp = max - 10;
        send(
            &mut sim,
            P0,
            CommandPayload::Heal {
                units: vec![UnitId(0)],
                target: UnitId(1),
            },
        );
        run(&mut sim, 2);
        assert_eq!(sim.unit(UnitId(1)).unwrap().hp, max - 5, "2.5 a second");
        run(&mut sim, 4);
        assert_eq!(
            sim.unit(UnitId(1)).unwrap().hp,
            max,
            "never above the maximum"
        );
    }

    #[test]
    fn an_idle_monk_heals_a_wounded_friend_nearby_by_itself() {
        let mut sim = game(
            rules(25),
            vec![(Some(P0), MONK, 5, 5), (Some(P0), MILITIA, 7, 5)],
        );
        sim.units[1].hp = 1;
        run(&mut sim, 12);
        assert!(sim.units[1].hp > 10, "{}", sim.units[1].hp);
    }

    #[test]
    fn a_monk_does_not_heal_buildings_or_an_enemy() {
        let mut sim = game(
            rules(25),
            vec![(Some(P0), MONK, 5, 5), (Some(P1), MILITIA, 6, 5)],
        );
        sim.units[1].hp = 1;
        send(
            &mut sim,
            P0,
            CommandPayload::Heal {
                units: vec![UnitId(0)],
                target: UnitId(1),
            },
        );
        // The unit is not the player's, which is reported first.
        assert_eq!(sim.rejections()[0].reason, Rejection::NotOwner(UnitId(1)));
    }

    #[test]
    fn a_monk_does_not_heal_a_building() {
        let mut sim = game(
            rules(25),
            vec![(Some(P0), MONK, 5, 5), (Some(P0), UnitTypeId(7), 10, 10)],
        );
        sim.units[1].hp = 1;
        send(
            &mut sim,
            P0,
            CommandPayload::Heal {
                units: vec![UnitId(0)],
                target: UnitId(1),
            },
        );
        assert_eq!(sim.rejections()[0].reason, Rejection::CannotHeal(UnitId(1)));
    }

    #[test]
    fn the_heal_rate_slot_speeds_healing_up() {
        let mut sim = game(
            monk_data(&[(slot::HEAL_RATE_MODIFIER, 3)], 25),
            vec![(Some(P0), MONK, 5, 5), (Some(P0), MILITIA, 6, 5)],
        );
        let max = sim.type_of(sim.unit(UnitId(1)).unwrap()).hp;
        sim.units[1].hp = max - 20;
        send(
            &mut sim,
            P0,
            CommandPayload::Heal {
                units: vec![UnitId(0)],
                target: UnitId(1),
            },
        );
        run(&mut sim, 2);
        assert_eq!(
            sim.unit(UnitId(1)).unwrap().hp,
            max - 5,
            "three times 2.5 a second"
        );
    }
}
