# AoK fields that vary and that nothing in our converter reads

AoK's data (`EMPIRES2.DAT`) has a fixed set of fields per record. A field that takes more than one value across the file's records is a thing the game does differently from object to object, so it is a mechanic or a piece of one. This list is every such field that the converter never carries into the game, so it is the list of what we cannot have implemented from the data. The tables are made by a tool, so they follow the data; the tool prints them, and the part above them is written by hand:

```sh
cargo run -p oar-convert --example aok_unread_fields -- ~/Downloads/AOE2
```

How to read it:

- **not copied:** `aok/adapt.rs` never reads the field.
- **dropped (into `x`):** `adapt.rs` copies the field into the DE-shaped record's `x`, and nothing in the rest of the converter reads `x`. The game never sees it.
- A field never set (all zero or -1) is left out. A field name that two records share counts as read when either is read, so the list can miss a field but never invents one.
- Many fields are not mechanics for the game's rules: sounds, graphics, editor and display fields, language strings. They matter for DE's look (1.0.0 assets), not for the rules. The rule fields below need a decision each.
- **The audit says a mechanic exists, not how it behaves.** The behaviour is in the executable. Each rule field gets an entry in `docs/de-unknowns.md` or is built from the executable's code.

## First readings: fields that carry rules

| Field | Where | What it is likely to be | Seen in |
|---|---|---|---|
| `auto_search_targets`, `search_wait_time` | Task | The unit looks for new work by itself, every 3 s, among the tasks it has, when its own work is done or it is idle. | 398 tasks: gathering, building, hunting, fishing, repair |
| `pick_for_construction` | Task | A builder's build task that may pick an unfinished building to go and help. | the villager's build task (units 118, 212) |
| `search_radius` | Bird | How far that search looks (4 to 9 tiles). | every working unit |
| `is_default` | Task | The task the right-click picks. | 12 tasks |
| `enable_targeting`, `target_diplomacy`, `carry_check`, `combat_level_flag`, `resource_multiplier`, `work_range` | Task | Who a task may target (own, ally, enemy), whether a full load blocks it, and how close the unit works. | many |
| `enable_auto_gather`, `resource_gather_group` | Unit | Units that gather by themselves and the gather groups. | 56 units |
| `combat_level`, `interaction_mode`, `blast_defense_level`, `blast_attack_level`, `blast_width` | Unit, Combat | Who may attack what, and area damage. | many |
| `smart_mode`, `vanish_mode`, `hit_mode`, `max_total_projectiles`, `total_projectiles`, `secondary_projectile_unit` | Projectile, Combat | Ballistics, piercing shots, volleys. | the archers, Cannon, Scorpion, Mangonel |
| `convert_terrain`, `can_be_built_on`, `recyclable`, `transform_unit`, `stack_unit_id`, `disappears_when_built`, `foundation_terrain_id` | Unit, Building | Terrain a building turns, rebuilding, stacking, foundations. | buildings, walls, gates |
| `hero_mode`, `create_doppelganger_on_death`, `fly_mode` | Unit | Heroes (in DE), what a death leaves behind, flying. | few |
| `full_tech_mode` | Tech | A tech that researches in full before it counts. | 28 techs |

The first three rows are exactly the builders' behaviour (`U-ECO-2`) the user found by hand: the 0.24.1 stand-in sends builders to the nearest site of what their building takes. AoK does it as data: the unit's own tasks plus a search of a given radius every 3 s. The executable's search is read (0.31.1, `00414f00`): builders of a farm farm it and other builders go idle.

Made by `cargo run -p oar-convert --example aok_unread_fields -- <AoK folder>`. 123 fields get nowhere, 98 are read.

## AngleSound

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `sound` | dropped (into `sound_id0`) | 41 | 329 ×208, 313 ×104, 410 ×88, 314 ×72, 312 ×64 |
| `sound2` | dropped (into `sound_id1`) | 11 | -1 ×833, 409 ×96, 329 ×40, 315 ×24, 313 ×16 |

## Bird

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `attack_sound` | dropped (into `command_sound_id`) | 44 | -1 ×3111, 422 ×938, 326 ×406, 328 ×224, 340 ×224 |
| `move_sound` | dropped (into `stop_sound_id`) | 19 | -1 ×3547, 421 ×938, 326 ×406, 340 ×224, 424 ×196 |
| `run_pattern` | dropped (into `run_pattern`) | 2 | 0 ×6039, 1 ×1 |
| `search_radius` | dropped (into `search_radius`) | 20 | 0.0 ×1340, 6.0 ×1247, 4.0 ×955, 9.0 ×602, 8.0 ×420 |
| `task_swap_group` | dropped (into `task_group`) | 3 | 0 ×5732, 1 ×154, 2 ×154 |

## Building

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `adjacent_mode` | dropped (into `adjacent_mode`) | 2 | 0 ×1585, 1 ×602 |
| `can_burn` | dropped (into `can_burn`) | 2 | 1 ×1416, 0 ×771 |
| `construction_graphic` | dropped (into `construction_graphic_id`) | 48 | 119 ×672, 118 ×448, 121 ×282, 120 ×266, -1 ×225 |
| `construction_sound` | dropped (into `construction_sound_id`) | 24 | -1 ×533, 412 ×504, 17 ×280, 23 ×112, 1 ×56 |
| `disappears_when_built` | dropped (into `disappears_when_built`) | 2 | 0 ×2019, 1 ×168 |
| `foundation_terrain_id` | dropped (into `foundation_terrain_id`) | 6 | 27 ×1218, -1 ×773, 28 ×112, 14 ×56, 7 ×14 |
| `looting_table` | dropped (into `salvage_attributes`) | 2 | 0 ×12100, 1 ×1022 |
| `stack_unit_id` | dropped (into `stack_unit_id`) | 7 | -1 ×2019, 109 ×56, 659 ×28, 667 ×28, 88 ×28 |
| `transform_unit` | dropped (into `transform_unit_id`) | 17 | -1 ×1863, 64 ×28, 659 ×28, 661 ×28, 667 ×28 |

## Combat

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `blast_attack_level` | dropped (into `blast_level_offence`) | 4 | 0 ×4443, 3 ×1121, 2 ×448, 1 ×28 |
| `blast_width` | dropped (into `blast_range`) | 8 | 0.0 ×5886, 0.5 ×28, 1.0 ×28, 1.5 ×28, 2.5 ×28 |
| `defense_terrain_bonus` | dropped (into `boundary_id`) | 2 | -1 ×3994, 4 ×2046 |
| `displayed_attack` | dropped (into `attack_displayed`) | 31 | 0 ×3544, 3 ×449, 8 ×252, 7 ×197, 5 ×169 |
| `displayed_melee_armour` | dropped (into `melee_armor_displayed`) | 13 | 0 ×2330, 232 ×1288, 2 ×728, 6 ×476, 1 ×448 |
| `displayed_range` | dropped (into `range_displayed`) | 19 | 0.0 ×3309, 20.0 ×938, 25.0 ×392, 5.0 ×350, 6.0 ×336 |
| `displayed_reload_time` | dropped (into `reload_time_displayed`) | 17 | 2.0 ×1782, 0.0 ×1527, 1.0 ×1218, 2.5 ×714, 3.0 ×196 |
| `graphic_displacement` | dropped (into `weapon_offset`) | 19 | 0.0 ×15360, 4.0 ×714, 3.0 ×616, 0.5 ×407, 1.5 ×322 |

## Creatable

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `displayed_pierce_armour` | dropped (into `pierce_armor_displayed`) | 19 | 0 ×1492, 6 ×630, 8 ×392, 232 ×374, 2 ×364 |
| `garrison_graphic` | dropped (into `garrison_graphic`) | 96 | -1 ×4206, 4785 ×16, 4786 ×16, 4432 ×14, 4459 ×14 |
| `hero_mode` | dropped (into `hero_mode`) | 2 | 0 ×3940, 1 ×798 |
| `max_total_projectiles` | dropped (into `projectile_max_count`) | 11 | 1 ×2510, 0 ×1878, 11 ×112, 5 ×84, 2 ×28 |
| `projectile_spawning_area` | dropped (into `projectile_spawning_area_width`, `projectile_spawning_area_length`, `projectile_spawning_area_randomness`) | 9 | 1.0 ×7656, 0.0 ×5662, 0.5 ×434, 2.0 ×140, 4.0 ×140 |
| `secondary_projectile_unit` | dropped (into `projectile_id1`) | 8 | -1 ×4416, 54 ×112, 505 ×70, 369 ×42, 510 ×28 |
| `special_graphic` | dropped (into `special_graphic_id`) | 13 | -1 ×4472, 2896 ×70, 2236 ×28, 2578 ×28, 2798 ×28 |
| `total_projectiles` | dropped (into `projectile_min_count`) | 8 | 1.0 ×2734, 0.0 ×1892, 4.0 ×28, 5.0 ×28, 10.0 ×14 |

## DamageGraphic

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `apply_mode` | dropped (into `old_apply_mode`, `apply_mode`) | 2 | 0 ×5844, 2 ×84 |
| `damage_percent` | dropped (into `damage_percent`) | 6 | 25 ×1948, 50 ×1948, 75 ×1948, 537 ×28, 562 ×28 |

## DeadFish

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `max_yaw_per_second_moving` | dropped (into `max_yaw_per_sec_moving`) | 4 | 3.4028235e38 ×7506, 3.926991 ×182, 1.5707964 ×42, 7.853982 ×14 |
| `max_yaw_per_second_stationary` | dropped (into `max_yaw_per_sec_stationary`) | 4 | 3.4028235e38 ×7506, 3.926991 ×182, 1.5707964 ×42, 7.853982 ×14 |
| `rotation_speed` | dropped (into `turn_speed`) | 3 | 0.0 ×7506, 0.1 ×196, 0.5 ×42 |
| `running_graphic` | dropped (into `run_graphics`) | 5 | -1 ×7697, 1608 ×31, 3179 ×14, 1701 ×1, 3238 ×1 |
| `stationary_yaw_revolution_time` | dropped (into `stationary_yaw_revolution_time`) | 4 | 0.0 ×7506, 1.6 ×182, 4.0 ×42, 0.8 ×14 |
| `tracking_unit` | dropped (into `trail_unit_id`) | 5 | -1 ×7226, 247 ×406, 654 ×56, 417 ×42, 677 ×14 |
| `tracking_unit_density` | dropped (into `trail_spacing`) | 5 | 0.0 ×6946, 0.4 ×714, 0.5 ×42, 0.2 ×28, 0.12 ×14 |
| `tracking_unit_mode` | dropped (into `trail_options`) | 2 | 0 ×6974, 2 ×770 |
| `turn_radius_speed` | dropped (into `turn_radius_speed`) | 1 | 3.4028235e38 ×7744 |

## Graphic

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `angle_sounds_used` | dropped (into `attack_sound_used`) | 2 | 0 ×4882, 1 ×142 |
| `coordinates` | dropped (into `coordinates`) | 5 | 0 ×20040, -42 ×14, -64 ×14, 32 ×14, 64 ×14 |
| `editor_flag` | dropped (into `editor_flag`) | 2 | 0 ×5013, 1 ×11 |
| `layer` | dropped (into `layer`) | 10 | 20 ×2665, 0 ×1267, 10 ×603, 5 ×382, 30 ×69 |
| `mirroring_mode` | dropped (into `mirroring_mode`) | 7 | 0 ×3374, 6 ×1363, 12 ×251, 54 ×13, 24 ×9 |
| `player_color` | dropped (into `player_color_force_id`) | 3 | -1 ×3768, 0 ×1254, 10 ×2 |
| `replay_delay` | dropped (into `replay_delay`) | 7 | 0.0 ×4645, 1.0 ×332, 2.0 ×16, 50.0 ×16, 60.0 ×8 |
| `sequence_type` | dropped (into `sequence_type`) | 13 | 0 ×2267, 5 ×782, 3 ×647, 11 ×442, 2 ×357 |
| `slp` (name shared) | dropped (into `slp_id`, `slp_id`) | 2582 | 0 ×1255, -1 ×302, 2219 ×175, 2220 ×175, 2260 ×175 |
| `sound_id` (name shared) | dropped (into `sound_id`, `sound_id`) | 23 | -1 ×4228, 324 ×450, 328 ×160, 294 ×52, 323 ×24 |
| `speed_multiplier` | dropped (into `speed_adjust`) | 7 | 0.0 ×4559, 1.0 ×459, 1.9 ×2, 1.2 ×1, 1.5 ×1 |
| `transparent_selection` | dropped (into `transparent_selection`) | 3 | 1 ×2877, 0 ×2124, 2 ×23 |

## Projectile

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `area_effect_specials` | dropped (into `area_of_effect_special`) | 2 | 0 ×1288, 1 ×14 |
| `hit_mode` | dropped (into `drop_animation_mode`) | 2 | 0 ×1120, 1 ×182 |
| `smart_mode` | dropped (into `smart_mode`) | 2 | 0 ×1288, 1 ×14 |
| `vanish_mode` | dropped (into `penetration_mode`) | 2 | 0 ×1246, 1 ×56 |

## Task

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `auto_search_targets` | dropped (into `search_mode`) | 2 | 0 ×544, 1 ×398 |
| `carry_check` | dropped (into `carry_check`) | 2 | 0 ×912, 1 ×30 |
| `combat_level_flag` | dropped (into `combat_level_flag`) | 2 | 0 ×755, 1 ×187 |
| `enable_targeting` | dropped (into `enable_targeting`) | 3 | 0 ×752, 1 ×179, 2 ×11 |
| `gather_type` | dropped (into `gather_type`) | 3 | 0 ×760, 1 ×179, 2 ×3 |
| `is_default` | dropped (into `is_default`) | 2 | 0 ×930, 1 ×12 |
| `moving_graphic` | dropped (into `move_sprite_id`) | 5 | -1 ×928, 1608 ×10, 637 ×2, 2783 ×1, 846 ×1 |
| `pick_for_construction` | dropped (into `state_build`) | 2 | 0 ×940, 1 ×2 |
| `proceeding_graphic` | dropped (into `proceed_sprite_id`) | 34 | -1 ×853, 1382 ×10, 1598 ×7, 1951 ×7, 1388 ×5 |
| `resource_multiplier` | dropped (into `resource_multiplier`) | 4 | -1 ×939, 1 ×1, 47 ×1, 79 ×1 |
| `resource_out` | dropped (into `resource_out`) | 3 | -1 ×911, 0 ×28, 3 ×3 |
| `search_wait_time` | dropped (into `search_time`) | 5 | 0.0 ×527, 3.0 ×398, 1.0 ×11, 10.0 ×5, 9.0 ×1 |
| `target_diplomacy` | dropped (into `owner_type`) | 5 | 4 ×485, 0 ×243, 5 ×168, 3 ×30, 2 ×16 |
| `task_type` | dropped (into `command_used`) | 1 | 1 ×942 |
| `terrain_id` | dropped (into `terrain_id`) | 2 | -1 ×939, 2 ×3 |
| `unused_resource` | dropped (into `unused_resource`) | 2 | -1 ×941, 56 ×1 |
| `work_range` | dropped (into `work_range`) | 5 | 0.0 ×587, 1.0 ×326, 0.1 ×16, 0.25 ×7, 0.3 ×6 |

## Tech

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `button_id` (name shared) | dropped (into `button_id`, `button_id`) | 18 | 0 ×317, 6 ×28, 1 ×13, 7 ×12, 11 ×9 |
| `full_tech_mode` | dropped (into `full_tech_mode`) | 2 | 0 ×398, 1 ×28 |
| `language_dll_description` | dropped (into `language_dll_description`) | 257 | 0 ×146, 8000 ×25, 8008 ×1, 8012 ×1, 8013 ×1 |
| `language_dll_help` (name shared) | dropped (into `language_dll_help`, `language_dll_help`) | 257 | 0 ×146, 107000 ×25, 107008 ×1, 107012 ×1, 107013 ×1 |
| `language_dll_techtree` | dropped (into `language_dll_techtree`) | 257 | 0 ×146, 157000 ×25, 157008 ×1, 157012 ×1, 157013 ×1 |

## Terrain

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `blend_priority` | dropped (into `blend_priority`) | 26 | 0 ×4, 37 ×3, 38 ×2, 18 ×1, 19 ×1 |
| `blend_type` | dropped (into `blend_mode`) | 5 | 0 ×20, 1 ×5, 3 ×4, 4 ×2, 2 ×1 |
| `elevation_graphics` | not copied | 7 | 0 ×32, 1 ×32, [ ×32, 100 ×26, 9 ×3 |
| `impassable_terrain` | dropped (into `impassable_terrain`) | 1 | 255 ×32 |
| `passable_terrain` | dropped (into `passable_terrain`) | 1 | 255 ×32 |
| `slp` (name shared) | dropped (into `slp_id`, `slp_id`) | 22 | -1 ×10, 15006 ×2, 15000 ×1, 15001 ×1, 15002 ×1 |
| `sound_id` (name shared) | dropped (into `sound_id`, `sound_id`) | 5 | 256 ×10, 254 ×7, 257 ×7, 255 ×6, -1 ×2 |

## TrainLocation

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `button_id` (name shared) | dropped (into `button_id`, `button_id`) | 19 | 0 ×1880, 1 ×940, 2 ×364, 4 ×322, 3 ×252 |

## Unit

| Field | What happens | Distinct values | Most common values |
|---|---|---|---|
| `base_id` | dropped (into `id2`) | 720 | 0 ×14, 10 ×14, 100 ×14, 101 ×14, 103 ×14 |
| `blast_defense_level` | dropped (into `blast_defense_level`) | 4 | 0 ×3995, 3 ×2612, 2 ×1568, 1 ×8 |
| `can_be_built_on` | dropped (into `can_be_built_on`) | 2 | 0 ×6371, 1 ×1812 |
| `clearance_size` | dropped (into `clearance_size_x`, `clearance_size_y`) | 15 | 0.5 ×4352, 0.1 ×2772, 0.2 ×2632, 0.3 ×1686, 1.0 ×1206 |
| `combat_level` | dropped (into `combat_level`) | 6 | 0 ×3721, 4 ×2121, 2 ×1878, 3 ×392, 5 ×70 |
| `convert_terrain` | dropped (into `convert_terrain`) | 2 | 0 ×8166, 1 ×17 |
| `copy_id` | dropped (into `id1`) | 720 | 0 ×14, 10 ×14, 100 ×14, 101 ×14, 103 ×14 |
| `create_doppelganger_on_death` | dropped (into `doppelgaenger_on_death`) | 3 | 0 ×8134, 1 ×31, 2 ×18 |
| `damage_graphics` | dropped (into `damage_graphic_count`, `damage_graphics`) | 1 | [] ×6207 |
| `editor_selection_colour` | dropped (into `editor_selection_color`) | 5 | 0 ×7982, 52 ×89, 116 ×77, 240 ×28, 133 ×7 |
| `enable_auto_gather` | dropped (into `enable_auto_gather`) | 2 | 0 ×8127, 1 ×56 |
| `fly_mode` | dropped (into `fly_mode`) | 2 | 0 ×6837, 1 ×1346 |
| `fog_visibility` | dropped (into `visible_in_fog`) | 3 | 0 ×6240, 1 ×1929, 3 ×14 |
| `hide_in_editor` | dropped (into `hidden_in_editor`) | 2 | 1 ×5201, 0 ×2982 |
| `hill_mode` | dropped (into `elevation_mode`) | 3 | 0 ×6829, 3 ×1022, 2 ×332 |
| `hotkey` (name shared) | dropped (into `hot_keys`, `hotkey`) | 489 | 16067 ×700, 16185 ×448, 16000 ×328, 16164 ×280, 16315 ×266 |
| `interaction_mode` | dropped (into `interaction_mode`) | 5 | 0 ×3633, 4 ×2602, 3 ×1876, 2 ×71, 1 ×1 |
| `interface_kind` | dropped (into `unit_level`) | 11 | 0 ×3457, 4 ×1834, 2 ×1220, 10 ×840, 3 ×322 |
| `language_dll_help` (name shared) | dropped (into `language_dll_help`, `language_dll_help`) | 489 | 105067 ×700, 105185 ×448, 105000 ×328, 105164 ×280, 105315 ×266 |
| `language_dll_hotkey_text` | dropped (into `language_dll_hotkey_text`) | 489 | 155067 ×700, 155185 ×448, 155000 ×328, 155164 ×280, 155315 ×266 |
| `minimap_color` | dropped (into `minimap_color`) | 9 | 0 ×8134, 170 ×18, 42 ×11, 20 ×7, 183 ×6 |
| `minimap_mode` | dropped (into `map_draw_level`) | 4 | 1 ×4637, 0 ×3534, 4 ×10, 10 ×2 |
| `multiple_attribute_mode` | dropped (into `attack_reaction`) | 2 | 1.0 ×4210, 0.0 ×3973 |
| `obstruction_class` | dropped (into `obstruction_class`) | 7 | 0 ×3631, 2 ×2582, 3 ×1429, 4 ×280, 5 ×224 |
| `obstruction_type` | dropped (into `obstruction_type`) | 4 | 0 ×3812, 5 ×2555, 2 ×1690, 3 ×126 |
| `occlusion_mode` | dropped (into `occlusion_mode`) | 6 | 0 ×3557, 1 ×2588, 6 ×1064, 10 ×442, 2 ×420 |
| `old_attack_reaction` | dropped (into `old_attack_mode`) | 5 | 0 ×7444, 2 ×592, 1 ×58, 3 ×56, 4 ×33 |
| `outline_size` | dropped (into `selection_shape_x`, `selection_shape_y`, `selection_shape_z`) | 22 | 0.5 ×5177, 0.0 ×3958, 2.0 ×3611, 0.1 ×2588, 0.2 ×2016 |
| `recyclable` | dropped (into `recyclable`) | 2 | 0 ×6867, 1 ×1316 |
| `resource_gather_group` | dropped (into `resource_gather_drop`) | 7 | 0 ×8152, 2 ×14, 5 ×11, 3 ×3, 1 ×1 |
| `selection_effect` | dropped (into `selection_effect`) | 4 | 0 ×6140, 2 ×1842, 3 ×112, 1 ×89 |
| `selection_sound` | dropped (into `selection_sound_id`) | 104 | -1 ×3517, 420 ×981, 325 ×448, 412 ×392, 17 ×280 |
| `sort_number` | dropped (into `placement_mode`) | 2 | 5 ×4983, 0 ×3200 |
| `train_sound` | dropped (into `train_sound_id`) | 11 | -1 ×6026, 337 ×1485, 317 ×224, 338 ×224, 291 ×56 |

