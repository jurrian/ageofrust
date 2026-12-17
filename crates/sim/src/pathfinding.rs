//! Tile-based flow-field pathfinding, after openage's pathfinder
//! (Emerson, "Crowd Pathfinding and Steering Using Flow Field Tiles").
//!
//! An integration field holds every tile's cost to reach the goal; the path
//! descends it from the start. Straight steps cost 10 per terrain cost unit,
//! diagonal steps 14, and diagonals never cut past an impassable tile.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use oar_core::{Phys2, Tile};

use crate::grid::{Grid, footprint_tiles};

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
pub fn find_path(grid: &Grid, from: Phys2, to: Phys2) -> Option<Vec<Phys2>> {
    let target = to.tile();
    grid.cost(target)?;
    if from.tile() == target {
        return Some(vec![to]);
    }
    let (mut waypoints, _) = descend(grid, from.tile(), &[target])?;
    waypoints.push(to);
    Some(waypoints)
}

/// Finds a path from `from` to the centre of a passable tile next to a square
/// `(anchor, size)`, such as a tree or a building.
///
/// Returns an empty path if `from` is already on such a tile, `None` if none is reachable.
pub fn find_path_next_to(grid: &Grid, from: Phys2, area: (Tile, u8)) -> Option<Vec<Phys2>> {
    let (anchor, size) = area;
    let size = i32::from(size);
    let inside = |t: Tile| {
        (anchor.ne..anchor.ne + size).contains(&t.ne)
            && (anchor.se..anchor.se + size).contains(&t.se)
    };
    let ring = footprint_tiles(
        Tile::new(anchor.ne - 1, anchor.se - 1),
        u8::try_from(size + 2).ok()?,
    );
    let goals: Vec<Tile> = ring
        .filter(|&t| !inside(t) && grid.cost(t).is_some())
        .collect();
    if goals.contains(&from.tile()) {
        return Some(Vec::new());
    }
    let (mut waypoints, end) = descend(grid, from.tile(), &goals)?;
    waypoints.push(end.center());
    Some(waypoints)
}

/// Walks the integration field from `start` to the nearest goal.
///
/// Returns the waypoints where the direction changes (not including the end)
/// and the goal tile reached.
fn descend(grid: &Grid, start: Tile, goals: &[Tile]) -> Option<(Vec<Phys2>, Tile)> {
    if goals.is_empty() {
        return None;
    }
    grid.cost(start)?;
    let map = grid.map();
    let field = integrate(grid, goals);
    let at = |t: Tile| map.index(t).map_or(u32::MAX, |i| field[i]);
    if at(start) == u32::MAX {
        return None;
    }

    let mut waypoints = Vec::new();
    let mut current = start;
    let mut direction = None;
    while at(current) != 0 {
        let (next, step) = steps(grid, current)
            .min_by_key(|&(t, _)| at(t))
            .expect("a reachable tile has a cheaper neighbour");
        if direction.is_some_and(|d| d != step) {
            waypoints.push(current.center());
        }
        direction = Some(step);
        current = next;
    }
    Some((waypoints, current))
}

/// Every tile's cost to reach the nearest goal; `u32::MAX` where unreachable.
fn integrate(grid: &Grid, goals: &[Tile]) -> Vec<u32> {
    let map = grid.map();
    let width = i32::from(map.width());
    let tile_of = |i: u32| {
        let i = i32::try_from(i).expect("map index fits i32");
        Tile::new(i % width, i / width)
    };
    let index =
        |t: Tile| u32::try_from(map.index(t).expect("tile on map")).expect("map index fits u32");

    let mut field = vec![u32::MAX; usize::from(map.width()) * usize::from(map.height())];
    let mut open = BinaryHeap::new();
    for &goal in goals {
        field[index(goal) as usize] = 0;
        open.push(Reverse((0u32, index(goal))));
    }
    while let Some(Reverse((dist, i))) = open.pop() {
        if dist > field[i as usize] {
            continue;
        }
        let tile = tile_of(i);
        // A unit on `n` reaches `tile` by leaving `n`, so the move pays `n`'s cost.
        for (n, step) in steps(grid, tile) {
            let weight = if step.0 != 0 && step.1 != 0 { 14 } else { 10 };
            let d = dist + weight * grid.cost(n).expect("steps only yields passable tiles");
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
fn steps<'a>(grid: &'a Grid, from: Tile) -> impl Iterator<Item = (Tile, (i32, i32))> + 'a {
    let passable =
        move |ne: i32, se: i32| grid.cost(Tile::new(from.ne + ne, from.se + se)).is_some();
    NEIGHBOURS.into_iter().filter_map(move |(ne, se)| {
        let diagonal_clear = ne == 0 || se == 0 || (passable(ne, 0) && passable(0, se));
        (passable(ne, se) && diagonal_clear)
            .then(|| (Tile::new(from.ne + ne, from.se + se), (ne, se)))
    })
}

#[cfg(test)]
mod tests {
    use super::{find_path, find_path_next_to};
    use crate::grid::{Grid, footprint_tiles};
    use crate::map::Map;
    use oar_core::{Fixed, Phys2, Tile};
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

    fn open(map: &Map) -> Vec<bool> {
        vec![false; usize::from(map.width()) * usize::from(map.height())]
    }

    fn path(map: &Map, from: Phys2, to: Phys2) -> Option<Vec<Phys2>> {
        let data = data();
        let blocked = open(map);
        find_path(&Grid::new(map, &data, &blocked), from, to)
    }

    #[test]
    fn straight_and_diagonal_lines_need_no_waypoints() {
        let map = Map::new(10, 10, GRASS);
        assert_eq!(path(&map, c(1, 1), c(6, 1)), Some(vec![c(6, 1)]));
        assert_eq!(path(&map, c(1, 1), c(5, 5)), Some(vec![c(5, 5)]));
    }

    #[test]
    fn same_tile_goes_straight_to_target() {
        let map = Map::new(4, 4, GRASS);
        let target = Phys2::new(Fixed::from_ratio(9, 4), Fixed::from_ratio(11, 4));
        assert_eq!(path(&map, c(2, 2), target), Some(vec![target]));
    }

    #[test]
    fn path_goes_around_a_wall() {
        let mut map = Map::new(10, 10, GRASS);
        for se in 0..8 {
            map.set(Tile::new(5, se), FOREST);
        }
        let p = path(&map, c(2, 2), c(8, 2)).unwrap();
        assert!(p.len() > 1);
        assert_eq!(*p.last().unwrap(), c(8, 2));
        assert!(p.iter().all(|w| map.get(w.tile()) == Some(GRASS)));
        assert!(p.iter().any(|w| w.tile().se >= 8), "{p:?}");
    }

    #[test]
    fn impassable_or_outside_target_has_no_path() {
        let mut map = Map::new(10, 10, GRASS);
        map.set(Tile::new(7, 7), WATER);
        assert_eq!(path(&map, c(1, 1), c(7, 7)), None);
        assert_eq!(path(&map, c(1, 1), c(12, 1)), None);
    }

    #[test]
    fn enclosed_target_has_no_path() {
        let mut map = Map::new(10, 10, GRASS);
        for (ne, se) in [(7, 7), (8, 7), (9, 7), (7, 8), (7, 9)] {
            map.set(Tile::new(ne, se), WATER);
        }
        assert_eq!(path(&map, c(1, 1), c(8, 8)), None);
    }

    #[test]
    fn diagonals_do_not_cut_corners() {
        let mut map = Map::new(3, 3, GRASS);
        map.set(Tile::new(1, 0), FOREST);
        assert_eq!(path(&map, c(0, 0), c(1, 1)), Some(vec![c(0, 1), c(1, 1)]));
        map.set(Tile::new(0, 1), FOREST);
        assert_eq!(path(&map, c(0, 0), c(1, 1)), None);
    }

    #[test]
    fn expensive_terrain_is_avoided_when_cheaper_detour_exists() {
        let mut map = Map::new(9, 5, GRASS);
        for se in 0..4 {
            map.set(Tile::new(4, se), TerrainId(3));
            map.set(Tile::new(5, se), TerrainId(3));
        }
        let p = path(&map, c(1, 1), c(7, 1)).unwrap();
        assert!(p.iter().all(|w| map.get(w.tile()) == Some(GRASS)), "{p:?}");
    }

    #[test]
    fn blocked_tiles_are_avoided_and_cannot_be_targets() {
        let map = Map::new(10, 10, GRASS);
        let data = data();
        let mut blocked = open(&map);
        for se in 0..8 {
            blocked[map.index(Tile::new(5, se)).unwrap()] = true;
        }
        let grid = Grid::new(&map, &data, &blocked);
        let p = find_path(&grid, c(2, 2), c(8, 2)).unwrap();
        assert!(p.iter().any(|w| w.tile().se >= 8), "{p:?}");
        assert_eq!(find_path(&grid, c(2, 2), c(5, 3)), None);
    }

    #[test]
    fn next_to_ends_beside_the_area_never_inside() {
        let map = Map::new(12, 12, GRASS);
        let data = data();
        let mut blocked = open(&map);
        let area = (Tile::new(6, 6), 2);
        for t in footprint_tiles(area.0, area.1) {
            blocked[map.index(t).unwrap()] = true;
        }
        let grid = Grid::new(&map, &data, &blocked);
        let p = find_path_next_to(&grid, c(1, 1), area).unwrap();
        let end = p.last().unwrap().tile();
        assert_eq!(*p.last().unwrap(), end.center());
        assert!(footprint_tiles(area.0, area.1).all(|t| t != end));
        assert!(
            (5..=8).contains(&end.ne) && (5..=8).contains(&end.se),
            "{end:?}"
        );
        assert!(p.iter().all(|w| grid.cost(w.tile()).is_some()));
    }

    #[test]
    fn already_next_to_needs_no_path() {
        let map = Map::new(8, 8, GRASS);
        let data = data();
        let blocked = open(&map);
        let grid = Grid::new(&map, &data, &blocked);
        assert_eq!(
            find_path_next_to(&grid, c(2, 3), (Tile::new(3, 3), 1)),
            Some(vec![])
        );
    }

    #[test]
    fn unreachable_area_has_no_path() {
        let mut map = Map::new(8, 8, WATER);
        map.set(Tile::new(0, 0), GRASS);
        map.set(Tile::new(5, 5), GRASS);
        let data = data();
        let blocked = open(&map);
        let grid = Grid::new(&map, &data, &blocked);
        assert_eq!(
            find_path_next_to(&grid, c(0, 0), (Tile::new(6, 6), 1)),
            None
        );
    }
}
