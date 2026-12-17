# Milestone 3a: Gathering Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Villagers gather food, wood, gold and stone from sites and deposit them at a town centre, raising the player's stockpile, visible in the sandbox.

**Architecture:** `oar-data` gains optional unit-type parts; `oar-sim` gains gaia ownership, footprint blocking, stockpiles and a gather state machine; `oar-game` draws sites and a resource bar.

**Tech Stack:** as milestone 2.

**Spec:** `docs/superpowers/specs/2026-12-17-m3a-gathering-design.md`

## Global Constraints

- All earlier constraints: determinism (no floats, no HashMap/HashSet in core/data/sim), fail hard, GPL-3.0-or-later, fmt + clippy `-D warnings` + tests green.
- No new dependencies.

## Review Focus

1. A site exhausted while several villagers gather it: every villager moves on or idles, none keeps gathering a removed unit. Test in Task 3.
2. No reachable dropsite: the villager stays full and idle instead of panicking. Test in Task 3.
3. Units ordered onto a footprint (move into a tree) do not walk into it: the move is ignored. Test in Task 2.
4. Gathering a site owned by gaia with a unit of a defeated player still works (no ownership check on sites). Test in Task 3.
5. Removing a unit keeps `units()` sorted and `unit(id)` correct. Test in Task 3.

---

### Task 1: Unit type parts in `oar-data`

**Files:** modify `crates/data/src/lib.rs`, `assets/sandbox.ron`.

**Interfaces — Produces:**
- `pub enum ResourceKind { Food, Wood, Gold, Stone }` (Copy, Eq, Ord, Debug, Serialize, Deserialize) with `pub const ALL: [ResourceKind; 4]` and `pub fn index(self) -> usize`.
- `UnitType { name, hp, speed: Option<Fixed>, radius, footprint: Option<u8>, supply: Option<Supply>, gatherer: Option<Gatherer>, dropsite: Vec<ResourceKind> }`, the last four `#[serde(default)]`.
- `pub struct Supply { pub kind: ResourceKind, pub amount: u32 }`; `pub struct Gatherer { pub capacity: u32, pub rates: Vec<GatherRate> }`; `pub struct GatherRate { pub kind: ResourceKind, pub rate: Fixed }`; `Gatherer::rate(&self, kind) -> Option<Fixed>`.
- Validation: speed if present > 0; footprint if present ≥ 1; supply amount > 0; gatherer capacity > 0, rates > 0 and unique kinds; dropsite kinds unique.
- Checksum covers the new fields.
- Sandbox: villager (gatherer capacity 10; food 0.31, wood 0.39, gold 0.38, stone 0.36), militia, scout, `tree` (wood 100, footprint 1), `gold_mine` (gold 800, footprint 1), `stone_mine` (stone 350, footprint 1), `berry_bush` (food 125, footprint 1), `town_center` (footprint 4, dropsite all four, hp 2400).

- [ ] Tests: sandbox loads; `tree` has no speed and wood supply 100; villager wood rate 0.39; duplicate gather kind → `Invalid`; `footprint: Some(0)` → `Invalid`; checksum changes with supply amount. RED, GREEN, commit `data: add resources, footprints, gatherers and dropsites`.

### Task 2: Footprints in pathfinding

**Files:** create `crates/sim/src/grid.rs`; modify `pathfinding.rs`, `sim.rs`.

**Interfaces — Produces:**
- `pub struct Grid<'a> { map: &'a Map, data: &'a GameData, blocked: &'a [bool] }` with `pub fn new(map, data, blocked) -> Grid` and `pub fn cost(&self, t: Tile) -> Option<u32>` (None if off-map, impassable terrain or blocked).
- `pub fn footprint_tiles(anchor: Tile, size: u8) -> impl Iterator<Item = Tile>`.
- `pub fn find_path(grid: &Grid, from: Phys2, to: Phys2) -> Option<Vec<Phys2>>` (as before, on the grid).
- `pub fn find_path_next_to(grid: &Grid, from: Phys2, area: (Tile, u8)) -> Option<Vec<Phys2>>`: goal = passable tiles 8-adjacent to the square; ends at the centre of the reached goal tile; `Some(vec![])` if already on a goal tile.
- `Sim` keeps `blocked: Vec<bool>` from footprint units, rebuilt when units are removed.

- [ ] Tests: existing pathfinding tests ported to `Grid`; a blocked tile is avoided; move onto a blocked tile → no path; `find_path_next_to` ends adjacent to a 2×2 area and never inside it; already adjacent → empty path; sim: a Move into a tree is ignored. RED, GREEN, commit `sim: block footprints in pathfinding`.

### Task 3: Gathering in `oar-sim`

**Files:** create `crates/sim/src/gather.rs`; modify `sim.rs`, `unit.rs`, `command.rs`, `replay.rs`.

**Interfaces — Produces:**
- `Unit.owner: Option<PlayerId>`, `StartUnit.owner: Option<PlayerId>` (`None` = gaia).
- `Unit` gains `pub supply_left: Option<u32>` (from type), `pub carrying: Option<(ResourceKind, Fixed)>`, `pub(crate) task: Task`.
- `pub enum Task { Idle, Move, Gather { site: UnitId }, Deliver { site: UnitId } }` — `Move`/`Gather`/`Deliver` walk `path` first.
- `Sim::stockpile(&self, p: PlayerId) -> [u32; 4]`.
- `CommandPayload::Gather { units: Vec<UnitId>, target: UnitId }`; `CommandError::CannotGather { unit: UnitId }` (unit not a gatherer, or target has no supply or a gatherer lacks its rate).
- Per tick, units in ID order: walk if a path remains; otherwise act on the task: gather (add `rate/TICKS` to carrying, take whole units from `supply_left` as carried crosses integers — carried amount is capped at capacity and at what the site still holds), deliver (add `floor(carried)` to stockpile, clear carrying, path back to the site or the nearest same-kind site within 10 tiles), retarget or go idle.
- Sites reaching 0 supply are removed after the movement phase of the tick.
- Checksum includes stockpiles and every new unit field.

- [ ] Tests: villager next to a tree gathers 10 wood in `ceil(10 / (0.39/20))` ticks ± 1, delivers to the town centre and the stockpile shows 10; full cycle repeats; site exhaustion moves gatherers to the nearest tree or idles them; no dropsite → stays full and idle; militia gather → `CannotGather`; gather on a villager (no supply) → `CannotGather`; Move cancels gathering; removing a unit keeps `unit(id)` correct; gaia owner works and gaia units cannot be commanded (`NotOwner`). RED, GREEN, commit `sim: add resources and gathering`.

### Task 4: Golden replay with gathering

**Files:** modify `crates/sim/tests/golden.rs`, re-bless.

- [ ] Add case `economy`: 1 player, town centre, 4 villagers, trees, berries, gold; gather orders at tick 5, run 2400 ticks; assert in the test that the final stockpile has wood, food and gold > 0. Bless both cases, verify, commit `sim: golden replay of gathering`.

### Task 5: Sandbox economy in `oar-game`

**Files:** modify `crates/game/src/{main.rs,input.rs,sandbox.rs}`.

- Sandbox: town centre for player 0 at (8, 10), forest replaced by gaia trees, berry bushes, a gold and a stone mine; player 1 keeps militia.
- Drawing: footprint units as diamonds covering their footprint, coloured by supply kind (wood dark green, food magenta, gold yellow, stone grey) or player colour; removed units' views despawn.
- Right click: on a unit with supply → `Gather` for the selected gatherers; otherwise `Move`.
- UI text top-left: `Food N  Wood N  Gold N  Stone N` for the local player.

- [ ] Tests: sandbox runs 100 ticks; `pick_target` (pure function from click position to the unit under it) finds a tree. Build, launch 15 s without panic, commit `game: gather resources in the sandbox`.
