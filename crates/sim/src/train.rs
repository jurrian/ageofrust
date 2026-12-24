//! Training: buildings turn queued unit types into units, within the population limit.
//!
//! The cost is paid when a unit is queued. The front of a queue trains one
//! second per second; a finished unit waits while the population is full or no
//! tile around the building is free.

use oar_core::{Fixed, Phys2, Tile};
use oar_data::UnitTypeId;

use crate::command::{PlayerId, Rejected, Rejection, TICKS_PER_SECOND};
use crate::sim::Sim;
use crate::unit::{Production, UnitId};

/// Most unit types queued in one building.
/// Stand-in, see U-PROD-1 in `docs/de-unknowns.md`.
pub const MAX_QUEUE: usize = 15;

/// Highest population space a player can have.
/// Stand-in, see U-PROD-2 in `docs/de-unknowns.md`.
pub const MAX_POPULATION: u32 = 200;

/// How many rings of tiles around a building are searched for a free tile.
const SPAWN_RINGS: i32 = 3;

/// How far from a blocked gather point a new unit looks for a tile to walk to.
const GATHER_POINT_RINGS: i32 = 6;

impl Sim {
    /// A player's population: (used by its units, space of its complete buildings).
    pub fn population(&self, player: PlayerId) -> (u32, u32) {
        let (mut used, mut space) = (0, 0);
        for u in self.units.iter().filter(|u| u.owner == Some(player)) {
            let t = self.type_of(u);
            used += u32::from(t.pop_cost);
            if u.is_complete() {
                space += u32::from(t.pop_space);
            }
            // Units inside a building still take their room.
            used += u
                .garrisoned
                .iter()
                .map(|g| u32::from(self.type_of(g).pop_cost))
                .sum::<u32>();
        }
        // Technologies and bonuses can add room (slot 32).
        let extra = u32::try_from(self.slot(player, 32).raw() >> 16).unwrap_or(0);
        (used, (space + extra).min(MAX_POPULATION))
    }

    /// Population already promised to units in production: the head of each
    /// queue that has started (its progress is above zero). Items still waiting
    /// do not count, so a halted item reserves nothing (`U-POP-1`).
    fn admitted_population(&self, player: PlayerId) -> u32 {
        self.units
            .iter()
            .filter(|b| b.owner == Some(player) && b.progress > Fixed::ZERO)
            .filter_map(|b| match b.queue.first() {
                Some(Production::Unit(t)) => {
                    Some(u32::from(self.unit_type(Some(player), *t).pop_cost))
                }
                _ => None,
            })
            .sum()
    }

    /// Applies a train command: pays and queues the unit type.
    pub(crate) fn enqueue(&mut self, player: PlayerId, building: UnitId, unit_type: UnitTypeId) {
        let Some(i) = self.owned(player, building) else {
            return;
        };
        let b = &self.units[i];
        let trains = self.type_of(b).train_ids.contains(&unit_type);
        // An upgraded unit's button trains what it has become.
        let unit_type = self.current_form(player, unit_type);
        if !trains || !b.is_complete() || b.queue.len() >= MAX_QUEUE {
            self.rejections.push(Rejected {
                player,
                reason: Rejection::CannotTrain,
            });
            return;
        }
        if !self.is_available(player, unit_type) {
            self.rejections.push(Rejected {
                player,
                reason: Rejection::NotAvailable,
            });
            return;
        }
        if !self.meets_requirements(player, unit_type) {
            self.rejections.push(Rejected {
                player,
                reason: Rejection::NotResearched,
            });
            return;
        }
        if !self.pay(
            player,
            self.unit_type(Some(player), unit_type).cost.as_array(),
        ) {
            self.rejections.push(Rejected {
                player,
                reason: Rejection::CannotAfford,
            });
            return;
        }
        self.units[i].queue.push(Production::Unit(unit_type));
    }

    /// Applies a cancel command: drops the queued item at `index` and gives
    /// back its whole price (`U-PROD-5`). Later items move up; when the one in
    /// progress goes, the next starts from zero. A bad building or index is ignored.
    pub(crate) fn cancel_production(&mut self, player: PlayerId, building: UnitId, index: usize) {
        let Some(i) = self.owned(player, building) else {
            return;
        };
        if index >= self.units[i].queue.len() {
            return;
        }
        let refund = match self.units[i].queue.remove(index) {
            Production::Unit(t) => self.unit_type(Some(player), t).cost.as_array(),
            Production::Tech(t) => self.tech_price(player, t),
        };
        if index == 0 {
            self.units[i].progress = Fixed::ZERO;
        }
        for (have, back) in self.stockpiles[usize::from(player.0)]
            .iter_mut()
            .zip(refund)
        {
            *have += back;
        }
    }

    /// One tick of training in building `i`, whose queue is not empty.
    pub(crate) fn produce(&mut self, i: usize) {
        let unit_type = match self.units[i].queue[0] {
            Production::Unit(t) => t,
            Production::Tech(t) => {
                self.research(i, t);
                return;
            }
        };
        let building = &self.type_of(&self.units[i]).name;
        let t = self.unit_type(self.units[i].owner, unit_type);
        let needed = t.create_time_at(building).expect("validated create_time");
        let pop_cost = t.pop_cost;
        let owner = self.units[i]
            .owner
            .expect("buildings that train have an owner");
        let (used, space) = self.population(owner);
        let full = used + u32::from(pop_cost) > space;
        if self.units[i].progress == Fixed::ZERO
            && used + self.admitted_population(owner) + u32::from(pop_cost) > space
        {
            // No room for the next unit: it is paid for but halted until there is
            // room. Each start counts the units admitted before it (`U-POP-1`).
            self.tell_population_full(owner, space);
            return;
        }
        if self.units[i].progress < needed {
            let ticks = Fixed::from_int(i32::try_from(TICKS_PER_SECOND).expect("small constant"));
            let rate = self.type_of(&self.units[i]).work_rate;
            self.units[i].progress += rate / ticks;
        }
        if self.units[i].progress < needed {
            return;
        }

        if full {
            self.tell_population_full(owner, space);
            return;
        }
        let Some(tile) = self.free_tile_around(i, self.unit_type(Some(owner), unit_type).naval)
        else {
            return;
        };
        self.units[i].queue.remove(0);
        self.units[i].progress = Fixed::ZERO;
        let point = self.units[i].gather_point;
        let new = self.spawn(Some(owner), unit_type, tile.center());
        // To the building's gather point, as AoK sends a new unit (`00546cc0`):
        // into an own building there that holds it, else to the point.
        let house = point.and_then(|p| {
            let tile = p.tile();
            self.units.iter().find(|b| {
                b.owner == Some(owner)
                    && b.is_complete()
                    && self.type_of(b).footprint.is_some_and(|size| {
                        crate::grid::footprint_tiles(b.pos.tile(), size).any(|t| t == tile)
                    })
                    && self
                        .type_of(b)
                        .garrison
                        .as_ref()
                        .is_some_and(|g| g.takes(unit_type))
            })
        });
        let new_id = self.units[new].id;
        if let Some(house) = house.map(|b| b.id) {
            self.order_garrison(owner, &[new_id], house);
        } else if point.is_some_and(|p| self.work_at_gather_point(new, p)) {
        } else if let Some(point) = point
            && let Some(path) = self.path_to_gather_point(new, tile.center(), point)
            && !path.is_empty()
        {
            self.units[new].path = path;
            self.units[new].task = crate::unit::Task::Move;
        }
    }

    /// Puts the new unit `i` to work on what its gather point was set on, as
    /// AoK gives a new unit an order on that object (`00546cc0`): a resource
    /// it can gather, or an own foundation it can build. The point of an object
    /// is the object's own position. Returns whether there was such work.
    fn work_at_gather_point(&mut self, i: usize, point: Phys2) -> bool {
        let unit = &self.units[i];
        let (owner, id, me) = (unit.owner, unit.id, self.type_of(unit));
        let Some(owner) = owner else {
            return false;
        };
        let Some(target) = self.units.iter().find(|t| {
            let kind = self.type_of(t);
            let own = t.owner == Some(owner);
            t.pos == point
                && if t.is_complete() {
                    (own || t.owner.is_none())
                        && kind.animal.is_none()
                        && kind.supply.is_some_and(|s| {
                            me.gatherer
                                .as_ref()
                                .is_some_and(|g| g.rate(s.kind).is_some())
                        })
                } else {
                    own && !me.builds.is_empty()
                }
        }) else {
            return false;
        };
        let (target, built) = (target.id, target.is_complete());
        if built {
            self.start_gather(i, target);
        } else {
            self.order_help_build(owner, &[id], target);
        }
        true
    }

    /// The way for the new unit `i` from `from` to a gather point. A point on a
    /// tree, a building or a wall cannot be entered, so the unit walks to the
    /// nearest tile it can reach instead of staying where it appeared
    /// (stand-in, `U-PROD-4`).
    fn path_to_gather_point(&self, i: usize, from: Phys2, point: Phys2) -> Option<Vec<Phys2>> {
        let grid = self.grid_of(i);
        if let Some(path) = crate::pathfinding::find_path(&grid, from, point) {
            return Some(path);
        }
        let centre = point.tile();
        (1..=GATHER_POINT_RINGS)
            .flat_map(|r| {
                let ring = (-r..=r).flat_map(move |se| (-r..=r).map(move |ne| (ne, se)));
                ring.filter(move |&(ne, se)| ne.abs() == r || se.abs() == r)
            })
            .map(|(ne, se)| Tile::new(centre.ne + ne, centre.se + se))
            .filter(|&t| grid.cost(t).is_some())
            .find_map(|t| crate::pathfinding::find_path(&grid, from, t.center()))
    }

    /// Tells the player once a second that there is no room, as The Age of Kings
    /// does (`U-POP-1`).
    fn tell_population_full(&mut self, owner: PlayerId, space: u32) {
        if self.tick().is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            let reason = if space >= MAX_POPULATION {
                Rejection::PopulationLimit
            } else {
                Rejection::NeedHouses
            };
            self.rejections.push(Rejected {
                player: owner,
                reason,
            });
        }
    }

    /// The first free, passable tile in the rings around unit `i`'s footprint.
    /// Stand-in, see U-PROD-4 in `docs/de-unknowns.md`.
    pub(crate) fn free_tile_around(&self, i: usize, naval: bool) -> Option<Tile> {
        let anchor = self.units[i].pos.tile();
        let size = i32::from(self.type_of(&self.units[i]).footprint.unwrap_or(1));
        let grid = self.grid_for(naval);
        let occupied = |t: Tile| self.units.iter().any(|u| u.pos.tile() == t);
        (1..=SPAWN_RINGS).find_map(|r| {
            let (lo_ne, lo_se) = (anchor.ne - r, anchor.se - r);
            let (hi_ne, hi_se) = (anchor.ne + size - 1 + r, anchor.se + size - 1 + r);
            (lo_se..=hi_se)
                .flat_map(|se| (lo_ne..=hi_ne).map(move |ne| Tile::new(ne, se)))
                .filter(|t| t.ne == lo_ne || t.ne == hi_ne || t.se == lo_se || t.se == hi_se)
                .find(|&t| grid.cost(t).is_some() && !occupied(t))
        })
    }
}

#[cfg(test)]
mod tests {
    use oar_core::{Fixed, Phys2, Tile};
    use oar_data::{CivId, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, Rejected, Rejection};
    use crate::map::Map;
    use crate::sim::tests::data;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Production, UnitId};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const TREE: UnitTypeId = UnitTypeId(3);
    const TOWN_CENTER: UnitTypeId = UnitTypeId(7);
    const P0: PlayerId = PlayerId(0);
    const TC: UnitId = UnitId(0);
    const WATER: TerrainId = TerrainId(4);

    fn unit(owner: Option<PlayerId>, unit_type: UnitTypeId, ne: i32, se: i32) -> StartUnit {
        StartUnit {
            owner,
            unit_type,
            pos: Tile::new(ne, se).center(),
        }
    }

    /// 16×16 grass; unit 0 is a town centre covering (4..8, 4..8).
    fn sim_with(map: Map, mut others: Vec<StartUnit>) -> Sim {
        let mut units = vec![unit(Some(P0), TOWN_CENTER, 4, 4)];
        units.append(&mut others);
        let setup = GameSetup {
            seed: 9,
            players: 1,
            resources: [500; 4],
            civs: vec![CivId(0); 1],
            map,
            units,
        };
        Sim::new(data(), &setup).unwrap()
    }

    fn grass() -> Map {
        Map::new(16, 16, TerrainId(0))
    }

    fn train(sim: &Sim, building: UnitId, unit_type: UnitTypeId) -> Command {
        Command {
            tick: sim.tick(),
            player: P0,
            payload: CommandPayload::Train {
                building,
                unit_type,
            },
        }
    }

    /// Steps until a unit appears; returns the number of steps.
    fn ticks_to_next_unit(sim: &mut Sim, limit: u32) -> u32 {
        let before = sim.units().len();
        for n in 1..=limit {
            sim.step(&[]).unwrap();
            if sim.units().len() > before {
                return n;
            }
        }
        panic!("no unit after {limit} ticks");
    }

    fn is_next_to_town_centre(p: Phys2) -> bool {
        let t = p.tile();
        (3..=8).contains(&t.ne)
            && (3..=8).contains(&t.se)
            && !((4..8).contains(&t.ne) && (4..8).contains(&t.se))
    }

    #[test]
    fn training_pays_and_queues() {
        let mut sim = sim_with(grass(), vec![]);
        sim.step(&[train(&sim, TC, VILLAGER)]).unwrap();
        assert!(sim.rejections().is_empty(), "{:?}", sim.rejections());
        assert_eq!(sim.stockpile(P0), [450, 500, 500, 500]);
        assert_eq!(sim.unit(TC).unwrap().queue(), [Production::Unit(VILLAGER)]);
    }

    #[test]
    fn a_villager_appears_next_to_the_town_centre_after_its_create_time() {
        let mut sim = sim_with(grass(), vec![]);
        sim.step(&[train(&sim, TC, VILLAGER)]).unwrap();
        // Villager create_time 25 s at 20 ticks per second.
        let ticks = ticks_to_next_unit(&mut sim, 600);
        assert!(ticks.abs_diff(500) <= 1, "{ticks}");
        let villager = sim.unit(UnitId(1)).expect("the next ID");
        assert_eq!((villager.unit_type, villager.owner), (VILLAGER, Some(P0)));
        assert!(
            is_next_to_town_centre(villager.pos),
            "{:?}",
            villager.pos.tile()
        );
        assert!(sim.unit(TC).unwrap().queue().is_empty());
        assert_eq!(sim.population(P0), (1, 5));
    }

    #[test]
    fn a_villager_sent_to_a_gather_point_on_a_tree_chops_it() {
        // The player set the gather point on a tree: its tile cannot be
        // entered, and the new villager used to stand where it appeared.
        let tree = Tile::new(12, 5);
        let mut sim = sim_with(grass(), vec![unit(None, TREE, tree.ne, tree.se)]);
        let set = Command {
            tick: sim.tick(),
            player: P0,
            payload: CommandPayload::SetGatherPoint {
                buildings: vec![TC],
                at: tree.center(),
            },
        };
        sim.step(&[set, train(&sim, TC, VILLAGER)]).unwrap();
        ticks_to_next_unit(&mut sim, 600);
        let id = sim.units().last().unwrap().id;
        for _ in 0..400 {
            sim.step(&[]).unwrap();
        }
        let at = sim.unit(id).unwrap().pos;
        assert!(
            (at - tree.center()).length() < Fixed::from_int(3),
            "the villager stayed at {:?}",
            at.tile()
        );
        assert!(
            matches!(
                sim.unit(id).unwrap().task(),
                crate::unit::Task::Gather { .. } | crate::unit::Task::Deliver { .. }
            ),
            "{:?}",
            sim.unit(id).unwrap().task()
        );
    }

    #[test]
    fn a_building_with_its_own_train_time_uses_it() {
        // DE gives each train location its own time: here 10 s at the town centre.
        let text = include_str!("../../../assets/sandbox.ron").replace(
            "cost: (food: 50), create_time: 25, pop_cost: 1,",
            "cost: (food: 50), create_time: 25, train_times: [(building: \"town_center\", time: 10.0)], pop_cost: 1,",
        );
        let data = std::sync::Arc::new(oar_data::GameData::from_ron(&text).unwrap());
        let setup = GameSetup {
            seed: 9,
            players: 1,
            resources: [500; 4],
            civs: vec![CivId(0); 1],
            map: grass(),
            units: vec![unit(Some(P0), TOWN_CENTER, 4, 4)],
        };
        let mut sim = Sim::new(data, &setup).unwrap();
        sim.step(&[train(&sim, TC, VILLAGER)]).unwrap();
        let ticks = ticks_to_next_unit(&mut sim, 600);
        assert!(ticks.abs_diff(200) <= 1, "{ticks}");
    }

    #[test]
    fn a_queue_trains_one_after_another() {
        let mut sim = sim_with(grass(), vec![]);
        sim.step(&[train(&sim, TC, VILLAGER), train(&sim, TC, VILLAGER)])
            .unwrap();
        assert_eq!(sim.stockpile(P0)[0], 400);
        let first = ticks_to_next_unit(&mut sim, 600);
        let second = ticks_to_next_unit(&mut sim, 600);
        assert!(
            first.abs_diff(500) <= 1 && second.abs_diff(500) <= 1,
            "{first}, {second}"
        );
        assert_ne!(
            sim.unit(UnitId(1)).unwrap().pos,
            sim.unit(UnitId(2)).unwrap().pos
        );
    }

    #[test]
    fn a_unit_waits_without_room_and_starts_when_room_appears() {
        // Room for 5, 3 villagers alive: two more fit, the third waits.
        let villagers = (0..3)
            .map(|i| unit(Some(P0), VILLAGER, 10, 2 + i))
            .collect();
        let mut sim = sim_with(grass(), villagers);
        let food = sim.stockpile(P0)[0];
        sim.step(&[
            train(&sim, TC, VILLAGER),
            train(&sim, TC, VILLAGER),
            train(&sim, TC, VILLAGER),
        ])
        .unwrap();
        assert_eq!(sim.stockpile(P0)[0], food - 150, "all three paid");
        let mut told = false;
        for _ in 0..1200 {
            sim.step(&[]).unwrap();
            told |= sim.rejections().contains(&Rejected {
                player: P0,
                reason: Rejection::NeedHouses,
            });
        }
        assert!(told);
        assert_eq!(sim.unit(TC).unwrap().queue().len(), 1, "third is halted");
        assert_eq!(sim.unit(TC).unwrap().progress, Fixed::ZERO);
        // A villager dies: room, and the third starts.
        sim.units.retain(|u| u.id != UnitId(1));
        for _ in 0..600 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.unit(TC).unwrap().queue().is_empty());
    }

    #[test]
    fn units_appear_only_on_free_passable_tiles() {
        // Ring around the town centre: water at (3, 3), (8, 8) free, trees elsewhere.
        let mut map = grass();
        map.set(Tile::new(3, 3), WATER);
        let mut trees = Vec::new();
        for ne in 3..=8 {
            for se in 3..=8 {
                let t = Tile { ne, se };
                let ring = !((4..8).contains(&ne) && (4..8).contains(&se));
                if ring && t != Tile::new(3, 3) && t != Tile::new(8, 8) {
                    trees.push(unit(None, TREE, ne, se));
                }
            }
        }
        let mut sim = sim_with(map, trees);
        let id = UnitId(u32::try_from(sim.units().len()).unwrap());
        sim.step(&[train(&sim, TC, VILLAGER)]).unwrap();
        ticks_to_next_unit(&mut sim, 600);
        assert_eq!(sim.unit(id).unwrap().pos.tile(), Tile::new(8, 8));
    }

    #[test]
    fn invalid_training_is_rejected_without_cost() {
        let mut sim = sim_with(grass(), vec![unit(None, TREE, 12, 12)]);
        let cases = [
            (train(&sim, TC, MILITIA), Rejection::CannotTrain),
            (
                train(&sim, UnitId(1), VILLAGER),
                Rejection::NotOwner(UnitId(1)),
            ),
            (
                train(&sim, UnitId(9), VILLAGER),
                Rejection::UnknownUnit(UnitId(9)),
            ),
        ];
        for (mut order, reason) in cases {
            order.tick = sim.tick();
            sim.step(&[order]).unwrap();
            assert_eq!(sim.rejections(), [Rejected { player: P0, reason }]);
        }
        assert_eq!(sim.stockpile(P0), [500; 4]);
    }

    #[test]
    fn queues_hold_fifteen() {
        // Three town centres: room for 15.
        let others = vec![
            unit(Some(P0), TOWN_CENTER, 10, 4),
            unit(Some(P0), TOWN_CENTER, 4, 10),
        ];
        let mut sim = sim_with(grass(), others);
        sim.stockpiles[0] = [5000; 4];
        let orders: Vec<Command> = (0..16).map(|_| train(&sim, TC, VILLAGER)).collect();
        sim.step(&orders).unwrap();
        assert_eq!(sim.unit(TC).unwrap().queue().len(), 15);
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotTrain
            }]
        );
        assert_eq!(sim.stockpile(P0)[0], 5000 - 15 * 50);
    }

    #[test]
    fn unaffordable_training_is_rejected() {
        let mut sim = sim_with(grass(), vec![]);
        sim.stockpiles[0] = [49, 500, 500, 500];
        sim.step(&[train(&sim, TC, VILLAGER)]).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotAfford
            }]
        );
        assert!(sim.unit(TC).unwrap().queue().is_empty());
    }

    #[test]
    fn foundations_cannot_train() {
        let mut sim = sim_with(grass(), vec![unit(Some(P0), VILLAGER, 12, 1)]);
        let build = Command {
            tick: 0,
            player: P0,
            payload: CommandPayload::Build {
                units: vec![UnitId(1)],
                unit_type: TOWN_CENTER,
                at: Tile::new(11, 11),
            },
        };
        sim.step(&[build]).unwrap();
        sim.step(&[train(&sim, UnitId(2), VILLAGER)]).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotTrain
            }]
        );
        assert_eq!(
            sim.population(P0),
            (1, 5),
            "a foundation gives no population space"
        );
    }

    #[test]
    fn training_changes_checksums() {
        let (mut a, mut b) = (sim_with(grass(), vec![]), sim_with(grass(), vec![]));
        assert_ne!(
            a.step(&[train(&a, TC, VILLAGER)]).unwrap(),
            b.step(&[]).unwrap()
        );
    }
}
