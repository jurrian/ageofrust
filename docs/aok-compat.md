# AoK rules with DE assets: what does not fit

The rules of the 1.0.0 game come from *The Age of Kings* (`docs/roadmap.md`); the look and sound stay DE's. This is the map of where the two do not fit, measured on 2026-12-19 with the examples named below. Each entry says what was measured, what it means, and what is done or planned.

How to repeat the measurements (`AOK` is the folder with `GAME/DATA/EMPIRES2.DAT`, `DE` the DE install):

```sh
cargo run -p oar-convert --example compare_aok_de -- AOK DE      # numbers of the shared units
cargo run -p oar-convert --example aok_compat -- AOK DE          # ids of graphics, strings, sounds, terrains, techs
cargo run -p oar-convert --example aok_assets -- AOK DE          # graphic, icon and sound ids of the units
cargo run -p oar-convert --example aok_convert -- AOK DE         # AoK through the converter, with the report
```

## The design these findings lead to

- **A ruleset is a converted data folder.** The converter writes one folder per ruleset: `aok` (the default) and `de`. A save names the ruleset it was made in (an old save without one is `de`), so everything made under DE keeps loading, and DE can become the default in a later version by changing one word.
- **Rules come from one file, assets from DE by unit id.** An AoK unit's numbers come from `EMPIRES2.DAT`. Its sprites, sounds and icons come from the DE unit with the same id (and the same internal name), see "Assets".
- **AoK is read into the DE record shapes** (`crate::aok::adapt::to_dat`), so one converter serves both rulesets. Where AoK lacks a field, the adapter writes a neutral value ("no id" is -1).

## What fits

| Area | Measured | Result |
|---|---|---|
| Data layout | The AoK file read into DE's records and through the existing converter gives 132 unit types, 166 technologies, 13 civilisations and 32 terrains; the game's own loader (`GameData::from_ron`) accepts it. | Fits. |
| Unit ids and internal names | Of the converted AoK units that DE also has, all but one (the Barracks, `BRKS` against `Barracks Age1`) have the same id and internal name. | Fits: assets follow the unit id. |
| Graphic ids | 5,017 of AoK's 5,024 graphic ids exist in DE. Of the 683 graphics the British units use, 603 (92 %) have the same id and the same sprite file (SLP id) in DE, 13 have the sprite file under another DE graphic, 38 have none, 29 have no sprite file. | Mostly fits (see "Graphics"). |
| Sound ids | All 496 AoK sound ids exist in DE; selection sounds of units agree in 303 of 306 cases. | Fits. |
| Terrain slots | The 32 AoK terrains sit at the same indexes in DE's list; the sprite file number (SLP id) is the same for 28, and 21 have the same name (the rest are renamed, such as `Water` and `Water, Shallow`). | Fits by index (see "Terrains"). |
| Civilisations | The 13 AoK civilisations are the first 13 of DE's; DE renamed the Germans to Teutons. | Fits by index. |
| Age technologies | AoK's ids 101 to 104 are the ages (101 is the Feudal Age, its internal name "Middle Age"), as the converter assumes (`DARK_AGE` is 104). | Fits. |

## What does not fit

### The numbers (the reason for this work)

Of 462 units both files hold under the same id and name: hit points differ for 76, cost for 55, train time for 51, speed for 48, reload for 69, line of sight for 29, accuracy for 25, range for 17, the attack frame for 42; attack values differ for 67 and armour values for 67, and DE added or dropped attack classes on over 100 more. The AoK numbers cannot be had by leaving DE's in place. Done: the AoK file is the source of the rules (`crate::aok`).

### Text (string ids)

Only 255 of 462 shared units use the same string id in DE, and DE's table gives AoK's ids other text (technologies that did not exist in 1999, such as Kasbah, Pavise and Elite Gbeto, appeared in the AoK conversion). Done: the names and text come from AoK's own `GAME/LANGUAGE.DLL` (`crate::aok::language`), so the roster is the 1999 one (Longboat, Arbalest, Mangonel; no Halberdier or Hussar).

### Technology names

AoK's pseudo-technologies (the age prerequisites, such as "any two of these buildings built") have no name in the file, and their string ids point at chat taunts, so they come out as `yes`, `laugh`, `blame_your_isp`, `dadgum` and so on. They work (they are `automatic` and the "any of" counts carry over), but the names are noise and the chat taunts are real technologies in AoK too (none has a research building, so none is offered). Planned: name a technology with no research building `tech_<id>` unless it is an age.

### Names the game looks for

The game and the computer player look units up by name. AoK's data has `forage_bush` (found by the game), but not `tree` (it has `forest_tree`, `pine_forest_tree` and others), `boar` (it has `wild_boar`) or `berry_bush`. `crates/game/src/start.rs` stops without a `tree`. Planned: the lookups accept the AoK names (a list of alternatives, as `forage_bush` already has).

### Graphics: timing against the picture

The rules read animation timing from graphics: an attack's swing is the frames times the frame time, and the launch frame is `frame_delay` times it (`convert_attack`). AoK's and DE's graphics of the same id differ: only 2,621 of 5,017 have the same frame and angle count, and the Archer's attack frame is 5 in AoK and 15 in DE. So the rules must read AoK's graphics, while the sprite sheets cut and shown are DE's. Done: the adapter keeps AoK's frames and frame times for the rules. Planned: the sprite exporter reads a DE graphic table of its own, and the game plays DE's frames over the duration AoK gives (the animation time comes from the rules, not from the sheet).

### Graphics: no DE counterpart

For 38 graphics of the British units' set, DE has no graphic with the same sprite file (the first ones listed: dying and other animations of the Hand Cannoneer, Fishing Ship and Junk, and a Mill graphic; the rest not yet looked at), and 29 have no sprite file. Those units show the idle sprite or nothing for that action. Planned: list them in the converter's report, and use the unit's idle sprite when a role has none.

### Assets by unit id

Icons agree for 223 of 301 shared units, train sounds for 37 of 145, dying graphics for 203 of 326, attack graphics for 132 of 167: the ids drift in DE, so the AoK unit's ids cannot be used as they are. Planned: for each AoK unit, take the sprites, sounds and icon from the DE unit with the same id, and the technology icons the same way by technology id; check by report that every converted unit found one.

### Terrains

AoK has 32 terrains and DE 200. Four AoK terrains have another sprite file number in DE (Desert, Old Water, Old Grass and an unused one, `Unused 7`, which DE uses for the Snow Forest); others are renamed only (`Water` is DE's `Water, Shallow`, `Leaves` is `Underbrush`). The restriction tables (which unit class may enter which terrain) are 32 long in AoK. Planned: map by index and take the sprite from DE's terrain of the same index, check the four.

### Effects and attributes the converter drops

The converter handles set, add and multiply effects on hit points, line of sight, speed, range, capacity, bonus-damage resistance, attack, armour and the villager's work rates, and upgrades. AoK's technologies also use these, which are dropped today (for DE too, where there are more of them):

| Dropped | Uses in AoK | What it is |
|---|---|---|
| attribute 23 | 81 | search radius (how far a unit looks for a target) |
| attribute 19 | 60 | smart projectiles (Ballistics) |
| attribute 100 | 36 | unit cost |
| attribute 10 | 9 | attack reload time |
| attribute 101 | 8 | train time |
| attributes 20, 21, 104, 107, 17 | 5, 4, 4, 1, 1 | minimum range, storage amount, wood cost, most projectiles, icon angle |
| effect type 2 | 50 | enable or disable a unit |
| effect type 1 | 33 | change a player resource |
| effect type 101 | 26 | change a technology's cost |
| effect type 103 | 8 | change a technology's time |
| work rates of units other than the villager | 49 | |

Planned: map each of these before 1.0.0; they change what the technologies do (for example the Ballistics tech, cost discounts and the reload effects).

### Player resource slots

AoK's civilisations have 189 resource slots, DE's 601. The converter reads DE's slot numbers (farm food amount, tribute fee, market fee and so on, `RESOURCE_SLOTS`), which mean nothing in AoK. Planned: the slot export is switched off for the AoK ruleset; AoK holds those numbers in other places (a farm's food is on the farm unit) or in code (`docs/de-unknowns.md`).

### DE-only inputs

The pairs of units trained in two buildings (`sharedbuildings.json`), the drop-off rules (`dropsites.json`), the hotkey tables and the interface layout are DE files. AoK has one train location per unit and its drop sites in the unit record. Planned: the converter reads them only for the DE ruleset; for AoK the hotkeys and panels are DE's, matched by name, with a report of the names that did not match.

### Unit kinds

DE's reader knows kinds 10, 20, 25, 30, 40, 60, 70, 80 and 90. AoK also has 15 (trees) and 50 (fighters that cannot be trained, such as wild animals). Done in the adapter: 15 becomes 10, 50 becomes 70 without a train location.

### Maps

The random map scripts are DE's (`.rms`). AoK makes its maps from the random-map block in its data file and from code. The scripts name DE objects. Planned: keep DE's scripts for 1.0.0 with AoK's units, list the script objects that AoK lacks, and treat AoK's own map generation as a later difference (`docs/de-unknowns.md`, maps).

### Saves

A save names unit types, technologies and civilisations. Converting to AoK removes the names DE has and AoK lacks. Planned: the ruleset goes into the save (a format change with a migration; a save without one is `de`), and each ruleset keeps its own data folder, so no DE save breaks.
