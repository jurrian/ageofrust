# Milestone 1a: Reading the DE2 game data design

First part of milestone 1 (converter) of [the main design](2026-12-17-openage-rust-design.md).
The user asked for autonomous progress; the calls below are the builder's.

## Intent

Read every record of AoE2 DE's `empires2_x2_p1.dat` into Rust types, so that later parts can map units, technologies and civilisations to the game's RON data (1b), and read sprites (1c) and terrain and sounds (1d).

## Decisions

- **New crate:** `oar-convert` (`crates/convert`), a library plus an `oar-convert` binary.
  - It may use floats, since the file stores them; the float ban stays on core, data, sim and net.
  - Floats become `Fixed` only when mapping, in 1b.
- **Finding the game:**
  - Look in Steam library folders: the library list in `libraryfolders.vdf` under Steam's root.
  - Steam roots per system:
    - Linux: `~/.local/share/Steam`, `~/.steam/steam`, `~/snap/steam/common/.local/share/Steam` and `~/.var/app/com.valvesoftware.Steam/.local/share/Steam`;
    - Windows: `C:\Program Files (x86)\Steam`;
    - macOS: `~/Library/Application Support/Steam`.
  - The game folder is `steamapps/common/AoE2DE`.
  - `--game PATH` always overrides.
- **Decompression:** the file is raw deflate. It is inflated with `miniz_oxide`, a small pure-Rust crate with no other dependencies.
- **Layout:**
  - Ported from openage's reader (`openage/convert/value_object/read/media/datfile/`), DE2 branches only, updated October 2026.
  - It covers the whole file in order:
    - header, terrain restrictions, player colours, sounds and graphics;
    - terrain block, random maps and effects;
    - unit headers, civilisations with their units, technologies;
    - the tech tree.
  - A reader over a byte slice with typed little-endian reads; every read failure names the field and offset.
- **Version:**
  - Only DE2's format, version string `VER 8.x`, is accepted. Other versions are refused with the version found.
  - Fields that differ between DE2 builds follow openage's DE2 layout. Where the current file disagrees, the file wins, and the change is noted in the code.
- **Proof:** parsing the installed file must consume all of its 93,272,287 decompressed bytes, and the records must hold known values:
  - civilisation 1 is "British";
  - unit 83 is the villager (`VMBAS`) with 25 hit points;
  - technology 22 is Loom.
- **Tests:**
  - CI has no game files and game files may never be committed, so unit tests build small byte sequences for each record type.
  - A test of the real file runs when `OAR_DE2_PATH` names an install, and is skipped otherwise.
- **Command line:** `oar-convert info [--game PATH]` finds the game and prints the version and the counts of civilisations, units, graphics, sounds, terrains and technologies.

Out of scope for 1a: mapping to RON (1b), sprites (1c), terrain textures and sounds (1d), and the viewer.
