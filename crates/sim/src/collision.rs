//! Units take up room: a group sent to one point spreads out around it, and
//! units standing on each other, idle, walking or working, are pushed apart.
//!
//! The room a unit takes is AoK's: a square of its collision size
//! (`radius`), which no other unit's square overlaps (`0047a080`). Stand-in
//! for the rest of `U-MOVE-1` (`docs/de-unknowns.md`): AoK blocks a walking
//! unit and finds it a way round; here walkers are pushed softly, never
//! blocked.

use oar_core::{Fixed, Phys2, Tile};
use oar_data::UnitType;

use crate::command::TICKS_PER_SECOND;
use crate::pathfinding::{clear_line, find_path};
use crate::sim::Sim;
use crate::unit::{Task, UnitId};

/// Unit vectors in eight directions, a fixed order: the way a unit standing
/// exactly on another one steps off it.
const DIRECTIONS: [(i64, i64); 8] = [
    (65536, 0),
    (46341, 46341),
    (0, 65536),
    (-46341, 46341),
    (-65536, 0),
    (-46341, -46341),
    (0, -65536),
    (46341, -46341),
];

/// How many places around a crowded fighter are looked at, a radius apart:
/// for foot soldiers about three tiles each way, past the far side of what
/// they fight.
const SPOTS_SEARCHED: usize = 400;

/// Whether units of this type take up room among other units.
fn takes_room(t: &UnitType) -> bool {
    t.speed.is_some() && t.footprint.is_none()
}

impl Sim {
    /// Sends `units` to `target`: one unit to the point itself, a group to
    /// spots around it, a collision size apart, nearest spots first (`U-MOVE-1`).
    pub(crate) fn order_move(&mut self, units: &[usize], target: Phys2) {
        let spacing = units
            .iter()
            .map(|&i| self.type_of(&self.units[i]).radius * Fixed::from_int(2))
            .max()
            .unwrap_or(Fixed::ZERO)
            .max(Fixed::from_ratio(1, 10));
        let spots = spots_around(target, spacing, units.len());
        let mut taken = vec![false; spots.len()];
        for &i in units {
            let grid = self.grid_of(i);
            let from = self.units[i].pos;
            let Some(mut path) = find_path(&grid, from, target) else {
                continue;
            };
            let free =
                (0..spots.len()).find(|&s| !taken[s] && grid.cost(spots[s].tile()).is_some());
            if let Some(s) = free {
                taken[s] = true;
                let spot = spots[s];
                // The route to the point, bent to the spot at its end, so the
                // group shares one path search.
                let before = path.len().checked_sub(2).map_or(from, |k| path[k]);
                if spot == target {
                } else if clear_line(&grid, before, spot) {
                    *path.last_mut().expect("paths end at the target") = spot;
                } else if clear_line(&grid, target, spot) {
                    path.push(spot);
                }
            }
            self.units[i].path = path;
            self.units[i].task = Task::Move;
        }
    }

    /// Pushes apart every pair of units that overlap, land with land and
    /// ships with ships, each along the line between them, never onto a tile
    /// it cannot enter (`U-MOVE-1`). The push is shared by how settled the
    /// units are: idle ones make most of the room, walking ones a little
    /// (never more than half their step, so they keep going), working ones
    /// least, and only while they stay within reach of what they work on.
    /// Overlaps under a small dead-zone are left, so a crowd at rest stays
    /// still. Needs the tick's buckets.
    pub(crate) fn separate(&mut self) {
        let largest = self
            .data
            .unit_types
            .iter()
            .filter(|t| takes_room(t))
            .map(|t| t.radius)
            .max()
            .unwrap_or(Fixed::ZERO);
        let reach = crate::buckets::tiles_up(largest * Fixed::from_int(2));
        let ticks = Fixed::from_int(i32::try_from(TICKS_PER_SECOND).expect("small constant"));
        // Which players own a gate: `grid_of` scans the map for that.
        let gated: Vec<bool> = (0..self.player_count())
            .map(|p| self.gate_tiles.iter().any(|&g| g == p + 1))
            .collect();
        let dead_zone = Fixed::from_ratio(1, 128).raw();
        // What the inner loop needs of each unit, so it looks up nothing.
        let mut info: Vec<Option<Body>> = self
            .units
            .iter()
            .map(|u| {
                let t = self.type_of(u);
                (u.hp > 0 && takes_room(t)).then(|| Body {
                    pos: u.pos,
                    radius: t.radius.raw(),
                    naval: t.naval,
                    speed: (t.speed.unwrap_or(Fixed::ZERO) / ticks).raw(),
                    weight: match (u.path.is_empty(), u.task == Task::Idle) {
                        (true, true) => 4,
                        (false, _) => 2,
                        (true, false) => 1,
                    },
                })
            })
            .collect();
        // The units by tile, as of the start of the pass: a unit moves far
        // less than a tile in it, and `reach` leaves that room.
        let (width, height) = (i32::from(self.map.width()), i32::from(self.map.height()));
        let cell =
            |t: Tile| (t.se.clamp(0, height - 1) * width + t.ne.clamp(0, width - 1)) as usize;
        let mut start = vec![0usize; (width * height) as usize + 1];
        for b in info.iter().flatten() {
            start[cell(b.pos.tile()) + 1] += 1;
        }
        for c in 0..start.len() - 1 {
            start[c + 1] += start[c];
        }
        let mut fill = start.clone();
        let mut by_tile = vec![0u32; start[start.len() - 1]];
        for (j, b) in info.iter().enumerate() {
            if let Some(b) = b {
                let c = cell(b.pos.tile());
                by_tile[fill[c]] = j as u32;
                fill[c] += 1;
            }
        }
        // The places around a unit, nearest first, made when first needed.
        let mut around: Option<Vec<Phys2>> = None;
        for i in 0..self.units.len() {
            let Some(me) = info[i] else { continue };
            let id = self.units[i].id;
            let mut push = (0i64, 0i64);
            // Whether it is on top of a unit that was there before it.
            let mut newcomer = false;
            let here = me.pos.tile();
            let (start, by_tile) = (&start, &by_tile);
            let neighbours = || {
                (here.se - reach..=here.se + reach)
                    .filter(|&se| (0..height).contains(&se))
                    .flat_map(move |se| {
                        let (a, z) = (
                            (here.ne - reach).clamp(0, width - 1),
                            (here.ne + reach).clamp(0, width - 1),
                        );
                        let row = (se * width) as usize;
                        by_tile[start[row + a as usize]..start[row + z as usize + 1]]
                            .iter()
                            .map(|&j| j as usize)
                    })
            };
            for j in neighbours() {
                let Some(other) = info[j] else { continue };
                if j == i || other.naval != me.naval {
                    continue;
                }
                // Integer arithmetic on the raw values: the exact same
                // result everywhere, and cheap, as this runs on every pair.
                let room = me.radius + other.radius;
                let (ax, ay) = (
                    me.pos.ne.raw() - other.pos.ne.raw(),
                    me.pos.se.raw() - other.pos.se.raw(),
                );
                // AoK's obstruction (`0047a080`): two units are squares of
                // their radius, in the way of each other when they overlap
                // on both axes.
                let (ox, oy) = (room - ax.abs(), room - ay.abs());
                if ox <= dead_zone || oy <= dead_zone {
                    continue;
                }
                let weights = me.weight + other.weight;
                let later = self.units[j].id < id;
                newcomer |= later;
                if ax == 0 && ay == 0 {
                    // Of two units on one spot, the later one steps off.
                    if later {
                        let (dx, dy) = DIRECTIONS[(id.0 % 8) as usize];
                        let k = room * me.weight;
                        push.0 += dx * k / (65536 * weights);
                        push.1 += dy * k / (65536 * weights);
                    }
                    continue;
                }
                // Out by the nearer side; level on that axis, the later one
                // takes the far side.
                let side = |d: i64| {
                    if d != 0 {
                        d.signum()
                    } else if later {
                        1
                    } else {
                        -1
                    }
                };
                if ox <= oy {
                    push.0 += side(ax) * ox * me.weight / weights;
                }
                if oy <= ox {
                    push.1 += side(ay) * oy * me.weight / weights;
                }
            }
            let length = ((push.0 * push.0 + push.1 * push.1) as u64).isqrt() as i64;
            if length == 0 {
                continue;
            }
            let cap = match me.weight {
                4 => me.speed,
                2 => me.speed / 2,
                _ => me.speed / 4,
            };
            let step = length.min(cap);
            let delta = Phys2::new(
                Fixed::from_raw(push.0 * step / length),
                Fixed::from_raw(push.1 * step / length),
            );
            let work = if me.weight == 1 {
                work_target(self.units[i].task).and_then(|t| self.index_of(t))
            } else {
                None
            };
            let grid = if self.units[i].owner.is_some_and(|p| gated[usize::from(p.0)]) {
                self.grid_of(i)
            } else {
                self.grid_for(me.naval)
            };
            let fighting = me.weight == 1 && matches!(self.units[i].task, Task::Attack { .. });
            // Of fighters on one another the one there first stands, and the
            // newcomer makes way, or a crowd would walk its target along.
            if fighting && !newcomer {
                continue;
            }
            // A fighter on top of others steps towards the nearest free place
            // it can strike from. Where there is none, it is pushed as others.
            if let Some(j) = work.filter(|_| fighting) {
                // A little inside the reach, so that a target that stirs
                // does not send it walking again.
                let held = self.reach(i, j) - crate::combat::contact() / Fixed::from_int(8);
                // The unit found in the way of the last place looked at is
                // likely in the way of the next one too: it is asked first.
                let blocker = std::cell::Cell::new(None::<usize>);
                let free = |p: Phys2| {
                    let clear_of = |k: usize| {
                        info[k].is_none_or(|o| {
                            let room = me.radius + o.radius - dead_zone;
                            k == i
                                || o.naval != me.naval
                                || (p.ne.raw() - o.pos.ne.raw()).abs() >= room
                                || (p.se.raw() - o.pos.se.raw()).abs() >= room
                        })
                    };
                    if blocker.get().is_some_and(|k| !clear_of(k)) {
                        return false;
                    }
                    let t = p.tile();
                    let far = reach + 1;
                    (t.se - far..=t.se + far)
                        .filter(|&se| (0..height).contains(&se))
                        .all(|se| {
                            let row = (se * width) as usize;
                            let a = (t.ne - far).clamp(0, width - 1) as usize;
                            let z = (t.ne + far).clamp(0, width - 1) as usize;
                            by_tile[start[row + a]..start[row + z + 1]]
                                .iter()
                                .all(|&k| {
                                    let clear = clear_of(k as usize);
                                    if !clear {
                                        blocker.set(Some(k as usize));
                                    }
                                    clear
                                })
                        })
                };
                let apart = Fixed::from_raw(me.radius).max(Fixed::from_ratio(1, 10));
                let spot = around
                    .get_or_insert_with(|| {
                        spots_around(
                            Phys2::new(Fixed::ZERO, Fixed::ZERO),
                            Fixed::ONE,
                            SPOTS_SEARCHED,
                        )
                    })
                    .iter()
                    .map(|&o| me.pos + o.scale(apart))
                    .find(|&p| {
                        grid.cost(p.tile()).is_some() && self.gap_at(i, p, j) <= held && free(p)
                    });
                if let Some(spot) = spot {
                    let way = spot - me.pos;
                    let far = way.length();
                    let pace = Fixed::from_raw(me.speed);
                    let to = if far > pace {
                        me.pos + way.scale(pace / far)
                    } else {
                        spot
                    };
                    if grid.cost(to.tile()).is_some() {
                        info[i] = Some(Body { pos: to, ..me });
                        continue;
                    }
                }
            }
            // How far from its work a push may take a worker: a fighter as far
            // as its attack reaches, others to the larger of where they stand
            // and 3/8.
            let limit = work.map(|j| {
                let held = match self.units[i].task {
                    Task::Attack { .. } => {
                        self.reach(i, j) - crate::combat::contact() / Fixed::from_int(8)
                    }
                    _ => crate::combat::contact() / Fixed::from_int(2),
                };
                self.gap_at(i, me.pos, j).max(held)
            });
            let to = [
                delta,
                Phys2::new(delta.ne, Fixed::ZERO),
                Phys2::new(Fixed::ZERO, delta.se),
            ]
            .into_iter()
            .map(|d| me.pos + d)
            .find(|&p| {
                grid.cost(p.tile()).is_some()
                    && match (work, limit) {
                        // A worker stays within reach of its work.
                        (Some(j), Some(limit)) => self.gap_at(i, p, j) <= limit,
                        _ => true,
                    }
            });
            if let Some(to) = to {
                info[i] = Some(Body { pos: to, ..me });
            }
        }
        for (i, b) in info.iter().enumerate() {
            if let Some(b) = b
                && b.pos != self.units[i].pos
            {
                self.units[i].pos = b.pos;
                self.buckets.moved(i, b.pos.tile());
            }
        }
    }
}

/// What `separate` keeps of a unit that takes room.
#[derive(Clone, Copy)]
struct Body {
    pos: Phys2,
    /// Raw fixed-point values.
    radius: i64,
    naval: bool,
    /// The unit's walking step per tick.
    speed: i64,
    /// How much of a push it takes: idle 4, walking 2, working 1.
    weight: i64,
}

/// The unit a working task stays next to.
fn work_target(task: Task) -> Option<UnitId> {
    match task {
        Task::Gather { site } | Task::Build { site } => Some(site),
        Task::Attack { target }
        | Task::Convert { target, .. }
        | Task::Heal { target }
        | Task::Repair { target }
        | Task::Trade { target } => Some(target),
        Task::PickUp { relic } => Some(relic),
        Task::Deposit { building } => Some(building),
        _ => None,
    }
}

/// At least `count` spots on a square lattice `spacing` apart around
/// `centre`, nearest first, the centre first of all.
fn spots_around(centre: Phys2, spacing: Fixed, count: usize) -> Vec<Phys2> {
    // Twice as many as asked, for spots on tiles the units cannot enter.
    let mut k = 0i32;
    while ((2 * k + 1) * (2 * k + 1)) < i32::try_from(count * 2).unwrap_or(i32::MAX) {
        k += 1;
    }
    let mut offsets: Vec<(i32, i32)> = (-k..=k)
        .flat_map(|a| (-k..=k).map(move |b| (a, b)))
        .collect();
    offsets.sort_by_key(|&(a, b)| (a * a + b * b, b, a));
    offsets
        .into_iter()
        .map(|(a, b)| {
            centre + Phys2::new(spacing * Fixed::from_int(a), spacing * Fixed::from_int(b))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::{Fixed, Phys2, Tile};
    use oar_data::{CivId, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId};
    use crate::map::Map;
    use crate::sim::tests::data;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::UnitId;

    fn sim(units: &[(u16, Tile)]) -> Sim {
        let at: Vec<(u16, Phys2)> = units.iter().map(|&(t, tile)| (t, tile.center())).collect();
        sim_at(&at)
    }

    fn sim_at(units: &[(u16, Phys2)]) -> Sim {
        let setup = GameSetup {
            seed: 1,
            players: 1,
            resources: [0; 4],
            civs: vec![CivId(0)],
            map: Map::new(16, 16, TerrainId(0)),
            units: units
                .iter()
                .map(|&(t, pos)| StartUnit {
                    owner: Some(PlayerId(0)),
                    unit_type: UnitTypeId(t),
                    pos,
                })
                .collect(),
        };
        Sim::new(data(), &setup).unwrap()
    }

    fn apart(sim: &Sim) {
        let units = sim.units();
        for (i, a) in units.iter().enumerate() {
            for b in &units[i + 1..] {
                let room = sim.type_of(a).radius + sim.type_of(b).radius;
                // Within a rounding step of touching.
                let slack = Fixed::from_ratio(1, 100);
                assert!(
                    (a.pos - b.pos).length() + slack >= room,
                    "{:?} and {:?} overlap at {:?} and {:?}",
                    a.id,
                    b.id,
                    a.pos,
                    b.pos
                );
            }
        }
    }

    #[test]
    fn idle_units_on_one_spot_step_apart() {
        let mut s = sim(&[(1, Tile::new(8, 8)); 6]);
        for _ in 0..100 {
            s.step(&[]).unwrap();
        }
        apart(&s);
    }

    #[test]
    fn a_group_sent_to_one_point_spreads_around_it() {
        let mut s = sim(&[
            (1, Tile::new(2, 2)),
            (1, Tile::new(2, 3)),
            (1, Tile::new(3, 2)),
            (1, Tile::new(3, 3)),
            (1, Tile::new(2, 4)),
        ]);
        let target = Tile::new(10, 10).center();
        s.step(&[Command {
            tick: 0,
            player: PlayerId(0),
            payload: CommandPayload::Move {
                units: (0..5).map(UnitId).collect(),
                target,
            },
        }])
        .unwrap();
        for _ in 0..400 {
            s.step(&[]).unwrap();
        }
        apart(&s);
        assert!(
            s.units()
                .iter()
                .all(|u| (u.pos - target).length() < Fixed::from_int(2))
        );
        assert_eq!(s.units()[0].pos, target);
    }

    #[test]
    fn units_are_not_pushed_onto_water() {
        // On the shore: most ways off the spot lead into the water.
        let shore = Phys2::new(Fixed::from_ratio(895, 100), Fixed::from_ratio(85, 10));
        let mut s = sim_at(&[(1, shore); 8]);
        for se in 0..16 {
            s.map.set(Tile::new(9, se), TerrainId(4));
        }
        for _ in 0..100 {
            s.step(&[]).unwrap();
        }
        assert!(s.units().iter().all(|u| u.pos.tile().ne == 8));
        apart(&s);
    }

    #[test]
    fn villagers_gathering_one_tree_stand_apart_and_keep_gathering() {
        let mut units = vec![(3, Tile::new(8, 8))];
        units.extend([(0, Tile::new(2, 8)); 8]);
        let mut s = sim(&units);
        s.step(&[Command {
            tick: 0,
            player: PlayerId(0),
            payload: CommandPayload::Gather {
                units: (1..9).map(UnitId).collect(),
                target: UnitId(0),
            },
        }])
        .unwrap();
        for _ in 0..600 {
            s.step(&[]).unwrap();
        }
        let villagers: Vec<_> = s.units().iter().filter(|u| u.unit_type.0 == 0).collect();
        for (i, a) in villagers.iter().enumerate() {
            for b in &villagers[i + 1..] {
                assert!((a.pos - b.pos).length() > Fixed::from_ratio(1, 10));
            }
        }
        assert!(villagers.iter().any(|u| u.carrying.is_some()));
    }

    #[test]
    fn units_attacking_one_target_spread_around_it_and_come_to_rest() {
        let mut units = vec![(1, Tile::new(10, 8))];
        units.extend((0..16).map(|k| (1, Tile::new(2 + k % 4, 7 + k / 4))));
        let mut data = (*data()).clone();
        data.unit_types[1].hp = 10_000;
        let mut setup = GameSetup {
            seed: 1,
            players: 2,
            resources: [0; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(16, 16, TerrainId(0)),
            units: units
                .iter()
                .map(|&(t, tile)| StartUnit {
                    owner: Some(PlayerId(0)),
                    unit_type: UnitTypeId(t),
                    pos: tile.center(),
                })
                .collect(),
        };
        setup.units[0].owner = Some(PlayerId(1));
        let mut s = Sim::new(Arc::new(data), &setup).unwrap();
        s.step(&[Command {
            tick: 0,
            player: PlayerId(0),
            payload: CommandPayload::Attack {
                units: (1..17).map(UnitId).collect(),
                target: UnitId(0),
            },
        }])
        .unwrap();
        for _ in 0..600 {
            s.step(&[]).unwrap();
        }
        let before: Vec<Phys2> = s.units().iter().map(|u| u.pos).collect();
        let units = s.units();
        for (i, a) in units.iter().enumerate() {
            // All of them reach the target, and none sits on another.
            assert!(i == 0 || s.gap(i, 0) <= s.reach(i, 0), "{:?}", a.id);
            for b in &units[i + 1..] {
                // As AoK's obstruction: two units are squares, which do not
                // overlap (to within a rounding step).
                let room = s.type_of(a).radius + s.type_of(b).radius;
                let (ne, se) = ((a.pos.ne - b.pos.ne).raw(), (a.pos.se - b.pos.se).raw());
                let most = Fixed::from_raw(ne.abs().max(se.abs()));
                assert!(
                    most + Fixed::from_ratio(1, 100) >= room,
                    "{:?} {:?}",
                    a.id,
                    b.id
                );
            }
        }
        for _ in 0..100 {
            s.step(&[]).unwrap();
        }
        assert!(s.units().iter().zip(&before).all(|(u, p)| u.pos == *p));
    }

    #[test]
    fn units_sent_one_by_one_to_one_point_end_apart() {
        let mut s = sim(&[(1, Tile::new(2, 2)); 6]);
        let target = Tile::new(10, 10).center();
        let orders: Vec<Command> = (0..6)
            .map(|i| Command {
                tick: 0,
                player: PlayerId(0),
                payload: CommandPayload::Move {
                    units: vec![UnitId(i)],
                    target,
                },
            })
            .collect();
        s.step(&orders).unwrap();
        for _ in 0..400 {
            s.step(&[]).unwrap();
        }
        apart(&s);
    }

    #[test]
    fn a_crowd_of_five_hundred_settles_and_stays_still() {
        let at: Vec<(u16, Phys2)> = (0..500)
            .map(|i| (1, Tile::new(4 + i % 10, 4 + i / 10 % 10).center()))
            .collect();
        let mut s = sim_at(&at);
        for _ in 0..300 {
            s.step(&[]).unwrap();
        }
        let before: Vec<Phys2> = s.units().iter().map(|u| u.pos).collect();
        for _ in 0..20 {
            s.step(&[]).unwrap();
        }
        let moved = s
            .units()
            .iter()
            .zip(&before)
            .filter(|(u, p)| u.pos != **p)
            .count();
        assert!(moved <= 5, "{moved} units still moving");
    }
}
