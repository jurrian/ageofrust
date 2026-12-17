# Milestone 7a: Fog of War, Minimap and HUD Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The game shows only what the local player has seen, has a minimap, and presents its state in HUD panels instead of one block of text.

**Architecture:** all in `oar-game`.
- `fog.rs`: the per-player visibility model, pure and unit-tested.
- `minimap.rs`: the minimap image and its click mapping.
- `hud.rs`: the panels and their text, with the text built by pure functions.
- `main.rs`: wiring, plus a `--screenshot` option to check visuals.

**Tech Stack:** as before; the `png` feature of Bevy for screenshots.

**Spec:** `docs/superpowers/specs/2026-12-17-m7a-fog-minimap-hud-design.md`

## Global Constraints

- All earlier constraints. The simulation crates are unchanged.

## Review Focus

1. An enemy building seen once stays drawn after the scout leaves, but an enemy unit does not. Test in Task 2.
2. A right click on the spot of a hidden enemy is a move, not an attack. Test in Task 3.
3. Clicking the minimap moves the camera and selects nothing in the world. Checked in Task 4.
4. Explored tiles stay explored when the unit that saw them dies. Test in Task 2.
5. A defeated player sees the whole map. Test in Task 2.

---

### Task 1: Screenshots

- [ ] Add `--screenshot PATH` (requires `--exit-at`): when the game stops at that tick, it saves the window as PNG before quitting.
  - Test: parsing (needs `--exit-at`, needs a path).
  - Look at a screenshot of the sandbox at tick 100 and note what looks wrong.
- Commit `game: add --screenshot`.

### Task 2: Fog model

**Files:** create `crates/game/src/fog.rs`.

**Interfaces — Produces:**
- `Fog::new(width, height)`.
- `update(&mut self, sim, player)`.
- `tile(t) -> TileFog { Unexplored, Explored, Visible }`.
- `shows(&self, sim, player, unit) -> bool`.
- `generation() -> u64`, which changes whenever tiles change.

- [ ] Tests:
  - Tiles within line of sight are visible, and those beyond are not.
  - A building's footprint widens its range.
  - Explored tiles persist after the unit moves away or dies.
  - Enemy units show only when visible.
  - Seen buildings and resources stay shown.
  - Own units always show.
  - Defeated players see everything.
- Commit `game: add the fog of war model`.

### Task 3: Fog in the world

- [ ] Each tile picks one of three materials per terrain by its fog state, changed only when the state changes. Unit views are hidden when the fog hides them, and so are their selection rings and health bars.
- [ ] `pick_target` and `pick_enemy` ignore units the fog hides (test with a hidden enemy). Selection skips hidden units.
- [ ] Screenshot at tick 100: black beyond the start area. Commit `game: fog of war`.

### Task 4: Minimap

**Files:** create `crates/game/src/minimap.rs`.

- [ ] A map-sized RGBA image, redrawn when the fog's generation or the units change, shown in a diamond, with the camera frame drawn as gizmos.
- [ ] `minimap_to_world(pos_in_node, node_size, map) -> Option<(f32, f32)>`, unit-tested at the corners and the centre.
- [ ] Clicking or dragging on it moves the camera. A `PointerOverUi` resource, set from the HUD nodes, makes the world input systems ignore the mouse.
- [ ] Screenshot. Commit `game: add the minimap`.

### Task 5: HUD

**Files:** create `crates/game/src/hud.rs`; `draw_resources` goes away.

- [ ] Pure text builders, unit-tested on the sandbox:
  - `top_bar(sim, player)`;
  - `selection_panel(sim, player, selected)`, for one unit (with its queue) and for several;
  - `actions_panel(sim, player, selected)`;
  - `messages(game state)`.
- [ ] The panels as UI nodes with dark backgrounds.
- [ ] Screenshot with a villager selected and with the town centre training. Commit `game: HUD panels`.
