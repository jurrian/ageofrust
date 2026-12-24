//! Construction: villagers place foundations and build them into buildings.
//!
//! The cost is paid when the foundation is placed. Every builder next to a
//! foundation adds one second of construction per second; at the type's
//! `create_time` the building is complete and its builders go idle.

use oar_core::{Fixed, Tile};
use oar_data::{ResourceKind, UnitTypeId};

use crate::command::{PlayerId, Rejected, Rejection, TICKS_PER_SECOND};
use crate::grid::footprint_tiles;
use crate::sim::Sim;
use crate::unit::{Task, UnitId};

/// The unit class of walls, the buildings AoK has the player drag out.
pub const WALL_CLASS: i16 = 27;

/// What `Sim::wall_tiles` holds on a gate's tiles: walls of any type join it.
pub const GATE_LINK: u16 = u16::MAX;

/// The frame of a wall graphic for a wall whose neighbours `joined` says
/// (`U-WALL-LINK-1`): AoK's wall graphics have five frames, 0 a run along the
/// north-east axis, 1 along the south-east axis, 3 a run across the screen,
/// 4 up the screen, and 2 the post. A wall joined along one line (an end
/// piece included) shows that line; a corner, a junction, a cross and a wall
/// with no neighbour show the post.
pub fn wall_variant(joined: impl Fn(i32, i32) -> bool) -> u16 {
    const LINES: [(u16, (i32, i32)); 4] = [(0, (1, 0)), (1, (0, 1)), (3, (1, 1)), (4, (1, -1))];
    // A diagonal neighbour that a wall beside this one already reaches
    // along an axis is the same line bending, not another line.
    let reach = |ne: i32, se: i32| {
        joined(ne, se) && (ne == 0 || se == 0 || !(joined(ne, 0) || joined(0, se)))
    };
    let mut lines = LINES
        .iter()
        .filter(|(_, (ne, se))| reach(*ne, *se) || reach(-ne, -se));
    match (lines.next(), lines.next()) {
        (Some((frame, _)), None) => *frame,
        _ => 2,
    }
}

impl Sim {
    /// The graphic variant (frame group) of a wall by the walls and gates on
    /// the tiles around it; 0 for other units.
    pub fn wall_variant(&self, unit: &crate::unit::Unit) -> u16 {
        let t = self.type_of(unit);
        if t.class != WALL_CLASS {
            return 0;
        }
        let own = unit.unit_type.0 + 1;
        let at = unit.pos.tile();
        wall_variant(|ne, se| {
            let tile = Tile {
                ne: at.ne + ne,
                se: at.se + se,
            };
            self.map
                .index(tile)
                .is_some_and(|i| self.wall_tiles[i] == own || self.wall_tiles[i] == GATE_LINK)
        })
    }
}

/// The tiles from `from` to `to` in a line (Bresenham), both ends included.
pub fn line_tiles(from: Tile, to: Tile) -> Vec<Tile> {
    let (dx, dy) = ((to.ne - from.ne).abs(), (to.se - from.se).abs());
    let (sx, sy) = ((to.ne - from.ne).signum(), (to.se - from.se).signum());
    let (mut x, mut y, mut err) = (from.ne, from.se, dx - dy);
    let mut tiles = vec![Tile::new(x, y)];
    while (x, y) != (to.ne, to.se) && tiles.len() < 256 {
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            x += sx;
        }
        if e2 < dx {
            err += dx;
            y += sy;
        }
        tiles.push(Tile::new(x, y));
    }
    tiles
}

impl Sim {
    /// Whether a building of `unit_type` fits with its west corner at `at`:
    /// every footprint tile is on the map, passable and free of units, but
    /// for those a building may stand on, such as a dead farm.
    pub fn can_place(&self, unit_type: UnitTypeId, at: Tile) -> bool {
        // Footprints are the same for every player.
        let Some(size) = self.unit_type(None, unit_type).footprint else {
            return false;
        };
        let tiles: Vec<Tile> = footprint_tiles(at, size).collect();
        // A passable building (a farm) may be laid under walking units, which
        // AoK lets stand on it; everything else must be clear of them.
        let passable = self.unit_type(None, unit_type).passable;
        let free = !self.units.iter().any(|u| {
            !self.built_over(u)
                && !(passable && self.type_of(u).speed.is_some())
                && self.covers(u, &tiles)
        });
        if self.unit_type(None, unit_type).shore {
            // A dock stands half on land, half on water.
            let (land, sea) = (self.grid_for(false), self.grid_for(true));
            let on = |g: &crate::grid::Grid, t: Tile| g.cost(t).is_some();
            return free
                && tiles.iter().all(|&t| on(&land, t) || on(&sea, t))
                && tiles.iter().any(|&t| on(&sea, t))
                && tiles.iter().any(|&t| on(&land, t));
        }
        let grid = self.grid();
        tiles.iter().all(|&t| grid.cost(t).is_some()) && free
    }

    /// Whether a building may be placed over unit `u`, which it removes: a
    /// type AoK lets be built on (`can_be_built_on`) that holds nothing.
    fn built_over(&self, u: &crate::unit::Unit) -> bool {
        self.type_of(u).built_on && u.supply_left.is_none_or(|n| n == 0)
    }

    /// Whether unit `u` stands on any of `tiles`, with its whole footprint.
    fn covers(&self, u: &crate::unit::Unit, tiles: &[Tile]) -> bool {
        match self.type_of(u).footprint {
            Some(size) => footprint_tiles(u.pos.tile(), size).any(|t| tiles.contains(&t)),
            None => tiles.contains(&u.pos.tile()),
        }
    }

    /// Applies a build command: places and pays for a foundation, sends the builders.
    pub(crate) fn place(
        &mut self,
        player: PlayerId,
        units: &[UnitId],
        unit_type: UnitTypeId,
        at: Tile,
    ) {
        let builders = self.builders_of(player, units, unit_type);
        if builders.is_empty() {
            return;
        }
        if let Some(site) = self.place_site(player, unit_type, at) {
            self.send_builders(&builders, site);
        }
    }

    /// Sends the builders to `site`. By id, as laying a foundation removes
    /// what it is built over, which moves the units after it.
    fn send_builders(&mut self, builders: &[UnitId], site: UnitId) {
        for &id in builders {
            if let Some(i) = self.index_of(id) {
                self.start_build(i, site);
            }
        }
    }

    /// Applies a line build command (walls, which AoK drags out): a foundation
    /// on every tile of the line where one fits, as far as the stockpile pays.
    /// The builders start at the first segment and, as AoK's unit AI does when
    /// a building is done, go on to the nearest unfinished one of the same kind.
    pub(crate) fn place_line(
        &mut self,
        player: PlayerId,
        units: &[UnitId],
        unit_type: UnitTypeId,
        from: Tile,
        to: Tile,
    ) {
        let builders = self.builders_of(player, units, unit_type);
        if builders.is_empty() {
            return;
        }
        let mut first = None;
        for at in line_tiles(from, to) {
            let form = self.current_form(player, unit_type);
            if !self.can_place(form, at) {
                continue;
            }
            let before = self.rejections.len();
            match self.place_site(player, unit_type, at) {
                Some(site) => {
                    first.get_or_insert(site);
                }
                None => {
                    // Out of money: AoK builds what it could pay for.
                    if self.rejections[before..]
                        .iter()
                        .any(|r| r.reason == Rejection::CannotAfford)
                    {
                        break;
                    }
                }
            }
        }
        match first {
            Some(site) => self.send_builders(&builders, site),
            None if self.rejections.is_empty() => self.reject(player, Rejection::CannotBuildThere),
            None => {}
        }
    }

    /// The units that can build `unit_type`; rejects the others.
    fn builders_of(
        &mut self,
        player: PlayerId,
        units: &[UnitId],
        unit_type: UnitTypeId,
    ) -> Vec<UnitId> {
        let mut builders = Vec::new();
        for &id in units {
            let Some(i) = self.owned(player, id) else {
                continue;
            };
            if self.type_of(&self.units[i]).build_ids.contains(&unit_type) {
                builders.push(id);
            } else {
                self.rejections.push(Rejected {
                    player,
                    reason: Rejection::CannotBuild(id),
                });
            }
        }
        builders
    }

    /// Checks, pays for and places one foundation; its id, or a rejection.
    fn place_site(&mut self, player: PlayerId, unit_type: UnitTypeId, at: Tile) -> Option<UnitId> {
        // An upgraded building (the watch tower after Guard Tower) is built
        // as what it has become.
        let unit_type = self.current_form(player, unit_type);
        if !self.can_place(unit_type, at) {
            self.reject(player, Rejection::CannotBuildThere);
            return None;
        }
        if !self.is_available(player, unit_type) {
            self.reject(player, Rejection::NotAvailable);
            return None;
        }
        if !self.meets_requirements(player, unit_type) {
            self.reject(player, Rejection::NotResearched);
            return None;
        }
        if !self.pay(
            player,
            self.unit_type(Some(player), unit_type).cost.as_array(),
        ) {
            self.reject(player, Rejection::CannotAfford);
            return None;
        }

        // What the building is placed over, such as a dead farm, goes.
        let size = self.unit_type(None, unit_type).footprint.unwrap_or(1);
        let tiles: Vec<Tile> = footprint_tiles(at, size).collect();
        let under: Vec<UnitId> = self
            .units
            .iter()
            .filter(|u| self.built_over(u) && self.covers(u, &tiles))
            .map(|u| u.id)
            .collect();
        self.units.retain(|u| !under.contains(&u.id));
        let site = self.spawn(Some(player), unit_type, at.center());
        self.units[site].construction = Some(Fixed::ZERO);
        let site = self.units[site].id;
        self.rebuild_blocked();
        Some(site)
    }

    /// A finished building that stands as another type takes it on (the Town
    /// Center a villager placed, which otherwise neither shoots nor holds
    /// anyone); one from an older save does too.
    pub(crate) fn stack_buildings(&mut self) {
        for i in 0..self.units.len() {
            if self.units[i].is_complete()
                && let Some(to) = self.type_of(&self.units[i]).becomes_id
            {
                self.units[i].unit_type = to;
            }
        }
    }

    /// Sends unit `i` to construct `site`; idles it if the site cannot be reached.
    fn start_build(&mut self, i: usize, site: UnitId) {
        match self.path_next_to_unit(self.units[i].pos, site, i) {
            Some(path) => {
                self.units[i].task = Task::Build { site };
                self.units[i].path = path;
            }
            None => {
                self.units[i].task = Task::Idle;
                self.units[i].path.clear();
            }
        }
    }

    /// One tick of construction by unit `i` on `site`.
    /// Builders add up linearly: a stand-in, see U-ECO-1 in `docs/de-unknowns.md`.
    pub(crate) fn construct(&mut self, i: usize, site: UnitId) {
        let Some(j) = self.index_of(site) else {
            self.units[i].task = Task::Idle;
            return;
        };
        let Some(done) = self.units[j].construction else {
            self.units[i].task = Task::Idle;
            return;
        };
        let ticks = Fixed::from_int(i32::try_from(TICKS_PER_SECOND).expect("small constant"));
        let rate = self.type_of(&self.units[i]).work_rate;
        let done = done + rate / ticks;
        let needed = self
            .type_of(&self.units[j])
            .create_time
            .expect("validated create_time");
        if done < needed {
            self.units[j].construction = Some(done);
            return;
        }
        self.units[j].construction = None;
        if let (Some(owner), unit_type) = (self.units[j].owner, self.units[j].unit_type) {
            self.building_finished(owner, unit_type);
        }
        // A finished gate opens for its owner.
        self.rebuild_blocked();
        let builders: Vec<usize> = (0..self.units.len())
            .filter(|&b| self.units[b].task == (Task::Build { site }))
            .collect();
        for b in builders {
            self.after_building(b, j);
        }
    }

    /// What builder `b` does when building `j` is finished. AoK's unit AI
    /// (`00417a40`, a finished action) looks for the nearest object of the
    /// same type as its target (`00414f00`) and works it if it can: that is
    /// the building itself, so one builder of a farm farms it and the others,
    /// like those of any other building, look for work: except that the builders of a drop site (not the
    /// Town Center, which takes everything) go to the nearest resource it
    /// takes, `U-ECO-14` for the search radius. Units have no order queue yet.
    fn after_building(&mut self, b: usize, j: usize) {
        self.units[b].path.clear();
        self.units[b].task = Task::Idle;
        let site = self.units[j].id;
        // One farmer to a farm: the other builders are free for the next one.
        if self.units[j].supply_left.is_some_and(|n| n > 0) && !self.worked_by_another(site, b) {
            self.start_gather(b, site);
            return;
        }
        // Walls are laid in lines: on to the nearest segment still unbuilt.
        if self.type_of(&self.units[j]).class == WALL_CLASS {
            let (owner, kind, from) = (
                self.units[j].owner,
                self.units[j].unit_type,
                self.units[b].pos.tile(),
            );
            let next = self
                .units
                .iter()
                .filter(|u| u.owner == owner && u.unit_type == kind && u.construction.is_some())
                .min_by_key(|u| {
                    let t = u.pos.tile();
                    ((t.ne - from.ne).pow(2) + (t.se - from.se).pow(2), u.id)
                })
                .map(|u| u.id);
            if let Some(next) = next {
                self.start_build(b, next);
            }
            return;
        }
        // Then on to the nearest foundation of the owner's close by, `U-ECO-15`.
        let (owner, from) = (self.units[j].owner, self.units[j].pos.tile());
        let near = self
            .units
            .iter()
            .filter(|u| u.owner == owner && u.construction.is_some() && u.id != site)
            .map(|u| {
                let t = u.pos.tile();
                ((t.ne - from.ne).pow(2) + (t.se - from.se).pow(2), u.id)
            })
            .filter(|&(d, _)| d <= NEARBY_BUILD_RADIUS.pow(2))
            .min();
        if let Some((_, next)) = near {
            self.start_build(b, next);
            return;
        }
        let kinds = self.type_of(&self.units[j]).dropsite.clone();
        if !kinds.is_empty()
            && kinds.len() < ResourceKind::ALL.len()
            && self.type_of(&self.units[b]).gatherer.is_some()
        {
            self.retarget_kinds(b, &kinds, None);
        }
    }

    /// Sends unit `i` to help construct the unfinished `site` of its owner's,
    /// as a second builder does.
    pub(crate) fn order_help_build(&mut self, player: PlayerId, units: &[UnitId], site: UnitId) {
        let ok = self.index_of(site).is_some_and(|j| {
            self.units[j].owner == Some(player) && self.units[j].construction.is_some()
        });
        if !ok {
            self.reject(player, Rejection::CannotBuildThere);
            return;
        }
        for &id in units {
            let Some(i) = self.owned(player, id) else {
                continue;
            };
            if self.type_of(&self.units[i]).build_ids.is_empty() {
                self.reject(player, Rejection::CannotBuild(id));
                continue;
            }
            self.start_build(i, site);
        }
    }
}

/// Tiles around a finished building within which its builders go on to another foundation (`U-ECO-15`).
const NEARBY_BUILD_RADIUS: i32 = 6;

#[cfg(test)]
mod tests {
    #[test]
    fn building_over_a_dead_farm_keeps_the_builder() {
        let mut data = (*data()).clone();
        data.unit_types[usize::from(TREE.0)].built_on = true;
        data.unit_types[usize::from(TREE.0)].supply = None;
        data.unit_types[usize::from(TREE.0)].footprint = None;
        let units = vec![unit(None, TREE, 5, 5), unit(Some(P0), VILLAGER, 3, 3)];
        let mut sim = sim_with_data(std::sync::Arc::new(data), [500; 4], units);
        sim.step(&build(&sim, &[1], HOUSE, 5, 5)).unwrap();
        assert!(matches!(
            sim.unit(UnitId(1)).unwrap().task(),
            Task::Build { .. }
        ));
    }

    #[test]
    fn a_wall_shows_the_line_it_joins_and_a_post_where_lines_meet() {
        let with = |tiles: &'static [(i32, i32)]| move |ne, se| tiles.contains(&(ne, se));
        assert_eq!(wall_variant(with(&[(-1, 0)])), 0, "the end of a line");
        assert_eq!(wall_variant(with(&[(0, 1), (0, -1)])), 1);
        assert_eq!(wall_variant(with(&[(1, 1), (-1, -1)])), 3);
        assert_eq!(wall_variant(with(&[(1, -1)])), 4);
        assert_eq!(wall_variant(with(&[(1, 0), (0, 1)])), 2, "a corner");
        assert_eq!(wall_variant(with(&[])), 2, "alone");
        assert_eq!(
            wall_variant(with(&[(0, -1), (0, 1), (-1, -1)])),
            1,
            "inside a bend"
        );
    }

    use super::wall_variant;
    use oar_core::{Phys2, Tile};
    use oar_data::{CivId, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, Rejected, Rejection};
    use crate::map::Map;
    use crate::sim::tests::data;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Task, UnitId};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const TREE: UnitTypeId = UnitTypeId(3);
    const TOWN_CENTER: UnitTypeId = UnitTypeId(7);
    const HOUSE: UnitTypeId = UnitTypeId(8);
    const LUMBER_CAMP: UnitTypeId = UnitTypeId(14);
    const P0: PlayerId = PlayerId(0);
    const WATER: TerrainId = TerrainId(4);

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

    /// 16×16 grass with water at (12, 3). Unit 0: villager at (3, 3);
    /// 1: villager at (3, 4); 2: tree at (10, 10); 3: militia at (1, 1).
    fn sim_with(resources: [u32; 4], units: Vec<StartUnit>) -> Sim {
        sim_with_data(data(), resources, units)
    }

    /// The sandbox data plus a lumber camp (unit 14) that villagers build.
    fn camp_data() -> std::sync::Arc<oar_data::GameData> {
        let ron = include_str!("../../../assets/sandbox.ron")
            .replacen(
                "\"archery_range\", \"blacksmith\"],",
                "\"archery_range\", \"blacksmith\", \"lumber_camp\"],",
                1,
            )
            .replacen(
                "requires: [\"feudal_age\"],\n        ),\n    ],",
                "requires: [\"feudal_age\"],\n        ),\n        (name: \"lumber_camp\", hp: 600, radius: 1.0, footprint: 2, dropsite: [Wood], cost: (wood: 100), create_time: 35,\n            armor: [(class: \"melee\", amount: 0)], line_of_sight: 2),\n    ],",
                1,
            );
        std::sync::Arc::new(oar_data::GameData::from_ron(&ron).unwrap())
    }

    fn sim_with_data(
        data: std::sync::Arc<oar_data::GameData>,
        resources: [u32; 4],
        units: Vec<StartUnit>,
    ) -> Sim {
        let mut map = Map::new(16, 16, TerrainId(0));
        map.set(Tile::new(12, 3), WATER);
        let setup = GameSetup {
            seed: 5,
            players: 1,
            resources,
            civs: vec![CivId(0)],
            map,
            units,
        };
        Sim::new(data, &setup).unwrap()
    }

    fn units() -> Vec<StartUnit> {
        vec![
            unit(Some(P0), VILLAGER, 3, 3),
            unit(Some(P0), VILLAGER, 3, 4),
            unit(None, TREE, 10, 10),
            unit(Some(P0), MILITIA, 1, 1),
        ]
    }

    fn sim() -> Sim {
        sim_with([500; 4], units())
    }

    fn build(sim: &Sim, units: &[u32], unit_type: UnitTypeId, ne: i32, se: i32) -> Vec<Command> {
        vec![Command {
            tick: sim.tick(),
            player: P0,
            payload: CommandPayload::Build {
                units: units.iter().map(|&u| UnitId(u)).collect(),
                unit_type,
                at: Tile::new(ne, se),
            },
        }]
    }

    /// Steps until `site` is complete; returns the number of steps.
    fn ticks_to_complete(sim: &mut Sim, site: UnitId, limit: u32) -> u32 {
        for n in 1..=limit {
            sim.step(&[]).unwrap();
            if sim.unit(site).unwrap().is_complete() {
                return n;
            }
        }
        panic!("not complete after {limit} ticks");
    }

    #[test]
    fn build_pays_and_places_a_foundation() {
        let mut sim = sim();
        sim.step(&build(&sim, &[0], HOUSE, 4, 3)).unwrap();
        assert!(sim.rejections().is_empty(), "{:?}", sim.rejections());
        assert_eq!(sim.stockpile(P0), [500, 475, 500, 500]);
        let house = sim.unit(UnitId(4)).expect("foundation gets the next ID");
        assert_eq!((house.unit_type, house.owner), (HOUSE, Some(P0)));
        assert!(!house.is_complete());
        for t in [Tile::new(4, 3), Tile::new(5, 4)] {
            assert_eq!(sim.grid().cost(t), None, "foundation blocks {t:?}");
        }
        assert_eq!(
            sim.unit(UnitId(0)).unwrap().task(),
            Task::Build { site: UnitId(4) }
        );
    }

    #[test]
    fn one_builder_takes_the_create_time_then_idles() {
        let mut sim = sim();
        sim.step(&build(&sim, &[0], HOUSE, 4, 3)).unwrap();
        // House create_time 25 s at 20 ticks per second; the builder starts next to it.
        let ticks = ticks_to_complete(&mut sim, UnitId(4), 600);
        assert!(ticks.abs_diff(500) <= 2, "{ticks}");
        assert_eq!(sim.unit(UnitId(0)).unwrap().task(), Task::Idle);
    }

    #[test]
    fn two_builders_take_half_the_time() {
        let mut sim = sim();
        sim.step(&build(&sim, &[0, 1], HOUSE, 4, 3)).unwrap();
        let ticks = ticks_to_complete(&mut sim, UnitId(4), 600);
        assert!(ticks.abs_diff(250) <= 2, "{ticks}");
        for v in [0, 1] {
            assert_eq!(sim.unit(UnitId(v)).unwrap().task(), Task::Idle);
        }
    }

    /// Repair command on `site` by `units`: the way a right-click on a foundation goes.
    fn help(sim: &Sim, units: &[u32], site: u32) -> Vec<Command> {
        vec![Command {
            tick: sim.tick(),
            player: P0,
            payload: CommandPayload::Repair {
                units: units.iter().map(|&u| UnitId(u)).collect(),
                target: UnitId(site),
            },
        }]
    }

    #[test]
    fn a_second_villager_helps_build_a_foundation() {
        let mut sim = sim();
        sim.step(&build(&sim, &[0], HOUSE, 4, 3)).unwrap();
        sim.step(&help(&sim, &[1], 4)).unwrap();
        assert_eq!(
            sim.unit(UnitId(1)).unwrap().task(),
            Task::Build { site: UnitId(4) }
        );
        let ticks = ticks_to_complete(&mut sim, UnitId(4), 600);
        assert!(ticks.abs_diff(250) <= 5, "{ticks}");
    }

    #[test]
    fn builders_of_a_lumber_camp_chop_the_nearest_tree() {
        let mut sim = sim_with_data(camp_data(), [500; 4], units());
        sim.step(&build(&sim, &[0, 1], LUMBER_CAMP, 7, 9)).unwrap();
        ticks_to_complete(&mut sim, UnitId(4), 2000);
        for v in [0, 1] {
            assert_eq!(
                sim.unit(UnitId(v)).unwrap().task(),
                Task::Gather { site: UnitId(2) }
            );
        }
    }

    #[test]
    fn a_builder_goes_on_to_a_foundation_close_by() {
        let mut sim = sim();
        sim.step(&build(&sim, &[0], HOUSE, 4, 3)).unwrap();
        sim.step(&build(&sim, &[1], HOUSE, 4, 6)).unwrap();
        ticks_to_complete(&mut sim, UnitId(4), 1000);
        assert_eq!(
            sim.unit(UnitId(0)).unwrap().task(),
            Task::Build { site: UnitId(5) }
        );
    }

    #[test]
    fn builder_walks_to_a_distant_foundation() {
        let mut sim = sim();
        sim.step(&build(&sim, &[0], HOUSE, 8, 3)).unwrap();
        assert!(sim.unit(UnitId(0)).unwrap().is_moving());
        let ticks = ticks_to_complete(&mut sim, UnitId(4), 1000);
        assert!(ticks > 520, "walking takes time first: {ticks}");
    }

    #[test]
    fn invalid_placements_are_rejected_without_cost() {
        let cases: [(&[u32], i32, i32, Rejection); 6] = [
            (&[0], 9, 9, Rejection::CannotBuildThere), // over the tree at (10, 10)
            (&[0], 2, 3, Rejection::CannotBuildThere), // over villager 0
            (&[0], 11, 2, Rejection::CannotBuildThere), // over the water at (12, 3)
            (&[0], 15, 15, Rejection::CannotBuildThere), // off the map's edge
            (&[0], -1, 5, Rejection::CannotBuildThere), // off the map
            (&[3], 6, 6, Rejection::CannotBuild(UnitId(3))), // militia cannot build
        ];
        for (units, ne, se, reason) in cases {
            let mut sim = sim();
            sim.step(&build(&sim, units, HOUSE, ne, se)).unwrap();
            assert_eq!(
                sim.rejections(),
                [Rejected { player: P0, reason }],
                "({ne}, {se})"
            );
            assert_eq!(sim.stockpile(P0), [500; 4]);
            assert_eq!(sim.units().len(), 4);
        }
    }

    #[test]
    fn foundations_cannot_overlap() {
        let mut sim = sim();
        sim.step(&build(&sim, &[0], HOUSE, 6, 6)).unwrap();
        sim.step(&build(&sim, &[1], HOUSE, 7, 7)).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotBuildThere
            }]
        );
        assert_eq!(sim.stockpile(P0)[1], 475);
    }

    #[test]
    fn unaffordable_building_is_rejected() {
        let mut sim = sim_with([500, 24, 500, 500], units());
        sim.step(&build(&sim, &[0], HOUSE, 6, 6)).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotAfford
            }]
        );
        assert_eq!(sim.stockpile(P0), [500, 24, 500, 500]);
        assert_eq!(sim.units().len(), 4);
    }

    #[test]
    fn can_place_answers_like_build() {
        let sim = sim();
        assert!(sim.can_place(HOUSE, Tile::new(6, 6)));
        assert!(!sim.can_place(HOUSE, Tile::new(9, 9)));
        assert!(!sim.can_place(HOUSE, Tile::new(15, 15)));
    }

    #[test]
    fn a_passable_building_may_be_placed_under_walking_units() {
        let ron = include_str!("../../../assets/sandbox.ron").replacen(
            "(name: \"house\", hp: 550,",
            "(name: \"house\", passable: true, hp: 550,",
            1,
        );
        let farm = std::sync::Arc::new(oar_data::GameData::from_ron(&ron).unwrap());
        let units = vec![unit(Some(P0), VILLAGER, 6, 6)];
        let sim = sim_with_data(farm, [500; 4], units.clone());
        assert!(sim.can_place(HOUSE, Tile::new(6, 6)));
        // A solid building is still kept off the tile a villager stands on.
        assert!(!sim_with([500; 4], units).can_place(HOUSE, Tile::new(6, 6)));
    }

    #[test]
    fn a_town_centre_foundation_is_no_dropsite() {
        // Villager 0 gathers the tree next to it while villager 1 walks to a town centre foundation.
        let units = vec![
            unit(Some(P0), VILLAGER, 3, 3),
            unit(Some(P0), VILLAGER, 14, 14),
            unit(None, TREE, 4, 3),
        ];
        let mut sim = sim_with([500; 4], units);
        let mut orders = build(&sim, &[1], TOWN_CENTER, 8, 8);
        orders.push(Command {
            tick: 0,
            player: P0,
            payload: CommandPayload::Gather {
                units: vec![UnitId(0)],
                target: UnitId(2),
            },
        });
        sim.step(&orders).unwrap();
        for _ in 0..700 {
            sim.step(&[]).unwrap();
        }
        assert!(!sim.unit(UnitId(3)).unwrap().is_complete());
        let gatherer = sim.unit(UnitId(0)).unwrap();
        assert_eq!(gatherer.task(), Task::Idle, "nowhere to deliver");
        assert!(gatherer.carrying.is_some());
        assert_eq!(sim.stockpile(P0)[1], 500 - 275);
    }

    #[test]
    fn construction_changes_checksums() {
        let (mut a, mut b) = (sim(), sim());
        let built = a.step(&build(&a, &[0], HOUSE, 4, 3)).unwrap();
        assert_ne!(built, b.step(&[]).unwrap());
    }

    #[test]
    fn a_dragged_wall_is_laid_as_far_as_the_stockpile_pays_and_built_in_turn() {
        let ron = include_str!("../../../assets/sandbox.ron")
            .replacen(
                "\"archery_range\", \"blacksmith\"],",
                "\"archery_range\", \"blacksmith\", \"wall\"],",
                1,
            )
            .replacen(
                "requires: [\"feudal_age\"],\n        ),\n    ],",
                "requires: [\"feudal_age\"],\n        ),\n        (name: \"wall\", hp: 300, radius: 0.5, footprint: 1, class: 27, cost: (wood: 2), create_time: 3,\n            armor: [(class: \"melee\", amount: 0)], line_of_sight: 1),\n    ],",
                1,
            );
        let data = std::sync::Arc::new(oar_data::GameData::from_ron(&ron).unwrap());
        let wall = data.unit_type_id("wall").unwrap();
        // Wood for two of the four segments; the tile at (5, 3) is occupied.
        let mut sim = sim_with_data(
            data,
            [0, 5, 0, 0],
            vec![unit(Some(P0), VILLAGER, 3, 3), unit(None, TREE, 5, 3)],
        );
        let line = Command {
            tick: sim.tick(),
            player: P0,
            payload: CommandPayload::BuildLine {
                units: vec![UnitId(0)],
                unit_type: wall,
                from: Tile::new(4, 3),
                to: Tile::new(7, 3),
            },
        };
        sim.step(&[line]).unwrap();
        // (4,3) and (6,3) are laid; (5,3) is skipped, (7,3) is unaffordable.
        let sites = |sim: &Sim| sim.units().iter().filter(|u| u.unit_type == wall).count();
        assert_eq!(sites(&sim), 2);
        for _ in 0..600 {
            sim.step(&[]).unwrap();
        }
        assert!(
            sim.units()
                .iter()
                .filter(|u| u.unit_type == wall)
                .all(|u| u.is_complete())
        );
    }
}
