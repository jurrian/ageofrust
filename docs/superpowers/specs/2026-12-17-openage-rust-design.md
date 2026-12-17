# openage_rust: design

A new Rust project that becomes a complete, polished, cross-platform engine for Age of Empires II: Definitive Edition (DE2), using [openage](https://github.com/SFTtech/openage) as the source of knowledge and code to port.

## Intent

openage spreads its work over C++26, Python, Cython, CMake, nyan, Qt and about 30 other dependencies.
openage_rust starts over in Rust to get:

- runtime performance,
- fast builds and a modern setup: `cargo` only, few dependencies,
- a polished game with strong debugging and hot reload,
- cross-play between Windows, macOS and Ubuntu.

The project is meant to be completed: playable AoE2 DE matches, online, across those three systems.

## Goals

- Play AoE2 DE using the player's own installed game files.
- Multiplayer cross-play between Windows, macOS (Apple Silicon) and Ubuntu, bit-identical simulation on all of them.
- Build with `cargo` alone on all three systems; CI builds and tests on all three.
- Fast iteration: incremental dev builds well under a second, asset hot reload, code hot-patching, in-game inspectors.
- Data-driven game content that modders can tweak (stats, units, technologies, civilizations).

## Non-goals

- Any game edition other than AoE2 DE (no AoE1, classic AoC, HD, SWGB).
- Compatibility with openage's file formats, modpacks or nyan.
- Scripting languages or modding of new mechanics (total conversions).
- Scenarios, campaigns and a scenario editor (after the roadmap).
- Web and mobile targets.

## Anti-goals

Results that would count as failure even if they technically work:

- Simulation results that differ between platforms or runs (desyncs).
- Floating-point arithmetic anywhere in game state.
- Shipping or committing copyrighted game files or converted assets.
- Re-growing a multi-tool build (CMake, Python, codegen steps).

## Constraints

- **License:** GPL-3.0-or-later, because openage code is ported (openage is GPL-3.0-or-later). Keep openage's copyright notices where code is ported.
- **Game files:** read only from the user's installed DE2. Converted output goes to the user data directory, never the repository.
- **Toolchain:** stable Rust (1.97 at time of writing), edition 2024. Bevy 0.20, pinned; upgrade deliberately, one release at a time.
- **Platforms:** Windows (x86_64), macOS (aarch64), Ubuntu (x86_64). Linux builds need `libasound2-dev`, `libudev-dev`, `libwayland-dev`, `libxkbcommon-dev`.
- **New dependencies:** each one must earn its place: prefer std, then a small well-maintained crate.

## Approaches considered

### Engine base

| Option | Trade-off | Decision |
|---|---|---|
| Custom: winit + wgpu + egui | Fewest deps (290 crates), 36 s clean dev build; renderer, UI, hot reload, inspectors all hand-built | Rejected: polish and tooling would cost months |
| **Bevy for presentation, engine-independent simulation crate** | Renderer, UI, audio, asset hot reload, code hot-patching (since 0.17), inspectors; 471 crates, 117 s clean dev build, 0.37 s incremental with dynamic linking; breaking release every ~4 months | **Chosen** |
| Bevy ECS for the simulation too | Bevy's parallel scheduling and `f32` transforms fight determinism; sim tests would compile all of Bevy | Rejected |

Build times measured on the author's machine (32 cores, rust-lld, Bevy without audio/gamepad/Wayland):

| | Clean dev | Incremental dev | Clean release | Incremental release |
|---|---|---|---|---|
| winit + wgpu + egui | 36 s | 0.5 s | 23 s | 0.4 s |
| Bevy, static | 114 s | 1.9 s | 73 s | 1.2 s |
| Bevy, dynamic linking | 117 s | 0.37 s | n/a | n/a |

### Simulation model

| Option | Trade-off | Decision |
|---|---|---|
| openage's tickless, time-indexed curves (keyframes interpolated at any time, events scheduled by time) | Idle units cost nothing and any time can be queried; interactions (chasing, collisions, retargeting) cause cascading re-prediction; complex to build and debug; openage planned server-authoritative networking with higher bandwidth | Rejected |
| **Fixed ticks with deterministic lockstep** | Used by AoE2 DE, AoE4, StarCraft II, Beyond All Reason; simple and fast; only commands go over the network; requires strict determinism | **Chosen** |

Two ideas taken from openage: scheduled timers so idle entities cost nothing, and rendering that interpolates between states.
Rollback (to hide input delay) may be added later without redesign.

### Game data

| Option | Trade-off | Decision |
|---|---|---|
| Port nyan | Flexible and openage-compatible; dynamic typing, string lookups, a language to maintain | Rejected |
| **Rust types + RON files** | Checked at load, array-indexed at runtime, Bevy hot reload; new mechanics need engine changes | **Chosen** |
| Scripting language (Lua or similar) | Total-conversion modding; runtime cost and determinism risk | Rejected; modding tweaks are enough |

### Port first or build by milestone

openage's gameplay stops at moving units, and most of its converter emits nyan, which is replaced.
Porting first would translate code only to rewrite it.
**Chosen:** build by playable milestones, porting openage code and knowledge when a milestone needs it.

## Architecture

A Cargo workspace.
Crate names below are a proposal (builder's call); the boundaries are not.

| Crate | Purpose | May depend on |
|---|---|---|
| `core` | Fixed-point numbers, coordinates, angles via integer tables, deterministic RNG, stable IDs, state checksums | std, small crates |
| `data` | Game-data schema as Rust types, RON loading, binary cache, mod overlays, validation | `core`, serde, ron |
| `sim` | Game simulation: ticks, entities, commands, timers, effects, pathfinding, replays | `core`, `data` |
| `formats` | Readers for DE2 files (`.dat`, SLD sprites, terrain, palettes, sounds) | std, small crates |
| `convert` | DE2 install detection, conversion to `data` RON and assets | `formats`, `data` |
| `net` | Lockstep networking, lobby, checksum exchange | `core`, `sim` |
| `game` | Bevy app: rendering, input, UI, audio, dev tools; the only crate depending on Bevy | all |

Rules:

- `sim`, `data`, `core`, `formats` never depend on Bevy and build and test headless.
- The presenter reads simulation state and submits commands; it never mutates simulation state.

### Simulation

- **Tick:** fixed rate, 20 ticks per second (builder may tune, must stay a constant).
- **Numbers:** world coordinates, speeds, HP, timers are integers or fixed-point. No `f32`/`f64` in `sim`, `core`, `data` runtime tables, or anything feeding them. Trigonometry via integer lookup tables.
- **Ordering:** no iteration over `HashMap`/`HashSet`; entities processed in stable ID order; parallel work only where results merge in a fixed order (start single-threaded).
- **RNG:** one seeded generator per game, part of the game state.
- **Timers:** an event queue ordered by `(tick, sequence)`; systems schedule wake-ups instead of polling every tick.
- **Input:** `Command { player, tick, payload }`; the simulation applies all commands for a tick in a fixed order, then advances.
- **Interface:** roughly `Sim::new(data, setup, seed)`, `Sim::step(commands) -> Checksum`, read-only state access for the presenter.
- **Replays:** a replay is the setup, seed and command list; replaying reproduces every checksum.
- **Behaviour:** unit behaviour is data-driven (abilities with states and transitions), following openage's activity-graph idea, not hard-coded per unit.
- **Pathfinding:** tile flow fields, ported from `libopenage/pathfinding/` and made integer-only.

### Game data

- **Schema:** entity types made of abilities (Move, Attack, Gather, Build, Garrison, …), effects and resistances (attack and armour classes), modifiers (bonuses). Start from openage's model in `doc/nyan/api_reference/` and trim what only existed to work around nyan.
- **IDs:** RON refers to things by name; loading resolves names to dense numeric IDs; runtime lookups are array indexing.
- **Technologies:** lists of typed effects, mirroring DE2's own effect commands: modify stat (set, add, multiply), enable or disable unit or tech, upgrade unit, modify resource, and so on.
- **Per player:** at game start each player gets resolved tables; researching applies effects as a simulation event on a tick, covered by the checksum.
- **Files:** RON for humans and mods; a binary cache keyed by content hash for fast loading; Bevy hot reload in dev.
- **Mods:** ordered overlays that add new entries or apply the same effect types to existing ones.

### Converter

- Detect DE2 through Steam library folders on Windows, macOS and Linux (Proton); a manual path option always available.
- Read `resources/_common/dat/empires2_x2_p1.dat` and the graphics, terrain and sound files of DE2.
- Output RON data and assets into the user data directory, versioned so the game knows when to reconvert.
- Sprites become texture atlases; player colours are applied in a shader from a mask, not baked per player.
- Shared mapping logic, parallel where it helps, reconverting only what changed.
- **Open research:** DE2 sounds are Wwise banks (`.bnk`/`.wem`); openage never implemented their export (`openage/convert/processor/conversion/de2/media_subprocessor.py`). Milestone 1 must investigate decoding them.

### Presentation

- Bevy 0.20 with `dynamic_linking` in dev builds only, static release builds.
- Code hot-patching, asset hot reload, an entity inspector and egui-based dev tools in dev builds.
- Renders interpolated between the last two simulation states, so animation is smooth at any frame rate.
- Floats are fine here: nothing in presentation feeds back into the simulation except commands.

### Networking

- Deterministic lockstep with input delay; commands scheduled for `current tick + delay`.
- Peers exchange checksums every N ticks; a mismatch stops the game and writes a desync report (both states, tick, replay).
- Transport, lobby and NAT traversal are decided in milestone 6's design.

## Sources to port from openage

| What | Where in openage |
|---|---|
| DE2 `.dat` structure | `openage/convert/value_object/read/media/datfile/` |
| SLD sprite format | `openage/convert/value_object/read/media/sld.pyx` |
| Other media formats | `openage/convert/value_object/read/media/`, `doc/media/` |
| AoE2 data → game model mapping | `openage/convert/processor/conversion/aoc/` and `de2/` (logic only; output changes from nyan to RON) |
| Data model | `doc/nyan/api_reference/` |
| Flow-field pathfinding | `libopenage/pathfinding/`, `doc/code/pathfinding/` |
| Unit behaviour graphs | `libopenage/gamestate/activity/`, `doc/code/game_simulation/activity.md` |
| Coordinate systems | `libopenage/coord/`, `doc/code/coordinate-systems.md` |

## Testing

- Unit tests for `core`, `data`, `sim`, `formats`: invariants and edge cases.
- **Determinism:** recorded replays run in CI on all three platforms; per-tick checksums must equal committed golden values.
- Converter tests use small hand-made inputs; tests needing a real DE2 install run only when an environment variable points to it.
- `sim` tests never build Bevy.
- `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` gate every change.

## CI

GitHub Actions matrix: `ubuntu-latest`, `windows-latest`, `macos-latest` (Apple Silicon), with build caching.
Release artifacts are built natively per platform; no cross-compilation for macOS.

## Roadmap

Each milestone gets its own design and plan when reached and ends in something runnable.

| # | Milestone | Result |
|---|---|---|
| 0 | Foundation: workspace, CI on three systems, fixed-point, RNG, checksums, replay format | Tests green on all three systems |
| 1 | Converter: DE2 detection, `.dat` → RON, SLD → atlases, terrain, sounds | Convert a DE2 install and browse units in a viewer |
| 2 | Sandbox: map rendering, camera, selection, flow-field movement | Move villagers around a map |
| 3 | Economy: gathering, drop-off, construction, training, population | A peaceful economy game |
| 4 | Combat: attacks, armour, projectiles, death, garrison | A battle |
| 5 | Civilizations and technologies: ages, research, all civ bonuses | Any civ with its full tech tree |
| 6 | Multiplayer: lockstep networking, cross-play, lobby, desync detection, replays | Play a friend on another OS |
| 7 | Presentation polish: HUD, minimap, fog of war, menus, audio, hotkeys | Feels like a finished game |
| 8 | Random maps: AoE2 random-map scripts | Arabia and other standard maps |
| 9 | Skirmish AI | Play against the computer |
| later | Scenarios, campaigns, editor | |

## Left to the builder

- Crate names, module layout, and choice of small crates within the rules above.
- Fixed-point representation details (for example Q16.16 vs Q32.32 per quantity).
- Exact tick rate, if 20 Hz proves wrong, before milestone 6.
- Asset formats for atlases and audio.
