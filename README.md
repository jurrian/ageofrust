<h1 align="center">ageofrust</h1>

<p align="center">
  <strong>A from-scratch Rust engine for Age of Empires II.</strong><br>
  Deterministic, cross-platform, multiplayer from the start, and driven by the game's own data.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024-orange?logo=rust">
  <img alt="Bevy" src="https://img.shields.io/badge/engine-Bevy-232326">
  <img alt="Platforms" src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Ubuntu-supported-blue">
  <img alt="License" src="https://img.shields.io/badge/license-GPL--3.0--or--later-green">
  <img alt="Status" src="https://img.shields.io/badge/status-early%20development-yellow">
</p>

ageofrust rebuilds the classic real-time strategy game on a modern foundation. It is built on the
knowledge and code of [openage](https://github.com/SFTtech/openage), written in Rust, and uses the
[Bevy](https://bevyengine.org/) game engine. It reads **your own copy** of Age of Empires II: Definitive
Edition, so the units, civilisations, technologies, maps and sounds come from the game you already own.

> **Not affiliated with Microsoft or Xbox Game Studios.** No game files are in this repository or
> distributed with it. You need your own installation of Age of Empires II: Definitive Edition.

The window takes the icon from your own copy of The Age of Kings. On Linux the game writes `~/.local/share/applications/ageofrust.desktop` for this, so the dock can show it.

## Why it is different

- **Deterministic by design.** The simulation uses fixed-point numbers and a seeded random generator,
  never floats. The same orders give the same game on every machine, which makes cross-play, replays and
  desync checks possible.
- **Multiplayer built in.** Lockstep play over encrypted QUIC links, a lobby that refuses a different
  game version, and state checksums that catch a desync the moment it happens.
- **Data driven.** A converter turns the installed game into the engine's own format: 62 civilisations,
  438 unit types, 469 technologies, terrains, sprites, sounds and the interface art. Nothing is
  hard-coded that the data can tell.
- **Honest about what it does not know.** Every rule that is not settled from the game's files is listed
  in [docs/de-unknowns.md](docs/de-unknowns.md) with the stand-in the game uses meanwhile, never silently
  guessed.
- **Fast to start.** The converter is incremental: sprites, sounds and interface art are made once and
  kept (or linked) while nothing they depend on has changed.

## What works today

| Area | State |
| --- | --- |
| **Economy** | Gathering, drop-offs, farms with reseeding, hunting with fleeing prey and fighting boars, livestock, building, training and population |
| **Combat** | Melee and ranged fights, DE's attack and armour classes with bonus damage, arrows with a launch delay, flight time, accuracy and dispersion, towers that shoot, garrisons, death and defeat |
| **Technologies** | Ages that need their buildings (DE's own "shadow tech" chain), research, upgrades, each civilisation's bonuses and restricted tech tree |
| **Maps** | DE's random map scripts run in the engine (Arabia, Black Forest and more), seeded and reproducible |
| **Computer player** | Gathers, builds houses, drop-off buildings, farms and a barracks, saves for the Feudal Age, trains soldiers, defends and attacks |
| **Multiplayer** | Lobby, lockstep over QUIC, version and data checks, desync detection with a report |
| **Saves** | Named slots from the in-game menu, versioned and migrated so old saves keep loading, plus replays |
| **Interface** | DE's own art in each civilisation's panel style, command panel with DE's hotkeys, minimap, fog of war, control groups |

It is early software: version 0.x. Expect missing features and rough edges. The full list of what is
done and what waits is in [CHANGELOG.md](CHANGELOG.md) and [docs/TODO.md](docs/TODO.md).

## Downloads

Every push to `main` builds the game (`oar-game`) and the converter (`oar-convert`) for Windows, macOS
(Apple silicon and Intel) and Ubuntu. Open the latest run of **Build executables** under the
repository's *Actions* tab and download the archive for your system from its *Artifacts* (kept 30 days;
a signed-in GitHub account is needed). The archives hold no game assets: the game asks for your own
copy of The Age of Kings on first start (see below).

## Getting The Age of Kings

The game plays by the rules of *Age of Empires II: The Age of Kings* and needs **your own copy** of it:
the 1999 disc version (its data file starts with `VER 5.7`). *The Conquerors* expansion and the HD and
Definitive editions are not what the 1.0 rules are made from. Any of these works:

- the folder the game is installed in (the one that holds `GAME/DATA/EMPIRES2.DAT`),
- the CD, or a copy of its folder,
- an ISO image of your own disc (an `.iso` file), which is read as it is, without mounting it.

On the first start without one, the game asks for it ("Choose folder…" or "Choose ISO file…"), checks it
and converts it. The same works from the command line: `oar-convert convert --aok PATH`.

The game remembers the path in `aok-path.txt` in its data folder, so it asks only once. To name it
yourself, set the `OAR_AOK_PATH` environment variable to the folder or the `.iso` file. Nothing from
the game is stored in this project: the converted files live in your user data folder
(`%APPDATA%\ageofrust` on Windows, `~/Library/Application Support/ageofrust` on macOS,
`~/.local/share/ageofrust` on Linux), and you can delete them at any time.

## Quick start

You need a recent stable [Rust toolchain](https://rustup.rs/) and an installation of Age of Empires II:
Definitive Edition.

```sh
git clone https://github.com/jurrian/ageofrust
cd ageofrust

# 1. Convert your installed game (a couple of minutes the first time, seconds after that)
cargo run --release -p oar-convert -- convert

# 2. Play
cargo run --release -p oar-game
```

On Ubuntu the game needs the ALSA headers for sound: `sudo apt install libasound2-dev`.

The game also converts by itself at start when its data is missing or of an older format. Without a
converted game it falls back to a small built-in sandbox.

### Play modes

```sh
cargo run --release -p oar-game                              # single player against the computer
cargo run --release -p oar-game -- --civ british --enemy militia:5   # pick your civilisation, add some enemies
cargo run --release -p oar-game -- --map arabia --seed 7     # a chosen map and seed
cargo run --release -p oar-game -- --host 47000 --name ana   # host a game on UDP port 47000
cargo run --release -p oar-game -- --join 192.0.2.7:47000 --name bo
cargo run --release -p oar-game -- --load mysave             # continue a saved game
```

The game starts once every player has joined. Over the internet the host must forward its UDP port;
there is no relay yet. Two players must run the same version (major.minor.patch) and the same converted
data, or the lobby says why not.

### Controls

| Key | Does |
| --- | --- |
| Mouse | Left click or drag selects, right click orders, wheel zooms |
| `W A S D` or arrows | Move the camera |
| `Ctrl` `+` / `Ctrl` `-` | Zoom in and out, `Ctrl+Backspace` resets |
| `1` to `0` | Select a control group; `Ctrl+number` makes one, `Shift+number` adds to it |
| `.` and `,` | Next idle villager, next idle military unit |
| `Ctrl` + a building letter | Jump to your next building of that kind (`Ctrl+B` barracks) |
| Panel keys | DE's own hotkeys for the buttons on show, read from its hotkey data |
| `F10` or `Esc` | The menu: resume, save, load, volume, leave |
| `F11` | Full screen on and off |

## How it is built

A workspace of small crates with one-way dependencies:

| Crate | Purpose |
| --- | --- |
| `oar-core` | Fixed-point numbers, a seeded random generator, checksums |
| `oar-data` | The game data model: units, technologies, civilisations, terrain |
| `oar-sim` | The deterministic simulation, commands, replays, saves |
| `oar-net` | The lobby, lockstep and desync detection over QUIC |
| `oar-maps` | A runner for DE's random map scripts |
| `oar-ai` | The computer player: a pure function from game state to commands |
| `oar-convert` | Converts an installed game into the engine's data |
| `oar-game` | The Bevy game: rendering, interface, audio, input |
| `oar-bench` | A simulation benchmark that runs in CI |

The simulation never touches rendering, networking or the clock, so any peer can replay any game from
its orders and checksums.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Continuous integration runs on Windows, macOS and Ubuntu. Work happens on one branch per feature, in its
own git worktree; [CLAUDE.md](CLAUDE.md) describes the workflow, the versioning (and what may break
saves) and how DE's rules are tracked.

More to read:

- [Design](docs/superpowers/specs/2026-12-17-openage-rust-design.md) and the [roadmap](docs/roadmap.md)
- [What is not known about the game yet](docs/de-unknowns.md)
- [Where the game keeps its hidden numbers](docs/de-hidden-sources.md)
- [Open work](docs/TODO.md) and the [changelog](CHANGELOG.md)

## Credits and license

Built on the knowledge of the [openage](https://github.com/SFTtech/openage) project. DE's Vorbis sounds are
rebuilt with the codebook library of [ww2ogg](https://github.com/hcs64/ww2ogg) (BSD), bundled in
`crates/convert/assets`.

GPL-3.0-or-later, see [LICENSE](LICENSE). Game files and converted assets are never committed or
distributed.
