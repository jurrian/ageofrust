//! Tile-based flow-field pathfinding, after openage's pathfinder
//! (Emerson, "Crowd Pathfinding and Steering Using Flow Field Tiles").
//!
//! An integration field holds every tile's cost to reach the target; the path
//! descends it from the start. Straight steps cost 10 per terrain cost unit,
//! diagonal steps 14, and diagonals never cut past an impassable tile.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use oar_core::{Phys2, Tile};
use oar_data::GameData;

use crate::map::Map;

/// Neighbour offsets `(ne, se)` in the fixed order used to break ties.
const NEIGHBOURS: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// Finds a path from `from` to `to`.
///
/// Returns the waypoints after `from`, the last being exactly `to`, or `None`
/// if the target is outside the map, impassable or unreachable.
pub fn find_path(map: &Map, data: &GameData, from: Phys2, to: Phys2) -> Option<Vec<Phys2>> {
    let cost = |t: Tile| {
        map.get(t)
            .and_then(|id| data.terrain(id).cost)
            .map(u32::from)
    };
    let target = to.tile();
    let start = from.tile();
    cost(target)?;
    if start == target {
        return Some(vec![to]);
    }
    cost(start)?;

    let field = integrate(map, &cost, target);
    let at = |t: Tile| map.index(t).map_or(u32::MAX, |i| field[i]);
    if at(start) == u32::MAX {
        return None;
    }

    let mut waypoints = Vec::new();
    let mut current = start;
    let mut direction = None;
    while current != target {
        let (next, step) = steps(current, &cost)
            .min_by_key(|&(t, _)| at(t))
            .expect("a reachable tile has a cheaper neighbour");
        if direction.is_some_and(|d| d != step) {
            waypoints.push(current.center());
        }
        direction = Some(step);
        current = next;
    }
    waypoints.push(to);
    Some(waypoints)
}

/// Every tile's cost to reach `target`; `u32::MAX` where unreachable.
fn integrate(map: &Map, cost: &impl Fn(Tile) -> Option<u32>, target: Tile) -> Vec<u32> {
    let width = i32::from(map.width());
    let tile_of = |i: u32| {
        let i = i32::try_from(i).expect("map index fits i32");
        Tile::new(i % width, i / width)
    };
    let index =
        |t: Tile| u32::try_from(map.index(t).expect("tile on map")).expect("map index fits u32");

    let mut field = vec![u32::MAX; usize::from(map.width()) * usize::from(map.height())];
    let mut open = BinaryHeap::new();
    field[index(target) as usize] = 0;
    open.push(Reverse((0u32, index(target))));
    while let Some(Reverse((dist, i))) = open.pop() {
        if dist > field[i as usize] {
            continue;
        }
        let tile = tile_of(i);
        // A unit on `n` reaches `tile` by leaving `n`, so the move pays `n`'s cost.
        for (n, step) in steps(tile, cost) {
            let weight = if step.0 != 0 && step.1 != 0 { 14 } else { 10 };
            let d = dist + weight * cost(n).expect("steps only yields passable tiles");
            let j = index(n);
            if d < field[j as usize] {
                field[j as usize] = d;
                open.push(Reverse((d, j)));
            }
        }
    }
    field
}

/// Passable neighbours reachable in one step, without cutting corners.
fn steps(
    from: Tile,
    cost: &impl Fn(Tile) -> Option<u32>,
) -> impl Iterator<Item = (Tile, (i32, i32))> {
    let passable = move |ne: i32, se: i32| cost(Tile::new(from.ne + ne, from.se + se)).is_some();
    NEIGHBOURS.into_iter().filter_map(move |(ne, se)| {
        let diagonal_clear = ne == 0 || se == 0 || (passable(ne, 0) && passable(0, se));
        (passable(ne, se) && diagonal_clear)
            .then(|| (Tile::new(from.ne + ne, from.se + se), (ne, se)))
    })
}

#[cfg(test)]
mod tests {
    use super::find_path;
    use crate::map::Map;
    use oar_core::{Phys2, Tile};
    use oar_data::{GameData, TerrainId};

    const GRASS: TerrainId = TerrainId(0);
    const FOREST: TerrainId = TerrainId(2);
    const WATER: TerrainId = TerrainId(4);

    fn data() -> GameData {
        GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap()
    }

    fn c(ne: i32, se: i32) -> Phys2 {
        Tile::new(ne, se).center()
    }

    #[test]
    fn straight_and_diagonal_lines_need_no_waypoints() {
        let map = Map::new(10, 10, GRASS);
        assert_eq!(
            find_path(&map, &data(), c(1, 1), c(6, 1)),
            Some(vec![c(6, 1)])
        );
        assert_eq!(
            find_path(&map, &data(), c(1, 1), c(5, 5)),
            Some(vec![c(5, 5)])
        );
    }

    #[test]
    fn same_tile_goes_straight_to_target() {
        let map = Map::new(4, 4, GRASS);
        let target = Phys2::new(
            oar_core::Fixed::from_ratio(9, 4),
            oar_core::Fixed::from_ratio(11, 4),
        );
        assert_eq!(
            find_path(&map, &data(), c(2, 2), target),
            Some(vec![target])
        );
    }

    #[test]
    fn path_goes_around_a_wall() {
        let mut map = Map::new(10, 10, GRASS);
        for se in 0..8 {
            map.set(Tile::new(5, se), FOREST);
        }
        let path = find_path(&map, &data(), c(2, 2), c(8, 2)).unwrap();
        assert!(path.len() > 1);
        assert_eq!(*path.last().unwrap(), c(8, 2));
        assert!(path.iter().all(|p| map.get(p.tile()) == Some(GRASS)));
        assert!(path.iter().any(|p| p.tile().se >= 8), "{path:?}");
    }

    #[test]
    fn impassable_or_outside_target_has_no_path() {
        let mut map = Map::new(10, 10, GRASS);
        map.set(Tile::new(7, 7), WATER);
        assert_eq!(find_path(&map, &data(), c(1, 1), c(7, 7)), None);
        assert_eq!(find_path(&map, &data(), c(1, 1), c(12, 1)), None);
    }

    #[test]
    fn enclosed_target_has_no_path() {
        let mut map = Map::new(10, 10, GRASS);
        for (ne, se) in [(7, 7), (8, 7), (9, 7), (7, 8), (7, 9)] {
            map.set(Tile::new(ne, se), WATER);
        }
        assert_eq!(find_path(&map, &data(), c(1, 1), c(8, 8)), None);
    }

    #[test]
    fn diagonals_do_not_cut_corners() {
        let mut map = Map::new(3, 3, GRASS);
        map.set(Tile::new(1, 0), FOREST);
        assert_eq!(
            find_path(&map, &data(), c(0, 0), c(1, 1)),
            Some(vec![c(0, 1), c(1, 1)])
        );
        map.set(Tile::new(0, 1), FOREST);
        assert_eq!(find_path(&map, &data(), c(0, 0), c(1, 1)), None);
    }

    #[test]
    fn expensive_terrain_is_avoided_when_cheaper_detour_exists() {
        let mut map = Map::new(9, 5, GRASS);
        for se in 0..4 {
            map.set(Tile::new(4, se), TerrainId(3));
            map.set(Tile::new(5, se), TerrainId(3));
        }
        let path = find_path(&map, &data(), c(1, 1), c(7, 1)).unwrap();
        assert!(
            path.iter().all(|p| map.get(p.tile()) == Some(GRASS)),
            "{path:?}"
        );
    }
}
