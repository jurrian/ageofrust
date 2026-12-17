# Milestone 0: Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Cargo workspace with deterministic building blocks (fixed-point numbers, RNG, checksums), a minimal tick-based simulation with replays, and CI proving identical results on Windows, macOS and Ubuntu.

**Architecture:** Two crates: `oar-core` (numbers, RNG, checksums; no simulation logic) and `oar-sim` (tick loop, commands, timers, replays). Neither depends on Bevy. Golden replays committed to the repo are re-simulated in CI on all three platforms.

**Tech Stack:** Rust stable, edition 2024; serde + ron; GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-17-openage-rust-design.md`

## Global Constraints

- License GPL-3.0-or-later; every `Cargo.toml` sets `license = "GPL-3.0-or-later"`.
- Edition 2024, workspace resolver 3, stable toolchain.
- No `f32`/`f64` arithmetic in `oar-core` or `oar-sim`: both crates `#![deny(clippy::float_arithmetic)]`; the single presentation conversion `Fixed::to_f32` carries a scoped `#[allow]` with a reason.
- No `HashMap`/`HashSet` in `oar-core` or `oar-sim`: `clippy.toml` `disallowed-types` in each crate dir.
- Dependencies: only `serde` (derive) and `ron`. Anything else needs a reason in the commit.
- Fail hard: overflow and invalid commands are errors or panics, never silently clamped.
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass.

## Review Focus

1. Negative fixed-point values: multiplication and division round toward negative infinity consistently (`floor`), so `-x` results never differ by platform or sign handling. Tests in Task 2.
2. Fixed-point overflow: `i64` overflow in mul/add panics instead of wrapping. Tests in Task 2.
3. RNG `below(n)` for `n == 0` panics, for `n == 1` always returns 0, and is unbiased (rejection sampling). Tests in Task 3.
4. Commands for the wrong tick or a nonexistent player are rejected with an error, not applied. Tests in Task 5.
5. A replay whose checksum disagrees reports the first diverging tick. Test in Task 6.

---

### Task 1: Workspace skeleton

**Files:**
- Create: `Cargo.toml` (workspace, `members = ["crates/*"]`, `[workspace.package]` edition/license/version `0.1.0`, `[workspace.dependencies]` serde 1 with `derive`, ron)
- Create: `crates/core/Cargo.toml` (package `oar-core`), `crates/core/src/lib.rs`, `crates/core/clippy.toml`
- Create: `crates/sim/Cargo.toml` (package `oar-sim`, depends on `oar-core`), `crates/sim/src/lib.rs`, `crates/sim/clippy.toml`
- Create: `.gitignore` (`/target`), `LICENSE` (GPL-3.0 text, copied from openage `legal/GPLv3`), `README.md` (purpose, build: `cargo test --workspace`, Linux packages from the spec, game files never committed)

`clippy.toml`:

```toml
disallowed-types = [
	{ path = "std::collections::HashMap", reason = "iteration order is random: breaks determinism" },
	{ path = "std::collections::HashSet", reason = "iteration order is random: breaks determinism" },
]
```

- [ ] **Step 1:** Create the files; both `lib.rs` start with `#![deny(clippy::float_arithmetic)]` and a crate doc comment.
- [ ] **Step 2:** Run `cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`. Expected: clean, 0 tests.
- [ ] **Step 3:** Commit `workspace: create oar-core and oar-sim crates`.

### Task 2: `Fixed` fixed-point number

**Files:**
- Create: `crates/core/src/fixed.rs`; export `pub mod fixed; pub use fixed::Fixed;`

**Interfaces:**
- Produces: `Fixed` — `#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default, Serialize, Deserialize)] #[serde(transparent)] pub struct Fixed(i64)`, Q47.16 (16 fractional bits, like openage `phys_t`/`time_t`).
  - `pub const FRAC_BITS: u32 = 16; pub const ZERO; pub const ONE;`
  - `pub const fn from_raw(raw: i64) -> Fixed`, `pub const fn raw(self) -> i64`
  - `pub const fn from_int(v: i32) -> Fixed`
  - `pub fn from_ratio(num: i64, den: i64) -> Fixed` (floor; panics on `den == 0` or overflow)
  - `Add`, `Sub`, `Neg`, `Mul`, `Div` (+ `*Assign`) panicking with `"Fixed overflow"` on overflow; `Mul`/`Div` via `i128`, rounding with floor (`>>` / `div_euclid`)
  - `pub fn to_f32(self) -> f32` — for presentation only

- [ ] **Step 1: Write failing tests** in `fixed.rs` `#[cfg(test)] mod tests`:

```rust
assert_eq!(Fixed::from_int(3).raw(), 3 << 16);
assert_eq!(Fixed::from_ratio(1, 3).raw(), 21845);
assert_eq!(Fixed::from_ratio(-1, 3).raw(), -21846);
assert_eq!(Fixed::from_ratio(3, 2) * Fixed::from_ratio(1, 2), Fixed::from_ratio(3, 4));
assert_eq!(Fixed::from_ratio(-3, 2) * Fixed::from_ratio(1, 2), Fixed::from_ratio(-3, 4));
assert_eq!((Fixed::from_raw(1) * Fixed::from_raw(1)).raw(), 0);
assert_eq!((Fixed::from_raw(-1) * Fixed::from_raw(1)).raw(), -1);
assert_eq!(Fixed::from_int(1) / Fixed::from_int(3), Fixed::from_ratio(1, 3));
assert_eq!(Fixed::from_int(-1) / Fixed::from_int(3), Fixed::from_ratio(-1, 3));
assert_eq!(Fixed::from_ratio(5, 4).to_f32(), 1.25);
// #[should_panic(expected = "Fixed overflow")] tests:
// Fixed::from_raw(i64::MAX) + Fixed::from_raw(1); Fixed::from_raw(i64::MAX) * Fixed::from_int(2);
// Fixed::from_raw(i64::MIN) / Fixed::from_raw(-1 << 16) (i.e. / -1)
// #[should_panic] Fixed::ONE / Fixed::ZERO
// ron round trip: ron::to_string(&Fixed::ONE) == "65536" and back
```

- [ ] **Step 2:** `cargo test -p oar-core fixed` — FAIL (not defined).
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo test -p oar-core fixed` — PASS; clippy clean.
- [ ] **Step 5:** Commit `core: add Fixed fixed-point number`.

### Task 3: Deterministic RNG

**Files:**
- Create: `crates/core/src/rng.rs`; export `pub use rng::Rng;`

**Interfaces:**
- Produces: `Rng` — xoshiro256** with state `[u64; 4]` seeded via splitmix64; `#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]`.
  - `pub fn new(seed: u64) -> Rng`
  - `pub fn next_u64(&mut self) -> u64`, `pub fn next_u32(&mut self) -> u32` (upper 32 bits)
  - `pub fn below(&mut self, n: u32) -> u32` (unbiased: Lemire multiply + rejection; panics on `n == 0`)
  - `pub fn state(&self) -> [u64; 4]` (for checksums)

Own implementation (≈40 lines) instead of the `rand` crate: the algorithm must never change under us, or replays break.

- [ ] **Step 1: Write failing tests:** same seed → same 1000-value sequence; different seeds differ; `below(1)` is always 0 over 1000 draws; `below(0)` panics; `below(6)` over 60 000 draws gives every value between 9 000 and 11 000 times; golden test: the first five `next_u64` values for seed 0 equal the reference xoshiro256** output seeded by splitmix64(0) — `0x99ec5f36cb75f2b4, 0xbf6e1f784956452a, 0x1a5f849d4933e6e0, 0x6aa594f1262d2d2c, 0xbba5ad4a1f842e59` (if the first run disagrees, verify against the reference C implementation before changing the constants).
- [ ] **Step 2:** `cargo test -p oar-core rng` — FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo test -p oar-core rng` — PASS.
- [ ] **Step 5:** Commit `core: add deterministic xoshiro256** RNG`.

### Task 4: State checksums

**Files:**
- Create: `crates/core/src/checksum.rs`; export `pub use checksum::{Checksum, Hasher, StateHash};`

**Interfaces:**
- Produces:
  - `pub struct Hasher` — FNV-1a 64-bit; `pub fn new() -> Hasher`, `pub fn write_bytes(&mut self, b: &[u8])`, `pub fn finish(&self) -> Checksum`
  - `#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)] #[serde(transparent)] pub struct Checksum(pub u64)`
  - `pub trait StateHash { fn hash_state(&self, h: &mut Hasher); }` implemented for `u8, u16, u32, u64, i32, i64, bool` (little-endian bytes), `Fixed`, `Rng` (its state), `[T]`/`Vec<T>` (length as `u64` first, then items), `Option<T>` (tag byte then value)

Own trait instead of `std::hash::Hash`: std's `Hash` writes `usize` lengths and is free to change; this one is explicit and platform-independent.

- [ ] **Step 1: Write failing tests:** FNV-1a of `b""` is `0xcbf29ce484222325`, of `b"a"` is `0xaf63dc4c8601ec8c`; `vec![1u32, 2]` and `vec![1u32]` + `2u32` hash differently (length prefix); `Some(0u8)` and `None` differ; equal `Rng`s hash equal, after one draw they differ.
- [ ] **Step 2:** `cargo test -p oar-core checksum` — FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** PASS.
- [ ] **Step 5:** Commit `core: add deterministic state checksums`.

### Task 5: Simulation tick loop, commands and timers

**Files:**
- Create: `crates/sim/src/command.rs`, `crates/sim/src/timer.rs`, `crates/sim/src/sim.rs`; `lib.rs` re-exports

**Interfaces:**
- Consumes: `Fixed`, `Rng`, `Checksum`, `Hasher`, `StateHash` from Task 2–4.
- Produces:
  - `pub const TICKS_PER_SECOND: u32 = 20;`
  - `pub type Tick = u64;`
  - `#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)] pub struct PlayerId(pub u8);`
  - `#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)] pub struct Command { pub tick: Tick, pub player: PlayerId, pub payload: CommandPayload }`
  - `pub enum CommandPayload { Resign }` (same derives). Resign is the first real AoE2 command; more arrive with later milestones.
  - `pub struct TimerQueue<E>` — `schedule(&mut self, at: Tick, event: E)`, `pop_due(&mut self, now: Tick) -> Option<E>`; ordered by `(tick, insertion sequence)` using `BTreeMap<(Tick, u64), E>`; scheduling in the past panics.
  - `#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)] pub struct GameSetup { pub seed: u64, pub players: u8 }`
  - `pub struct Sim` — `pub fn new(setup: &GameSetup) -> Sim`; `pub fn tick(&self) -> Tick`; `pub fn is_defeated(&self, p: PlayerId) -> bool`; `pub fn step(&mut self, commands: &[Command]) -> Result<Checksum, CommandError>`; `pub fn checksum(&self) -> Checksum`
  - `pub enum CommandError { WrongTick { expected: Tick, got: Tick }, UnknownPlayer(PlayerId) }` implementing `Display` + `std::error::Error`
- `step` semantics: validate all commands first (nothing applied if any is invalid); apply in `(player, original order)` order; resigning player is defeated; draw one `next_u64` from the RNG per tick (stand-in for systems that consume randomness, so checksums exercise RNG state); increment tick; return checksum of `(tick, rng, players)`.

- [ ] **Step 1: Write failing tests:** `TimerQueue`: events at equal tick pop in insertion order, earlier tick first, nothing due before its tick, scheduling before `now` panics. `Sim`: two sims from the same setup produce equal checksums for 100 steps; different seeds diverge; `Resign` for player 1 at tick 0 makes `is_defeated(PlayerId(1))` true and changes the checksum vs. a run without it; a command for tick 5 at tick 0 → `Err(WrongTick { expected: 0, got: 5 })` and tick stays 0; `PlayerId(9)` in a 2-player game → `Err(UnknownPlayer(PlayerId(9)))`.
- [ ] **Step 2:** `cargo test -p oar-sim` — FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** PASS, clippy clean.
- [ ] **Step 5:** Commit `sim: add tick loop, commands and timer queue`.

### Task 6: Replays and golden determinism tests

**Files:**
- Create: `crates/sim/src/replay.rs`
- Create: `crates/sim/tests/golden.rs`, `crates/sim/tests/replays/basic.ron`

**Interfaces:**
- Produces:
  - `pub const REPLAY_FORMAT: u32 = 1;` and `pub const CHECKSUM_INTERVAL: Tick = 20;`
  - `#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)] pub struct Replay { pub format: u32, pub setup: GameSetup, pub ticks: Tick, pub commands: Vec<Command>, pub checksums: Vec<(Tick, Checksum)> }`
  - `pub fn record(setup: GameSetup, ticks: Tick, commands: Vec<Command>) -> Result<Replay, CommandError>` — runs the sim, stores the checksum after every tick that is a multiple of `CHECKSUM_INTERVAL` and after the last tick
  - `pub fn verify(replay: &Replay) -> Result<(), ReplayError>`
  - `pub enum ReplayError { Format(u32), Command(CommandError), Desync { tick: Tick, expected: Checksum, actual: Checksum } }` (`Display` + `Error`); `Desync` reports the first mismatching tick
- [ ] **Step 1: Write failing tests:** record→verify round trip is `Ok`; corrupting the checksum at tick 40 gives `Desync { tick: 40, .. }`; `format: 99` gives `Format(99)`; ron round trip is lossless. In `tests/golden.rs`: load every `tests/replays/*.ron` and `verify` it; if the env var `OAR_BLESS=1` is set, re-record instead and write the file (used once to create `basic.ron`: 4 players, seed `0x0A0E2DE`, 600 ticks, player 2 resigns at tick 100).
- [ ] **Step 2:** `cargo test -p oar-sim` — FAIL.
- [ ] **Step 3:** Implement; run `OAR_BLESS=1 cargo test -p oar-sim --test golden` once to create `basic.ron`.
- [ ] **Step 4:** `cargo test --workspace` — PASS without `OAR_BLESS`.
- [ ] **Step 5:** Commit `sim: add replays and golden determinism test`.

### Task 7: CI on Windows, macOS and Ubuntu

**Files:**
- Create: `.github/workflows/ci.yml`

Matrix `os: [ubuntu-latest, windows-latest, macos-latest]`, `fail-fast: false`; steps: checkout, `dtolnay/rust-toolchain@stable` with `rustfmt, clippy`, `Swatinem/rust-cache@v2`, `cargo fmt --all --check` (ubuntu only), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Golden replays therefore verify on x86_64 Linux, x86_64 Windows and aarch64 macOS.

- [ ] **Step 1:** Write the workflow.
- [ ] **Step 2:** Validate YAML locally (`python3 -c 'import yaml,sys; yaml.safe_load(open(sys.argv[1]))' .github/workflows/ci.yml`) and run the same three cargo commands locally — all pass.
- [ ] **Step 3:** Commit `ci: build and test on Windows, macOS and Ubuntu`.
