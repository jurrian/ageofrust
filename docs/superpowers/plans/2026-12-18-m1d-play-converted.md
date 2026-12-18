# Milestone 1d: Play Converted Data Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `oar-game` plays AoE2 DE's converted data, drawn with its sprites.

**Architecture:** in `oar-game`:
- `content.rs`: which data and sprites to load.
- `start.rs`: the generated start.
- `sprites.rs`, shared with the viewer through `#[path]`: sheet cache, tint, frame and facing.
- `main.rs`: draws sprites when present.

**Spec:** `docs/superpowers/specs/2026-12-18-m1d-play-converted-design.md`

## Global Constraints

- All earlier constraints.

## Review Focus

1. The sandbox still plays exactly as before with `--sandbox`; golden checksums are unchanged. Test in Task 1.
2. A missing or broken `data.ron` falls back to the sandbox with a message, not a crash. Test in Task 1.
3. Facing: a unit moving right shows angle 0, moving down-screen angle 4. Test in Task 2.
4. Units whose graphics are missing still draw, as shapes. Task 2.
5. Scripted runs (`--exit-at`, `--screenshot`) work with converted data. Task 3.

---

### Task 1: Load converted data and start a game with it

- [ ] Options:
  - `--sandbox` and `--data DIR` in `net::Options`, with parse tests.
  - The start screen's play, host and join use the same content.
- [ ] `content::load(&Options) -> Content`:
  - `Content { data, sprites: Option<Sprites>, origin }`;
  - falls back to the sandbox, with a reason.
- [ ] `start::setup(data) -> Result<GameSetup, String>`, tested on the sandbox data, and the game uses it for converted data.
- Commit `game: play converted data`.

### Task 2: Draw sprites

- [ ] `sprites.rs`:
  - `facing(dx, dy) -> u16`;
  - `frame_index` and `tint`, moved from the viewer;
  - `SheetCache` (sheet name, player) → texture.
- [ ] `UnitView` entities hold sprite children when the unit's graphics exist. Each frame picks role, angle and frame. Buildings use their annexes and deltas, half transparent while being built.
- [ ] Tests: facing directions and role choice.
- Commit `game: draw units with their sprites`.

### Task 3: Verify

- [ ] Screenshots with converted data: the start, and villagers gathering.
- Commit any fixes.
