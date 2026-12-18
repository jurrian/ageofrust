//! Gathering: villagers collect resources from sites and deliver them to dropsites.
//!
//! The cycle, as in AoE2: walk next to the site, gather until full or the site
//! is empty, walk next to the nearest own dropsite accepting the resource,
//! deposit, walk back. Exhausted sites are removed and their gatherers move on
//! to the nearest site of the same kind within [`RETARGET_RANGE`] tiles.

use oar_core::{Fixed, Phys2};
use oar_data::ResourceKind;

use crate::command::TICKS_PER_SECOND;
use crate::pathfinding::find_path_next_to;
use crate::sim::Sim;
use crate::unit::{Task, UnitId};

/// How far, in tiles, gatherers look for a new site when theirs is exhausted.
const RETARGET_RANGE: i32 = 10;

impl Sim {
    /// Sends unit `i` to gather from `site`; idles it if the site cannot be reached.
    pub(crate) fn start_gather(&mut self, i: usize, site: UnitId) {
        match self.path_next_to_unit(self.units[i].pos, site) {
            Some(path) => {
                self.units[i].task = Task::Gather { site };
                self.units[i].path = path;
            }
            None => {
                self.units[i].task = Task::Idle;
                self.units[i].path.clear();
            }
        }
    }

    /// Removes sites without resources left; their gatherers move on.
    pub(crate) fn remove_exhausted_sites(&mut self) {
        let exhausted: Vec<(UnitId, ResourceKind)> = self
            .units
            .iter()
            .filter(|u| u.supply_left == Some(0))
            .map(|u| (u.id, self.type_of(u).supply.expect("site has supply").kind))
            .collect();
        if exhausted.is_empty() {
            return;
        }
        self.units.retain(|u| u.supply_left != Some(0));
        self.rebuild_blocked();
        for i in 0..self.units.len() {
            if let Task::Gather { site } = self.units[i].task
                && let Some(&(_, kind)) = exhausted.iter().find(|(id, _)| *id == site)
            {
                self.retarget(i, kind);
            }
        }
    }

    /// One tick of gathering by unit `i` from site `j`.
    pub(crate) fn gather_from(&mut self, i: usize, j: usize) {
        let site = self.units[j].id;
        let kind = self
            .type_of(&self.units[j])
            .supply
            .expect("site has supply")
            .kind;
        let gatherer = self
            .type_of(&self.units[i])
            .gatherer
            .as_ref()
            .expect("validated gatherer");
        let rate = gatherer.rate(kind).expect("validated gather rate");
        let capacity =
            Fixed::from_int(i32::try_from(gatherer.capacity).expect("capacity fits i32"));
        let per_tick =
            rate / Fixed::from_int(i32::try_from(TICKS_PER_SECOND).expect("small constant"));

        let old = match self.units[i].carrying {
            Some((k, amount)) if k == kind => amount,
            _ => Fixed::ZERO,
        };
        let whole = |v: Fixed| v.raw() >> Fixed::FRAC_BITS;
        let mut new = (old + per_tick).min(capacity);
        let left = self.units[j].supply_left.expect("site has supply");
        // Whole units leave the site as the carried amount crosses them.
        let wanted = whole(new) - whole(old);
        let taken = wanted.min(i64::from(left));
        if taken < wanted {
            new = Fixed::from_raw((whole(old) + taken) << Fixed::FRAC_BITS);
        }
        let taken = u32::try_from(taken).expect("taken is small and non-negative");
        self.units[j].supply_left = Some(left - taken);
        self.units[i].carrying = Some((kind, new));

        // A gatherer that got nothing from an emptied site waits for the
        // site's removal, which moves it on.
        if (new >= capacity || left == taken) && whole(new) > 0 {
            self.go_deliver(i, site, kind);
        }
    }

    /// Sends unit `i` to the nearest reachable own dropsite for `kind`; idles it if there is none.
    pub(crate) fn go_deliver(&mut self, i: usize, site: UnitId, kind: ResourceKind) {
        let owner = self.units[i].owner;
        let from = self.units[i].pos;
        let mut dropsites: Vec<(Fixed, UnitId)> = self
            .units
            .iter()
            .filter(|u| {
                u.owner == owner && u.is_complete() && self.type_of(u).dropsite.contains(&kind)
            })
            .map(|u| (distance_squared(from, u.pos), u.id))
            .collect();
        dropsites.sort();
        for (_, dropsite) in dropsites {
            if let Some(path) = self.path_next_to_unit(from, dropsite) {
                self.units[i].task = Task::Deliver { site, dropsite };
                self.units[i].path = path;
                return;
            }
        }
        self.units[i].task = Task::Idle;
    }

    /// Unit `i` has arrived at a dropsite: deposits its load and returns to work.
    pub(crate) fn deposit(&mut self, i: usize, site: UnitId) {
        let unit = &mut self.units[i];
        let (kind, amount) = unit
            .carrying
            .take()
            .expect("delivering units carry resources");
        let owner = unit.owner.expect("gaia does not deliver");
        let whole = u32::try_from(amount.raw() >> Fixed::FRAC_BITS).expect("load fits u32");
        self.stockpiles[usize::from(owner.0)][kind.index()] += whole;

        if self.index_of(site).is_some() {
            self.start_gather(i, site);
        } else {
            self.retarget(i, kind);
        }
    }

    /// Sends unit `i` to the nearest reachable site of `kind` within range; idles it if there is none.
    fn retarget(&mut self, i: usize, kind: ResourceKind) {
        let from = self.units[i].pos;
        let range = Fixed::from_int(RETARGET_RANGE * RETARGET_RANGE);
        let mut sites: Vec<(Fixed, UnitId)> = self
            .units
            .iter()
            .filter(|u| u.supply_left.is_some_and(|n| n > 0))
            .filter(|u| self.type_of(u).supply.is_some_and(|s| s.kind == kind))
            .map(|u| (distance_squared(from, u.pos), u.id))
            .filter(|&(d, _)| d <= range)
            .collect();
        sites.sort();
        for (_, site) in sites {
            if let Some(path) = self.path_next_to_unit(from, site) {
                self.units[i].task = Task::Gather { site };
                self.units[i].path = path;
                return;
            }
        }
        self.units[i].task = Task::Idle;
        self.units[i].path.clear();
    }

    /// Path from `from` to a free tile next to `target`'s footprint.
    pub(crate) fn path_next_to_unit(&self, from: Phys2, target: UnitId) -> Option<Vec<Phys2>> {
        let t = self.unit(target)?;
        let size = self.type_of(t).footprint.unwrap_or(1);
        find_path_next_to(&self.grid(), from, (t.pos.tile(), size))
    }
}

fn distance_squared(a: Phys2, b: Phys2) -> Fixed {
    let d = a - b;
    d.ne * d.ne + d.se * d.se
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::{Fixed, Phys2, Tile};
    use oar_data::{CivId, GameData, ResourceKind, TerrainId, UnitTypeId};

    use crate::command::{
        Command, CommandPayload, PlayerId, Rejected, Rejection, TICKS_PER_SECOND,
    };
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Task, UnitId};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const TREE: UnitTypeId = UnitTypeId(3);
    const TOWN_CENTER: UnitTypeId = UnitTypeId(7);
    const P0: PlayerId = PlayerId(0);
    const WOOD: usize = 1;

    fn data(tree_wood: u32) -> Arc<GameData> {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        data.unit_types[usize::from(TREE.0)]
            .supply
            .as_mut()
            .unwrap()
            .amount = tree_wood;
        Arc::new(data)
    }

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

    /// Unit 0: villager at (3, 3); 1: tree at (4, 3); 2: town centre at (8, 2);
    /// 3: tree at (4, 6); 4: militia at (1, 1).
    fn units() -> Vec<StartUnit> {
        vec![
            unit(Some(P0), VILLAGER, 3, 3),
            unit(None, TREE, 4, 3),
            unit(Some(P0), TOWN_CENTER, 8, 2),
            unit(None, TREE, 4, 6),
            unit(Some(P0), MILITIA, 1, 1),
        ]
    }

    fn sim_with(tree_wood: u32, units: Vec<StartUnit>) -> Sim {
        let setup = GameSetup {
            seed: 3,
            players: 1,
            resources: [0; 4],
            civs: vec![CivId(0); 1],
            map: Map::new(16, 16, TerrainId(0)),
            units,
        };
        Sim::new(data(tree_wood), &setup).unwrap()
    }

    fn gather(units: &[u32], target: u32) -> Vec<Command> {
        vec![Command {
            tick: 0,
            player: P0,
            payload: CommandPayload::Gather {
                units: units.iter().map(|&u| UnitId(u)).collect(),
                target: UnitId(target),
            },
        }]
    }

    fn run(sim: &mut Sim, ticks: u32) {
        for _ in 0..ticks {
            sim.step(&[]).unwrap();
        }
    }

    fn carried(sim: &Sim, id: u32) -> Fixed {
        sim.unit(UnitId(id))
            .unwrap()
            .carrying
            .map_or(Fixed::ZERO, |(_, a)| a)
    }

    #[test]
    fn villager_fills_up_at_the_gather_rate_then_delivers() {
        let mut sim = sim_with(100, units());
        sim.step(&gather(&[0], 1)).unwrap();
        let rate = sim.data().unit_types[0]
            .gatherer
            .as_ref()
            .unwrap()
            .rate(ResourceKind::Wood)
            .unwrap();
        let per_tick = rate.raw() / i64::from(TICKS_PER_SECOND);
        let expected = (10 * Fixed::ONE.raw() + per_tick - 1) / per_tick;
        let mut ticks = 1;
        while carried(&sim, 0) < Fixed::from_int(10) {
            sim.step(&[]).unwrap();
            ticks += 1;
            assert!(ticks < 1000, "never filled up");
        }
        assert!(
            (expected - 1..=expected + 1).contains(&ticks),
            "full after {ticks}, expected {expected}"
        );
        while sim.stockpile(P0)[WOOD] == 0 {
            sim.step(&[]).unwrap();
            ticks += 1;
            assert!(ticks < 2000, "never delivered");
        }
        assert_eq!(sim.stockpile(P0)[WOOD], 10);
        assert_eq!(sim.unit(UnitId(1)).unwrap().supply_left, Some(90));
    }

    #[test]
    fn gathering_repeats_and_conserves_resources() {
        let mut sim = sim_with(100, units());
        sim.step(&gather(&[0], 1)).unwrap();
        for _ in 0..4000 {
            sim.step(&[]).unwrap();
            let left = sim.unit(UnitId(1)).map_or(0, |t| t.supply_left.unwrap());
            let carried = carried(&sim, 0).raw() >> Fixed::FRAC_BITS;
            let total = i64::from(sim.stockpile(P0)[WOOD]) + carried + i64::from(left);
            assert_eq!(
                total,
                100,
                "wood appeared or vanished at tick {}",
                sim.tick()
            );
        }
        assert!(sim.stockpile(P0)[WOOD] >= 30);
    }

    #[test]
    fn exhausted_site_is_removed_and_gatherers_move_to_the_nearest_one() {
        let mut more = units();
        more.push(unit(Some(P0), VILLAGER, 5, 4));
        let mut sim = sim_with(5, more);
        sim.step(&gather(&[0, 5], 1)).unwrap();
        for _ in 0..3000 {
            sim.step(&[]).unwrap();
            if sim.unit(UnitId(1)).is_none() {
                break;
            }
        }
        assert!(sim.unit(UnitId(1)).is_none(), "tree 1 was never exhausted");
        assert_eq!(sim.unit(UnitId(2)).unwrap().unit_type, TOWN_CENTER);
        assert!(sim.units().windows(2).all(|w| w[0].id < w[1].id));
        run(&mut sim, 200);
        for v in [0, 5] {
            assert!(
                matches!(
                    sim.unit(UnitId(v)).unwrap().task(),
                    Task::Gather { site: UnitId(3) }
                        | Task::Deliver {
                            site: UnitId(3),
                            ..
                        }
                ),
                "villager {v}: {:?}",
                sim.unit(UnitId(v)).unwrap().task()
            );
        }
    }

    #[test]
    fn without_another_site_gatherers_go_idle() {
        let mut lone = units();
        lone.remove(3);
        let mut sim = sim_with(5, lone);
        sim.step(&gather(&[0], 1)).unwrap();
        run(&mut sim, 3000);
        assert!(sim.unit(UnitId(1)).is_none());
        assert_eq!(sim.unit(UnitId(0)).unwrap().task(), Task::Idle);
        assert_eq!(sim.stockpile(P0)[WOOD], 5);
    }

    #[test]
    fn without_a_dropsite_villager_stays_full_and_idle() {
        let mut no_tc = units();
        no_tc.remove(2);
        let mut sim = sim_with(100, no_tc);
        sim.step(&gather(&[0], 1)).unwrap();
        run(&mut sim, 1000);
        assert_eq!(sim.unit(UnitId(0)).unwrap().task(), Task::Idle);
        assert_eq!(carried(&sim, 0), Fixed::from_int(10));
    }

    #[test]
    fn only_gaia_or_own_finished_units_can_be_gathered() {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let house = data.unit_type_id("house").unwrap();
        data.unit_types[usize::from(house.0)].supply = Some(oar_data::Supply {
            kind: ResourceKind::Food,
            amount: 175,
        });
        let p1 = PlayerId(1);
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [0, 500, 0, 0],
            civs: vec![CivId(0); 2],
            map: Map::new(16, 16, TerrainId(0)),
            units: vec![
                unit(Some(P0), VILLAGER, 3, 3),
                unit(Some(P0), house, 5, 3),
                unit(Some(p1), house, 5, 8),
                unit(Some(P0), TOWN_CENTER, 10, 2),
            ],
        };
        let mut sim = Sim::new(Arc::new(data), &setup).unwrap();
        sim.step(&gather(&[0], 2)).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotGather(UnitId(0))
            }],
            "an enemy's"
        );
        let build = Command {
            tick: 1,
            player: P0,
            payload: CommandPayload::Build {
                units: vec![UnitId(0)],
                unit_type: house,
                at: Tile::new(12, 12),
            },
        };
        sim.step(&[build]).unwrap();
        let foundation = sim
            .units()
            .iter()
            .find(|u| !u.is_complete())
            .expect("a foundation")
            .id;
        let mut order = gather(&[0], foundation.0);
        order[0].tick = sim.tick();
        sim.step(&order).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotGather(UnitId(0))
            }],
            "unfinished"
        );
        let mut order = gather(&[0], 1);
        order[0].tick = sim.tick();
        sim.step(&order).unwrap();
        assert!(sim.rejections().is_empty());
        assert_eq!(
            sim.unit(UnitId(0)).unwrap().task(),
            Task::Gather { site: UnitId(1) },
            "one's own"
        );
    }

    #[test]
    fn invalid_gather_orders_are_skipped_and_reported() {
        let mut sim = sim_with(100, units());
        for (units, target, reason) in [
            (vec![4], 1, Rejection::CannotGather(UnitId(4))),
            (vec![0], 2, Rejection::CannotGather(UnitId(0))),
            (vec![0], 9, Rejection::UnknownUnit(UnitId(9))),
            (vec![1], 3, Rejection::NotOwner(UnitId(1))),
        ] {
            let mut order = gather(&units, target);
            order[0].tick = sim.tick();
            sim.step(&order).unwrap();
            assert_eq!(sim.rejections(), [Rejected { player: P0, reason }]);
        }
        assert_eq!(sim.unit(UnitId(0)).unwrap().task(), Task::Idle);
        assert_eq!(sim.unit(UnitId(4)).unwrap().task(), Task::Idle);
        assert_eq!(sim.tick(), 4);
    }

    #[test]
    fn valid_gatherers_of_a_partly_invalid_order_still_gather() {
        let mut sim = sim_with(100, units());
        sim.step(&gather(&[4, 0], 1)).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotGather(UnitId(4))
            }]
        );
        assert_eq!(
            sim.unit(UnitId(0)).unwrap().task(),
            Task::Gather { site: UnitId(1) }
        );
    }

    #[test]
    fn move_cancels_gathering_but_keeps_the_load() {
        let mut sim = sim_with(100, units());
        sim.step(&gather(&[0], 1)).unwrap();
        run(&mut sim, 100);
        let load = carried(&sim, 0);
        assert!(load > Fixed::ZERO);
        let mv = Command {
            tick: sim.tick(),
            player: P0,
            payload: CommandPayload::Move {
                units: vec![UnitId(0)],
                target: c(2, 10),
            },
        };
        sim.step(&[mv]).unwrap();
        run(&mut sim, 300);
        let v = sim.unit(UnitId(0)).unwrap();
        assert_eq!(v.task(), Task::Idle);
        assert_eq!(v.pos, c(2, 10));
        assert_eq!(carried(&sim, 0), load);
    }

    #[test]
    fn immobile_units_ignore_move_orders() {
        let mut sim = sim_with(100, units());
        let mv = Command {
            tick: 0,
            player: P0,
            payload: CommandPayload::Move {
                units: vec![UnitId(2)],
                target: c(1, 12),
            },
        };
        sim.step(&[mv]).unwrap();
        let tc = sim.unit(UnitId(2)).unwrap();
        assert!(!tc.is_moving());
        assert_eq!(tc.task(), Task::Idle);
    }

    #[test]
    fn gathering_changes_checksums() {
        let mut a = sim_with(100, units());
        let mut b = sim_with(100, units());
        a.step(&gather(&[0], 1)).unwrap();
        b.step(&[]).unwrap();
        run(&mut a, 5);
        run(&mut b, 5);
        assert_ne!(a.checksum(), b.checksum());
    }
}
