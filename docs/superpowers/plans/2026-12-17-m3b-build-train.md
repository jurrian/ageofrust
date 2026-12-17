# Milestone 3b: Construction, Training and Population Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Villagers construct houses, barracks and town centres; buildings train units; population limits training.

**Architecture:** `oar-data` gains costs, times, population and build/train lists; `oar-sim` changes command validity, then adds construction, production and population; `oar-game` adds placement, training keys and feedback.

**Tech Stack:** as before.

**Spec:** `docs/superpowers/specs/2026-12-17-m3b-build-train-design.md`

## Global Constraints

- All earlier constraints (determinism, fail hard on malformed input, GPL, fmt/clippy/tests).
- No new dependencies.

## Review Focus

1. A command valid when issued but unaffordable when executed is skipped and reported, and the rest of the tick's commands still apply. Test in Task 2.
2. Placing a building over a unit, another foundation, water or the map edge is rejected. Test in Task 3.
3. A finished unit with a full population waits and appears once a house completes. Test in Task 4.
4. Spawned units never appear on blocked or impassable tiles, even with the ring around the building partly filled. Test in Task 4.
5. Resources are conserved: stockpile changes equal costs paid plus deliveries. Test in Tasks 3 and 4.

---

### Task 1: Data for costs, times, population and build/train lists

**Files:** `crates/data/src/lib.rs`, `assets/sandbox.ron`.

**Interfaces — Produces:** on `UnitType`, all `#[serde(default)]`: `cost: Cost` (`pub struct Cost { food, wood, gold, stone: u32 }` with `fn as_array(&self) -> [u32; 4]`), `create_time: Option<Fixed>`, `pop_cost: u8`, `pop_space: u8`, `trains: Vec<String>`, `builds: Vec<String>`, plus `#[serde(skip)] pub train_ids: Vec<UnitTypeId>`, `pub build_ids: Vec<UnitTypeId>` resolved by `from_ron`. Validation: unknown names → `Invalid`; a type in `trains`/`builds` needs `create_time > 0`; built types need a `footprint`. Checksum covers the new fields (using the resolved IDs).

Sandbox: villager cost food 50, time 25, pop 1, builds house, barracks, town_center; militia food 60 gold 20, time 21, pop 1; scout food 80, time 30, pop 1; house footprint 2, wood 25, time 25, space 5, hp 550; barracks footprint 3, wood 175, time 50, trains militia, hp 1200; town_center wood 275 stone 100, time 150, space 5, trains villager.

- [ ] Tests: sandbox resolves `trains`/`builds` to IDs; unknown name → `Invalid`; trainable type without time → `Invalid`; built type without footprint → `Invalid`; checksum changes with cost. RED, GREEN, commit `data: add costs, times, population and build/train lists`.

### Task 2: Command validity in lockstep and starting resources

**Files:** `crates/sim/src/{command.rs,sim.rs,replay.rs}`, tests, golden.

**Interfaces — Produces:**
- `CommandError` keeps only `WrongTick` and `UnknownPlayer`.
- `pub enum Rejection { UnknownUnit(UnitId), NotOwner(UnitId), CannotGather(UnitId), CannotAfford, CannotBuild, CannotTrain }`; `pub struct Rejected { pub player: PlayerId, pub reason: Rejection }`; `Sim::rejections(&self) -> &[Rejected]` (last step only).
- Per-unit problems skip that unit; command-level problems skip the command.
- `GameSetup.resources: [u32; 4]` sets every player's stockpile.
- `REPLAY_FORMAT = 4`.

- [ ] Tests: existing error tests become rejection tests (state unchanged for the skipped part, other commands applied, tick advances); a tick with one rejected and one valid command applies the valid one; starting resources appear in stockpiles. RED, GREEN, re-bless, commit `sim: skip and report commands the game state does not allow`.

### Task 3: Construction

**Files:** create `crates/sim/src/build.rs`; modify `sim.rs`, `unit.rs`, `command.rs`.

**Interfaces — Produces:** `CommandPayload::Build { units: Vec<UnitId>, unit_type: UnitTypeId, at: Tile }`; `Unit.construction: Option<Fixed>` (seconds done; `None` when complete); `Task::Build { site: UnitId }`; `Sim::is_complete(&Unit) -> bool`; foundations block at once; completed buildings act as dropsites, foundations do not. Unit IDs from `Sim.next_id`.

- [ ] Tests: build pays the cost and creates a foundation with the next ID; builder walks over, progress reaches `create_time` after ~`create_time * 20` ticks (±2), building completes and the builder idles; two builders halve the time (±2 ticks); placement over a unit, water, another foundation, off-map, by a non-builder, or unaffordable → rejected with no cost paid; a foundation town centre is not a dropsite. RED, GREEN, commit `sim: add building construction`.

### Task 4: Training and population

**Files:** create `crates/sim/src/train.rs`; modify `sim.rs`, `unit.rs`, `command.rs`.

**Interfaces — Produces:** `CommandPayload::Train { building: UnitId, unit_type: UnitTypeId }`; `Unit.queue: Vec<UnitTypeId>`, `Unit.progress: Fixed`; `Sim::population(&self, p) -> (u32 used, u32 cap)`; `MAX_QUEUE = 15`, `MAX_POPULATION = 200`.

- [ ] Tests: training pays and queues; a villager appears after `create_time * 20` ticks (±1) on a free passable tile next to the building with the next ID; queue of 2 trains sequentially; full population blocks training until a house completes, then the unit appears; ring partly blocked → unit appears on a free tile; foundation or wrong type or 16th entry → rejected; resources conserved over a build-and-train session. RED, GREEN, commit `sim: add training and population`.

### Task 5: Golden replay

- [ ] Re-bless existing cases; add `build_and_train`: one player, town centre, 3 villagers, 500 of each resource; build a house and a barracks, queue villagers and militia, run 3000 ticks; the test asserts population and the barracks completed. Commit `sim: golden replay of construction and training`.

### Task 6: Sandbox construction and training

**Files:** `crates/game/src/{main.rs,input.rs,sandbox.rs}`.

- Keys and placement as in the spec; ghost footprint drawn with gizmos (green if `Sim::can_place(player, type, tile)` else red — add that query to the sim, reused by `Build` validation).
- Unit views spawn for units that appear; foundations dimmed; bar shows `Pop used/cap`; last rejection shown for 3 s.
- Sandbox starts with 200 of each resource.

- [ ] Tests: `can_place` true on grass, false over a tree; sandbox build of a house completes headless. Build, launch 15 s, commit `game: construction, training and population in the sandbox`.
