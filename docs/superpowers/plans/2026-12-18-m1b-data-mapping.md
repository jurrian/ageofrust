# Milestone 1b: DE2 Data Mapping Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `oar-convert convert` turns DE2's records into the game's `GameData` RON and a report of what it left out.

**Architecture:** in `oar-convert`:
- `strings.rs`: the key-value string table and naming.
- `map/` modules:
  - `units.rs`: selection and unit fields;
  - `techs.rs`: technologies and effects;
  - `civs.rs`: civilisations;
  - `mod.rs`: `convert(&Dat, &Strings) -> (GameData, Report)`.
- `paths.rs`: the output folder.
- The crate gains `oar-data`, `oar-core` and `ron`.
  - Floats become `Fixed` in `map/`. Converting goes through one helper, `fixed(f32) -> Fixed`, rounding to 1/65536.

**Spec:** `docs/superpowers/specs/2026-12-18-m1b-data-mapping-design.md`

## Global Constraints

- All earlier constraints. No game files committed.

## Review Focus

1. Every name written resolves when loaded: `GameData::from_ron` accepts the output. Test in Task 4.
2. Names stay unique even when English names repeat. Test in Task 1.
3. Values out of range (negative hp or costs, NaN floats) do not panic; they are clamped and counted. Test in Task 2.
4. Effects on classes reach only included units. Test in Task 3.
5. The converted data plays: the simulation runs with it. Test in Task 4.

---

### Task 1: Strings, names, output folder, command

- [ ] `Strings::parse(text)`: lines `ID "text"`, skipping `//` comments.
- [ ] `Names::name(lang_id, internal) -> String`: snake case, unique.
- [ ] `paths::data_dir(env) -> PathBuf`, per system.
- [ ] `convert` writes `data.ron` with terrains only:
  - every enabled terrain;
  - cost 1 if villagers' restriction allows it, else impassable;
  - colour blue for water, green otherwise.
- [ ] Tests for parsing, naming collisions and the folder.
- Commit `convert: name things and write game data`.

### Task 2: Units

- [ ] Selection and fields as the spec says, including gathering, drop sites, training and building.
- [ ] Report counters: skipped armour and attack classes, clamped values.
- [ ] Unit tests on a built `Dat` with a villager, a town centre, a barracks with militia, and a tree.
- Commit `convert: map units`.

### Task 3: Technologies

- [ ] Selection, fields, requirements, unit `requires`, and effects as the spec says.
- [ ] Tests:
  - an attack effect on class 0 (archers) reaches the archer only;
  - "any N of" keeps only the age;
  - unsupported effects are counted.
- Commit `convert: map technologies`.

### Task 4: Civilisations and proof

- [ ] Civilisations: disabled items and bonuses.
- [ ] The real-install test (`OAR_DE2_PATH`):
  - the data loads;
  - the expected names are present;
  - a 600-tick simulation runs.
- [ ] The report printed after converting.
- Commit `convert: map civilisations`.
