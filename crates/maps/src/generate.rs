//! Generating a map and its start units from a parsed script.

use std::collections::BTreeMap;

use oar_core::{Fixed, Rng, Tile};
use oar_data::{GameData, TerrainId, UnitTypeId};
use oar_sim::{Map, PlayerId, StartUnit};

use crate::MapIds;
use crate::script::{Command, Script, Value};

/// A generated map with its start units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generated {
    pub map: Map,
    pub units: Vec<StartUnit>,
    /// Each player's start tile.
    pub starts: Vec<Tile>,
    /// Commands and attributes not supported, and things that could not be
    /// placed, counted by name.
    pub skipped: BTreeMap<String, usize>,
}

/// The side of a map without `override_map_size`: tiny.
const DEFAULT_SIZE: u16 = 120;

/// Scripts scale counts against a 100 by 100 map.
const SCALE_BASE: i64 = 10_000;

/// cos and sin of 16 directions, times 65536.
const DIRECTIONS: [(i64, i64); 16] = [
    (65536, 0),
    (60547, 25080),
    (46341, 46341),
    (25080, 60547),
    (0, 65536),
    (-25080, 60547),
    (-46341, 46341),
    (-60547, 25080),
    (-65536, 0),
    (-60547, -25080),
    (-46341, -46341),
    (-25080, -60547),
    (0, -65536),
    (25080, -60547),
    (46341, -46341),
    (60547, -25080),
];

/// Attributes of `create_object` that generation reads.
const OBJECT_ATTRIBUTES: [&str; 17] = [
    "number_of_objects",
    "number_of_groups",
    "group_placement_radius",
    "set_place_for_every_player",
    "min_distance_to_players",
    "max_distance_to_players",
    "terrain_to_place_on",
    "set_gaia_object_only",
    "set_scaling_to_map_size",
    "set_scale_by_groups",
    "set_scale_by_size",
    "min_distance_group_placement",
    "temp_min_distance_group_placement",
    "second_object",
    "set_tight_grouping",
    "find_closest",
    "min_distance_to_map_edge",
];

/// Attributes of `create_terrain` that generation reads.
const TERRAIN_ATTRIBUTES: [&str; 8] = [
    "spacing_to_other_terrain_types",
    "base_terrain",
    "number_of_clumps",
    "number_of_tiles",
    "land_percent",
    "set_scale_by_groups",
    "set_scale_by_size",
    "set_avoid_player_start_areas",
];

/// Attributes of `create_land` and `create_player_lands` that generation reads.
const LAND_ATTRIBUTES: [&str; 5] = [
    "terrain_type",
    "base_size",
    "number_of_tiles",
    "land_percent",
    "land_position",
];

fn whole(v: Fixed) -> i64 {
    v.raw() >> Fixed::FRAC_BITS
}

struct Generator<'a> {
    ids: &'a MapIds,
    data: &'a GameData,
    rng: &'a mut Rng,
    size: i32,
    /// Each tile's terrain as a `.dat` id, placeholders included; only the
    /// finished map is converted.
    ground: Vec<u32>,
    /// Which land owns each tile.
    land: Vec<Option<u16>>,
    occupied: Vec<bool>,
    starts: Vec<Tile>,
    units: Vec<StartUnit>,
    skipped: BTreeMap<String, usize>,
}

impl Generator<'_> {
    fn skip(&mut self, what: impl Into<String>) {
        *self.skipped.entry(what.into()).or_default() += 1;
    }

    fn index(&self, t: Tile) -> Option<usize> {
        (t.ne >= 0 && t.se >= 0 && t.ne < self.size && t.se < self.size)
            .then(|| (t.se * self.size + t.ne) as usize)
    }

    /// A `.dat` terrain id from a script value.
    fn terrain(&self, v: &Value) -> Option<u32> {
        u32::try_from(whole(v.number()?)).ok()
    }

    /// The converted terrain of a `.dat` id, if it was converted.
    fn converted(&self, id: u32) -> Option<TerrainId> {
        self.data.terrain_id(self.ids.terrains.get(&id)?)
    }

    fn ground_at(&self, t: Tile) -> Option<u32> {
        self.index(t).map(|i| self.ground[i])
    }

    fn unit(&self, v: &Value) -> Option<UnitTypeId> {
        let id = u32::try_from(whole(v.number()?)).ok()?;
        self.data.unit_type_id(self.ids.units.get(&id)?)
    }

    fn below(&mut self, n: i64) -> i64 {
        i64::from(self.rng.below(u32::try_from(n.max(1)).unwrap_or(u32::MAX)))
    }

    fn tiles(&self) -> i64 {
        i64::from(self.size) * i64::from(self.size)
    }

    /// Grows a region from `seeds` onto tiles `allowed` accepts until it has
    /// `target` tiles, in random order; returns the region.
    fn grow(
        &mut self,
        seeds: Vec<Tile>,
        target: i64,
        allowed: &dyn Fn(&Self, Tile) -> bool,
    ) -> Vec<Tile> {
        let mut taken = vec![false; self.land.len()];
        let mut region = Vec::new();
        let mut frontier = Vec::new();
        for seed in seeds {
            if let Some(i) = self.index(seed)
                && !taken[i]
                && allowed(self, seed)
            {
                taken[i] = true;
                region.push(seed);
                frontier.push(seed);
            }
        }
        while (region.len() as i64) < target && !frontier.is_empty() {
            let pick = self.below(frontier.len() as i64) as usize;
            let tile = frontier[pick];
            let next = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .map(|(dn, ds)| Tile::new(tile.ne + dn, tile.se + ds));
            let open: Vec<Tile> = next
                .into_iter()
                .filter(|&t| self.index(t).is_some_and(|i| !taken[i]) && allowed(self, t))
                .collect();
            if open.is_empty() {
                frontier.swap_remove(pick);
                continue;
            }
            let t = open[self.below(open.len() as i64) as usize];
            taken[self.index(t).expect("checked")] = true;
            region.push(t);
            frontier.push(t);
        }
        region
    }

    fn count(&self, command: &Command, scale: &str) -> Option<i64> {
        let tiles = command
            .attribute("number_of_tiles")
            .and_then(|a| a.args.first())
            .and_then(Value::number)
            .map(whole);
        let percent = command
            .attribute("land_percent")
            .and_then(|a| a.args.first())
            .and_then(Value::number)
            .map(|p| whole(p) * self.tiles() / 100);
        let n = tiles.or(percent)?;
        Some(if command.attribute(scale).is_some() {
            n * self.tiles() / SCALE_BASE
        } else {
            n
        })
    }

    /// `players` is how many lands share `land_percent`: DE divides the
    /// percentage of player lands among the players (its scripting guide:
    /// 20% for two players is 10% each).
    /// How many tiles a land grows to: `number_of_tiles` as it is, or each
    /// land's share of `land_percent`.
    fn land_target(&self, command: &Command, players: i64) -> i64 {
        let tiles = command
            .attribute("number_of_tiles")
            .and_then(|a| a.args.first())
            .and_then(Value::number)
            .map(whole);
        let percent = command
            .attribute("land_percent")
            .and_then(|a| a.args.first())
            .and_then(Value::number)
            .map(|p| whole(p) * self.tiles() / 100 / players.max(1));
        tiles.or(percent).unwrap_or(0)
    }

    fn land(&mut self, command: &Command, at: Tile, owner: u16, players: i64) {
        let arg = |name: &str| {
            command
                .attribute(name)
                .and_then(|a| a.args.first())
                .and_then(Value::number)
                .map(whole)
        };
        let base = arg("base_size").unwrap_or(3);
        let terrain = command
            .attribute("terrain_type")
            .and_then(|a| a.args.first())
            .and_then(|v| self.terrain(v));
        let mut seeds = Vec::new();
        for dn in -base..=base {
            for ds in -base..=base {
                seeds.push(Tile::new(at.ne + dn as i32, at.se + ds as i32));
            }
        }
        let target = self.land_target(command, players).max(seeds.len() as i64);
        let region = self.grow(seeds, target, &|g, t| {
            g.index(t)
                .is_some_and(|i| g.land[i].is_none_or(|l| l == owner))
        });
        for t in region {
            let i = self.index(t).expect("in the region");
            self.land[i] = Some(owner);
            if let Some(terrain) = terrain {
                self.ground[i] = terrain;
            }
        }
    }

    fn lands(&mut self, script: &Script) {
        let Some(section) = script.section("LAND_GENERATION") else {
            return;
        };
        let mut next_land = u16::try_from(self.starts.len()).unwrap_or(0);
        for command in &section.commands {
            match command.name.as_str() {
                "base_terrain" => {}
                "create_player_lands" => {
                    let players = self.starts.len() as i64;
                    for (p, start) in self.starts.clone().into_iter().enumerate() {
                        self.land(command, start, p as u16, players);
                    }
                }
                "create_land" => {
                    let position = command.attribute("land_position").map(|a| {
                        a.args
                            .iter()
                            .filter_map(Value::number)
                            .map(whole)
                            .collect::<Vec<_>>()
                    });
                    let at = match position.as_deref() {
                        Some([x, y, ..]) => Tile::new(
                            (x * i64::from(self.size) / 100) as i32,
                            (y * i64::from(self.size) / 100) as i32,
                        ),
                        _ => Tile::new(
                            self.below(i64::from(self.size)) as i32,
                            self.below(i64::from(self.size)) as i32,
                        ),
                    };
                    self.land(command, at, next_land, 1);
                    next_land += 1;
                }
                other => self.skip(other),
            }
            if command.name.starts_with("create_") {
                for a in command
                    .attributes
                    .iter()
                    .filter(|a| !LAND_ATTRIBUTES.contains(&a.name.as_str()))
                {
                    self.skip(format!("{}.{}", command.name, a.name));
                }
            }
        }
    }

    /// `CONNECTION_GENERATION`: for `create_connect_all_players_land`, the
    /// cheapest path between the players' start tiles (by `terrain_cost`),
    /// widened by `terrain_size` and laid in `replace_terrain`'s terrain, as
    /// DE's scripting guide describes. How DE breaks ties, what an unlisted
    /// terrain costs (taken as 1 here) and how it picks the pairs are not
    /// documented: they have to be measured on DE.
    fn connections(&mut self, script: &Script) {
        let Some(section) = script.section("CONNECTION_GENERATION") else {
            return;
        };
        for command in &section.commands {
            if command.name != "create_connect_all_players_land" {
                self.skip(command.name.clone());
                continue;
            }
            // Each player joins the nearest player already joined.
            let starts = self.starts.clone();
            let mut joined = vec![0usize];
            while joined.len() < starts.len() {
                let distance = |a: Tile, b: Tile| {
                    i64::from(a.ne - b.ne).pow(2) + i64::from(a.se - b.se).pow(2)
                };
                let (from, to) = (0..starts.len())
                    .filter(|p| !joined.contains(p))
                    .flat_map(|p| joined.iter().map(move |&q| (q, p)))
                    .min_by_key(|&(q, p)| (distance(starts[q], starts[p]), q, p))
                    .expect("a player is left");
                self.connect(command, starts[from], starts[to]);
                joined.push(to);
            }
        }
    }

    fn connect(&mut self, command: &Command, from: Tile, to: Tile) {
        let pairs = |name: &str| -> Vec<(u32, Vec<i64>)> {
            command
                .attributes
                .iter()
                .filter(|a| a.name == name)
                .filter_map(|a| {
                    let mut numbers = a.args.iter().filter_map(Value::number).map(whole);
                    let terrain = u32::try_from(numbers.next()?).ok()?;
                    Some((terrain, numbers.collect()))
                })
                .collect()
        };
        let cost: BTreeMap<u32, i64> = pairs("terrain_cost")
            .into_iter()
            .filter_map(|(t, v)| Some((t, *v.first()?)))
            .collect();
        let replace: BTreeMap<u32, u32> = pairs("replace_terrain")
            .into_iter()
            .filter_map(|(t, v)| Some((t, u32::try_from(*v.first()?).ok()?)))
            .collect();
        let size: BTreeMap<u32, (i64, i64)> = pairs("terrain_size")
            .into_iter()
            .filter_map(|(t, v)| Some((t, (*v.first()?, v.get(1).copied().unwrap_or(0)))))
            .collect();
        let (Some(start), Some(goal)) = (self.index(from), self.index(to)) else {
            return;
        };
        let side = self.size as usize;
        let mut best = vec![i64::MAX; self.ground.len()];
        let mut before = vec![usize::MAX; self.ground.len()];
        let mut queue = std::collections::BinaryHeap::new();
        best[start] = 0;
        queue.push(std::cmp::Reverse((0i64, start)));
        while let Some(std::cmp::Reverse((so_far, i))) = queue.pop() {
            if i == goal {
                break;
            }
            if so_far > best[i] {
                continue;
            }
            let (x, y) = (i % side, i / side);
            let next = [
                (x > 0).then(|| i - 1),
                (x + 1 < side).then(|| i + 1),
                (y > 0).then(|| i - side),
                (y + 1 < side).then(|| i + side),
            ];
            for j in next.into_iter().flatten() {
                let step = cost.get(&self.ground[j]).copied().unwrap_or(1).max(0);
                if so_far + step < best[j] {
                    best[j] = so_far + step;
                    before[j] = i;
                    queue.push(std::cmp::Reverse((best[j], j)));
                }
            }
        }
        if before[goal] == usize::MAX {
            self.skip("connections without a path");
            return;
        }
        let mut path = vec![goal];
        while *path.last().expect("not empty") != start {
            path.push(before[*path.last().expect("not empty")]);
        }
        let mut laid = Vec::new();
        for &i in &path {
            let (radius, variance) = size.get(&self.ground[i]).copied().unwrap_or((1, 0));
            let width = (radius + self.below(2 * variance + 1) - variance).max(1);
            let half = (width / 2) as i32;
            let (x, y) = ((i % side) as i32, (i / side) as i32);
            for dn in -half..=half {
                for ds in -half..=half {
                    if let Some(j) = self.index(Tile::new(x + dn, y + ds))
                        && let Some(&terrain) = replace.get(&self.ground[j])
                    {
                        laid.push((j, terrain));
                    }
                }
            }
        }
        // Replacements apply after the path is chosen, so a widened stretch
        // does not change what the rest of it replaces.
        for (j, terrain) in laid {
            self.ground[j] = terrain;
        }
    }

    fn near_start(&self, t: Tile, distance: i64) -> bool {
        self.starts.iter().any(|s| {
            i64::from(t.ne - s.ne).pow(2) + i64::from(t.se - s.se).pow(2) < distance * distance
        })
    }

    fn terrains(&mut self, script: &Script) {
        let Some(section) = script.section("TERRAIN_GENERATION") else {
            return;
        };
        for command in &section.commands {
            if command.name != "create_terrain" {
                self.skip(command.name.clone());
                continue;
            }
            for a in command
                .attributes
                .iter()
                .filter(|a| !TERRAIN_ATTRIBUTES.contains(&a.name.as_str()))
            {
                self.skip(format!("create_terrain.{}", a.name));
            }
            let Some(terrain) = command.args.first().and_then(|v| self.terrain(v)) else {
                self.skip("terrains without an id");
                continue;
            };
            // A masked terrain is a visual layer over the ground, which stays
            // what it was for later steps; layers are not drawn yet.
            if command.attribute("terrain_mask").is_some() {
                self.skip("terrain layers (terrain_mask)");
                continue;
            }
            // Without a base terrain, terrain grows on grass (0), as in the game.
            let base = Some(
                command
                    .attribute("base_terrain")
                    .and_then(|a| a.args.first())
                    .and_then(|v| self.terrain(v))
                    .unwrap_or(0),
            );
            let spacing = command
                .attribute("spacing_to_other_terrain_types")
                .and_then(|a| a.args.first())
                .and_then(Value::number)
                .map_or(0, whole);
            let near_other = self.distances(|here| Some(here) != base && here != terrain);
            let clumps = command
                .attribute("number_of_clumps")
                .and_then(|a| a.args.first())
                .and_then(Value::number)
                .map_or(1, whole);
            let clumps = if command.attribute("set_scale_by_groups").is_some() {
                clumps * self.tiles() / SCALE_BASE
            } else {
                clumps
            }
            .clamp(1, 1000);
            let total = self.count(command, "set_scale_by_size").unwrap_or(clumps);
            let avoid = command
                .attribute("set_avoid_player_start_areas")
                .map(|a| a.args.first().and_then(Value::number).map_or(13, whole));
            let near_other = &near_other;
            let allowed = move |g: &Self, t: Tile| {
                g.index(t)
                    .is_some_and(|i| i64::from(near_other[i]) > spacing)
                    && g.ground_at(t)
                        .is_some_and(|here| base.is_none_or(|b| here == b))
                    && avoid.is_none_or(|d| !g.near_start(t, d))
            };
            for _ in 0..clumps {
                let mut seed = None;
                for _ in 0..50 {
                    let t = Tile::new(
                        self.below(i64::from(self.size)) as i32,
                        self.below(i64::from(self.size)) as i32,
                    );
                    if allowed(self, t) {
                        seed = Some(t);
                        break;
                    }
                }
                let Some(seed) = seed else { continue };
                for t in self.grow(vec![seed], total / clumps, &allowed) {
                    let i = self.index(t).expect("grown on the map");
                    self.ground[i] = terrain;
                }
            }
        }
    }

    /// Each tile's distance in steps to the nearest tile whose terrain
    /// `other` accepts, capped at 255.
    fn distances(&self, other: impl Fn(u32) -> bool) -> Vec<u8> {
        let mut distance = vec![u8::MAX; self.ground.len()];
        let mut queue = std::collections::VecDeque::new();
        for (i, &terrain) in self.ground.iter().enumerate() {
            if other(terrain) {
                distance[i] = 0;
                queue.push_back(i);
            }
        }
        let size = self.size as usize;
        while let Some(i) = queue.pop_front() {
            let next = distance[i].saturating_add(1);
            let (x, y) = (i % size, i / size);
            let neighbours = [
                (x > 0).then(|| i - 1),
                (x + 1 < size).then(|| i + 1),
                (y > 0).then(|| i - size),
                (y + 1 < size).then(|| i + size),
            ];
            for j in neighbours.into_iter().flatten() {
                if distance[j] > next {
                    distance[j] = next;
                    queue.push_back(j);
                }
            }
        }
        distance
    }

    fn put(&mut self, unit_type: UnitTypeId, owner: Option<PlayerId>, center: Tile) {
        let size = i32::from(self.data.unit_type(unit_type).footprint.unwrap_or(1));
        let anchor = Tile::new(center.ne - size / 2, center.se - size / 2);
        for dn in 0..size {
            for ds in 0..size {
                if let Some(i) = self.index(Tile::new(anchor.ne + dn, anchor.se + ds)) {
                    self.occupied[i] = true;
                }
            }
        }
        self.units.push(StartUnit {
            owner,
            unit_type,
            pos: anchor.center(),
        });
    }

    fn trees(&mut self) {
        let trees: BTreeMap<u32, UnitTypeId> = self
            .ids
            .terrain_trees
            .iter()
            .filter_map(|(&id, tree)| Some((id, self.data.unit_type_id(tree)?)))
            .collect();
        for se in 0..self.size {
            for ne in 0..self.size {
                let t = Tile::new(ne, se);
                if let Some(&tree) = self.ground_at(t).and_then(|terrain| trees.get(&terrain)) {
                    self.put(tree, None, t);
                }
            }
        }
    }

    /// Whether the tile `t` is at least `edge` tiles from the map's edge.
    fn inside_edge(&self, t: Tile, edge: i32) -> bool {
        t.ne >= edge && t.se >= edge && t.ne < self.size - edge && t.se < self.size - edge
    }

    /// Whether `unit_type` fits with its centre at `t`.
    fn fits(&self, unit_type: UnitTypeId, t: Tile, on: Option<u32>) -> bool {
        let size = i32::from(self.data.unit_type(unit_type).footprint.unwrap_or(1));
        let naval = self.data.unit_type(unit_type).naval;
        let anchor = Tile::new(t.ne - size / 2, t.se - size / 2);
        (0..size).all(|dn| {
            (0..size).all(|ds| {
                let tile = Tile::new(anchor.ne + dn, anchor.se + ds);
                let Some(i) = self.index(tile) else {
                    return false;
                };
                let terrain = self.ground[i];
                // Placeholders that were not converted count as land.
                let ground = match on {
                    Some(wanted) => terrain == wanted,
                    // Sea units (fish) go in water they can be sure of: a
                    // placeholder that is converted later counts as land.
                    None if naval => self
                        .converted(terrain)
                        .is_some_and(|t| self.data.terrain(t).sea.is_some()),
                    None => self
                        .converted(terrain)
                        .is_none_or(|t| self.data.terrain(t).cost.is_some()),
                };
                !self.occupied[i] && ground
            })
        })
    }

    fn objects(&mut self, script: &Script) {
        let Some(section) = script.section("OBJECTS_GENERATION") else {
            return;
        };
        for command in &section.commands {
            if command.name != "create_object" {
                self.skip(command.name.clone());
                continue;
            }
            for a in command
                .attributes
                .iter()
                .filter(|a| !OBJECT_ATTRIBUTES.contains(&a.name.as_str()))
            {
                self.skip(format!("create_object.{}", a.name));
            }
            let arg = |name: &str| {
                command
                    .attribute(name)
                    .and_then(|a| a.args.first())
                    .and_then(Value::number)
                    .map(whole)
            };
            let primary = command.args.first().and_then(|v| self.unit(v));
            let second = command
                .attribute("second_object")
                .and_then(|a| a.args.first())
                .and_then(|v| self.unit(v));
            let every = command.attribute("set_place_for_every_player").is_some();
            let closest = command.attribute("find_closest").is_some();
            let gaia = command.attribute("set_gaia_object_only").is_some();
            let players: Vec<Option<usize>> = if every {
                (0..self.starts.len()).map(Some).collect()
            } else {
                vec![None]
            };
            let mut n = arg("number_of_objects").unwrap_or(1);
            if command.attribute("set_scaling_to_map_size").is_some() {
                n = n * self.tiles() / SCALE_BASE;
            }
            let (groups, per_group) = match arg("number_of_groups") {
                Some(g) => {
                    let g = if command.attribute("set_scale_by_groups").is_some() {
                        g * self.tiles() / SCALE_BASE
                    } else {
                        g
                    };
                    (g, n)
                }
                None => (n, 1),
            };
            let radius = if command.attribute("set_tight_grouping").is_some() {
                1
            } else {
                arg("group_placement_radius").unwrap_or(3)
            };
            let (min, max) = (
                arg("min_distance_to_players").unwrap_or(0),
                arg("max_distance_to_players"),
            );
            let spacing = arg("min_distance_group_placement")
                .or(arg("temp_min_distance_group_placement"))
                .unwrap_or(0);
            let on = command
                .attribute("terrain_to_place_on")
                .and_then(|a| a.args.first())
                .and_then(|v| self.terrain(v));
            let edge = arg("min_distance_to_map_edge").map_or(0, |v| v as i32);
            for player in players {
                if primary.is_none() {
                    self.skip("objects not converted");
                }
                let placed: Vec<UnitTypeId> = primary.into_iter().chain(second).collect();
                let Some(&first) = placed.first() else {
                    continue;
                };
                let owner = player.filter(|_| !gaia).map(|p| PlayerId(p as u8));
                let mut centres: Vec<Tile> = Vec::new();
                for _ in 0..groups.clamp(0, 500) {
                    // `find_closest` takes the nearest valid spot to the
                    // player's start, searching outwards from the minimum.
                    let nearest = player.filter(|_| closest).map(|p| {
                        let start = self.starts[p];
                        let reach = max
                            .unwrap_or(i64::from(self.size))
                            .min(i64::from(self.size)) as i32;
                        let mut spots: Vec<(i64, i32, i32)> = (-reach..=reach)
                            .flat_map(|dn| (-reach..=reach).map(move |ds| (dn, ds)))
                            .map(|(dn, ds)| {
                                (
                                    i64::from(dn).pow(2) + i64::from(ds).pow(2),
                                    start.ne + dn,
                                    start.se + ds,
                                )
                            })
                            .filter(|&(d, ..)| d >= min * min && max.is_none_or(|m| d <= m * m))
                            .collect();
                        spots.sort_unstable();
                        spots.into_iter().find_map(|(_, ne, se)| {
                            let t = Tile::new(ne, se);
                            let spaced = centres.iter().all(|&c| {
                                i64::from(t.ne - c.ne).pow(2) + i64::from(t.se - c.se).pow(2)
                                    >= spacing * spacing
                            });
                            (spaced && self.inside_edge(t, edge) && self.fits(first, t, on))
                                .then_some(t)
                        })
                    });
                    let centre = nearest.unwrap_or_else(|| {
                        (0..300).find_map(|_| {
                            let t = match player.map(|p| self.starts[p]) {
                                Some(start) => {
                                    let reach = max.unwrap_or(i64::from(self.size)) as i32;
                                    Tile::new(
                                        start.ne + self.below(i64::from(2 * reach + 1)) as i32
                                            - reach,
                                        start.se + self.below(i64::from(2 * reach + 1)) as i32
                                            - reach,
                                    )
                                }
                                None => Tile::new(
                                    self.below(i64::from(self.size)) as i32,
                                    self.below(i64::from(self.size)) as i32,
                                ),
                            };
                            let d2 = |s: Tile| {
                                i64::from(t.ne - s.ne).pow(2) + i64::from(t.se - s.se).pow(2)
                            };
                            let distance_ok = match player {
                                Some(p) => {
                                    let d = d2(self.starts[p]);
                                    d >= min * min && max.is_none_or(|m| d <= m * m)
                                }
                                None => self.starts.iter().all(|&s| d2(s) >= min * min),
                            };
                            let spaced = centres.iter().all(|&c| d2(c) >= spacing * spacing);
                            (distance_ok
                                && spaced
                                && self.inside_edge(t, edge)
                                && self.fits(first, t, on))
                            .then_some(t)
                        })
                    });
                    let Some(centre) = centre else {
                        self.skip("object groups without room");
                        continue;
                    };
                    centres.push(centre);
                    for k in 0..per_group.clamp(0, 200) {
                        let spot = if k == 0 {
                            Some(centre)
                        } else {
                            (0..60).find_map(|_| {
                                let t = Tile::new(
                                    centre.ne + self.below(2 * radius + 1) as i32 - radius as i32,
                                    centre.se + self.below(2 * radius + 1) as i32 - radius as i32,
                                );
                                (self.inside_edge(t, edge) && self.fits(first, t, on)).then_some(t)
                            })
                        };
                        let Some(spot) = spot else { continue };
                        for &unit_type in &placed {
                            if self.inside_edge(spot, edge) && self.fits(unit_type, spot, on) {
                                self.put(unit_type, owner, spot);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Generates a map for `players` from `script`, naming things through `ids`.
pub fn generate(
    script: &Script,
    ids: &MapIds,
    data: &GameData,
    players: u8,
    rng: &mut Rng,
) -> Result<Generated, String> {
    let size = script
        .section("")
        .and_then(|s| s.commands.iter().find(|c| c.name == "override_map_size"))
        .and_then(|c| c.args.first())
        .and_then(Value::number)
        .map_or(i64::from(DEFAULT_SIZE), whole)
        .clamp(20, 400) as i32;
    let base = script
        .section("LAND_GENERATION")
        .and_then(|s| s.commands.iter().find(|c| c.name == "base_terrain"))
        .and_then(|c| c.args.first())
        .and_then(Value::number)
        .and_then(|v| u32::try_from(whole(v)).ok())
        .unwrap_or(0);
    let tiles = usize::try_from(size * size).map_err(|_| "map too large")?;
    let mut g = Generator {
        ids,
        data,
        rng,
        size,
        ground: vec![base; tiles],
        land: vec![None; tiles],
        occupied: vec![false; tiles],
        starts: Vec::new(),
        units: Vec::new(),
        skipped: BTreeMap::new(),
    };
    // Players on a circle around the centre, evenly spaced from a random direction.
    let first = g.below(16);
    let radius = i64::from(size) * 38 / 100;
    for p in 0..i64::from(players) {
        let (cos, sin) = DIRECTIONS[((first + p * 16 / i64::from(players.max(1))) % 16) as usize];
        let centre = i64::from(size) / 2;
        g.starts.push(Tile::new(
            (centre + radius * cos / 65536) as i32,
            (centre + radius * sin / 65536) as i32,
        ));
    }
    for section in &script.sections {
        let handled = [
            "",
            "PLAYER_SETUP",
            "LAND_GENERATION",
            "TERRAIN_GENERATION",
            "CONNECTION_GENERATION",
            "OBJECTS_GENERATION",
        ];
        if !handled.contains(&section.name.as_str()) {
            g.skip(format!("<{}>", section.name));
        }
    }
    g.lands(script);
    g.terrains(script);
    g.connections(script);
    g.trees();
    g.objects(script);
    // The finished map: tiles whose terrain was not converted, such as
    // placeholders, take the base terrain.
    let fallback = g
        .converted(base)
        .or_else(|| data.terrain_id("grass"))
        .ok_or("the base terrain was not converted")?;
    let side = u16::try_from(size).map_err(|_| "map too large")?;
    let mut map = Map::new(side, side, fallback);
    for se in 0..size {
        for ne in 0..size {
            let t = Tile::new(ne, se);
            if let Some(terrain) = g.ground_at(t).and_then(|id| g.converted(id)) {
                map.set(t, terrain);
            }
        }
    }
    Ok(Generated {
        map,
        units: g.units,
        starts: g.starts,
        skipped: g.skipped,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use oar_core::{Rng, Tile};
    use oar_data::GameData;

    use super::{Generated, generate};
    use crate::MapIds;
    use crate::script::{Context, Script};

    fn data() -> Arc<GameData> {
        Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap())
    }

    fn ids() -> MapIds {
        let map = |pairs: &[(u32, &str)]| {
            pairs
                .iter()
                .map(|(k, v)| (*k, v.to_string()))
                .collect::<BTreeMap<_, _>>()
        };
        MapIds {
            units: map(&[
                (109, "town_center"),
                (83, "villager"),
                (66, "gold_mine"),
                (411, "tree"),
            ]),
            terrains: map(&[(0, "grass"), (6, "dirt"), (10, "forest"), (23, "water")]),
            terrain_trees: map(&[(10, "tree")]),
        }
    }

    const SCRIPT: &str = "
        override_map_size 40
        <PLAYER_SETUP> random_placement
        <LAND_GENERATION>
        base_terrain 0
        create_player_lands { terrain_type 6 base_size 3 }
        <TERRAIN_GENERATION>
        create_terrain 23 { base_terrain 0 number_of_clumps 1 number_of_tiles 40 set_avoid_player_start_areas }
        create_terrain 10 { base_terrain 0 number_of_clumps 2 number_of_tiles 30 }
        <OBJECTS_GENERATION>
        create_object 999 { second_object 109 set_place_for_every_player max_distance_to_players 0 }
        create_object 83 { set_place_for_every_player number_of_objects 3 min_distance_to_players 4 max_distance_to_players 6 }
        create_object 66 { set_place_for_every_player set_gaia_object_only number_of_objects 4 group_placement_radius 2 min_distance_to_players 8 max_distance_to_players 12 }
        create_object 66 { number_of_objects 0 unknown_attribute 5 }
        mystery_command 1
    ";

    fn generated(seed: u64) -> Generated {
        let script = Script::parse(
            SCRIPT,
            &Context::standard(2),
            &mut Rng::new(seed),
            &|_: &str| None,
        )
        .unwrap();
        generate(&script, &ids(), &data(), 2, &mut Rng::new(seed)).unwrap()
    }

    fn count(g: &Generated, data: &GameData, name: &str, owner: Option<u8>) -> usize {
        let id = data.unit_type_id(name).unwrap();
        g.units
            .iter()
            .filter(|u| u.unit_type == id && u.owner.map(|p| p.0) == owner)
            .count()
    }

    #[test]
    fn players_get_their_base_and_resources() {
        let data = data();
        let g = generated(3);
        assert_eq!((g.map.width(), g.map.height()), (40, 40));
        assert_eq!(g.starts.len(), 2);
        for p in 0..2 {
            assert_eq!(count(&g, &data, "town_center", Some(p)), 1, "player {p}");
            assert_eq!(count(&g, &data, "villager", Some(p)), 3);
        }
        assert_eq!(
            count(&g, &data, "gold_mine", None),
            8,
            "four per player, owned by gaia"
        );
        let villager = data.unit_type_id("villager").unwrap();
        for u in g.units.iter().filter(|u| u.unit_type == villager) {
            let start = g.starts[usize::from(u.owner.unwrap().0)];
            let tile = u.pos.tile();
            let d2 = (tile.ne - start.ne).pow(2) + (tile.se - start.se).pow(2);
            assert!((16..=36).contains(&d2), "villager at distance² {d2}");
        }
        assert_eq!(
            g.map.get(g.starts[0]),
            data.terrain_id("dirt"),
            "player land around the start"
        );
    }

    fn from_script(text: &str, seed: u64) -> Generated {
        let script = Script::parse(
            text,
            &Context::standard(2),
            &mut Rng::new(seed),
            &|_: &str| None,
        )
        .unwrap();
        generate(&script, &ids(), &data(), 2, &mut Rng::new(seed)).unwrap()
    }

    fn tiles_of(g: &Generated, terrain: &str) -> Vec<Tile> {
        let id = data().terrain_id(terrain).unwrap();
        let side = i32::from(g.map.width());
        (0..side)
            .flat_map(|se| (0..side).map(move |ne| Tile::new(ne, se)))
            .filter(|&t| g.map.get(t) == Some(id))
            .collect()
    }

    #[test]
    fn player_land_percent_is_divided_among_the_players() {
        // DE's scripting guide: 20% for player lands is 10% each for two
        // players, so 40% of a 40 by 40 map is 320 tiles each.
        let g = from_script(
            "override_map_size 40
            <PLAYER_SETUP> random_placement
            <LAND_GENERATION>
            base_terrain 0
            create_player_lands { terrain_type 6 base_size 1 land_percent 40 }",
            3,
        );
        let dirt = tiles_of(&g, "dirt").len();
        assert!((600..=640).contains(&dirt), "{dirt} tiles of player land");
    }

    #[test]
    fn connections_cut_a_path_through_the_forest_between_the_players() {
        let text = |connection: &str| {
            format!(
                "override_map_size 40
                <PLAYER_SETUP> random_placement
                <LAND_GENERATION>
                base_terrain 10
                create_player_lands {{ terrain_type 6 base_size 1 number_of_tiles 0 }}
                <CONNECTION_GENERATION>
                {connection}"
            )
        };
        let connected = |g: &Generated| {
            let dirt: std::collections::BTreeSet<Tile> = tiles_of(g, "dirt").into_iter().collect();
            let mut seen = std::collections::BTreeSet::from([g.starts[0]]);
            let mut open = vec![g.starts[0]];
            while let Some(t) = open.pop() {
                for (dn, ds) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let n = Tile::new(t.ne + dn, t.se + ds);
                    if dirt.contains(&n) && seen.insert(n) {
                        open.push(n);
                    }
                }
            }
            seen.contains(&g.starts[1])
        };
        let without = from_script(&text(""), 5);
        assert!(!connected(&without), "separate lands in a forest");
        let with = from_script(
            &text(
                "create_connect_all_players_land {
                    replace_terrain 10 6
                    terrain_cost 10 5
                    terrain_cost 6 1
                    terrain_size 10 3 1
                }",
            ),
            5,
        );
        assert!(connected(&with), "a clearing joins the two starts");
        assert_eq!(
            from_script(
                &text("create_connect_all_players_land { replace_terrain 10 6 }"),
                5
            ),
            from_script(
                &text("create_connect_all_players_land { replace_terrain 10 6 }"),
                5
            ),
            "same seed, same map"
        );
    }

    /// Villagers placed for every player with `find_closest` and no maximum
    /// distance, as DE's start scripts do.
    fn closest_villagers(seed: u64) -> Generated {
        let script = Script::parse(
            "
            override_map_size 60
            <PLAYER_SETUP> random_placement
            <LAND_GENERATION>
            base_terrain 0
            create_player_lands { terrain_type 6 base_size 3 }
            <OBJECTS_GENERATION>
            create_object 999 { second_object 109 set_place_for_every_player max_distance_to_players 0 }
            create_object 83 { set_place_for_every_player number_of_objects 3 min_distance_to_players 5 find_closest }
            ",
            &Context::standard(2),
            &mut Rng::new(seed),
            &|_: &str| None,
        )
        .unwrap();
        generate(&script, &ids(), &data(), 2, &mut Rng::new(seed)).unwrap()
    }

    #[test]
    fn find_closest_puts_start_units_just_outside_the_minimum_distance() {
        let data = data();
        for seed in 1..=6 {
            let g = closest_villagers(seed);
            let villager = data.unit_type_id("villager").unwrap();
            let mine: Vec<_> = g.units.iter().filter(|u| u.unit_type == villager).collect();
            assert_eq!(mine.len(), 6, "three for each of two players, seed {seed}");
            for u in mine {
                let start = g.starts[usize::from(u.owner.unwrap().0)];
                let t = u.pos.tile();
                let d2 = (t.ne - start.ne).pow(2) + (t.se - start.se).pow(2);
                assert!(
                    (25..=64).contains(&d2),
                    "seed {seed}: a villager at distance² {d2} from its start"
                );
            }
        }
    }

    #[test]
    fn find_closest_is_not_counted_as_unsupported() {
        let g = closest_villagers(3);
        assert_eq!(g.skipped.get("create_object.find_closest"), None);
    }

    #[test]
    fn objects_keep_their_distance_from_the_map_edge() {
        let data = data();
        let script = Script::parse(
            "
            override_map_size 60
            <PLAYER_SETUP> random_placement
            <LAND_GENERATION>
            base_terrain 0
            create_player_lands { terrain_type 6 base_size 3 }
            <OBJECTS_GENERATION>
            create_object 999 { second_object 109 set_place_for_every_player max_distance_to_players 0 }
            create_object 411 { number_of_objects 300 set_gaia_object_only min_distance_to_map_edge 7 }
            ",
            &Context::standard(2),
            &mut Rng::new(2),
            &|_: &str| None,
        )
        .unwrap();
        let g = generate(&script, &ids(), &data, 2, &mut Rng::new(2)).unwrap();
        let tree = data.unit_type_id("tree").unwrap();
        let trees: Vec<Tile> = g
            .units
            .iter()
            .filter(|u| u.unit_type == tree)
            .map(|u| u.pos.tile())
            .collect();
        assert!(trees.len() > 50, "trees were placed: {}", trees.len());
        for t in trees {
            assert!(
                (7..60 - 7).contains(&t.ne) && (7..60 - 7).contains(&t.se),
                "a tree at {t:?} within 7 tiles of the edge"
            );
        }
        assert_eq!(
            g.skipped.get("create_object.min_distance_to_map_edge"),
            None
        );
    }

    #[test]
    fn forests_grow_trees_and_nothing_stands_in_water() {
        let data = data();
        let g = generated(3);
        let forest = data.terrain_id("forest").unwrap();
        let water = data.terrain_id("water").unwrap();
        let tiles = |t| {
            (0..40)
                .flat_map(|ne| (0..40).map(move |se| Tile::new(ne, se)))
                .filter(|&tile| g.map.get(tile) == Some(t))
                .count()
        };
        let forest_tiles = tiles(forest);
        assert!(
            (1..=30).contains(&forest_tiles),
            "{forest_tiles} forest tiles"
        );
        assert!(tiles(water) > 0, "a lake");
        let tree = data.unit_type_id("tree").unwrap();
        assert_eq!(
            count(&g, &data, "tree", None),
            forest_tiles,
            "a tree on every forest tile"
        );
        for u in &g.units {
            assert_ne!(
                g.map.get(u.pos.tile()),
                Some(water),
                "{:?} in water",
                u.unit_type
            );
            if u.unit_type == tree {
                assert_eq!(g.map.get(u.pos.tile()), Some(forest));
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_map() {
        let (a, b, c) = (generated(9), generated(9), generated(10));
        assert_eq!(a.units, b.units);
        assert_eq!(a.map, b.map);
        assert_ne!(a.units, c.units, "another seed, another map");
    }

    #[test]
    fn unsupported_parts_are_counted() {
        let g = generated(3);
        assert_eq!(g.skipped.get("mystery_command"), Some(&1));
        assert_eq!(g.skipped.get("create_object.unknown_attribute"), Some(&1));
        assert_eq!(
            g.skipped.get("objects not converted"),
            Some(&2),
            "the placeholder, once per player"
        );
    }
}
