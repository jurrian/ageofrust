# Issue #2: Units Take Up Space (Unit Collision) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Units no longer walk through each other or end on the same spot. They take up the space DE's data gives them and resolve contact the way DE does in play.

**Ticket:** GitHub issue #2, "Units are walking through each other" (bug, p2). The ticket is a feature request to this plan; the plan leads.

**Architecture:** The converter keeps DE's collision size and obstruction fields. The simulation adds a deterministic collision rule on top of the existing per-tick `walk` (`crates/sim/src/sim.rs`), using the spatial buckets (`crates/sim/src/buckets.rs`) to find neighbours. Which rule (separation after movement, or steering inside `walk`) is chosen from Task 1's DE measurements.

**Status:** blocked on Task 1 (label `measure-on-de`). Tasks 2 to 6 start only after Task 1's results are written down.

## Findings at triage (2026-12-18, version 0.12.1)

- The simulation has no unit-to-unit collision. `walk` moves a unit straight to its next waypoint; the flow-field pathfinder (`crates/sim/src/pathfinding.rs`) avoids terrain and buildings only.
- A unit type's `radius` (`crates/data/src/lib.rs`, "for selection and drawing") comes from DE's `radius_x` (`crates/convert/src/map/units.rs`). DE's `radius_y`, `obstruction_type` and `obstruction_class` (`crates/convert/src/dat/units.rs`) are read but dropped.
- A group move sends every unit to the same point (no formations), so groups stack on one spot today.
- Unit collision was out of scope for the M2 sandbox (`docs/superpowers/specs/2026-12-17-m2-sandbox-design.md`) and is not in `docs/TODO.md`.

## Global Constraints

- AoE2 DE is the reference (CLAUDE.md). No collision rule is invented: every behaviour comes from Task 1's measurements or DE's `.dat`. Anything Task 1 could not settle stays a listed "measure on DE" item, not a guess.
- In scope: units take up space, do not overlap, and resolve contact (shove, steer, wait) as DE does.
- Out of scope: formations (a group move giving each unit its own spot), which gets its own ticket; changes to the pathfinder's tile search.
- Deterministic: fixed-point only, a fixed iteration order (unit index), no hash-map iteration order in the rule. The state hash must cover anything new.
- Branch and worktree `issue-2-units-are-walking-through-each-other`, from an up-to-date `main`.

## Task 1: Measure DE (blocks everything else)

Run each scenario in DE's scenario editor (one player, or two for enemy cases), record a short clip or notes, and write the results to `docs/de-measurements-unit-collision.md` in the style of `docs/de-measurements-armour-classes.md` (scenario, what was seen, DE version).

- [ ] **Overlap at start:** two of your own idle villagers placed on top of each other. Do they separate by themselves, and how far?
- [ ] **Own idle unit in the way:** a villager ordered to walk through a standing villager of the same player. Shoved aside, steered around, or waits? Same with a militia through villagers.
- [ ] **Enemy idle unit in the way:** the same with an idle enemy unit (stance: no attack, if possible). Shoved, steered around, or blocking?
- [ ] **Moving units meet:** two units of the same player walk head-on in the open, and through a one-tile gap between trees.
- [ ] **Crowd at one point:** 20 militia each ordered to the same point one by one (so no formation). How tightly do they pack? Measure the spacing against `radius_x`/`radius_y` (militia, villager, a cavalry unit).
- [ ] **Melee crowd:** 10 militia attack one enemy unit. Do the attackers overlap each other or the target while fighting?
- [ ] **Work spots:** 8 villagers on one tree, one gold mine and one deer carcass. Do they overlap while working?
- [ ] **Animals:** a villager walking through a sheep, a deer and a boar (gaia). Blocked, shoved, or passes?
- [ ] **What never collides:** list DE units with each `obstruction_type`/`obstruction_class` value (read them from the `.dat` with the converter) and check one unit of each in game.
- [ ] **Spacing by unit size:** for one small (villager), one medium (militia) and one large unit (a cavalry or siege unit), the closest centre distance two of them reach.
- [ ] Commit the measurements doc. If a scenario cannot be run, write it down as still to measure, with the reason. On the issue, say what was measured and what is still open.

## Task 2: Converter keeps the collision fields

- [ ] Add `radius_y` (collision size along the second axis) and the obstruction type/class to `UnitType` in `crates/data/src/lib.rs`, with `#[serde(default)]` and a doc comment from the `.dat` meaning. Keep `radius` as it is for selection and drawing, unless Task 1 shows DE uses one field for both.
- [ ] Fill them in `crates/convert/src/map/units.rs`, validate them (finite, not negative) like `radius`, and add them to the unit type's state hash.
- [ ] Add the fields to `assets/sandbox.ron` for its units.
- [ ] Raise `DATA_FORMAT` in `crates/data/src/lib.rs`.
- [ ] Tests: the converter keeps DE's values (`crates/convert/tests/de2.rs`), and a NaN or negative value is refused or clamped as `radius` is.

## Task 3: Choose the collision rule from Task 1

- [ ] Write the rule down in this plan from the measurements before coding: who moves whom (own and enemy, moving and idle, animals), whether units wait or find a new path, and the size each unit takes.
- [ ] Pick the approach:
  - **A, separation after movement:** units walk as now; then every overlapping pair, found through `buckets`, is pushed apart in unit-index order, with moving units shoving idle ones as DE does. Choose this if DE shows shoving and packing.
  - **B, steering inside `walk`:** before a step, a unit checks its neighbours' circles and sidesteps, waits, or asks for a new path. Choose this if DE shows units going around each other.
  - Not an occupancy grid: DE's units do not move on tiles.
- [ ] Note any DE behaviour the measurements left open, in `docs/TODO.md`, as a measure-on-DE item.

## Task 4: Simulation

- [ ] Write the failing tests first in `crates/sim/src/sim.rs` (or a new `crates/sim/src/collision.rs` if the rule is more than a few functions), one per measured behaviour: two units at rest never overlap; a unit ordered through another one behaves as measured; enemy units behave as measured; units that never collide (by obstruction type) pass through.
- [ ] Implement the chosen rule. Keep `walk` small: the collision step is its own function called from the unit loop.
- [ ] The pushed position must stay on passable terrain and off buildings; a unit never ends up inside a tree or water.
- [ ] Gather, build, hunt, garrison and attack still reach their targets (run the existing tests; add one per task if a crowd can now block it).
- [ ] If the rule adds unit state (for example a shove velocity), it goes into the state hash and the save (Task 6).

## Task 5: Determinism and performance

- [ ] A test that runs the same commands twice with a crowd of 50 units and compares state hashes each tick.
- [ ] A benchmark in `crates/bench` with a few hundred units walking into one crowd; record the tick time before and after in the commit message, and tell the user if it grows noticeably.

## Task 6: Versions and changelog

- [ ] Raise `PROTOCOL_VERSION` (`crates/net/src/message.rs`) and `REPLAY_FORMAT` (`crates/sim/src/replay.rs`) by 1: the simulation changes.
- [ ] If Task 4 added state to a save: raise `SAVE_FORMAT`, freeze the current schema as `save/v<N>.rs` before changing `save/schema.rs`, add a typed migration, and commit a fixture in `crates/sim/tests/saves/` (CLAUDE.md, Savegames). Existing fixtures must still load. If no migration can be written, stop: that is a MAJOR break and needs the user's yes.
- [ ] Changelog under *Unreleased*: units take up space and no longer walk through each other (*Added*); the data format, protocol and replay numbers (*Changed*).
- [ ] Version bump as the last step, from `main`'s version at that time: minor (a feature the player notices). Not major.
- [ ] `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass. Stop before merging; the user reviews.

## Review Focus

- Every collision behaviour traces back to a line in `docs/de-measurements-unit-collision.md` or the `.dat`, not to a guess.
- Determinism: iteration order, fixed-point maths, state hash coverage.
- Units pushed into impassable terrain or buildings; units unable to reach a resource because of a crowd.
- Saves from 0.12.x still load.
