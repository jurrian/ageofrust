# Milestone 9a: Skirmish AI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A computer opponent that gathers, builds, trains and attacks.

**Spec:** `docs/superpowers/specs/2026-12-18-m9a-skirmish-ai-design.md`

## Global Constraints

- All earlier constraints.
- `oar-ai` denies float arithmetic and uses no hash maps and no randomness.

## Review Focus

1. Determinism: the same simulation gives the same commands. Test in Task 1.
2. Data without some names (no barracks, no feudal age) does not panic; the AI does less. Test in Task 1.
3. The AI never commands units it does not own. Test in Task 1.
4. A defeated AI issues nothing. Task 1.

---

### Task 1: The AI

- [ ] `oar-ai` with `think(sim, player)`, as the spec says.
- [ ] Unit tests on the sandbox, and an AI-against-AI game that ends or grows.
- Commit `ai: add a skirmish AI`.

### Task 2: Play against it

- [ ] The game runs `think` for player 2 offline; `--no-ai`.
- [ ] Screenshot.
- Commit `game: play against the AI`.
