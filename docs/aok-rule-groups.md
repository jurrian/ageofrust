# AoK rule groups: what is built from AoK's own code or data

The rule fields in `docs/aok-unread-fields.md` fall into groups. Each group is one mechanic (or a family of them) that AoK's data switches on and that our converter does not carry yet. This page tracks them. Statuses:

- **not started:** nothing in the game.
- **stand-in:** the game does something near it; the entry in `docs/de-unknowns.md` says what, and the code names it (`U-…`).
- **done:** built from AoK's data and the algorithm read in its executable.

**All groups must be done before 1.0.0** (`docs/roadmap.md`, *The rule groups are a requirement for 1.0.0*). Update a row in the same change that moves it. Re-run the audit (`aok_unread_fields`) when the converter changes, so the fields in the second column keep matching the list.

| # | Group | Fields (see the audit) | Status | Where |
|---|---|---|---|---|
| 1 | Task search: a unit with nothing to do looks for new work among its tasks | Task `auto_search_targets`, `search_wait_time`, `work_range`, `pick_for_construction`; Bird `search_radius` | **done** (0.31.1: when its work ends, AoK's unit AI (`00417a40`) looks for the nearest object of the same type as its target (`00414f00`) and works it if it can; for a builder that is the building itself, so the builders of a farm farm it and other builders go idle; an idle unit looks for an enemy once per its tasks' search wait within its search radius; a gatherer whose site runs out looks within its radius and gather group) | `after_building` in `crates/sim/src/build.rs` |
| 2 | Default task: what a right-click does | Task `is_default`, `enable_targeting`, `target_diplomacy`, `carry_check`, `resource_multiplier` | **done** (0.28.0: read from `0058a3c0` and its check `0058a5e0`; the right-click picks the first of the unit's tasks that accepts the target: fighting tasks for targets with a combat level, then tasks naming the target's type, then its class, each checked for diplomacy and carried resources; a unit with a task swap group also has its group's tasks, as `004080a0` does. Garrison, repair and healing keep their own picks, as in the executable; the terrain pass is not used) | `Sim::task_for` in `crates/sim/src/tasks.rs`, `order_by_tasks` in `crates/game/src/input.rs` |
| 3 | Combat level and interaction: who may attack what | Unit `combat_level`, `interaction_mode`, Task `combat_level_flag` | **done** (0.30.0: a unit without a combat level cannot be fought; the idle target pick is read from the unit AI, see "Group 3" below; `interaction_mode` only sorts scenery, resources, buildings and units, which the game already tells apart) |  |
| 4 | Blast and area damage | Unit `blast_defense_level`, Combat `blast_attack_level`, `blast_width` | **done** (0.29.1, read from `00536730`: levels, width edge to edge, the accuracy as chance, falloff for shots, no harm to own units from melee blasts; four unit-id exceptions open, `U-COMBAT-17`) | `U-COMBAT-17`, `blast_around` in `crates/sim/src/combat.rs` |
| 5 | Projectiles: smart shots, piercing, volleys | Projectile `smart_mode`, `vanish_mode`, `hit_mode`, Combat `total_projectiles`, `max_total_projectiles`, `secondary_projectile_unit` | **stand-in**, mostly read (0.29.8: garrison arrows and volleys from the executable, each extra projectile with its own attack from the data; Ballistics `U-COMBAT-15`; stray arrows and piercing bolts by the tools' reading, `U-COMBAT-19`) |  |
| 6 | Terrain and foundations | Unit `convert_terrain`, `can_be_built_on`; Building `foundation_terrain_id`, `disappears_when_built`, `stack_unit_id`, `transform_unit` | **done** where AoK uses it (0.26.3 audit): the ground under a building is drawn only; packing and unpacking are the siege stand-in (`U-SIEGE-1`); gates are a separate gap (row 11) | `docs/aok-rules.md` |
| 7 | Recycling and what a death leaves | Unit `recyclable`, `create_doppelganger_on_death` | **done**: only arrows are recyclable and no unit makes a doppelganger; neither has a rule |  |
| 8 | Gathering by itself | Unit `enable_auto_gather`, `resource_gather_group` | **done** (0.28.2: a gatherer whose site runs out moves on only to a site the data marks as auto-gather, and only of the same gather group: trees 0, berries 1, fish 2, stone 3, gold 4, piles 5) |  |
| 9 | Technologies that research in full | Tech `full_tech_mode` | **done**: all 28 are civilisations' own technologies, and each is disabled for the other 12 civilisations (checked on the converted data, 0.26.3) |  |
| 10 | Heroes and flying | Combat `hero_mode`, Unit `fly_mode` | not started (heroes are DE's, 2.0.0) | |
| 11 | Gates: own units pass, others do not; open and closed forms (`transform_unit`) | Building `transform_unit`, class 39 units | **done** (0.27.0: the owner's units path through a finished gate; the open and closed forms are only visual) | `grid_of` in `crates/sim/src/sim.rs` |
| 12 | Stances: aggressive, defensive, stand ground, no attack | the unit AI's stance byte (`+0x169`) | **done** (0.31.0, read from `00418880`, `00418930`, `13207`: aggressive seeks and chases; defensive gives up a target it picked itself past 5 tiles from where it stood and walks back; stand ground past half a tile, so it does not chase; no attack does not look for enemies; a player's order is never limited) | `seek_enemy` and `fight` in `crates/sim/src/combat.rs` |

Fields about sounds, graphics, the editor, hotkeys and language strings are not rule groups; they belong to the look (see the audit).

## Group 1: what is known about the task search

Read from `EMPIRES2.EXE` (Ghidra project in `~/oar-re/aok/`) and from the data.

- **Data:** 398 of the 942 tasks have `auto_search_targets = 1`, nearly always with `search_wait_time = 3` seconds. They are the gather, hunt, fish, build and repair tasks. The villager's build task has `pick_for_construction = 1`, `work_range = 0.1`. `search_radius` is 4 to 9 tiles per unit.
- **The click:** `FUN_0046dce0` (`0046dce0`) is the right-click: for each selected unit it calls the unit's virtual method at slot `0xa4` with the clicked target to get an action id, then switches on it (3, 5, 12, 101, 105, 106, 110, 111, 132, 136 start a work command, 7, 9, 104, 125 other commands). So the click is a lookup in the unit's tasks, as the data says.
- **Not read yet:** what a unit does by itself when its work ends (the search every `search_wait_time` seconds, within `search_radius`, for a target one of its tasks accepts), and what `pick_for_construction` changes. Read in 0.31.1: the search when work ends is `00414f00`, called from the unit AI's finished-action handler (`00417a40`, notice `0x202` in state `0x261`).

- **Task record in memory (read 2026-12-19):** `FUN_00589b70` loads one task from the `.dat` (the file's read helper is `FUN_004be980`; `FUN_00589f20` writes it). Offsets in the task object: `is_default` +0x04, `enable_targeting` +0x0c, `combat_level_flag` +0x0d, `target_diplomacy` +0x10, `carry_check` +0x11, `pick_for_construction` +0x12, `work_value1` +0x1c, `work_value2` +0x20, `work_range` +0x24, `auto_search_targets` +0x28, `search_wait_time` +0x2c, `gather_type` +0x30. A search for functions that touch both +0x28 and +0x2c found no idle-search yet: the hits (`FUN_00477ea0`, `FUN_00479350`) copy action objects, which share those offsets by chance. The next step is to find the unit method that walks a unit's task list (follow the callers of `FUN_00589b70`'s owner `FUN_0058a160`) and reads these offsets.

## Group 3: how an idle unit picks a target (read so far)

From `EMPIRES2.EXE`, the unit AI (class at `00629e10`):

- **Search:** `004135d0` takes the unit's search radius (type `+0x100`, getter `00408bc0`) and gathers the objects in that area (`005dd0b0`) into lists by category.
- **Categories (`00411c30`):** by class and unit id: 0 buildings and walls; 1 melee foot and mounted; 2 (classes 28, 46); 3 archers (4 for skirmishers, ids 6 and 7); 5 rams (ids 35, 422, 548); 7 villagers, trade carts, livestock, king; 8 monks; 9 warships and fire ships; 10 transports; 11 fishing ships and cogs.
- **Filter (`00413810`):** alive, not allied, not inside a building, attackable by this unit; walls and gates, and other buildings, only when the caller allows them; within the unit's minimum and maximum range and its search reach.
- **Table (`00414310`):** for each candidate its distance, whether it can hit back (and the nearest that can), and its time to kill (its hit points over this unit's damage against it); counts per category.
- **Pick (`004145d0`, end of `00413810`):** targets that can hit back first, if there are any (not for rams); within them the highest score: 75 for being nearest (scaled from the nearest to the farthest), 10 for being quickest to kill (hit points over this unit's damage), 10 times the weight of its category (each hit the unit took from that category in the last minute adds `(60 s - age) / 60 s`), and 5 for its current target; the first reachable one in that order. Combat levels play no part.
- **Ours (0.30.0):** the same, without the reachability check; ties go to the nearer, then the lower ID.
