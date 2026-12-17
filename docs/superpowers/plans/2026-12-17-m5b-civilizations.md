# Milestone 5b: Civilizations Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Each player plays a civilization whose bonuses change its unit types and whose disabled list removes techs and units.

**Architecture:** `oar-data` gains `Civ`; `oar-sim` takes a civ per player, applies bonuses when the game starts, and gates disabled things; `oar-game` shows the civ.

**Tech Stack:** as before.

**Spec:** `docs/superpowers/specs/2026-12-17-m5b-civilizations-design.md`

## Global Constraints

- All earlier constraints; no new dependencies.

## Review Focus

1. Start units already have their civ's bonus hp. Test in Task 2.
2. Bonuses and later research stack: fletching on britons gives archer range 4 + 1 + 1. Test in Task 2.
3. A disabled tech never shows in `can_research`, even when its requirements are met. Test in Task 2.
4. Setups with the wrong number of civs, or an unknown civ, fail with a `SetupError`. Test in Task 2.
5. Two players of the same civ get separate copies: one's research doesn't affect the other. Test in Task 2.

---

### Task 1: Data for civilizations

**Files:** `crates/data/src/{lib.rs,tech.rs}`, `assets/sandbox.ron`.

**Interfaces — Produces:**
- `CivId(u16)`.
- `Civ { name, bonuses: Vec<Effect>, disabled: Vec<String>, disabled_techs: Vec<TechId>, disabled_units: Vec<UnitTypeId> }`; the last two are resolved.
- `GameData.civs: Vec<Civ>` (required, at least one), with `civ(id)` and `civ_id(name)`.
- Validation:
  - civ names are unique;
  - unknown names in bonuses or the disabled list are `Invalid`;
  - a name that is both a tech and a unit type is `Invalid` (ambiguous);
  - having no civs is `Invalid`.
- The checksum covers civs.

- [ ] Tests:
  - The sandbox resolves: franks disable fletching; the britons' bonus resolves to the archer.
  - Invalid data is rejected: unknown names, no civs.
  - The checksum covers civs.
- Re-bless. Commit `data: add civilizations`.

### Task 2: Civilizations in the simulation

**Files:** `crates/sim/src/{sim.rs,research.rs,train.rs,build.rs,command.rs,replay.rs}`, tests, golden.

**Interfaces — Produces:**
- `GameSetup.civs: Vec<CivId>`, with `SetupError::Civs` for a wrong count or an unknown civ.
- `Sim::civ(p) -> CivId` and `Sim::is_available(p, unit_type) -> bool`.
- `Rejection::NotAvailable`.
- `REPLAY_FORMAT = 5`.

- [ ] Tests, for each Review Focus line:
  - Franks start scouts with 54 hp.
  - Britons archer range is 5, then 6 after fletching.
  - Franks can't research fletching, and are rejected when they try.
  - Franks training an archer works; a civ with the archery range disabled is rejected with `NotAvailable` (make a test data variant).
  - Setup errors for civ count and unknown civ.
  - Two players of the same civ stay independent.
  - The checksum differs by civ.
- Update every existing setup with `civs`. Re-bless. Commit `sim: add civilizations`.

### Task 3: Civilizations in the sandbox

**Files:** `crates/game/src/{main.rs,sandbox.rs}`.

- [ ] Sandbox: britons (player 0) against franks (player 1). The bar shows the civ. Build and launch for 15 s. Commit `game: civilizations in the sandbox`.
