# Milestone 5a: Technologies and Ages Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Players research techs at buildings; effects change their unit stats; ages gate units, buildings and techs.

**Architecture:**
- `oar-data` gains `Tech`, `Effect` and `requires` lists.
- `oar-sim` gives every player its own unit types with effects applied, reads all rules through them, generalizes the production queue, and adds `Research` (new `research.rs`).
- `oar-game` lists and queues research.

**Tech Stack:** as before.

**Spec:** `docs/superpowers/specs/2026-12-17-m5a-technologies-design.md`

## Global Constraints

- All earlier constraints; no new dependencies.

## Review Focus

1. An hp effect raises the current hp of existing units, not only new ones. Test in Task 3.
2. A tech already researched or already queued anywhere by that player cannot be queued again. Test in Task 3.
3. Gaia and other players are unaffected by a player's research. Test in Task 3.
4. Speed and gather-rate multipliers change movement and gathering timing deterministically. Test in Task 3 (gathering) and the golden case.
5. Units requiring an unresearched age are rejected for training and building placement. Test in Task 3.

---

### Task 1: Data for techs

**Files:** `crates/data/src/lib.rs`, `assets/sandbox.ron`.

**Interfaces — Produces:**
- `TechId(u16)`.
- `Tech { name, cost: Cost, research_time: Fixed, researched_at: Vec<String>, requires: Vec<String>, effects: Vec<Effect> }`, with resolved `researched_at_ids: Vec<UnitTypeId>` and `requires_ids: Vec<TechId>`.
- `Effect { units: Vec<String>, attribute: Attribute, op: Op, value: Fixed }`, with resolved `unit_ids`.
- `enum Attribute { Hp, Speed, Damage, Range, MeleeArmor, PierceArmor, LineOfSight, Capacity, GatherRate(ResourceKind) }`; `enum Op { Add, Multiply }`.
- `GameData.techs: Vec<Tech>` (`serde(default)`); `UnitType.requires: Vec<String>` and `requires_ids: Vec<TechId>`.
- `GameData::{tech, tech_id}`, and `Effect::apply(&self, &mut UnitType)`.
- Validation: unique tech names; unknown names → `Invalid`; `research_time > 0`; `researched_at` non-empty; no tech requires itself.
- The checksum covers techs and `requires`.

- [ ] Tests:
  - The sandbox resolves.
  - `Effect::apply` behaviour:
    - adds and multiplies `Fixed` attributes;
    - rounds integer attributes to the nearest whole number;
    - applies `GatherRate` to that kind only;
    - leaves a type without an attack or gatherer alone.
  - Invalid data is rejected: unknown names, zero research time, self-requirement.
  - The checksum covers techs.
- Commit `data: add technologies and requirements`.

### Task 2: Per-player unit types

**Files:** `crates/sim/src/{sim.rs,gather.rs,build.rs,train.rs,combat.rs,unit.rs}`.

**Interfaces — Produces:**
- `Sim::unit_type(&self, owner: Option<PlayerId>, t: UnitTypeId) -> &UnitType`. It is the per-player copy, or the base data for gaia.
- Every rule reads through it; no `self.data.unit_type` calls remain in rule code.
- `pub(crate) players: Vec<PlayerState { types: Vec<UnitType>, researched: Vec<bool> }>`.

- [ ] Pure refactor: all tests and golden replays pass unchanged; no re-bless. Commit `sim: read unit types per player`.

### Task 3: Research

**Files:** create `crates/sim/src/research.rs`; modify `unit.rs` (queue of `Production { Unit(UnitTypeId), Tech(TechId) }`), `command.rs`, `train.rs`, `build.rs`, `sim.rs`.

**Interfaces — Produces:**
- `CommandPayload::Research { building, tech }`.
- Rejections `CannotResearch` and `NotResearched`.
- `Sim::has_researched(p, tech) -> bool`.
- `Sim::can_research(p, building, tech) -> bool`, also used by the UI.
- `Unit::queue() -> &[Production]`.

- [ ] Tests:
  - Research pays, queues and completes after `research_time × 20` ticks (±1).
  - Effects apply only to that player: loom adds 15 hp to an existing villager; player 1's villagers and gaia are unchanged.
  - Double-bit axe speeds up gathering wood: full in fewer ticks.
  - Wheelbarrow raises capacity to 13.
  - Rejections:
    - a tech whose requirement isn't researched;
    - a tech already researched or already queued;
    - the wrong building or a foundation.
  - Training and placing types that require the Feudal Age are rejected before it and allowed after.
  - Checksums change.
- Re-bless. Commit `sim: add research and tech effects`.

### Task 4: Golden replay

- [ ] Case `research`: a town centre and villagers gather; at tick 5 they research loom, then the Feudal Age once affordable. Starts with 600 food; runs 3200 ticks. The test asserts the Feudal Age was researched. Commit `sim: golden replay of research`.

### Task 5: Research in the sandbox

**Files:** `crates/game/src/{main.rs,input.rs}`.

- [ ] Steps:
  - A pure function `research_options(sim, player, selected) -> Vec<(UnitId, TechId)>`, tested, lists the researchable techs of the selected complete buildings.
  - Keys 1–9 queue the corresponding option.
  - The bar lists the options with their costs and shows the age.
  - Sandbox resources rise to 1000 each, so the Feudal Age is reachable.
  - Build, launch for 15 s, commit `game: research in the sandbox`.
