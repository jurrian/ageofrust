# Milestone 8a: Random Maps Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Games on converted data start on a map generated from AoE2 DE's Arabia script.

**Spec:** `docs/superpowers/specs/2026-12-18-m8a-random-maps-design.md`

## Global Constraints

- All earlier constraints.
- `oar-maps` denies float arithmetic and takes chance only from `oar_core::Rng`.

## Review Focus

1. Same seed, same map: generation is deterministic, with no hash maps or float maths. Test in Task 3.
2. Unknown commands, labels and names never panic; they are skipped and counted. Tests in Tasks 1 and 3.
3. Unterminated blocks, ifs or randoms are errors with a line number. Test in Task 1.
4. Include cycles are refused. Test in Task 1.
5. Objects are never placed off the map or on impassable terrain (unless the script names such terrain). Test in Task 3.

---

### Task 1: Script preprocessor and parser

- [ ] `Script::parse(text, &Context, &mut Rng, loader) -> Result<Script, ScriptError>`:
  - `Script { sections: Vec<Section>, constants }`;
  - `Section { name, commands }`;
  - `Command { name, args, attributes }`.
- [ ] Tests: consts and expressions, defines and ifs, random choice by seed, includes and cycles, errors.
- Commit `maps: parse random map scripts`.

### Task 2: Converter output for maps

- [ ] Copy the scripts, includes and `random_map.def`, and write `ids.ron` (dat ids to converted names).
- Commit `convert: export random map scripts`.

### Task 3: Generation

- [ ] `generate(&Script, &Names, players, &mut Rng) -> Result<Generated, String>`, with `Generated { map: Map, units: Vec<StartUnit>, skipped: BTreeMap<String, usize> }`.
- [ ] Lands, terrains and objects as the spec says, with tests on small scripts.
- [ ] Real test with Arabia.
- Commit `maps: generate maps from scripts`.

### Task 4: Play on generated maps

- [ ] `--map NAME`, start setup from the script, screenshot.
- Commit `game: play on random maps`.
