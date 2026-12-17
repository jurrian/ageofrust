# Milestone 6a: Lockstep Protocol Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Peers running the same simulation agree on commands per tick with input delay, detect desyncs, and join through a lobby handshake, all without a network.

**Architecture:** new crate `oar-net` (depends on `oar-core`, `oar-data`, `oar-sim`, serde, ron).
- `message.rs`: wire types, `encode` and `decode`.
- `lockstep.rs`: the per-peer state machine.
- `lobby.rs`: the handshake.
- `desync.rs`: reports.

Tests drive several peers through in-memory queues.

**Tech Stack:** as before; no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-17-m6a-lockstep-design.md`

## Global Constraints

- All earlier constraints. `oar-net` has no float arithmetic and no hash maps.

## Review Focus

1. A peer that falls behind or stops sending blocks the others: they wait and never simulate past it. Test in Task 2.
2. Commands from different players in the same tick apply in the same order everywhere. Test in Task 2.
3. A message for a tick already simulated, or a duplicate, is an error. Test in Task 2.
4. A desync is caught at the first checkpoint after the states diverge. Test in Task 3.
5. A client with different game data is rejected in the lobby, before the game starts. Test in Task 4.

---

### Task 1: Crate and wire messages

**Files:** create `crates/net/{Cargo.toml,src/lib.rs,src/message.rs}`; add the crate to the workspace.

**Interfaces — Produces:**
- `pub const PROTOCOL_VERSION: u32 = 1`.
- `pub enum Message { Hello { version, data: Checksum, name: String }, Welcome { player: PlayerId, setup: GameSetup, delay: u64 }, Reject { reason: String }, Start, Tick(TickInput) }`.
- `pub struct TickInput { tick: Tick, player: PlayerId, commands: Vec<CommandPayload>, checksum: Option<(Tick, Checksum)> }`.
- `encode(&Message) -> String` and `decode(&str) -> Result<Message, NetError>`.
- `NetError { Malformed(String), … }`, extended by later tasks.

- [ ] Tests:
  - Every message variant round-trips.
  - Garbage decodes to `Malformed`.
- Commit `net: add the lockstep wire messages`.

### Task 2: Lockstep

**Files:** create `crates/net/src/lockstep.rs`.

**Interfaces — Produces:**
- `Lockstep::new(player, players, delay)`.
- `queue(&mut self, CommandPayload)`.
- `outgoing(&mut self, sim_tick) -> TickInput`, the local input for `sim_tick + delay`.
- `receive(&mut self, TickInput) -> Result<(), NetError>`.
- `ready(&self, tick) -> Option<Vec<Command>>`.
- `advance(&mut self, tick, checksum) -> Result<(), NetError>`, called after stepping; it records checksums and drops old inputs.
- New errors: `Duplicate { tick, player }`, `Late { tick, player }`, `UnknownPlayer`.

- [ ] Tests, with three peers, each running its own `Sim` of one setup, exchanging messages through queues:
  - All checksums are equal after 200 ticks with commands from every player.
  - A command queued at tick `t` executes at `t + delay`.
  - If peer 2 stops sending, peers 0 and 1 stall at the same tick: `ready` returns `None` and nobody steps.
  - Duplicate, late and unknown-player messages are errors.
- Commit `net: add lockstep with input delay`.

### Task 3: Desync detection and reports

**Files:** `crates/net/src/{lockstep.rs,desync.rs}`.

**Interfaces — Produces:**
- `NetError::Desync { tick, player, local, remote }`.
- `DesyncReport { replay: Replay, tick, local, remote }`.
- `Lockstep::report(&self, setup, data) -> Replay`, built from the commands executed so far.
- `write_report(path, &DesyncReport)`.

- [ ] Tests:
  - Two peers whose sims differ (one peer's sim gets an extra command applied locally) report `Desync` at the next checkpoint, naming the tick.
  - A report round-trips through RON.
  - Its replay verifies up to the desync tick against the honest peer's sim.
- Commit `net: detect desyncs and write reports`.

### Task 4: Lobby handshake

**Files:** create `crates/net/src/lobby.rs`.

**Interfaces — Produces:**
- `Host::new(data_checksum, setup, delay)`.
- `Host::hello(&mut self, Message) -> Message`: Welcome or Reject, assigning the next free player slot (the host is player 0).
- `Host::full() -> bool`.
- `client_hello(name, data_checksum) -> Message`.

- [ ] Tests:
  - A client with matching data gets player 1 and the setup.
  - Wrong data or version is rejected.
  - Clients beyond the setup's player count are rejected.
- Commit `net: add the lobby handshake`.
