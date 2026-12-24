//! Tile-based flow-field pathfinding, after openage's pathfinder
//! (Emerson, "Crowd Pathfinding and Steering Using Flow Field Tiles").
//!
//! An integration field holds every tile's cost to reach the goal; the path
//! descends it from the start. Straight steps cost 10 per terrain cost unit,
//! diagonal steps 14, and diagonals never cut past an impassable tile.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Mutex;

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
    if from.tile() == target || clear_line(grid, from, to) {
        return Some(vec![to]);
    }
    let (mut waypoints, _) = descend(grid, from.tile(), &[target])?;
    waypoints.push(to);
    Some(waypoints)
}

/// Samples per tile along a straight line.
const LINE_SAMPLES_PER_TILE: i64 = 8;

/// Whether the straight line from `from` to `to` crosses only passable
/// tiles of the same cost as `from`'s, never squeezing diagonally between
/// two impassable corners. Such a line is the best path.
pub(crate) fn clear_line(grid: &Grid, from: Phys2, to: Phys2) -> bool {
    let Some(cost) = grid.cost(from.tile()) else {
        return false;
    };
    let delta = to - from;
    let length = delta.length();
    let samples = ((length.raw() * LINE_SAMPLES_PER_TILE) >> oar_core::Fixed::FRAC_BITS) + 1;
    let mut last = from.tile();
    for i in 1..=samples {
        let tile = (from + delta.scale(oar_core::Fixed::from_ratio(i, samples))).tile();
        if tile == last {
            continue;
        }
        if grid.cost(tile) != Some(cost) {
            return false;
        }
        // A diagonal step needs both tiles beside it open.
        if tile.ne != last.ne
            && tile.se != last.se
            && (grid.cost(Tile::new(tile.ne, last.se)) != Some(cost)
                || grid.cost(Tile::new(last.ne, tile.se)) != Some(cost))
        {
            return false;
        }
        last = tile;
    }
    true
}

/// Finds a path from `from` to the centre of a passable tile next to a square
/// `(anchor, size)`, such as a tree or a building.
///
/// Returns an empty path if `from` is already on such a tile, `None` if none is reachable.
pub fn find_path_next_to(grid: &Grid, from: Phys2, area: (Tile, u8)) -> Option<Vec<Phys2>> {
    let goals = tiles_next_to(grid, area);
    if goals.contains(&from.tile()) {
        return Some(Vec::new());
    }
    let (mut waypoints, end) = descend(grid, from.tile(), &goals)?;
    waypoints.push(end.center());
    Some(waypoints)
}

/// The passable tiles around a square `(anchor, size)`.
pub(crate) fn tiles_next_to(grid: &Grid, (anchor, size): (Tile, u8)) -> Vec<Tile> {
    let size = i32::from(size);
    let inside = |t: Tile| {
        (anchor.ne..anchor.ne + size).contains(&t.ne)
            && (anchor.se..anchor.se + size).contains(&t.se)
    };
    let Ok(around) = u8::try_from(size + 2) else {
        return Vec::new();
    };
    footprint_tiles(Tile::new(anchor.ne - 1, anchor.se - 1), around)
        .filter(|&t| !inside(t) && grid.cost(t).is_some())
        .collect()
}

/// Whether there is a way from `from` to any of `goals`, without finding it:
/// cheap once the grid's regions are known.
pub(crate) fn connects(grid: &Grid, from: Phys2, goals: &[Tile]) -> bool {
    match grid.fields {
        Some(cache) => grid.cost(from.tile()).is_some() && cache.connects(grid, from.tile(), goals),
        None => descend(grid, from.tile(), goals).is_some(),
    }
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
    match grid.fields {
        Some(cache) => {
            if !cache.connects(grid, start, goals) {
                return None;
            }
            cache.walk(grid, goals, start)
        }
        None => walk_down(grid, start, &integrate(grid, goals, Some(start))),
    }
}

/// Most goal sets a cache remembers between two emptyings.
const CACHED_GOALS: usize = 64;

/// Searches shared by units heading for the same goals, such as an army
/// sent at one building or villagers sent to one tree. A shared search
/// carries on only as far as each new unit needs: the costs it has settled
/// are final, so every unit walks the path it would find alone.
///
/// It also knows which passable tiles connect, so a search for goals walled
/// off from its start gives up at once instead of filling the whole map.
#[derive(Default)]
pub struct FieldCache(Mutex<Cached>);

#[derive(Default)]
struct Cached {
    /// Goals, their search and when it was last used.
    searches: Vec<(Vec<Tile>, Search, u64)>,
    /// Counts uses, to know which search is the stalest.
    uses: u64,
    /// Each tile's connected region; `u32::MAX` where impassable.
    regions: Option<Vec<u32>>,
}

impl FieldCache {
    /// Forgets the searches, keeping what connects; for a new tick, so
    /// memory stays bounded.
    pub fn new_tick(&self) {
        self.0.lock().expect("not poisoned").searches.clear();
    }

    /// Forgets everything, for when the costs have changed.
    pub fn clear(&self) {
        *self.0.lock().expect("not poisoned") = Cached::default();
    }

    /// Whether a search for `goals` is kept.
    pub fn remembers(&self, goals: &[Tile]) -> bool {
        let cached = self.0.lock().expect("not poisoned");
        cached.searches.iter().any(|(g, ..)| g == goals)
    }

    /// Whether the regions have been worked out since the last emptying.
    pub fn knows_regions(&self) -> bool {
        self.0.lock().expect("not poisoned").regions.is_some()
    }

    /// Whether any goal lies in `start`'s region.
    fn connects(&self, grid: &Grid, start: Tile, goals: &[Tile]) -> bool {
        let mut cached = self.0.lock().expect("not poisoned");
        let regions = cached.regions.get_or_insert_with(|| regions(grid));
        let map = grid.map();
        let region = |t: Tile| map.index(t).map_or(u32::MAX, |i| regions[i]);
        let own = region(start);
        own != u32::MAX && goals.iter().any(|&g| region(g) == own)
    }

    /// Walks down from `start` to `goals` on the shared search.
    fn walk(&self, grid: &Grid, goals: &[Tile], start: Tile) -> Option<(Vec<Phys2>, Tile)> {
        let mut cached = self.0.lock().expect("not poisoned");
        cached.uses += 1;
        let now = cached.uses;
        let searches = &mut cached.searches;
        let at = match searches.iter().position(|(g, ..)| g == goals) {
            Some(at) => at,
            None if searches.len() < CACHED_GOALS => {
                searches.push((goals.to_vec(), Search::new(grid, goals), now));
                searches.len() - 1
            }
            None => {
                // The stalest search makes room.
                let stalest = (0..searches.len())
                    .min_by_key(|&k| searches[k].2)
                    .expect("the cache is full");
                searches[stalest] = (goals.to_vec(), Search::new(grid, goals), now);
                stalest
            }
        };
        searches[at].2 = now;
        let search = &mut searches[at].1;
        if !search.has_settled(grid, start) {
            search.run(grid, Some(start));
        }
        walk_down(grid, start, &search.field)
    }
}

impl Clone for FieldCache {
    /// A copy starts empty: fields are only a shortcut.
    fn clone(&self) -> Self {
        FieldCache::default()
    }
}

impl std::fmt::Debug for FieldCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FieldCache")
    }
}

/// Walks down `field` from `start` to a goal: the waypoints where the
/// direction changes (not including the end) and the goal tile reached.
fn walk_down(grid: &Grid, start: Tile, field: &[u32]) -> Option<(Vec<Phys2>, Tile)> {
    let map = grid.map();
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
///
/// With `until`, it stops once that tile's cost is final. Every tile
/// cheaper than it is final by then, and walking down from it only visits
/// cheaper tiles, so the path is the same as on the complete field.
fn integrate(grid: &Grid, goals: &[Tile], until: Option<Tile>) -> Vec<u32> {
    let mut search = Search::new(grid, goals);
    search.run(grid, until);
    search.field
}

/// A cost field being filled outward from its goals, cheapest tile first,
/// which can stop at any tile and later carry on.
struct Search {
    field: Vec<u32>,
    /// Tiles whose cost is final.
    settled: Vec<bool>,
    open: BinaryHeap<Reverse<(u32, u32)>>,
}

impl Search {
    fn new(grid: &Grid, goals: &[Tile]) -> Search {
        let map = grid.map();
        let tiles = usize::from(map.width()) * usize::from(map.height());
        let mut search = Search {
            field: vec![u32::MAX; tiles],
            settled: vec![false; tiles],
            open: BinaryHeap::new(),
        };
        for &goal in goals {
            let i = map.index(goal).expect("goals are on the map");
            search.field[i] = 0;
            search
                .open
                .push(Reverse((0, u32::try_from(i).expect("map index fits u32"))));
        }
        search
    }

    /// Whether `t`'s cost is final.
    fn has_settled(&self, grid: &Grid, t: Tile) -> bool {
        grid.map().index(t).is_some_and(|i| self.settled[i]) || self.open.is_empty()
    }

    /// Settles tiles until `until` is settled, or all of them.
    fn run(&mut self, grid: &Grid, until: Option<Tile>) {
        let map = grid.map();
        let width = i32::from(map.width());
        let tile_of = |i: u32| {
            let i = i32::try_from(i).expect("map index fits i32");
            Tile::new(i % width, i / width)
        };
        let stop = until.and_then(|t| map.index(t));
        if stop.is_some_and(|i| self.settled[i]) {
            return;
        }
        while let Some(Reverse((dist, i))) = self.open.pop() {
            if self.settled[i as usize] {
                continue;
            }
            self.settled[i as usize] = true;
            let tile = tile_of(i);
            // A unit on `n` reaches `tile` by leaving `n`, so the move pays `n`'s cost.
            for (n, step) in steps(grid, tile) {
                let weight = if step.0 != 0 && step.1 != 0 { 14 } else { 10 };
                let d = dist + weight * grid.cost(n).expect("steps only yields passable tiles");
                let j = map.index(n).expect("steps stay on the map");
                if d < self.field[j] {
                    self.field[j] = d;
                    self.open
                        .push(Reverse((d, u32::try_from(j).expect("map index fits u32"))));
                }
            }
            if stop == Some(i as usize) {
                return;
            }
        }
    }
}

/// Labels the passable tiles by connected region. Steps never cut corners,
/// so a diagonal step joins tiles already joined through a side: regions
/// only need the four side neighbours.
fn regions(grid: &Grid) -> Vec<u32> {
    let map = grid.map();
    let (width, height) = (i32::from(map.width()), i32::from(map.height()));
    let mut labels = vec![u32::MAX; usize::from(map.width()) * usize::from(map.height())];
    let mut next = 0;
    let mut stack = Vec::new();
    for se in 0..height {
        for ne in 0..width {
            let t = Tile::new(ne, se);
            let i = map.index(t).expect("on the map");
            if labels[i] != u32::MAX || grid.cost(t).is_none() {
                continue;
            }
            labels[i] = next;
            stack.push(t);
            while let Some(t) = stack.pop() {
                for (dne, dse) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let n = Tile::new(t.ne + dne, t.se + dse);
                    if let Some(j) = map.index(n)
                        && labels[j] == u32::MAX
                        && grid.cost(n).is_some()
                    {
                        labels[j] = next;
                        stack.push(n);
                    }
                }
            }
            next += 1;
        }
    }
    labels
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

    #[test]
    fn a_clear_straight_line_is_walked_at_any_angle() {
        let map = Map::new(20, 20, GRASS);
        assert_eq!(path(&map, c(1, 1), c(15, 6)), Some(vec![c(15, 6)]));
    }

    #[test]
    fn a_line_blocked_or_over_other_terrain_is_searched_instead() {
        let mut map = Map::new(20, 20, GRASS);
        map.set(Tile::new(8, 3), FOREST);
        let around = path(&map, c(1, 1), c(15, 6)).unwrap();
        assert!(
            around.len() > 1,
            "the forest tile is on the line: {around:?}"
        );
        let mut map = Map::new(20, 20, GRASS);
        map.set(Tile::new(8, 3), TerrainId(3));
        let costly = path(&map, c(1, 1), c(15, 6)).unwrap();
        assert!(
            costly.len() > 1,
            "costlier terrain is not crossed blindly: {costly:?}"
        );
    }

    #[test]
    fn a_diagonal_line_does_not_squeeze_between_blocked_corners() {
        let mut map = Map::new(10, 10, GRASS);
        map.set(Tile::new(3, 2), FOREST);
        map.set(Tile::new(2, 3), FOREST);
        let p = path(&map, c(1, 1), c(5, 5)).unwrap();
        assert!(p.len() > 1, "goes around: {p:?}");
    }

    /// Every path search on a random map of walls and costly terrain gives
    /// the same path as walking down the complete field.
    #[test]
    fn stopping_the_field_at_the_start_changes_no_path() {
        use super::{descend, integrate, walk_down};

        let data = data();
        let mut map = Map::new(40, 40, GRASS);
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            seed >> 16
        };
        for _ in 0..500 {
            let t = Tile::new((next() % 40) as i32, (next() % 40) as i32);
            map.set(t, [FOREST, WATER, TerrainId(3)][(next() % 3) as usize]);
        }
        let mut blocked = open(&map);
        for _ in 0..80 {
            blocked[(next() % 1600) as usize] = true;
        }
        let grid = Grid::new(&map, &data, &blocked);
        let mut compared = 0;
        for _ in 0..300 {
            let from = Tile::new((next() % 40) as i32, (next() % 40) as i32);
            let goals = [Tile::new((next() % 40) as i32, (next() % 40) as i32)];
            if grid.cost(from).is_none() || grid.cost(goals[0]).is_none() {
                continue;
            }
            let full = integrate(&grid, &goals, None);
            assert_eq!(
                descend(&grid, from, &goals),
                walk_down(&grid, from, &full),
                "from {from:?} to {goals:?}"
            );
            compared += 1;
        }
        assert!(compared > 100, "enough searches compared: {compared}");
    }

    /// Searches sharing a cache, many to the same goals, find the paths
    /// they find alone.
    #[test]
    fn shared_fields_change_no_path() {
        use super::{FieldCache, find_path_next_to};

        let data = data();
        let mut map = Map::new(30, 30, GRASS);
        for se in 3..27 {
            map.set(Tile::new(15, se), FOREST);
        }
        let blocked = open(&map);
        let alone = Grid::new(&map, &data, &blocked);
        let cache = FieldCache::default();
        let shared = alone.with_fields(&cache);
        for round in 0..3 {
            for ne in 0..10 {
                let from = c(ne, (ne * 3 + round) % 30);
                assert_eq!(
                    find_path(&shared, from, c(25, 10)),
                    find_path(&alone, from, c(25, 10))
                );
                let area = (Tile::new(22, 20), 3);
                assert_eq!(
                    find_path_next_to(&shared, from, area),
                    find_path_next_to(&alone, from, area)
                );
            }
        }
    }

    /// Many one-off searches do not push out a search an army keeps using.
    #[test]
    fn a_busy_search_keeps_its_place_in_the_cache() {
        use super::{CACHED_GOALS, FieldCache};

        let data = data();
        let mut map = Map::new(60, 60, GRASS);
        // A wall with a gap, so no path is a straight line.
        for se in 0..55 {
            map.set(Tile::new(30, se), FOREST);
        }
        let blocked = open(&map);
        let cache = FieldCache::default();
        let grid = Grid::new(&map, &data, &blocked).with_fields(&cache);
        let target = c(58, 2);
        let one_off = |i: i32| c(i % 25 + 33, i / 25 + 5);
        // The cache fills with one-off goals first, as villagers sent to
        // their own trees fill it.
        for i in 0..CACHED_GOALS as i32 {
            find_path(&grid, c(1, 1), one_off(i));
        }
        for i in 0..CACHED_GOALS as i32 * 2 {
            if i % 8 == 0 {
                find_path(&grid, c(0, i % 50), target);
            }
            find_path(&grid, c(1, 1), one_off(CACHED_GOALS as i32 + i));
        }
        assert!(
            cache.remembers(&[target.tile()]),
            "the army's goal stays cached"
        );
    }

    /// A goal walled off from the start has no path, with or without
    /// shared fields, and the cache knows it from the regions alone.
    #[test]
    fn walled_off_goals_have_no_path() {
        use super::{FieldCache, find_path_next_to};

        let data = data();
        let mut map = Map::new(30, 30, GRASS);
        for t in 0..30 {
            map.set(Tile::new(15, t), WATER);
        }
        let blocked = open(&map);
        let alone = Grid::new(&map, &data, &blocked);
        let cache = FieldCache::default();
        let shared = alone.with_fields(&cache);
        for grid in [alone, shared] {
            assert_eq!(find_path(&grid, c(2, 2), c(25, 25)), None);
            assert_eq!(
                find_path_next_to(&grid, c(2, 2), (Tile::new(22, 20), 2)),
                None
            );
            assert!(find_path(&grid, c(2, 2), c(10, 25)).is_some());
        }
        assert!(cache.knows_regions(), "the regions were worked out");
    }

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
