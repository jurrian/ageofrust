# Milestone 2: sandbox design

Refines the main design ([2026-12-17-openage-rust-design.md](2026-12-17-openage-rust-design.md)) for milestone 2: map rendering, camera, selection and flow-field movement.
The user asked for autonomous progress; the calls below are the builder's, recorded for review.

## Order change

Milestone 1 (DE2 converter) needs a DE2 installation for real-data tests, and none is available yet.
Milestone 2 goes first with a small hand-written dataset in `assets/sandbox.ron`.
This also fixes the `data` schema the converter will write into.

## Scope

- `oar-core`: `Fixed::sqrt`, 2D physical vectors (`Phys2`, NE/SE axes as in openage) and tile coordinates; human-readable `Fixed` in RON (`0.8`).
- `oar-data`: schema for terrains and unit types, RON loading with name → ID resolution and validation.
- `oar-sim`: map, units, `Move` command, flow-field pathfinding, straight-line movement between waypoints.
- `oar-game`: Bevy app drawing the map isometrically, camera pan/zoom, click and box selection, right-click move, fixed 20 Hz simulation with interpolated drawing.

Out of scope: collisions between units, sprites (placeholder shapes until converted graphics exist), the portal-based pathfinding hierarchy, networking.

## Decisions

- **Coordinates:** openage's `phys2`: NE and SE axes in tiles, origin at the west corner of tile (0, 0), tile centre at (0.5, 0.5).
- **Fixed in data files:** written as plain numbers (`speed: 0.8`). RON parses them to `f64`, and an integer-only bit decoding converts them to `Fixed` exactly (rounded down), so parsing is deterministic without float arithmetic. Serialization writes the exact decimal value.
- **Data identity:** `GameData` has a checksum; replays store it and refuse to verify against different data.
- **Pathfinding:** cost field (terrain cost 1–254, impassable = none) → integration field by Dijkstra with 8 neighbours (diagonal cost ×1.4 in integers: straight 10, diagonal 14), no diagonal corner cutting → path by descending the integration field → waypoints at direction changes. Computed per `Move` command for the whole map. Map sizes in this milestone stay small; the portal hierarchy is a later milestone.
- **Movement:** per tick a unit moves `speed / TICKS_PER_SECOND` toward its next waypoint using `Fixed::sqrt`; arrival snaps to the waypoint.
- **Group moves:** every unit in a `Move` command gets its own path to the same target; formations come later.
- **Setup:** `GameSetup` gains the map (size and terrain per tile) and starting units; random maps replace the explicit map in milestone 8.
- **Presentation:** tiles as isometric diamonds coloured per terrain, units as circles coloured per player, selection as rings; Bevy compiled without audio, gamepad and Wayland until the milestones that need them.
