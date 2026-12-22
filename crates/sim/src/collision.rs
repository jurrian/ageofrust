//! Units take up room: a group sent to one point spreads out around it, and
//! idle units standing on each other step apart.
//!
//! Stand-in for `U-MOVE-1` (`docs/de-unknowns.md`): AoK's own obstruction
//! and formation code is not read yet. The size each unit takes is AoK's:
//! the unit type's collision size (`radius`, from the data's
//! `collision_size`). Walking units still pass through each other.

use oar_core::{Fixed, Phys2};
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

    /// Moves idle units that overlap another standing unit apart, each at
    /// most its walking step per tick, never onto a tile it cannot enter
    /// (`U-MOVE-1`). Needs the tick's buckets.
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
        for i in 0..self.units.len() {
            let unit = &self.units[i];
            if unit.task != Task::Idle || !unit.path.is_empty() || unit.hp == 0 {
                continue;
            }
            let t = self.type_of(unit);
            let Some(speed) = t.speed.filter(|_| takes_room(t)) else {
                continue;
            };
            let (radius, naval, pos, id) = (t.radius, t.naval, unit.pos, unit.id);
            let mut push = Phys2::default();
            for j in self.buckets.near(pos.tile(), reach) {
                let other = &self.units[j];
                if j == i || other.hp == 0 || !other.path.is_empty() {
                    continue;
                }
                let ot = self.type_of(other);
                if !takes_room(ot) || ot.naval != naval {
                    continue;
                }
                let room = radius + ot.radius;
                let away = pos - other.pos;
                let distance = away.length();
                if distance >= room {
                    continue;
                }
                let direction = if distance > Fixed::ZERO {
                    Phys2::new(away.ne / distance, away.se / distance)
                } else if other.id < id {
                    // Of two units on one spot, the later one steps off.
                    spread(id)
                } else {
                    continue;
                };
                push = push + direction.scale(room - distance);
            }
            let length = push.length();
            if length == Fixed::ZERO {
                continue;
            }
            let step = length.min(speed / ticks);
            let delta = Phys2::new(push.ne * step / length, push.se * step / length);
            let grid = self.grid_of(i);
            let to = [
                delta,
                Phys2::new(delta.ne, Fixed::ZERO),
                Phys2::new(Fixed::ZERO, delta.se),
            ]
            .into_iter()
            .map(|d| pos + d)
            .find(|p| grid.cost(p.tile()).is_some());
            if let Some(to) = to {
                self.units[i].pos = to;
                self.buckets.moved(i, to.tile());
            }
        }
    }
}

/// The direction unit `id` steps off a unit standing on the same spot.
fn spread(id: UnitId) -> Phys2 {
    let (ne, se) = DIRECTIONS[(id.0 % 8) as usize];
    Phys2::new(Fixed::from_raw(ne), Fixed::from_raw(se))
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
}
