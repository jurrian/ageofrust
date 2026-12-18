# Milestone 4c part 1: projectiles and accuracy: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ranged attacks shoot real projectiles with a launch delay, a flight time, accuracy and dispersion, saved in the save file and drawn by the game.

**Architecture:** `Attack` data gains accuracy, dispersion, launch delay and a projectile (speed, arc). `Sim` keeps a list of `Shot`s: waiting to launch, then in flight; they are stepped once per tick, hashed, saved (format 4) and exposed read-only to the game, which draws them.

**Tech Stack:** Rust workspace (`oar-data`, `oar-convert`, `oar-sim`, `oar-game`), Bevy 0.20 in the game only, RON saves.

**Spec:** `docs/superpowers/specs/2026-12-18-m4c-projectiles-design.md`

## Global Constraints

- AoE2 DE is the reference; what the data does not say is a flagged stand-in, never a silent choice.
- No floats in `core`, `data`, `sim`; no `HashMap` iteration in the sim; fixed-point `Fixed`.
- An attack without a projectile hits at once as before: sandbox data, golden replays and old data checksums are unchanged (hash new fields only when present).
- Save change rules (CLAUDE.md, Savegames): `SAVE_FORMAT` 4, previous schema frozen as `save/v3.rs` with a typed migration, a new fixture `format-4.save.ron`, a changelog line. Fixtures are never edited.
- Format numbers: `DATA_FORMAT` +1 (converted data changes), `PROTOCOL_VERSION` +1 (the simulation changes); `REPLAY_FORMAT` unchanged.
- Version: minor bump, set last, after merging `main`, from `main`'s current version. Not a major change.
- Each task ends with `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` green and a commit on branch `projectiles`.

## Review Focus

- An archer killed before its launch tick: no arrow, no panic (test in Task 3).
- A target that died or was removed while an arrow flies: the arrow is gone without a panic (Task 3).
- A save made with arrows waiting and in flight loads and continues identically (Task 4).
- A hostile save with a shot naming an unknown unit type, tick order out of range or a huge flight time loads as an error, not a panic or a hang (Task 4).
- Two shooters hitting one target on the same tick, the target dying from the first: the second does not panic (Task 3).

---

### Task 1: Attack data

**Files:** Modify `crates/data/src/lib.rs` (and tests in it).

**Interfaces:**
- Produces: `Attack { accuracy: Fixed /* percent, default 100 */, dispersion: Fixed /* tiles, default 0 */, launch: Fixed /* seconds, default 0 */, projectile: Option<Projectile> }`, `Projectile { speed: Fixed /* tiles per second, > 0 */, arc: Fixed }`, all `#[serde(default)]`.

- [ ] **Step 1: Write failing tests** in `crates/data/src/lib.rs`: a sandbox with the archer's attack extended by `accuracy: 80, dispersion: 0.33, launch: 0.75, projectile: (speed: 7, arc: -0.06)` loads and the fields read back; the checksum differs from the plain sandbox; the plain sandbox's checksum is unchanged (compare with a value recorded before the change); invalid values are rejected naming the unit: accuracy above 100 or below 0, negative dispersion, negative launch, projectile speed 0 or negative.
- [ ] **Step 2: Run** `cargo test -p oar-data` and see them fail.
- [ ] **Step 3: Implement** the fields with serde defaults (`accuracy` defaults to 100 through a `fn default_accuracy()`), the validation in `validate()` next to the other attack checks (also for `gatherer.hunt`), and the hash: add `accuracy`, `dispersion`, `launch`, `projectile` to the attack hash only when `projectile.is_some()`.
- [ ] **Step 4: Run** `cargo test --workspace` (fix every `Attack {..}` literal with `..` defaults or the new fields) until green.
- [ ] **Step 5: Commit** `data: attacks have accuracy, dispersion, a launch delay and a projectile`.

### Task 2: Converter

**Files:** Modify `crates/convert/src/map/units.rs`, `crates/convert/tests/de2.rs`, `crates/data/src/lib.rs` (`DATA_FORMAT`).

**Interfaces:**
- Consumes: Task 1's fields. `convert_attack(combat, graphics, report)` exists; it needs the projectile unit, so give it `dat: &Dat` (or a `&dyn Fn(i16) -> Option<&Unit>`) instead of only `graphics`.
- Produces: converted attacks with `accuracy` (`CombatTail.accuracy`, clamped 0..=100), `dispersion` (`accuracy_dispersion`, at least 0), `launch` (`frame_delay` times the attack graphic's frame time, at most `swing`), `projectile` (`Some` when `projectile_id0 >= 0` and that unit exists with a speed above 0: its `speed` and `MissilePart.projectile_arc`).

- [ ] **Step 1: Write the failing DE test** `archers_shoot_projectiles_with_accuracy` in `crates/convert/tests/de2.rs`: the archer has accuracy 80, dispersion about 0.33, launch above 0 and at most 2 (its reload), projectile speed 7; the hunting villager's hunt attack has accuracy 100 and range 3; a melee unit (militia) has no projectile and launch 0.
- [ ] **Step 2: Run** it (`OAR_DE2_PATH=...`) and see it fail.
- [ ] **Step 3: Implement** the conversion. Report (`report.note`) a projectile unit that is missing.
- [ ] **Step 4:** raise `DATA_FORMAT` by 1.
- [ ] **Step 5: Run** the workspace tests, clippy, fmt; **commit** `convert: accuracy, dispersion, launch delay and projectile speed`.

### Task 3: Shots in the simulation

**Files:** Create `crates/sim/src/shots.rs`; modify `crates/sim/src/combat.rs`, `crates/sim/src/sim.rs`, `crates/sim/src/lib.rs`, `crates/sim/src/unit.rs` if needed.

**Interfaces:**
- Consumes: Task 1's `Attack` fields; `Sim::rng`, `Sim::tick`, `Sim::react` (private in combat: make it `pub(crate)`), `ticks(Fixed) -> u32`.
- Produces:
  - `pub struct Shot { pub shooter: UnitId, pub target: UnitId, pub owner: Option<PlayerId>, pub unit_type: UnitTypeId, pub hunting: bool, pub phase: ShotPhase }` and `pub enum ShotPhase { Waiting { launch_at: Tick }, Flying { from: Phys2, aim: Phys2, launched: Tick, arrives: Tick } }`.
  - `Sim::projectiles(&self) -> &[Shot]`, `Shot::position(&self, now: Tick, fraction: Fixed) -> Phys2` helper for drawing (linear between `from` and `aim`).
  - `Sim::step_shots(&mut self)`, called in `update_units` after the unit loop and before `remove_dead`.

- [ ] **Step 1: Write failing tests** in `crates/sim/src/shots.rs` (test module, sandbox data patched with a projectile on the archer: accuracy, dispersion, launch, speed 7; helper like `hunting.rs`):
  - an archer at distance 4 from a standing villager: nothing lands on the attack tick, the damage lands on tick `launch + ceil(4/7 s)` (assert the exact tick), the reload is unchanged;
  - 100% accuracy and dispersion 0: every shot at a standing target hits (20 shots);
  - a villager that walks away across the flight dodges (hp unchanged);
  - the archer removed before the launch tick: no shot, no damage, no panic;
  - the target removed during flight: no panic, nothing happens;
  - the shooter dying in flight: the arrow still hits;
  - two archers on one target, the first kills it: the second's arrow finds it gone without panic;
  - accuracy 50 and dispersion 0.5 over seeds 1..=40 with a standing target of radius 0.2: the number of hits is deterministic per seed (run twice and compare) and lies strictly between 0 and 40;
  - an attack without a projectile still hits at once (the old test `archers_hit_from_range_without_walking` keeps passing);
  - the checksum with a shot in flight differs from without, and a sim without shots hashes as before (golden replays pass).
- [ ] **Step 2: Run** and see them fail.
- [ ] **Step 3: Implement.** In `combat::hit`: if the attack has a `projectile`, push `Shot { phase: Waiting { launch_at: tick + ticks(attack.launch) } }` and set the cooldown, no damage now; otherwise damage at once as before. `step_shots`: for each shot in order, a `Waiting` shot whose `launch_at <= now`: if the shooter or target is gone, drop it; else roll accuracy with `rng.below(100) < accuracy` (aim at the target's position); on a miss add an offset inside a disc of the dispersion radius (rejection sampling with `rng.next_u32`, at most 8 tries, else the centre), compute `arrives = now + max(1, ceil(distance / speed * 20))`, switch to `Flying`. A `Flying` shot with `arrives <= now`: resolve: the target must exist and be alive and the aim point within its radius of its centre (units) or inside its footprint (buildings); then damage as `hit` does (`damage()` against its armour now) and `react`. Remove resolved and dropped shots. Hash shots into `Sim::checksum` only when there are some. Use the shooter's and target's current types at impact (`owner`'s upgraded type through `self.unit_type(owner, unit_type)`).
- [ ] **Step 4: Run** the tests, workspace tests, clippy, fmt until green.
- [ ] **Step 5: Commit** `sim: projectiles with launch delay, flight, accuracy and dispersion`.

### Task 4: Save format 4

**Files:** Create `crates/sim/src/save/v3.rs`, `crates/sim/tests/saves/format-4.save.ron`; modify `crates/sim/src/save/{mod,schema,sim,v2}.rs`, `crates/sim/tests/save_fixtures.rs`, `crates/sim/tests/save.rs` if needed.

**Interfaces:**
- Consumes: Task 3's `Shot`, `ShotPhase`.
- Produces: `schema::ProjectileSave { shooter: u32, target: u32, owner: Option<u8>, unit_type: String, hunting: bool, phase: PhaseSave }`, `PhaseSave::{Waiting { launch_at: u64 }, Flying { from: [i64;2], aim: [i64;2], launched: u64, arrives: u64 }}`, `SimSave.projectiles: Vec<ProjectileSave>`; `Sim::to_save` / `from_save` carry them.

- [ ] **Step 1: Write failing tests:** (a) save and restore with a shot waiting and a shot in flight (archers shooting): same checksum, same checksums for the next 100 ticks; (b) the golden replays still continue after a save (existing test); (c) a hostile save: unknown unit type name, a shot with an unknown shooter or target id (must not panic: unknown ids are dropped or an error, choose error `Invalid`), `arrives` earlier than `launched`, a flight longer than 100_000 ticks, more than 100_000 shots: each is an `Err`, never a panic; (d) fixture `format-4` loads, round-trips byte for byte, plays 100 ticks; a format-3 fixture (`format-3.save.ron`) migrates with no shots; extend `FACTS` and the migration tests.
- [ ] **Step 2: Run** and see them fail.
- [ ] **Step 3: Implement.** Follow `save/mod.rs`'s "Adding format N+1": copy `schema.rs` to `v3.rs` (with its `SaveFile` and migration to current, shots empty); make `v2.rs`'s migration chain to `v3` (as `v1.rs` chains to `v2`); change `schema.rs`; raise `SAVE_FORMAT` to 4; add the `3 =>` arm in `from_text`. Write the fixture with the ignored writer test in `save_fixtures.rs` (a replay's sim with an archer fight and a shot in flight on patched sandbox data; keep the data in the test).
- [ ] **Step 4: Run** all tests, clippy, fmt; check no fixture was modified or deleted (`git diff --diff-filter=MD --name-only main -- crates/sim/tests/saves` is empty).
- [ ] **Step 5: Commit** `sim: save format 4 holds the shots in the air`.

### Task 5: The game draws the shots

**Files:** Modify `crates/game/src/arrows.rs`, `crates/game/src/main.rs`; remove `Sim::shoots` and `Unit::cooldown` if nothing else uses them.

**Interfaces:**
- Consumes: Task 3's `Sim::projectiles()` and `Shot::position`.

- [ ] **Step 1: Write a failing test** for the pure part: a function `arrow_pose(from: Vec2, to: Vec2, fraction: f32, arc: f32) -> (Vec2, f32)` returning the position (with the arc as a vertical screen offset that is 0 at both ends) and the rotation along the flight; test endpoints, the midpoint offset sign and that a zero-length flight does not give NaN.
- [ ] **Step 2: Run** and see it fail.
- [ ] **Step 3: Implement:** `arrows::draw` spawns or moves one sprite entity per `Sim::projectiles()` entry in flight (keyed by index in the list; despawn the extras), using the tick fraction the game already has for unit interpolation; remove the cosmetic `shoot`/`fly` systems and their `Local` map; attacks without a projectile show no arrow (instant hits).
- [ ] **Step 4: Run** all tests, clippy, fmt; run the game headless on converted data to a tick with archers fighting (`--exit-at`) without a panic.
- [ ] **Step 5: Commit** `game: draw the simulation's arrows`.

### Task 6: Release

**Files:** `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `docs/TODO.md`, `crates/net/src/message.rs`.

- [ ] **Step 1:** merge `main` into the branch; resolve conflicts keeping both sides.
- [ ] **Step 2:** raise `PROTOCOL_VERSION` by 1; set the version to the next minor of `main`'s; `cargo check` so `Cargo.lock` follows; move the changelog entries under the new heading: *Added* (arrows fly, with delay, accuracy and dodging), *Changed* (save format 4, protocol, data format).
- [ ] **Step 3:** `docs/TODO.md`: list what is left out (stray hits, friendly fire, blast and splash, minimum range, leading targets, the arc's height, projectile sprites, buildings that shoot, fractional hit points as part 2) and the stand-ins to measure on DE (the miss rule, the hit test, the shot cancelled when its archer dies).
- [ ] **Step 4:** full `cargo test --workspace`, clippy, fmt; fixtures untouched; say in the report that the bump is not major.
- [ ] **Step 5:** commit, fast-forward `main` with the exit status checked (never through a pipe), tag `vX.Y.Z` from `main` after checking it names the merge commit, remove the worktree and branch.
