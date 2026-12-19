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
        let queued = self
            .units
            .iter()
            .filter(|u| u.owner == Some(player))
            .any(|u| u.queue.contains(&Production::Tech(tech)));
        b.owner == Some(player)
            && b.is_complete()
            && t.researched_at_ids.contains(&b.unit_type)
            && self.requirements_met(player, tech)
            && !self.has_researched(player, tech)
            && self.is_tech_available(player, tech)
            && !queued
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

    /// Marks a tech researched and applies its effects to the player's unit types.
    pub(crate) fn complete_research(&mut self, player: PlayerId, tech: TechId) {
        let p = usize::from(player.0);
        let data = self.data.clone();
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
}
