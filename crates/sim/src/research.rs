//! Research: buildings turn queued techs into changes to their player's unit types.
//!
//! A tech is paid when queued and shares the building's production queue with
//! training. Once its research time has passed, its effects apply to the
//! player's unit types at once; units already in play gain any added hp.

use oar_core::Fixed;
use oar_data::{TechId, UnitTypeId};

use crate::command::{PlayerId, Rejected, Rejection, TICKS_PER_SECOND};
use crate::sim::Sim;
use crate::unit::{Production, UnitId};

impl Sim {
    /// Whether a player has researched a tech.
    pub fn has_researched(&self, player: PlayerId, tech: TechId) -> bool {
        self.players[usize::from(player.0)].researched[usize::from(tech.0)]
    }

    /// Whether a player has researched everything a unit type requires.
    pub fn meets_requirements(&self, player: PlayerId, unit_type: UnitTypeId) -> bool {
        self.data
            .unit_type(unit_type)
            .requires_ids
            .iter()
            .all(|&t| self.has_researched(player, t))
    }

    /// Whether the requirements of `tech` are researched: all of them, or
    /// as many as the tech asks for.
    pub fn requirements_met(&self, player: PlayerId, tech: TechId) -> bool {
        let t = self.data.tech(tech);
        let done = t
            .requires_ids
            .iter()
            .filter(|&&r| self.has_researched(player, r))
            .count();
        let needed = t.requires_count.map_or(t.requires_ids.len(), usize::from);
        done >= needed
    }

    /// Whether `player` can queue `tech` in `building` now, costs aside: the
    /// building is theirs, complete and researches it, its requirements are
    /// researched, and it is neither researched nor queued.
    pub fn can_research(&self, player: PlayerId, building: UnitId, tech: TechId) -> bool {
        let Some(b) = self.unit(building) else {
            return false;
        };
        let t = self.data.tech(tech);
        // Looking through every unit's queue comes last: the computer player
        // asks this of all its buildings for every technology.
        let queued = || {
            self.units
                .iter()
                .filter(|u| u.owner == Some(player))
                .any(|u| u.queue.contains(&Production::Tech(tech)))
        };
        b.owner == Some(player)
            && b.is_complete()
            && t.researched_at_ids.contains(&b.unit_type)
            && self.requirements_met(player, tech)
            && !self.has_researched(player, tech)
            && self.is_tech_available(player, tech)
            && !queued()
    }

    /// Whether the research building `building` lists `tech` for `player`, as
    /// The Age of Kings does: it is theirs and finished, researches the tech,
    /// their civilisation has it, it is not researched or queued yet, and the
    /// technologies before it are done. What is still missing is only the
    /// steps that buildings or ages give (two Dark Age buildings for the
    /// Feudal Age): the button shows, greyed, until [`Sim::requirements_met`].
    pub fn research_listed(&self, player: PlayerId, building: UnitId, tech: TechId) -> bool {
        let Some(b) = self.unit(building) else {
            return false;
        };
        let queued = self
            .units
            .iter()
            .filter(|u| u.owner == Some(player))
            .any(|u| u.queue.contains(&Production::Tech(tech)));
        b.owner == Some(player)
            && b.is_complete()
            && self
                .data
                .tech(tech)
                .researched_at_ids
                .contains(&b.unit_type)
            && !self.has_researched(player, tech)
            && self.is_tech_available(player, tech)
            && !queued
            && self.hard_requirements_met(player, tech, 0)
    }

    /// Whether the requirements of `tech` that a player researches are done,
    /// not counting the steps (flags buildings give, the ages' building
    /// counts), which are looked through.
    fn hard_requirements_met(&self, player: PlayerId, tech: TechId, depth: u8) -> bool {
        let t = self.data.tech(tech);
        let done = t
            .requires_ids
            .iter()
            .filter(|&&r| {
                let step = self.data.tech(r);
                if step.automatic || step.researched_at.is_empty() {
                    depth > 8 || self.hard_requirements_met(player, r, depth + 1)
                } else {
                    self.has_researched(player, r)
                }
            })
            .count();
        done >= t.requires_count.map_or(t.requires_ids.len(), usize::from)
    }

    /// Why `player` cannot research `tech` yet, in words for the button's
    /// tooltip: the technologies and the buildings still missing. `None` when
    /// the requirements are met.
    pub fn missing_requirements(&self, player: PlayerId, tech: TechId) -> Option<String> {
        if self.requirements_met(player, tech) {
            return None;
        }
        let mut parts = Vec::new();
        self.missing_parts(player, tech, &mut parts, 0);
        parts.dedup();
        Some(format!("requires {}", parts.join(", ")))
    }

    fn missing_parts(&self, player: PlayerId, tech: TechId, out: &mut Vec<String>, depth: u8) {
        let t = self.data.tech(tech);
        let pretty = |s: &str| s.replace('_', " ");
        let needed = t.requires_count.map_or(t.requires_ids.len(), usize::from);
        if needed < t.requires_ids.len() {
            // "Any n of these": the buildings that give them, or the techs.
            let mut names: Vec<String> = Vec::new();
            for &r in &t.requires_ids {
                let givers: Vec<String> = self
                    .data
                    .unit_types
                    .iter()
                    .filter(|u| u.completes_id == Some(r))
                    .map(|u| pretty(&u.name))
                    .collect();
                if givers.is_empty() {
                    names.push(pretty(&self.data.tech(r).name));
                } else {
                    names.extend(givers);
                }
            }
            names.sort();
            names.dedup();
            out.push(format!("{needed} of: {}", names.join(", ")));
            return;
        }
        for &r in &t.requires_ids {
            if self.has_researched(player, r) {
                continue;
            }
            let step = self.data.tech(r);
            if step.automatic && depth < 8 {
                self.missing_parts(player, r, out, depth + 1);
            } else if let Some(u) = self
                .data
                .unit_types
                .iter()
                .find(|u| u.completes_id == Some(r))
                .filter(|_| step.researched_at.is_empty())
            {
                out.push(format!("a {}", pretty(&u.name)));
            } else {
                out.push(pretty(&step.name));
            }
        }
    }

    /// What `tech` costs `player`: the technology's price with the changes
    /// its civilisation has (the Byzantines' cheaper Imperial Age), never below 0.
    pub fn tech_price(&self, player: PlayerId, tech: TechId) -> [u32; 4] {
        let t = self.data.tech(tech);
        let mut cost = t.cost.as_array();
        let civ = self.data.civ(self.players[usize::from(player.0)].civ);
        for c in civ.tech_costs.iter().filter(|c| c.tech == t.name) {
            for (v, d) in cost.iter_mut().zip(c.change) {
                *v = u32::try_from((i64::from(*v) + i64::from(d)).max(0)).unwrap_or(0);
            }
        }
        // The civilisation's research cost multiplier (slot 85): the Chinese
        // pay less. Stand-in for the ages, see U-SLOT-1 in `docs/de-unknowns.md`.
        let factor = self.slot(player, 85);
        if factor > Fixed::ZERO && factor != Fixed::ONE {
            for v in &mut cost {
                let scaled = Fixed::from_int(i32::try_from(*v).unwrap_or(i32::MAX)) * factor
                    + Fixed::from_ratio(1, 2);
                *v = u32::try_from(scaled.raw() >> Fixed::FRAC_BITS).unwrap_or(0);
            }
        }
        cost
    }

    /// Applies a research command: pays and queues the tech.
    pub(crate) fn order_research(&mut self, player: PlayerId, building: UnitId, tech: TechId) {
        let Some(i) = self.owned(player, building) else {
            return;
        };
        if !self.can_research(player, building, tech) {
            self.rejections.push(Rejected {
                player,
                reason: Rejection::CannotResearch,
            });
            return;
        }
        if !self.pay(player, self.tech_price(player, tech)) {
            self.rejections.push(Rejected {
                player,
                reason: Rejection::CannotAfford,
            });
            return;
        }
        self.units[i].queue.push(Production::Tech(tech));
    }

    /// One tick of researching `tech` at the front of building `i`'s queue.
    pub(crate) fn research(&mut self, i: usize, tech: TechId) {
        let ticks = Fixed::from_int(i32::try_from(TICKS_PER_SECOND).expect("small constant"));
        let rate = self.type_of(&self.units[i]).work_rate;
        self.units[i].progress += rate / ticks;
        if self.units[i].progress < self.data.tech(tech).research_time {
            return;
        }
        self.units[i].queue.remove(0);
        self.units[i].progress = Fixed::ZERO;
        let owner = self.units[i]
            .owner
            .expect("buildings that research have an owner");
        self.complete_research(owner, tech);
    }

    /// The unit type `unit_type` has become for `player` through the unit
    /// upgrades researched (militia: the man-at-arms after Man-at-Arms). In
    /// The Age of Kings an upgrade replaces the player's unit of the old type
    /// with the new one, so what was the militia's button trains the new one.
    pub fn current_form(&self, player: PlayerId, unit_type: UnitTypeId) -> UnitTypeId {
        let mut form = unit_type;
        // Each researched upgrade moves one step; chains are short.
        for _ in 0..8 {
            let next = self.players[usize::from(player.0)]
                .research_order
                .iter()
                .flat_map(|&t| &self.data.tech(t).upgrades)
                .find(|u| u.from_id == Some(form))
                .and_then(|u| u.to_id);
            match next {
                Some(to) if to != form => form = to,
                _ => break,
            }
        }
        form
    }

    /// Whether a researched upgrade has replaced `unit_type` for `player` by
    /// another, so that buildings no longer offer it.
    pub fn is_upgraded_away(&self, player: PlayerId, unit_type: UnitTypeId) -> bool {
        self.current_form(player, unit_type) != unit_type
    }

    /// The unit types that stand for `unit_type` for `player` now: itself and
    /// what researched upgrades have made of it (the guard tower that the
    /// Keep's watch-tower upgrade reaches).
    fn forms(&self, player: PlayerId, unit_type: UnitTypeId) -> Vec<UnitTypeId> {
        let mut forms = vec![unit_type];
        let mut i = 0;
        while i < forms.len() {
            let from = forms[i];
            for u in self.players[usize::from(player.0)]
                .research_order
                .iter()
                .flat_map(|&t| &self.data.tech(t).upgrades)
            {
                if u.from_id == Some(from)
                    && let Some(to) = u.to_id
                    && !forms.contains(&to)
                {
                    forms.push(to);
                }
            }
            i += 1;
        }
        forms
    }

    /// Turns `player`'s units of `from` (and what it has become) into `to`:
    /// on the map, inside buildings and in the training queues. A unit keeps
    /// its share of hit points and what it is doing (U-UPGRADE-1 in
    /// `docs/de-unknowns.md`).
    fn upgrade_units(&mut self, player: PlayerId, from: &[UnitTypeId], to: UnitTypeId) {
        let p = usize::from(player.0);
        let new_hp = self.players[p].types[usize::from(to.0)].hp;
        let old_hp: Vec<(UnitTypeId, u32)> = from
            .iter()
            .map(|&t| (t, self.players[p].types[usize::from(t.0)].hp))
            .collect();
        let upgrade = |u: &mut crate::unit::Unit| {
            if u.owner != Some(player) {
                return false;
            }
            for q in &mut u.queue {
                if let Production::Unit(t) = q
                    && from.contains(t)
                {
                    *q = Production::Unit(to);
                }
            }
            let Some(&(_, max)) = old_hp.iter().find(|(t, _)| *t == u.unit_type) else {
                return false;
            };
            u.unit_type = to;
            if max > 0 {
                let hp = u64::from(u.hp) * u64::from(new_hp) / u64::from(max);
                u.hp = u32::try_from(hp).unwrap_or(new_hp).clamp(1, new_hp.max(1));
            }
            true
        };
        let mut changed = false;
        for u in &mut self.units {
            changed |= upgrade(u);
            for g in &mut u.garrisoned {
                upgrade(g);
            }
        }
        if changed {
            self.rebuild_blocked();
        }
    }

    /// Marks a tech researched and applies its effects to the player's unit types.
    pub(crate) fn complete_research(&mut self, player: PlayerId, tech: TechId) {
        let p = usize::from(player.0);
        let data = self.data.clone();
        // What each upgrade's old type stands for, before this tech counts.
        let upgrades: Vec<(Vec<UnitTypeId>, UnitTypeId)> = data
            .tech(tech)
            .upgrades
            .iter()
            .filter_map(|u| Some((self.forms(player, u.from_id?), u.to_id?)))
            .collect();
        for (id, gained) in self.players[p].apply_tech(&data, tech) {
            for u in self
                .units
                .iter_mut()
                .filter(|u| u.owner == Some(player) && u.unit_type == id)
            {
                // Stand-in, see U-COMBAT-9 in `docs/de-unknowns.md`.
                u.hp += gained;
            }
        }
        for (from, to) in upgrades {
            let from: Vec<UnitTypeId> = from.into_iter().filter(|&t| t != to).collect();
            self.upgrade_units(player, &from, to);
        }
        self.age_gift(player, &data.tech(tech).name);
        self.settle(player);
    }

    /// A building of `unit_type` is finished for `player`: it gives them the
    /// tech DE ties to it, if any (such as "Mill built").
    pub(crate) fn building_finished(&mut self, player: PlayerId, unit_type: UnitTypeId) {
        let Some(tech) = self.data.unit_type(unit_type).completes_id else {
            return;
        };
        if !self.has_researched(player, tech) {
            self.complete_research(player, tech);
        }
    }

    /// Researches, for `player`, every automatic tech whose requirements are
    /// met, until there is none left.
    pub(crate) fn settle(&mut self, player: PlayerId) {
        let data = self.data.clone();
        loop {
            let next = (0..data.techs.len())
                .map(|t| TechId(u16::try_from(t).expect("fewer than 2^16 techs")))
                .find(|&t| {
                    data.tech(t).automatic
                        && !self.has_researched(player, t)
                        && self.requirements_met(player, t)
                });
            let Some(tech) = next else {
                return;
            };
            self.complete_research(player, tech);
        }
    }
}

#[cfg(test)]
mod tests {
    use oar_core::{Fixed, Tile};
    use oar_data::{CivId, TechId, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, Rejected, Rejection};
    use crate::map::Map;
    use crate::sim::tests::data;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Production, UnitId};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const TREE: UnitTypeId = UnitTypeId(3);
    const TOWN_CENTER: UnitTypeId = UnitTypeId(7);
    const ARCHER: UnitTypeId = UnitTypeId(10);
    const ARCHERY_RANGE: UnitTypeId = UnitTypeId(11);
    const LOOM: TechId = TechId(0);
    const FEUDAL: TechId = TechId(1);
    const WHEELBARROW: TechId = TechId(2);
    const DOUBLE_BIT_AXE: TechId = TechId(3);
    const FORGING: TechId = TechId(4);
    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);
    const TC: UnitId = UnitId(0);

    fn unit(owner: Option<PlayerId>, unit_type: UnitTypeId, ne: i32, se: i32) -> StartUnit {
        StartUnit {
            owner,
            unit_type,
            pos: Tile::new(ne, se).center(),
        }
    }

    /// 0: town centre (p0); 1: villager (p0); 2: villager (p1); 3: tree; 4: town centre (p1);
    /// 5: archery range (p0).
    fn sim() -> Sim {
        let units = vec![
            unit(Some(P0), TOWN_CENTER, 4, 4),
            unit(Some(P0), VILLAGER, 10, 10),
            unit(Some(P1), VILLAGER, 15, 15),
            unit(None, TREE, 1, 15),
            unit(Some(P1), TOWN_CENTER, 14, 4),
            unit(Some(P0), ARCHERY_RANGE, 9, 15),
        ];
        let setup = GameSetup {
            seed: 17,
            players: 2,
            resources: [1000; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(20, 20, TerrainId(0)),
            units,
        };
        Sim::new(data(), &setup).unwrap()
    }

    fn command(sim: &Sim, payload: CommandPayload) -> Vec<Command> {
        vec![Command {
            tick: sim.tick(),
            player: P0,
            payload,
        }]
    }

    fn research(sim: &Sim, building: UnitId, tech: TechId) -> Vec<Command> {
        command(sim, CommandPayload::Research { building, tech })
    }

    #[test]
    fn research_pays_queues_and_completes_after_its_time() {
        let mut sim = sim();
        sim.step(&research(&sim, TC, LOOM)).unwrap();
        assert!(sim.rejections().is_empty(), "{:?}", sim.rejections());
        assert_eq!(sim.stockpile(P0), [1000, 1000, 950, 1000]);
        assert_eq!(sim.unit(TC).unwrap().queue(), [Production::Tech(LOOM)]);
        let mut ticks = 1u32;
        while !sim.has_researched(P0, LOOM) {
            sim.step(&[]).unwrap();
            ticks += 1;
            assert!(ticks < 600);
        }
        // Loom takes 25 s at 20 ticks per second.
        assert!(ticks.abs_diff(500) <= 1, "{ticks}");
        assert!(sim.unit(TC).unwrap().queue().is_empty());
        assert!(!sim.has_researched(P1, LOOM));
    }

    #[test]
    fn cancelling_refunds_the_price_and_the_next_item_starts_from_zero() {
        let mut sim = sim();
        let cancel = |sim: &Sim, index| {
            command(
                sim,
                CommandPayload::CancelProduction {
                    building: TC,
                    index,
                },
            )
        };
        sim.step(&research(&sim, TC, LOOM)).unwrap();
        sim.step(&command(
            &sim,
            CommandPayload::Train {
                building: TC,
                unit_type: VILLAGER,
            },
        ))
        .unwrap();
        let after_both = sim.stockpile(P0);
        for _ in 0..40 {
            sim.step(&[]).unwrap();
        }
        // Nonsense is ignored.
        sim.step(&cancel(&sim, 9)).unwrap();
        assert_eq!(sim.unit(TC).unwrap().queue().len(), 2);
        // The villager behind loom goes back first: its food returns.
        sim.step(&cancel(&sim, 1)).unwrap();
        assert_eq!(sim.stockpile(P0)[0], after_both[0] + 50);
        // Cancelling loom in progress gives back its price, and it can be chosen again.
        sim.step(&cancel(&sim, 0)).unwrap();
        assert_eq!(sim.stockpile(P0), [1000; 4]);
        assert!(sim.unit(TC).unwrap().queue().is_empty());
        assert_eq!(sim.unit(TC).unwrap().progress(), Fixed::ZERO);
        assert!(sim.can_research(P0, TC, LOOM));
    }

    #[test]
    fn effects_change_only_the_researching_player() {
        let mut sim = sim();
        sim.complete_research(P0, LOOM);
        assert_eq!(
            sim.unit(UnitId(1)).unwrap().hp,
            40,
            "existing villagers gain the hp"
        );
        let mine = sim.unit_type(Some(P0), VILLAGER);
        let data = sim.data();
        let against = |number| mine.armor_against(data.armor_class_by_number(number).unwrap());
        assert_eq!(
            (mine.hp, against(oar_data::MELEE), against(oar_data::PIERCE)),
            (40, 1, 2)
        );
        assert_eq!(sim.unit(UnitId(2)).unwrap().hp, 25);
        assert_eq!(sim.unit_type(Some(P1), VILLAGER).hp, 25);
        assert_eq!(sim.unit_type(None, VILLAGER).hp, 25);
    }

    #[test]
    fn wheelbarrow_raises_capacity_and_speed() {
        let mut sim = sim();
        let base = sim.unit_type(Some(P0), VILLAGER).speed.unwrap();
        sim.complete_research(P0, FEUDAL);
        sim.complete_research(P0, WHEELBARROW);
        let villager = sim.unit_type(Some(P0), VILLAGER);
        assert_eq!(villager.gatherer.as_ref().unwrap().capacity, 13);
        assert_eq!(villager.speed, Some(base * Fixed::from_ratio(11, 10)));
    }

    #[test]
    fn double_bit_axe_speeds_up_woodcutting() {
        let ticks_to_fill = |axe: bool| {
            let mut sim = sim();
            if axe {
                sim.complete_research(P0, FEUDAL);
                sim.complete_research(P0, DOUBLE_BIT_AXE);
            }
            let gather = CommandPayload::Gather {
                units: vec![UnitId(1)],
                target: UnitId(3),
            };
            sim.step(&command(&sim, gather)).unwrap();
            let mut n = 0;
            while sim
                .unit(UnitId(1))
                .unwrap()
                .carrying
                .is_none_or(|(_, a)| a < Fixed::from_int(10))
            {
                sim.step(&[]).unwrap();
                n += 1;
                assert!(n < 2000);
            }
            n
        };
        let (without, with) = (ticks_to_fill(false), ticks_to_fill(true));
        assert!(with < without, "{with} < {without}");
    }

    #[test]
    fn invalid_research_is_rejected() {
        let mut sim = sim();
        let range = UnitId(5);
        for (building, tech, reason) in [
            (TC, WHEELBARROW, Rejection::CannotResearch),
            (TC, FORGING, Rejection::CannotResearch),
            (range, LOOM, Rejection::CannotResearch),
            (UnitId(4), LOOM, Rejection::NotOwner(UnitId(4))),
        ] {
            sim.step(&research(&sim, building, tech)).unwrap();
            assert_eq!(sim.rejections(), [Rejected { player: P0, reason }]);
        }
        assert_eq!(sim.stockpile(P0), [1000; 4]);

        sim.step(&research(&sim, TC, LOOM)).unwrap();
        sim.step(&research(&sim, TC, LOOM)).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotResearch
            }],
            "queued"
        );
        sim.complete_research(P0, LOOM);
        sim.step(&research(&sim, TC, LOOM)).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotResearch
            }],
            "researched"
        );

        sim.stockpiles[0] = [0; 4];
        sim.complete_research(P0, FEUDAL);
        sim.step(&research(&sim, TC, WHEELBARROW)).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotAfford
            }]
        );
    }

    #[test]
    fn foundations_cannot_research() {
        let mut sim = sim();
        let build = CommandPayload::Build {
            units: vec![UnitId(1)],
            unit_type: TOWN_CENTER,
            at: Tile::new(12, 9),
        };
        sim.step(&command(&sim, build)).unwrap();
        let foundation = UnitId(6);
        assert!(!sim.unit(foundation).unwrap().is_complete());
        sim.step(&research(&sim, foundation, LOOM)).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotResearch
            }]
        );
    }

    #[test]
    fn ages_gate_training_and_building() {
        let mut sim = sim();
        let train = CommandPayload::Train {
            building: UnitId(5),
            unit_type: ARCHER,
        };
        let place = CommandPayload::Build {
            units: vec![UnitId(1)],
            unit_type: ARCHERY_RANGE,
            at: Tile::new(12, 9),
        };
        sim.step(&command(&sim, train.clone())).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::NotResearched
            }]
        );
        sim.step(&command(&sim, place.clone())).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::NotResearched
            }]
        );

        sim.complete_research(P0, FEUDAL);
        let mut both = command(&sim, train);
        both.extend(command(&sim, place));
        sim.step(&both).unwrap();
        assert!(sim.rejections().is_empty(), "{:?}", sim.rejections());
    }

    #[test]
    fn research_changes_checksums() {
        let (mut a, mut b) = (sim(), sim());
        assert_ne!(
            a.step(&research(&a, TC, LOOM)).unwrap(),
            b.step(&[]).unwrap()
        );
        let (mut c, d) = (sim(), sim());
        c.complete_research(P0, LOOM);
        assert_ne!(c.checksum(), d.checksum());
    }

    /// The sandbox where the Feudal Age asks for any two of three "built"
    /// techs, which a house, a barracks and an archery range give, through
    /// an automatic tech in between, as DE does.
    fn age_data(starting: &str) -> std::sync::Arc<oar_data::GameData> {
        let text = include_str!("../../../assets/sandbox.ron")
            .replace(
                r#"(name: "feudal_age", cost: (food: 500), research_time: 130, researched_at: ["town_center"]),"#,
                r#"(name: "feudal_age", cost: (food: 500), research_time: 130, researched_at: ["town_center"], requires: ["two_built"]),
        (name: "house_built", research_time: 1, researched_at: []),
        (name: "barracks_built", research_time: 1, researched_at: []),
        (name: "range_built", research_time: 1, researched_at: []),
        (name: "two_built", research_time: 1, researched_at: [], requires: ["house_built", "barracks_built", "range_built"], requires_count: Some(2), automatic: true),"#,
            )
            .replace(r#"name: "house", hp: 550,"#, r#"name: "house", completes: Some("house_built"), hp: 550,"#)
            .replace(r#"name: "barracks", hp: 1200,"#, r#"name: "barracks", completes: Some("barracks_built"), hp: 1200,"#)
            .replace(r#"name: "archery_range", hp: 1200,"#, r#"name: "archery_range", completes: Some("range_built"), hp: 1200,"#)
            .replace(r#"(name: "generic"),"#, &format!(r#"(name: "generic", starting_techs: [{starting}]),"#));
        std::sync::Arc::new(oar_data::GameData::from_ron(&text).unwrap())
    }

    fn age_sim(starting: &str, units: Vec<StartUnit>) -> Sim {
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [1000; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(20, 20, TerrainId(0)),
            units,
        };
        Sim::new(age_data(starting), &setup).unwrap()
    }

    const HOUSE: UnitTypeId = UnitTypeId(8);
    const BARRACKS: UnitTypeId = UnitTypeId(9);

    #[test]
    fn an_age_that_asks_for_two_buildings_waits_for_the_second() {
        let one = age_sim(
            "",
            vec![
                unit(Some(P0), TOWN_CENTER, 4, 4),
                unit(Some(P0), HOUSE, 9, 4),
            ],
        );
        assert!(!one.can_research(P0, TC, FEUDAL));
        // The button is there, greyed, and says what it waits for.
        assert!(one.research_listed(P0, TC, FEUDAL));
        assert_eq!(
            one.missing_requirements(P0, FEUDAL).as_deref(),
            Some("requires 2 of: archery range, barracks, house")
        );
        let two = age_sim(
            "",
            vec![
                unit(Some(P0), TOWN_CENTER, 4, 4),
                unit(Some(P0), HOUSE, 9, 4),
                unit(Some(P0), BARRACKS, 9, 9),
            ],
        );
        assert!(two.can_research(P0, TC, FEUDAL));
        assert!(!two.can_research(P1, UnitId(0), FEUDAL), "P1 has none");
    }

    #[test]
    fn two_houses_are_one_kind_of_building() {
        let sim = age_sim(
            "",
            vec![
                unit(Some(P0), TOWN_CENTER, 4, 4),
                unit(Some(P0), HOUSE, 9, 4),
                unit(Some(P0), HOUSE, 12, 4),
            ],
        );
        assert!(!sim.can_research(P0, TC, FEUDAL));
    }

    #[test]
    fn a_civilisation_can_start_with_a_requirement_met() {
        let sim = age_sim(
            r#""house_built", "barracks_built""#,
            vec![unit(Some(P0), TOWN_CENTER, 4, 4)],
        );
        assert!(sim.can_research(P0, TC, FEUDAL));
        // Starting techs are not in the order researched, so a save does not
        // apply their effects a second time.
        assert!(
            sim.to_save().players[0]
                .researched
                .iter()
                .all(|t| t == "two_built")
        );
    }

    #[test]
    fn finishing_a_building_gives_its_tech() {
        let mut sim = age_sim(
            r#""house_built""#,
            vec![
                unit(Some(P0), TOWN_CENTER, 4, 4),
                unit(Some(P0), VILLAGER, 10, 10),
            ],
        );
        assert!(!sim.can_research(P0, TC, FEUDAL));
        let build = CommandPayload::Build {
            units: vec![UnitId(1)],
            unit_type: BARRACKS,
            at: Tile::new(12, 9),
        };
        sim.step(&command(&sim, build)).unwrap();
        for _ in 0..2000 {
            sim.step(&[]).unwrap();
            if sim.can_research(P0, TC, FEUDAL) {
                return;
            }
        }
        panic!("a finished barracks should have met the requirement");
    }

    #[test]
    fn a_civilisation_can_pay_less_for_a_tech_but_never_below_nothing() {
        let mut d = (*data()).clone();
        d.civs[0].tech_costs = vec![oar_data::TechCostChange {
            tech: d.tech(FEUDAL).name.clone(),
            change: [-100, 0, 0, -10_000],
        }];
        let sim = Sim::new(
            std::sync::Arc::new(d),
            &GameSetup {
                seed: 1,
                players: 1,
                resources: [0; 4],
                civs: vec![CivId(0)],
                map: Map::new(8, 8, TerrainId(0)),
                units: vec![],
            },
        )
        .unwrap();
        let plain = sim.data().tech(FEUDAL).cost.as_array();
        let paid = sim.tech_price(P0, FEUDAL);
        assert_eq!(paid[0], plain[0].saturating_sub(100));
        assert_eq!(paid[3], 0);
    }

    #[test]
    fn an_upgrade_turns_the_players_units_and_their_button_into_the_new_type() {
        let text = include_str!("../../../assets/sandbox.ron").replace(
            r#"(name: "feudal_age", cost: (food: 500), research_time: 130, researched_at: ["town_center"]),"#,
            r#"(name: "feudal_age", cost: (food: 500), research_time: 130, researched_at: ["town_center"]),
        (name: "upgrade", research_time: 1, researched_at: ["barracks"], upgrades: [(from: "militia", to: "spearman")]),"#,
        );
        let data = std::sync::Arc::new(oar_data::GameData::from_ron(&text).unwrap());
        let militia = data.unit_type_id("militia").unwrap();
        let spearman = data.unit_type_id("spearman").unwrap();
        let barracks = data.unit_type_id("barracks").unwrap();
        let upgrade = data.tech_id("upgrade").unwrap();
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [1000; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(20, 20, TerrainId(0)),
            units: vec![
                unit(Some(P0), barracks, 4, 4),
                unit(Some(P0), militia, 10, 10),
                unit(Some(P1), militia, 12, 12),
                // Room for the unit the last step trains.
                unit(Some(P0), data.unit_type_id("house").unwrap(), 15, 15),
            ],
        };
        let mut sim = Sim::new(data, &setup).unwrap();
        sim.units[1].hp = 20; // half of the militia's 40
        sim.units[0].queue.push(Production::Unit(militia));
        sim.complete_research(P0, FEUDAL);
        sim.complete_research(P0, upgrade);

        let (mine, theirs) = (&sim.units[1], &sim.units[2]);
        assert_eq!((mine.unit_type, mine.hp), (spearman, 22), "45 × 20 / 40");
        assert_eq!(theirs.unit_type, militia, "only the researching player's");
        assert_eq!(sim.units[0].queue, [Production::Unit(spearman)]);
        assert!(sim.is_upgraded_away(P0, militia) && !sim.is_upgraded_away(P1, militia));
        // The militia's button now trains the spearman.
        sim.enqueue(P0, UnitId(0), militia);
        assert_eq!(sim.units[0].queue[1], Production::Unit(spearman));
    }
}
