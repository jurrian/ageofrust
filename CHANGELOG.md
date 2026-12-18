# Changelog

All notable changes to ageofrust, newest first. The version is `major.minor.patch`
(see "Versioning" in `CLAUDE.md`); a build number is added when the game is built.
Write entries under *Unreleased* as you work. The last step of a branch moves
them under a new version heading.

## [Unreleased]

## [0.2.0] - 2026-12-18

### Added

- **Saved games:** a single-player game can be saved to a named slot with `--exit-at TICK --save NAME` and continued with `--load NAME`, paused. With `--exit-at` a loaded game runs on to that tick first. Save and load screens in the menu come later.
- **Saves keep working across versions:** every save loads in all later versions of the same major version. A save from another major version is shown as incompatible, with both versions named; one from a newer format is refused with "update the game".

## [0.1.0] - 2026-12-18

The first versioned release: everything built so far, as the baseline.

### Added

- **Converter:** reads an installed AoE2 DE and writes game data, sprites, terrain, sounds, music, ambience and maps to the user's data folder.
- **Simulation:** deterministic lockstep on fixed ticks with fixed-point numbers, state checksums and replays; flow-field pathfinding.
- **Economy:** gathering, drop-off, construction, training and population; food from foragers.
- **Combat:** melee and ranged fights, death and defeat. Attacks and armour use DE's classes with bonus damage, and technologies and civilisation bonuses change them as in DE.
- **Technologies and civilisations:** ages, research and civilisation bonuses from DE's data.
- **Multiplayer:** lobby and lockstep play over the network, with desync detection.
- **Presentation:** fog of war, minimap, HUD, start menu, sprites, terrain, sounds and music with volume settings.
- **Random maps and AI:** Arabia and a skirmish AI.
- **Performance:** a faster simulation, culled sprites, chunked terrain and a frame-time benchmark.
- **Version:** shown in the window title and by `oar-game --version`.
