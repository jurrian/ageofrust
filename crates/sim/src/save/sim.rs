//! Snapshot and restore of the simulation.
//!
//! Names stand in for IDs (unit types, techs, civs, terrains), so a save
//! survives content being reordered or added. Only what the checksum covers
//! plus the research order is stored; unit types are rebuilt from the
//! current data and the research order, caches stay empty.

use std::sync::Arc;

use oar_core::{Fixed, Phys2, Rng};
use oar_data::{GameData, ResourceKind, TerrainId};

use super::SaveError;
use super::schema::{
    MapSave, PlayerSave, ProductionSave, ShotPhaseSave, ShotSave, SimSave, TaskSave, UnitSave,
};
use crate::command::PlayerId;
use crate::computer::Computer;
use crate::map::Map;
use crate::shots::ShotPhase;
use crate::sim::{PlayerState, Sim};
use crate::unit::{Production, Task, Unit, UnitId, Work};

/// More shots than this cannot be in the air at once.
const MAX_SHOTS: usize = 100_000;
/// The longest flight a save may hold, in ticks.
const MAX_FLIGHT: u64 = 100_000;

fn invalid(what: impl Into<String>) -> SaveError {
    SaveError::Invalid(what.into())
}

fn unknown(kind: &'static str, name: &str) -> SaveError {
    SaveError::UnknownName {
        kind,
        name: name.to_string(),
    }
}

fn raw2(p: Phys2) -> [i64; 2] {
    [p.ne.raw(), p.se.raw()]
}

fn from_raw2(p: [i64; 2]) -> Phys2 {
    Phys2::new(Fixed::from_raw(p[0]), Fixed::from_raw(p[1]))
}

impl Sim {
    /// Everything about the game that a save must keep.
    ///
    /// Its `expect` calls cannot fail: a tile's terrain id is a `u16`, so
    /// fewer than 2^16 terrains are in use; a `ResourceKind` has four
    /// values; and a `PlayerId` is a `u8`.
    pub fn to_save(&self) -> SimSave {
        let data = &self.data;
        let players = self
            .players
            .iter()
            .map(|p| PlayerSave {
                civ: data.civ(p.civ).name.clone(),
                researched: p
                    .research_order
                    .iter()
                    .map(|&t| data.tech(t).name.clone())
                    .collect(),
                market: p
                    .market
                    .moved()
                    .then(|| (p.market.prices.map(Fixed::raw), p.market.net)),
                computer: p.computer.map(|c| (c.difficulty, c.bonus_at)),
            })
            .collect();

        let mut terrains: Vec<String> = Vec::new();
        let mut palette: Vec<Option<u16>> = vec![None; data.terrains.len()];
        let mut tiles = Vec::with_capacity(self.map.tiles().len());
        for &t in self.map.tiles() {
            let slot = &mut palette[usize::from(t.0)];
            let index = *slot.get_or_insert_with(|| {
                terrains.push(data.terrains[usize::from(t.0)].name.clone());
                u16::try_from(terrains.len() - 1).expect("fewer than 2^16 terrains")
            });
            tiles.push(index);
        }

        SimSave {
            tick: self.tick,
            rng: self.rng.state(),
            next_id: self.next_id,
            defeated: self.defeated.clone(),
            stockpiles: self.stockpiles.clone(),
            players,
            map: MapSave {
                width: self.map.width(),
                height: self.map.height(),
                terrains,
                tiles,
            },
            units: self.units.iter().map(|u| self.unit_save(u)).collect(),
            shots: self.shots.iter().map(|s| self.shot_save(s)).collect(),
        }
    }

    fn shot_save(&self, s: &crate::shots::Shot) -> ShotSave {
        ShotSave {
            shooter: s.shooter.0,
            target: s.target.0,
            owner: s.owner.map(|p| p.0),
            unit_type: self.data.unit_type(s.unit_type).name.clone(),
            hunting: s.hunting,
            extra: s.extra,
            missed: s.missed,
            phase: match s.phase {
                ShotPhase::Waiting { launch_at } => ShotPhaseSave::Waiting { launch_at },
                ShotPhase::Flying {
                    from,
                    aim,
                    launched,
                    arrives,
                } => ShotPhaseSave::Flying {
                    from: raw2(from),
                    aim: raw2(aim),
                    launched,
                    arrives,
                },
            },
        }
    }

    fn unit_save(&self, u: &Unit) -> UnitSave {
        let data = &self.data;
        let id = |u: UnitId| u.0;
        UnitSave {
            id: u.id.0,
            owner: u.owner.map(|p| p.0),
            unit_type: data.unit_type(u.unit_type).name.clone(),
            pos: raw2(u.pos),
            hp: u.hp,
            supply_left: u.supply_left,
            carrying: u.carrying.map(|(k, a)| {
                (
                    u8::try_from(k.index()).expect("four resource kinds"),
                    a.raw(),
                )
            }),
            cooldown: u.cooldown,
            swing: u.swing,
            stroke: u.stroke,
            construction: u.construction.map(Fixed::raw),
            task: match u.task {
                Task::Idle => TaskSave::Idle,
                Task::Move => TaskSave::Move,
                Task::Gather { site } => TaskSave::Gather { site: id(site) },
                Task::Deliver { site, dropsite } => TaskSave::Deliver {
                    site: id(site),
                    dropsite: id(dropsite),
                },
                Task::Attack { target } => TaskSave::Attack { target: id(target) },
                Task::Build { site } => TaskSave::Build { site: id(site) },
                Task::Garrison { building } => TaskSave::Garrison {
                    building: id(building),
                },
                Task::Convert {
                    target,
                    elapsed,
                    remaining,
                } => TaskSave::Convert {
                    target: id(target),
                    elapsed: elapsed.raw(),
                    remaining: remaining.raw(),
                },
                Task::Heal { target } => TaskSave::Heal { target: id(target) },
                Task::Repair { target } => TaskSave::Repair { target: id(target) },
                Task::Trade { target } => TaskSave::Trade { target: id(target) },
                Task::PickUp { relic } => TaskSave::PickUp { relic: id(relic) },
                Task::Deposit { building } => TaskSave::Deposit {
                    building: id(building),
                },
            },
            path: u.path.iter().map(|&p| raw2(p)).collect(),
            queue: u
                .queue
                .iter()
                .map(|p| match *p {
                    Production::Unit(t) => ProductionSave::Unit(data.unit_type(t).name.clone()),
                    Production::Tech(t) => ProductionSave::Tech(data.tech(t).name.clone()),
                })
                .collect(),
            progress: u.progress.raw(),
            decay: u.decay,
            faith: u.faith.raw(),
            heal_progress: u.heal_progress.raw(),
            trade_home: u.trade_home.map(|h| h.0),
            gather_point: u.gather_point.map(raw2),
            unpacked: u.unpacked,
            packing: u.packing,
            attacked: u.attacked.clone(),
            stance: u.stance,
            auto_target: u.auto_target,
            home: u.home.map(raw2),
            work: u.work.map(|w| (w.target.map(|t| t.0), raw2(w.pos))),
            bell: u.bell,
            garrisoned: u.garrisoned.iter().map(|g| self.unit_save(g)).collect(),
        }
    }

    /// Rebuilds a game from a snapshot, against the current game data.
    ///
    /// Every length and range is checked before anything sized by the file
    /// is allocated. Unit types are rebuilt from the data and the research
    /// order, so saved hp is capped at the type's current maximum.
    pub fn from_save(data: Arc<GameData>, save: &SimSave) -> Result<Sim, SaveError> {
        let count = save.players.len();
        if count > usize::from(u8::MAX) {
            return Err(invalid("too many players"));
        }
        if save.defeated.len() != count || save.stockpiles.len() != count {
            return Err(invalid(
                "defeated, stockpiles and players must have the same length",
            ));
        }
        let rng = Rng::from_state(save.rng).ok_or_else(|| invalid("the random state is zero"))?;

        let map = &save.map;
        let area = usize::from(map.width) * usize::from(map.height);
        if map.tiles.len() != area {
            return Err(invalid(format!(
                "the map is {}x{} but has {} tiles",
                map.width,
                map.height,
                map.tiles.len()
            )));
        }
        if map
            .tiles
            .iter()
            .any(|&t| usize::from(t) >= map.terrains.len())
        {
            return Err(invalid("a tile refers to a terrain beyond the palette"));
        }

        // Names.
        let palette: Vec<TerrainId> = map
            .terrains
            .iter()
            .map(|n| data.terrain_id(n).ok_or_else(|| unknown("terrain", n)))
            .collect::<Result<_, _>>()?;
        let tiles: Vec<TerrainId> = map.tiles.iter().map(|&t| palette[usize::from(t)]).collect();
        let sim_map = Map::from_tiles(map.width, map.height, tiles);

        let mut players = Vec::with_capacity(count);
        for p in &save.players {
            let civ = data
                .civ_id(&p.civ)
                .ok_or_else(|| unknown("civilization", &p.civ))?;
            let mut state = PlayerState::new(&data, civ);
            for name in &p.researched {
                let tech = data.tech_id(name).ok_or_else(|| unknown("tech", name))?;
                if state.researched[usize::from(tech.0)] {
                    return Err(invalid(format!("tech \"{name}\" is researched twice")));
                }
                // Units keep their saved hp, so the gains are ignored.
                state.apply_tech(&data, tech);
            }
            if let Some((prices, net)) = p.market {
                state.market.prices = prices.map(Fixed::from_raw);
                state.market.net = net;
            }
            state.computer = p.computer.map(|(difficulty, bonus_at)| Computer {
                difficulty,
                bonus_at,
            });
            players.push(state);
        }

        // Bound the raw values first: `Phys2::tile` panics beyond i32.
        let on_map = |p: [i64; 2]| {
            let inside =
                |raw: i64, size: u16| (0..i64::from(size)).contains(&(raw >> Fixed::FRAC_BITS));
            inside(p[0], sim_map.width()) && inside(p[1], sim_map.height())
        };
        let known = |id: u32| id < save.next_id;
        let mut units: Vec<Unit> = Vec::with_capacity(save.units.len());
        let mut last: Option<u32> = None;
        // Restores one unit, without what is inside it.
        let restore = |u: &UnitSave| -> Result<Unit, SaveError> {
            if !known(u.id) {
                return Err(invalid(format!("unit {} is not below next_id", u.id)));
            }
            if u.owner.is_some_and(|o| usize::from(o) >= count) {
                return Err(invalid(format!("unit {} has an unknown owner", u.id)));
            }
            if u.hp == 0 {
                return Err(invalid(format!("unit {} has no hp", u.id)));
            }
            if !on_map(u.pos) || !u.path.iter().all(|&p| on_map(p)) {
                return Err(invalid(format!("unit {} is outside the map", u.id)));
            }
            // A hand-edited file must not make later additions overflow.
            let in_range = |raw: i64| (0..=Fixed::from_int(i32::MAX).raw()).contains(&raw);
            if !in_range(u.progress)
                || !u.construction.is_none_or(in_range)
                || !u.carrying.is_none_or(|(_, a)| in_range(a))
            {
                return Err(invalid(format!("unit {} has a value out of range", u.id)));
            }
            let carrying = match u.carrying {
                Some((k, a)) => {
                    let kind = *ResourceKind::ALL
                        .get(usize::from(k))
                        .ok_or_else(|| invalid(format!("unit {} carries resource {k}", u.id)))?;
                    Some((kind, Fixed::from_raw(a)))
                }
                None => None,
            };
            let task = match u.task {
                TaskSave::Idle => Task::Idle,
                TaskSave::Move => Task::Move,
                TaskSave::Gather { site } => Task::Gather { site: UnitId(site) },
                TaskSave::Deliver { site, dropsite } => Task::Deliver {
                    site: UnitId(site),
                    dropsite: UnitId(dropsite),
                },
                TaskSave::Attack { target } => Task::Attack {
                    target: UnitId(target),
                },
                TaskSave::Build { site } => Task::Build { site: UnitId(site) },
                TaskSave::Garrison { building } => Task::Garrison {
                    building: UnitId(building),
                },
                TaskSave::Convert {
                    target,
                    elapsed,
                    remaining,
                } => Task::Convert {
                    target: UnitId(target),
                    elapsed: Fixed::from_raw(elapsed),
                    remaining: Fixed::from_raw(remaining),
                },
                TaskSave::Heal { target } => Task::Heal {
                    target: UnitId(target),
                },
                TaskSave::Repair { target } => Task::Repair {
                    target: UnitId(target),
                },
                TaskSave::Trade { target } => Task::Trade {
                    target: UnitId(target),
                },
                TaskSave::PickUp { relic } => Task::PickUp {
                    relic: UnitId(relic),
                },
                TaskSave::Deposit { building } => Task::Deposit {
                    building: UnitId(building),
                },
            };
            // A referenced unit may have died since; it must only be a
            // number that was handed out.
            let refs_known = match u.task {
                TaskSave::Idle | TaskSave::Move => true,
                TaskSave::Gather { site } | TaskSave::Build { site } => known(site),
                TaskSave::Deliver { site, dropsite } => known(site) && known(dropsite),
                TaskSave::Attack { target } => known(target),
                TaskSave::Garrison { building } => known(building),
                TaskSave::Convert { target, .. }
                | TaskSave::Heal { target }
                | TaskSave::Repair { target }
                | TaskSave::Trade { target } => known(target),
                TaskSave::PickUp { relic: id } | TaskSave::Deposit { building: id } => known(id),
            };
            if !refs_known {
                return Err(invalid(format!(
                    "unit {} has a task on an unknown ID",
                    u.id
                )));
            }
            let unit_type = data
                .unit_type_id(&u.unit_type)
                .ok_or_else(|| unknown("unit type", &u.unit_type))?;
            let queue = u
                .queue
                .iter()
                .map(|p| match p {
                    ProductionSave::Unit(n) => data
                        .unit_type_id(n)
                        .map(Production::Unit)
                        .ok_or_else(|| unknown("unit type", n)),
                    ProductionSave::Tech(n) => data
                        .tech_id(n)
                        .map(Production::Tech)
                        .ok_or_else(|| unknown("tech", n)),
                })
                .collect::<Result<Vec<_>, _>>()?;

            let owner = u.owner.map(PlayerId);
            let max = match owner {
                Some(p) => players[usize::from(p.0)].types[usize::from(unit_type.0)].hp,
                None => data.unit_type(unit_type).hp,
            };
            Ok(Unit {
                id: UnitId(u.id),
                owner,
                unit_type,
                pos: from_raw2(u.pos),
                supply_left: u.supply_left,
                carrying,
                hp: u.hp.min(max),
                cooldown: u.cooldown,
                swing: u.swing.min(10_000),
                stroke: u.stroke.min(2),
                construction: u.construction.map(Fixed::from_raw),
                task,
                path: u.path.iter().map(|&p| from_raw2(p)).collect(),
                queue,
                progress: Fixed::from_raw(u.progress),
                // Only what has a lifetime decays; a unit whose type lost it stays.
                decay: u
                    .decay
                    .filter(|_| data.unit_type(unit_type).lifetime.is_some()),
                garrisoned: Vec::new(),
                faith: Fixed::from_raw(u.faith)
                    .clamp(Fixed::ZERO, Fixed::from_int(crate::monk::FAITH_FULL)),
                heal_progress: Fixed::from_raw(u.heal_progress).clamp(Fixed::ZERO, Fixed::ONE),
                trade_home: u.trade_home.filter(|&h| known(h)).map(UnitId),
                gather_point: u.gather_point.filter(|&p| on_map(p)).map(from_raw2),
                unpacked: u.unpacked,
                packing: u.packing.min(10_000),
                attacked: u.attacked.iter().copied().take(32).collect(),
                stance: u.stance.min(3),
                auto_target: u.auto_target,
                home: u.home.filter(|&p| on_map(p)).map(from_raw2),
                work: u.work.filter(|&(_, p)| on_map(p)).map(|(t, p)| Work {
                    target: t.filter(|&t| known(t)).map(UnitId),
                    pos: from_raw2(p),
                }),
                bell: u.bell,
            })
        };
        let mut seen = std::collections::BTreeSet::new();
        for u in &save.units {
            if last.is_some_and(|l| u.id <= l) {
                return Err(invalid(format!(
                    "unit {} is duplicated or out of order",
                    u.id
                )));
            }
            last = Some(u.id);
            seen.insert(u.id);
            let mut unit = restore(u)?;
            for g in &u.garrisoned {
                if !g.garrisoned.is_empty() {
                    return Err(invalid(format!("unit {} holds units inside a unit", g.id)));
                }
                if !seen.insert(g.id) {
                    return Err(invalid(format!("unit {} is duplicated", g.id)));
                }
                unit.garrisoned.push(restore(g)?);
            }
            units.push(unit);
        }

        // An arrow may name a shooter or a target that is gone: that is
        // normal in flight. Only ids that never existed, times that run
        // backwards or absurd counts are errors.
        if save.shots.len() > MAX_SHOTS {
            return Err(invalid("too many shots"));
        }
        let mut shots = Vec::with_capacity(save.shots.len());
        for s in &save.shots {
            if !known(s.shooter) || !known(s.target) {
                return Err(invalid("a shot names a unit that never existed"));
            }
            if s.owner.is_some_and(|p| usize::from(p) >= count) {
                return Err(invalid("a shot has an unknown owner"));
            }
            let unit_type = data
                .unit_type_id(&s.unit_type)
                .ok_or_else(|| unknown("unit type", &s.unit_type))?;
            let phase = match s.phase {
                ShotPhaseSave::Waiting { launch_at } => ShotPhase::Waiting { launch_at },
                ShotPhaseSave::Flying {
                    from,
                    aim,
                    launched,
                    arrives,
                } => {
                    if arrives < launched || arrives - launched > MAX_FLIGHT {
                        return Err(invalid("a shot has an impossible flight time"));
                    }
                    // `Phys2::tile` panics beyond i32, so keep both ends near the map.
                    if !on_map(from) || !on_map(aim) {
                        return Err(invalid("a shot flies outside the map"));
                    }
                    ShotPhase::Flying {
                        from: from_raw2(from),
                        aim: from_raw2(aim),
                        launched,
                        arrives,
                    }
                }
            };
            shots.push(crate::shots::Shot {
                shooter: UnitId(s.shooter),
                target: UnitId(s.target),
                owner: s.owner.map(PlayerId),
                unit_type,
                hunting: s.hunting,
                extra: s.extra,
                missed: s.missed,
                phase,
            });
        }

        let mut sim = Sim {
            shots,
            data,
            tick: save.tick,
            rng,
            defeated: save.defeated.clone(),
            stockpiles: save.stockpiles.clone(),
            players,
            rejections: Vec::new(),
            map: sim_map,
            units,
            next_id: save.next_id,
            blocked: Vec::new(),
            fields: crate::pathfinding::FieldCache::default(),
            sea_fields: crate::pathfinding::FieldCache::default(),
            gate_fields: (0..count)
                .map(|_| crate::pathfinding::FieldCache::default())
                .collect(),
            gate_tiles: Vec::new(),
            wall_tiles: Vec::new(),
            buckets: crate::buckets::Buckets::default(),
            entering: Vec::new(),
            lifting: Vec::new(),
        };
        sim.rebuild_blocked();
        // A save from before the age requirements holds no building techs
        // and no steps: the finished buildings give them now. For a newer
        // save nothing is missing and nothing happens.
        let built: Vec<_> = sim
            .units
            .iter()
            .filter(|u| u.is_complete())
            .filter_map(|u| Some((u.owner?, u.unit_type)))
            .collect();
        for (player, unit_type) in built {
            sim.building_finished(player, unit_type);
        }
        for p in 0..count {
            sim.settle(PlayerId(u8::try_from(p).expect("at most 255 players")));
        }
        Ok(sim)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, TechId, TerrainId, UnitTypeId};

    use super::*;
    use crate::command::{Command, CommandPayload};
    use crate::sim::tests::data;
    use crate::sim::{GameSetup, StartUnit};

    type Case = (&'static str, fn(&mut SimSave));

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const TREE: UnitTypeId = UnitTypeId(3);
    const TOWN_CENTER: UnitTypeId = UnitTypeId(7);
    const LOOM: TechId = TechId(0);
    const FEUDAL: TechId = TechId(1);
    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);

    fn start(owner: Option<PlayerId>, unit_type: UnitTypeId, ne: i32, se: i32) -> StartUnit {
        StartUnit {
            owner,
            unit_type,
            pos: Tile::new(ne, se).center(),
        }
    }

    /// 0: town centre (p0); 1, 2: villagers (p0); 3: villager (p1); 4: tree.
    fn sim_with(data: Arc<GameData>) -> Sim {
        let mut map = Map::new(24, 24, TerrainId(0));
        map.set(Tile::new(20, 20), TerrainId(4));
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [1000; 4],
            civs: vec![CivId(0); 2],
            map,
            units: vec![
                start(Some(P0), TOWN_CENTER, 4, 4),
                start(Some(P0), VILLAGER, 10, 10),
                start(Some(P0), VILLAGER, 11, 10),
                start(Some(P1), VILLAGER, 15, 15),
                start(None, TREE, 2, 15),
            ],
        };
        Sim::new(data, &setup).unwrap()
    }

    fn sim() -> Sim {
        sim_with(data())
    }

    fn step(sim: &mut Sim, payload: Option<CommandPayload>) {
        let commands: Vec<Command> = payload
            .into_iter()
            .map(|payload| Command {
                tick: sim.tick(),
                player: P0,
                payload,
            })
            .collect();
        sim.step(&commands).unwrap();
    }

    fn restored(sim: &Sim) -> Sim {
        Sim::from_save(sim.data.clone(), &sim.to_save()).unwrap()
    }

    #[test]
    fn restore_keeps_the_checksum() {
        let mut sim = sim();
        step(
            &mut sim,
            Some(CommandPayload::Move {
                units: vec![UnitId(1)],
                target: Tile::new(18, 3).center(),
            }),
        );
        step(
            &mut sim,
            Some(CommandPayload::Build {
                units: vec![UnitId(2)],
                unit_type: data().unit_type_id("house").unwrap(),
                at: Tile::new(8, 12),
            }),
        );
        step(
            &mut sim,
            Some(CommandPayload::Train {
                building: UnitId(0),
                unit_type: VILLAGER,
            }),
        );
        step(
            &mut sim,
            Some(CommandPayload::Gather {
                units: vec![UnitId(1)],
                target: UnitId(4),
            }),
        );
        for _ in 0..300 {
            step(&mut sim, None);
        }
        assert!(sim.units().len() > 5, "the build created a foundation");
        let back = restored(&sim);
        assert_eq!(back.checksum(), sim.checksum());
        assert_eq!(back.to_save(), sim.to_save());
    }

    #[test]
    fn research_order_is_recorded() {
        let mut sim = sim();
        sim.complete_research(P0, FEUDAL);
        sim.complete_research(P0, LOOM);
        assert_eq!(sim.to_save().players[0].researched, ["feudal_age", "loom"]);
        assert!(sim.to_save().players[1].researched.is_empty());
        let back = restored(&sim);
        assert_eq!(back.players[0].research_order, [FEUDAL, LOOM]);
    }

    #[test]
    fn unit_types_follow_the_current_data() {
        let sim = sim();
        let save = sim.to_save();
        let mut raised = (*data()).clone();
        raised.unit_types[usize::from(VILLAGER.0)].hp += 5;
        let back = Sim::from_save(Arc::new(raised), &save).unwrap();
        assert_eq!(back.unit_type(Some(P0), VILLAGER).hp, 30);
        for (a, b) in back.units().iter().zip(sim.units()) {
            assert_eq!(a.hp, b.hp);
        }

        let mut lowered = (*data()).clone();
        lowered.unit_types[usize::from(VILLAGER.0)].hp = 10;
        let back = Sim::from_save(Arc::new(lowered), &save).unwrap();
        assert_eq!(back.unit(UnitId(1)).unwrap().hp, 10);
        assert_eq!(back.unit(UnitId(3)).unwrap().hp, 10);
        assert_eq!(
            back.unit(UnitId(0)).unwrap().hp,
            sim.unit(UnitId(0)).unwrap().hp
        );
    }

    #[test]
    fn research_gains_are_not_applied_twice() {
        let mut sim = sim();
        sim.complete_research(P0, LOOM);
        assert_eq!(sim.unit(UnitId(1)).unwrap().hp, 40);
        let back = restored(&sim);
        assert_eq!(back.unit(UnitId(1)).unwrap().hp, 40);
        assert_eq!(back.unit_type(Some(P0), VILLAGER).hp, 40);
        assert_eq!(back.unit(UnitId(3)).unwrap().hp, 25);
    }

    #[test]
    fn a_dangling_task_target_restores_and_runs() {
        let mut save = sim().to_save();
        save.next_id = 20;
        save.units[1].task = TaskSave::Attack { target: 17 };
        let mut back = Sim::from_save(data(), &save).unwrap();
        for _ in 0..20 {
            step(&mut back, None);
        }
    }

    #[test]
    fn unknown_names_are_errors() {
        let base = sim().to_save();
        let cases: [Case; 4] = [
            ("unit type", |s| s.units[1].unit_type = "nope".into()),
            ("tech", |s| s.players[0].researched = vec!["nope".into()]),
            ("civilization", |s| s.players[1].civ = "nope".into()),
            ("terrain", |s| s.map.terrains[0] = "nope".into()),
        ];
        for (kind, change) in cases {
            let mut save = base.clone();
            change(&mut save);
            assert_eq!(
                Sim::from_save(data(), &save).err(),
                Some(SaveError::UnknownName {
                    kind,
                    name: "nope".into()
                })
            );
        }
    }

    #[test]
    fn invalid_files_are_errors() {
        let base = sim().to_save();
        let cases: [Case; 22] = [
            ("defeated length", |s| {
                s.defeated.pop();
            }),
            ("stockpiles length", |s| {
                s.stockpiles.pop();
            }),
            ("players length", |s| {
                s.players.pop();
            }),
            ("tiles length", |s| {
                s.map.tiles.pop();
            }),
            ("huge map without tiles", |s| {
                s.map.width = u16::MAX;
                s.map.height = u16::MAX;
                s.map.tiles.clear();
            }),
            ("tile index", |s| s.map.tiles[0] = 99),
            ("owner", |s| s.units[1].owner = Some(2)),
            ("position", |s| s.units[1].pos = [-1, 0]),
            ("position max", |s| s.units[1].pos = [i64::MAX, 0]),
            ("position min", |s| s.units[1].pos = [0, i64::MIN]),
            ("path max", |s| s.units[1].path = vec![[i64::MAX, i64::MAX]]),
            ("path min", |s| s.units[1].path = vec![[i64::MIN, 0]]),
            ("hp", |s| s.units[1].hp = 0),
            ("duplicate id", |s| s.units[2].id = 1),
            ("next_id", |s| s.next_id = 4),
            ("resource index", |s| s.units[1].carrying = Some((4, 0))),
            ("rng", |s| s.rng = [0; 4]),
            ("negative progress", |s| s.units[1].progress = -1),
            ("huge progress", |s| s.units[1].progress = i64::MAX),
            ("negative construction", |s| {
                s.units[1].construction = Some(i64::MIN)
            }),
            ("huge carrying", |s| {
                s.units[1].carrying = Some((0, i64::MAX))
            }),
            ("tech twice", |s| {
                s.players[0].researched = vec!["loom".into(), "loom".into()]
            }),
        ];
        for (what, change) in cases {
            let mut save = base.clone();
            change(&mut save);
            assert!(
                matches!(Sim::from_save(data(), &save), Err(SaveError::Invalid(_))),
                "{what}"
            );
        }
    }
}
