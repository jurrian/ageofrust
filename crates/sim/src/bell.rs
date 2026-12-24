//! The Town Center's bell and "Back to work", as The Age of Kings rings them
//! (`005a38c0`, `005a3c10`, `005a3e70` of its executable).
//!
//! A villager that goes into a Town Center, tower or Castle remembers what it
//! was doing ([`Work`]) until it is given another order or is unloaded. A
//! civilian that walks away from a blow keeps it the same way (`flee.rs`).

use oar_data::UnitType;

use crate::command::{PlayerId, Rejection};
use crate::sim::Sim;
use crate::unit::{Task, UnitId, Work};

/// The bell reaches this many tiles around its Town Center, and calls a
/// villager into a building no further away than that.
const REACH: i32 = 25;
/// The squared distance the nearest villagers are placed within first; each
/// further round reaches this much further.
const ROUND: i32 = 5;
/// AoK's unit classes of villagers and of towers.
const VILLAGER_CLASS: i16 = 4;
const TOWER_CLASS: i16 = 52;

fn is_villager(t: &UnitType) -> bool {
    // The sandbox's data has no classes: there a villager is who builds.
    t.class == VILLAGER_CLASS || (t.class < 0 && !t.builds.is_empty())
}

/// Where a building belongs among those the bell calls into, Town Centers
/// first; `None` for the others.
fn shelter_rank(t: &UnitType) -> Option<u8> {
    match t.name.as_str() {
        "town_center" => Some(0),
        "castle" => Some(2),
        _ => (t.class == TOWER_CLASS).then_some(1),
    }
}

impl Sim {
    /// Whether "Back to work" applies to `building`: a Town Center, tower or
    /// Castle with villagers inside.
    pub fn can_send_back_to_work(&self, building: UnitId) -> bool {
        self.unit(building).is_some_and(|b| {
            shelter_rank(self.type_of(b)).is_some()
                && b.garrisoned().iter().any(|u| is_villager(self.type_of(u)))
        })
    }

    /// The tile of the middle of the unit at index `i`, as AoK measures.
    fn middle(&self, i: usize) -> (i32, i32) {
        let tile = self.units[i].pos.tile();
        let half = i32::from(self.type_of(&self.units[i]).footprint.unwrap_or(0) / 2);
        (tile.ne + half, tile.se + half)
    }

    /// Whether the unit at `i` is within the bell's square around `centre`.
    fn in_reach(&self, i: usize, centre: (i32, i32)) -> bool {
        let (ne, se) = self.middle(i);
        (ne - centre.0).abs() <= REACH && (se - centre.1).abs() <= REACH
    }

    /// The finished Town Centers, towers and Castles of `player` around
    /// `centre`, in that order.
    fn shelters(&self, player: PlayerId, centre: (i32, i32)) -> Vec<usize> {
        let mut found: Vec<(u8, usize)> = (0..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                u.owner == Some(player) && u.is_complete() && self.in_reach(i, centre)
            })
            .filter_map(|i| Some((shelter_rank(self.type_of(&self.units[i]))?, i)))
            .collect();
        found.sort();
        found.into_iter().map(|(_, i)| i).collect()
    }

    /// Notes what the unit at `i` was doing, unless it already remembers.
    pub(crate) fn remember_work(&mut self, i: usize) {
        if self.units[i].work.is_some() {
            return;
        }
        let target = match self.units[i].task {
            Task::Gather { site } | Task::Deliver { site, .. } | Task::Build { site } => Some(site),
            Task::Repair { target } | Task::Attack { target } | Task::Trade { target } => {
                Some(target)
            }
            _ => None,
        };
        let at = target.and_then(|t| self.unit(t)).map(|t| t.pos);
        self.units[i].work = Some(Work {
            target,
            pos: at.unwrap_or(self.units[i].pos),
        });
    }

    /// An order to go into the building at `b`: a villager going into a Town
    /// Center, tower or Castle remembers its work, any other unit forgets it.
    pub(crate) fn garrison_memory(&mut self, i: usize, b: usize) {
        if is_villager(self.type_of(&self.units[i]))
            && shelter_rank(self.type_of(&self.units[b])).is_some()
        {
            self.remember_work(i);
        } else {
            self.units[i].work = None;
        }
    }

    /// Rings (`ring`) or calls off the bell of the Town Center `building`.
    pub(crate) fn order_bell(&mut self, player: PlayerId, building: UnitId, ring: bool) {
        let Some(b) = self.owned(player, building) else {
            return;
        };
        if !self.units[b].is_complete() || self.type_of(&self.units[b]).name != "town_center" {
            self.reject(player, Rejection::CannotGarrison(building));
            return;
        }
        let centre = self.middle(b);
        let shelters = self.shelters(player, centre);
        for &s in &shelters {
            self.units[s].bell = ring;
        }
        if ring {
            self.call_in(player, centre, &shelters);
        } else {
            let ids: Vec<UnitId> = shelters.iter().map(|&s| self.units[s].id).collect();
            for id in ids {
                // Letting units out moves the others in the list.
                if let Some(s) = self.index_of(id) {
                    self.eject(s, |u| u.work.is_some());
                }
            }
            let back: Vec<UnitId> = (0..self.units.len())
                .filter(|&i| {
                    let u = &self.units[i];
                    u.owner == Some(player) && u.work.is_some() && self.in_reach(i, centre)
                })
                .map(|i| self.units[i].id)
                .collect();
            for id in back {
                self.resume_work(player, id);
            }
        }
    }

    /// Sends the villagers around `centre` into `shelters`: the nearest get
    /// the room first, each going to the nearest building that still has some.
    fn call_in(&mut self, player: PlayerId, centre: (i32, i32), shelters: &[usize]) {
        let mut waiting: Vec<(usize, Option<(usize, i32)>)> = (0..self.units.len())
            .filter(|&i| {
                let u = &self.units[i];
                u.owner == Some(player)
                    && is_villager(self.type_of(u))
                    && self.type_of(u).speed.is_some()
                    && self.in_reach(i, centre)
            })
            .map(|i| (i, None))
            .collect();
        let mut room: Vec<usize> = shelters
            .iter()
            .map(|&s| {
                let u = &self.units[s];
                self.type_of(u).garrison.as_ref().map_or(0, |g| {
                    usize::from(g.capacity).saturating_sub(u.garrisoned.len())
                })
            })
            .collect();
        for round in 1..=REACH * REACH / ROUND {
            if waiting.is_empty() {
                break;
            }
            waiting.retain_mut(|(i, best)| {
                let i = *i;
                if best.is_none_or(|(k, _)| room[k] == 0) {
                    let (ne, se) = self.middle(i);
                    let unit_type = self.units[i].unit_type;
                    *best = (0..shelters.len())
                        .filter(|&k| {
                            room[k] > 0
                                && self
                                    .type_of(&self.units[shelters[k]])
                                    .garrison
                                    .as_ref()
                                    .is_some_and(|g| g.takes(unit_type))
                        })
                        .map(|k| {
                            let (bne, bse) = self.middle(shelters[k]);
                            (k, (bne - ne).pow(2) + (bse - se).pow(2))
                        })
                        // The first of equally near buildings.
                        .min_by_key(|&(_, d)| d);
                }
                match *best {
                    Some((k, d)) if d <= round * ROUND => {
                        room[k] -= 1;
                        self.send_in(i, shelters[k]);
                        false
                    }
                    Some((_, d)) => d <= REACH * REACH,
                    None => false,
                }
            });
        }
    }

    /// Has the villager at `i` remember its work and walk into the building
    /// at `b`.
    fn send_in(&mut self, i: usize, b: usize) {
        self.remember_work(i);
        let building = self.units[b].id;
        let path = self.path_next_to_unit(self.units[i].pos, building, i);
        let unit = &mut self.units[i];
        unit.auto_target = false;
        unit.home = None;
        unit.task = match path {
            Some(_) => Task::Garrison { building },
            None => Task::Idle,
        };
        unit.path = path.unwrap_or_default();
    }

    /// The villagers inside `building` come out and take up their work.
    pub(crate) fn order_back_to_work(&mut self, player: PlayerId, building: UnitId) {
        let Some(b) = self.owned(player, building) else {
            return;
        };
        if self.type_of(&self.units[b]).garrison.is_none() {
            self.reject(player, Rejection::CannotGarrison(building));
            return;
        }
        let villagers: Vec<UnitId> = self.units[b]
            .garrisoned
            .iter()
            .filter(|u| is_villager(self.type_of(u)))
            .map(|u| u.id)
            .collect();
        self.eject(b, |u| villagers.contains(&u.id));
        for id in villagers {
            self.resume_work(player, id);
        }
    }

    /// Orders the unit `id` back to what it remembers, as a right click on it
    /// would; with nothing left there, to where it was.
    pub(crate) fn resume_work(&mut self, player: PlayerId, id: UnitId) {
        // Still inside (there was no room around): it keeps what it knows.
        let Some(i) = self.index_of(id) else {
            return;
        };
        let Some(work) = self.units[i].work.take() else {
            return;
        };
        self.units[i].task = Task::Idle;
        self.units[i].path.clear();
        if let Some(target) = work.target
            && let Some(j) = self.index_of(target)
        {
            let (me, t) = (self.type_of(&self.units[i]), &self.units[j]);
            let target_type = self.type_of(t);
            let own = t.owner == Some(player);
            let builder = !me.builds.is_empty();
            let gathers = (own || t.owner.is_none())
                && t.is_complete()
                && target_type.animal.is_none()
                && target_type.supply.is_some_and(|s| {
                    me.gatherer
                        .as_ref()
                        .is_some_and(|g| g.rate(s.kind).is_some())
                });
            let hunts = (own || t.owner.is_none())
                && target_type.animal.is_some()
                && me.gatherer.as_ref().is_some_and(|g| g.hunt.is_some());
            if me
                .trader
                .as_ref()
                .is_some_and(|r| r.between == target_type.name)
            {
                // Its round goes on where it was (its home is kept), whether
                // it was on its way out or back.
                self.units[i].task = Task::Trade { target };
                return;
            } else if own && !t.is_complete() && builder {
                return self.order_help_build(player, &[id], target);
            } else if gathers {
                return self.start_gather(i, target);
            } else if own && builder && t.hp < target_type.hp {
                return self.order_repair(player, &[id], target);
            } else if hunts || t.owner.is_some_and(|o| o != player) {
                return self.order_attack(player, &[id], target);
            }
        }
        self.order_move(&[i], work.pos);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, Rejection};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Task, UnitId};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const TREE: UnitTypeId = UnitTypeId(3);
    const TOWN_CENTER: UnitTypeId = UnitTypeId(7);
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

    /// Unit 0: P0's Town Center at (8, 8), holding `room`; then `units`.
    fn sim(room: u8, units: &[StartUnit]) -> Sim {
        let text = include_str!("../../../assets/sandbox.ron").replace(
            "cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8,",
            &format!("cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8, garrison: (capacity: {room}, accepts: [\"villager\", \"militia\"]),"),
        );
        let data = Arc::new(GameData::from_ron(&text).unwrap());
        assert!(data.unit_type(TOWN_CENTER).garrison.is_some());
        assert_eq!(data.unit_type(TREE).name, "tree");
        let mut all = vec![unit(Some(P0), TOWN_CENTER, 8, 8)];
        all.extend_from_slice(units);
        Sim::new(
            data,
            &GameSetup {
                seed: 1,
                players: 2,
                resources: [500; 4],
                civs: vec![CivId(0); 2],
                map: Map::new(64, 64, TerrainId(0)),
                units: all,
            },
        )
        .unwrap()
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

    fn run(sim: &mut Sim, ticks: u32) {
        for _ in 0..ticks {
            sim.step(&[]).unwrap();
        }
    }

    fn ring(sim: &mut Sim, ring: bool) {
        order(sim, P0, CommandPayload::TownBell { building: TC, ring });
    }

    fn inside(sim: &Sim) -> Vec<u32> {
        sim.unit(TC)
            .unwrap()
            .garrisoned()
            .iter()
            .map(|u| u.id.0)
            .collect()
    }

    fn task(sim: &Sim, id: u32) -> Task {
        sim.unit(UnitId(id)).expect("in the world").task()
    }

    fn gather(sim: &mut Sim, unit: u32, site: u32) {
        order(
            sim,
            P0,
            CommandPayload::Gather {
                units: vec![UnitId(unit)],
                target: UnitId(site),
            },
        );
    }

    #[test]
    fn the_bell_sends_villagers_in_and_back_to_the_work_they_left() {
        // 1: a gatherer, 2: its tree, 3: an idle villager, 4: a militia.
        let mut sim = sim(
            5,
            &[
                unit(Some(P0), VILLAGER, 5, 8),
                unit(None, TREE, 3, 8),
                unit(Some(P0), VILLAGER, 8, 4),
                unit(Some(P0), MILITIA, 8, 14),
            ],
        );
        gather(&mut sim, 1, 2);
        run(&mut sim, 100);
        let stood = sim.unit(UnitId(3)).unwrap().pos;
        ring(&mut sim, true);
        assert!(sim.unit(TC).unwrap().bell_rung());
        assert_eq!(task(&sim, 4), Task::Idle, "soldiers do not heed the bell");
        run(&mut sim, 400);
        assert_eq!(inside(&sim), [1, 3]);
        ring(&mut sim, false);
        assert!(!sim.unit(TC).unwrap().bell_rung());
        assert!(inside(&sim).is_empty());
        assert_eq!(task(&sim, 1), Task::Gather { site: UnitId(2) });
        run(&mut sim, 400);
        assert_eq!(
            sim.unit(UnitId(3)).unwrap().pos,
            stood,
            "back where it stood"
        );
    }

    #[test]
    fn the_nearest_villagers_get_the_room_and_those_far_off_stay() {
        // 1: far (within 25), 2 and 3: near, 4: more than 25 tiles away.
        let mut sim = sim(
            2,
            &[
                unit(Some(P0), VILLAGER, 25, 10),
                unit(Some(P0), VILLAGER, 6, 10),
                unit(Some(P0), VILLAGER, 10, 6),
                unit(Some(P0), VILLAGER, 36, 10),
            ],
        );
        ring(&mut sim, true);
        assert!(matches!(task(&sim, 2), Task::Garrison { building: TC }));
        assert!(matches!(task(&sim, 3), Task::Garrison { building: TC }));
        assert_eq!(task(&sim, 1), Task::Idle, "no room left");
        assert_eq!(task(&sim, 4), Task::Idle, "out of the bell's reach");
        // Calling it off stops those still walking.
        ring(&mut sim, false);
        assert!(!matches!(task(&sim, 2), Task::Garrison { .. }));
    }

    #[test]
    fn a_new_order_or_an_unload_forgets_the_work() {
        let mut sim = sim(
            5,
            &[
                unit(Some(P0), VILLAGER, 5, 8),
                unit(None, TREE, 3, 8),
                unit(Some(P0), VILLAGER, 8, 4),
            ],
        );
        gather(&mut sim, 1, 2);
        ring(&mut sim, true);
        // 3 is sent elsewhere on its way in.
        order(
            &mut sim,
            P0,
            CommandPayload::Move {
                units: vec![UnitId(3)],
                target: Tile::new(60, 4).center(),
            },
        );
        run(&mut sim, 400);
        order(&mut sim, P0, CommandPayload::Ungarrison { building: TC });
        ring(&mut sim, false);
        assert_eq!(task(&sim, 1), Task::Idle, "let out by hand");
        assert_eq!(task(&sim, 3), Task::Move, "still on its own errand");
    }

    #[test]
    fn back_to_work_empties_a_building_of_villagers_only() {
        let mut sim = sim(
            5,
            &[
                unit(Some(P0), VILLAGER, 5, 8),
                unit(None, TREE, 3, 8),
                unit(Some(P0), MILITIA, 8, 14),
            ],
        );
        gather(&mut sim, 1, 2);
        // Sent in by hand, the villager still remembers its tree.
        order(
            &mut sim,
            P0,
            CommandPayload::Garrison {
                units: vec![UnitId(1), UnitId(3)],
                building: TC,
            },
        );
        run(&mut sim, 400);
        assert_eq!(inside(&sim).len(), 2);
        order(&mut sim, P0, CommandPayload::BackToWork { building: TC });
        assert_eq!(inside(&sim), [3], "the soldier stays");
        assert_eq!(task(&sim, 1), Task::Gather { site: UnitId(2) });
    }

    #[test]
    fn only_an_own_town_center_has_a_bell() {
        let mut sim = sim(5, &[unit(Some(P0), VILLAGER, 5, 8)]);
        order(
            &mut sim,
            P1,
            CommandPayload::TownBell {
                building: TC,
                ring: true,
            },
        );
        assert_eq!(sim.rejections()[0].reason, Rejection::NotOwner(TC));
        order(
            &mut sim,
            P0,
            CommandPayload::TownBell {
                building: UnitId(1),
                ring: true,
            },
        );
        assert_eq!(
            sim.rejections()[0].reason,
            Rejection::CannotGarrison(UnitId(1))
        );
        assert_eq!(task(&sim, 1), Task::Idle);
    }

    #[test]
    fn a_save_keeps_the_bell_and_the_work() {
        let mut sim = sim(5, &[unit(Some(P0), VILLAGER, 5, 8), unit(None, TREE, 3, 8)]);
        gather(&mut sim, 1, 2);
        ring(&mut sim, true);
        run(&mut sim, 400);
        let mut back = Sim::from_save(sim.data.clone(), &sim.to_save()).unwrap();
        assert_eq!(back.checksum(), sim.checksum());
        assert!(back.unit(TC).unwrap().bell_rung());
        ring(&mut back, false);
        assert_eq!(task(&back, 1), Task::Gather { site: UnitId(2) });
    }
}
