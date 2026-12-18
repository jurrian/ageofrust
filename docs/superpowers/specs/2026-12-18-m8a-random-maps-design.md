# Milestone 8a: Random maps design

First part of milestone 8 (random maps) of [the main design](2026-12-17-openage-rust-design.md): AoE2 DE's random map scripts, starting with Arabia. The user is away, so the calls below are the builder's.

## Facts

- **Files:** scripts are `resources/_common/drs/gamedata_x2/*.rms` (180), with includes in `includes/` (54) and constants in `random_map.def` (1,400 `#const`, mapping names to `.dat` ids).
- **Language:**
  - comments `/* */`;
  - `#const NAME value-or-(expression)`, `#define LABEL`;
  - `#include_drs path`;
  - `if/elseif/else/endif` on labels;
  - `start_random / percent_chance N / end_random`;
  - `rnd(min,max)`;
  - decimals such as `1.2`.
- **Sections:** `<PLAYER_SETUP>`, `<LAND_GENERATION>`, `<ELEVATION_GENERATION>`, `<CLIFF_GENERATION>`, `<TERRAIN_GENERATION>`, `<CONNECTION_GENERATION>`, `<OBJECTS_GENERATION>`. Each holds commands with arguments and an optional `{ attribute args … }` block.
- **Engine labels:** about 480 labels are tested but never defined. Most are optional switches that stay off; the engine defines a few, such as `2_PLAYER_GAME`, `MAPSIZE_TINY`, `0_TEAM_GAME` and the starting age.

## Decisions

- **New crate `oar-maps`:** no floats, like the simulation (numbers are `Fixed`, chance comes from `oar_core::Rng`), so every peer generates the same map from the seed.
  - `script.rs`: tokenizer, preprocessor and parser into sections of commands. Includes come through a loader function; the engine labels and the player count go in. The result is the same for the same seed.
  - `generate.rs`: a map and start units from a parsed script and a name lookup.
- **Supported, with an approximation where noted:**
  - **Map size:** 2 players, `MAPSIZE_TINY`, 120×120 tiles (`MAPSIDE_TINY`).
  - **Player positions:** on a circle at 35–40 % of the side from the centre, in random order.
  - **Lands:** `base_terrain`, `create_player_lands` and `create_land`, using `terrain_type`, `base_size`, `number_of_tiles` and `land_percent`. Each land is a square of `base_size` around its position, grown by random tile spreading to its tile count.
  - **Terrain:** `create_terrain` with `base_terrain`, `number_of_clumps`, `number_of_tiles`/`land_percent` and `spacing_to_other_terrain_types`. Clumps are grown from random seed tiles of the base terrain.
  - **Objects:** `create_object` with:
    - `number_of_objects`, `number_of_groups`, `group_placement_radius`;
    - `set_place_for_every_player`, `min/max_distance_to_players`;
    - `terrain_to_place_on`, `set_gaia_object_only`;
    - `min_distance_group_placement`/`temp_min_distance_group_placement`.

    Groups are placed at random valid tiles, objects scattered within the group radius.
  - **Ignored:**
    - elevation, cliffs and connections, since the game has no elevation;
    - water definitions, effects and colour correction;
    - actor areas, zones and avoidance attributes beyond distances.

    Every ignored command and attribute is counted by name, so the gap is visible.
- **Names:** the converter writes `maps/ids.ron`, which maps `.dat` unit and terrain ids to converted names, and copies the scripts, includes and `random_map.def` to `maps/`. A script object whose unit was not converted is skipped and counted.
- **Game:** `--map NAME`, default `arabia` when converted maps exist. Each player gets a town centre, 3 villagers and a scout when the script's own `create_object TOWN_CENTER`/`VILLAGER` with `set_place_for_every_player` say so; the generated map keeps the current start only when the script fails, with the reason logged.
- **Proof:**
  - Unit tests on small scripts: preprocessing, randomness by seed, and each generation step.
  - With `OAR_DE2_PATH`: Arabia generates for two players with forests, gold, stone, berries and players' town centres, and is identical for the same seed.
  - A screenshot.
