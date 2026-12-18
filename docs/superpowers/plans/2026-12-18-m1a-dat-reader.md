# Milestone 1a: DE2 .dat Reader Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Read every record of DE2's `empires2_x2_p1.dat` into Rust types, and print a summary with `oar-convert info`.

**Architecture:** new crate `oar-convert` (`crates/convert`).
- `reader.rs`: a cursor over the inflated bytes with typed little-endian reads and errors that name field and offset.
- `dat/*.rs`: one module per section, each `fn read(r: &mut Reader) -> Result<T>`.
- `game.rs`: finds the install.
- `main.rs`: the command line.

**Tech Stack:** Rust 2024; `miniz_oxide` for inflate.

**Spec:** `docs/superpowers/specs/2026-12-18-m1a-dat-reader-design.md`

**Layout source:** `/home/jurrian/develop/openage/openage/convert/value_object/read/media/datfile/*.py`, the DE2 (`AOE2DE`) branches.

## Global Constraints

- All earlier constraints apart from the float ban, which does not apply to this crate.
- No game files committed. The real file is used only through `OAR_DE2_PATH`.

## Review Focus

1. A truncated or corrupt file gives an error naming the field and offset, never a panic. Tests in Task 1 and in each section's tests.
2. A file of another version is refused with the version found. Test in Task 1.
3. Graphics with a zero offset are absent, not read. Test in Task 2.
4. The whole real file is consumed exactly, with known values. Test in Task 5.
5. Steam library folders listed in `libraryfolders.vdf` are found, and so are snap and flatpak roots. Test in Task 1.

---

### Task 1: Crate, reader, finding the game

- [ ] Crate `oar-convert` in the workspace, with deps `miniz_oxide` and `ron`/`serde` as needed.
- [ ] `Reader`:
  - integers and `f32`;
  - fixed `char[N]` strings;
  - DE2 debug strings (`u16` 0x0A60 marker, `u16` length, bytes);
  - `bytes(n)`, `remaining()` and `offset()`.
  - Errors are `DatError { field, offset, kind }`.
  - Tests cover reads and errors past the end.
- [ ] `inflate(bytes) -> Result<Vec<u8>>`, and `check_version`, which accepts "VER 8." and refuses others.
- [ ] `game::find(home, extra_roots)` reads the library paths from `libraryfolders.vdf` and returns the first `steamapps/common/AoE2DE` holding the dat file. Tested with temporary folders.
- [ ] `oar-convert info [--game PATH]` prints the path and the version.
- Commit `convert: start the converter with the dat reader`.

### Task 2: Header to graphics

- [ ] Terrain restrictions, player colours, sounds (with items) and graphics (with deltas and angle sounds), as structs with the fields openage reads.
- [ ] Unit tests on built byte sequences. Check against the real file: graphics count and the offset after graphics.
- Commit `convert: read graphics and sounds`.

### Task 3: Terrain block, random maps, effects

- [ ] Tile sizes, 200 terrains, the map fields, random map infos and maps, and effect bundles with effects.
- [ ] Unit tests, and the real file's offset after effects.
- Commit `convert: read terrains, maps and effects`.

### Task 4: Units and civilisations

- [ ] Unit headers with tasks, and civilisations with resources and their units.
  - All unit kinds: 10, 20, 25, 30, 40, 50, 60, 70 and 80, each with the fields openage reads for DE2.
- [ ] Unit tests on a villager-like record, and the real file's offset after civs.
- Commit `convert: read units and civilisations`.

### Task 5: Technologies, tech tree, whole file

- [ ] Researches, then the tech tree connections (ages, buildings, units, researches).
- [ ] The real file test, skipped without `OAR_DE2_PATH`:
  - every byte consumed;
  - civ 1 named British;
  - unit 83 `VMBAS` with 25 hp;
  - research 22 Loom.
- [ ] `info` prints the counts.
- Commit `convert: read technologies and the tech tree`.
