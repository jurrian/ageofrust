# AoK rules with DE assets: what does not fit

The rules of the 1.0.0 game come from *The Age of Kings* (`docs/roadmap.md`); the look and sound stay DE's. This is the map of where the two do not fit, measured on 2026-12-19 with the examples named below. Each entry says what was measured, what it means, and what is done or planned.

How to repeat the measurements (`AOK` is the folder with `GAME/DATA/EMPIRES2.DAT`, `DE` the DE install):

```sh
cargo run -p oar-convert --example compare_aok_de -- AOK DE      # numbers of the shared units
cargo run -p oar-convert --example aok_compat -- AOK DE          # ids of graphics, strings, sounds, terrains, techs
cargo run -p oar-convert --example aok_assets -- AOK DE          # graphic, icon and sound ids of the units
cargo run -p oar-convert --example aok_convert -- AOK DE         # AoK through the converter, with the report
```

## Status

Built and running (0.20.0): `oar-convert convert --aok FOLDER` writes the AoK ruleset to its own folder (`aok-f13`; DE's stays `de2-f13`), the game converts and plays it by default (`--ruleset de` plays DE's), saves record their ruleset (save format 5) and refuse the other one. A real run of 1,500 ticks on the AoK rules with DE's art gave a normal start (Dark Age, 200 of each resource, the British Town Centre, villagers and scout).

Still open, all listed below: effects the converter does not map yet, assets with no DE counterpart, DE-only hotkey and map inputs, and AoK's own random maps.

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

AoK's pseudo-technologies (the age prerequisites, such as "any two of these buildings built") have no name in the file, and their string ids point at chat taunts, so they come out as `yes`, `laugh`, `blame_your_isp`, `dadgum` and so on. They work (they are `automatic` and the "any of" counts carry over), but the names are noise and the chat taunts are real technologies in AoK too (none has a research building, so none is offered). Still to do: name a technology with no research building `tech_<id>` unless it is an age.

### Names the game looks for

The game looks units up by name in one place outside tests: the generated start (`crates/game/src/start.rs`), which wanted `tree`. AoK's data has `forest_tree` and others. Done: the start accepts the AoK tree names (a real-data test runs it). Animals are classified by unit class, not by name, so the AoK `wild_boar` needs nothing. The computer player's and the tests' names (`tree`, `boar`, `berry_bush`) are for DE or the sandbox.

### Graphics: timing against the picture

The rules read animation timing from graphics: an attack's swing is the frames times the frame time, and the launch frame is `frame_delay` times it (`convert_attack`). AoK's and DE's graphics of the same id differ: only 2,621 of 5,017 have the same frame and angle count, and the Archer's attack frame is 5 in AoK and 15 in DE. Done: the rules read AoK's graphics (the adapter keeps AoK's frames and frame times) and the sprite sheets cut and shown are DE's (the exporter reads DE's graphic table by unit id). Done in 0.25.2: the sprite manifest's frame time of each graphic is set so that DE's frames play over the length AoK's graphic of the same id has (`sprites::retime`). Not done: the frame at which a hit or shot lands follows the rules' launch frame, not the art's.

### Graphics: no DE counterpart

For 38 graphics of the British units' set, DE has no graphic with the same sprite file (the first ones listed: dying and other animations of the Hand Cannoneer, Fishing Ship and Junk, and a Mill graphic; the rest not yet looked at), and 29 have no sprite file. Those units show the idle sprite or nothing for that action. Planned: list them in the converter's report, and use the unit's idle sprite when a role has none.

### Assets by unit id

Icons agree for 223 of 301 shared units, train sounds for 37 of 145, dying graphics for 203 of 326, attack graphics for 132 of 167: the ids drift in DE, so the AoK unit's ids cannot be used as they are. Done: sprites, sounds, icons, hotkey targets and crests are taken from the DE unit, technology or civilisation with the same id or place in the list (`icon_sources_with`, `hotkey_targets_with`, `civ_art_names`; the Germans' art is found as DE's Teutons). The real conversion wrote 389 sprite sheets, 2,146 sounds and 237 icons for 132 unit types. Still open: the conversion report notes 94 missing sprite files and 4 that do not decode; which units they belong to is not listed yet.

### Terrains

AoK has 32 terrains and DE 200. Four AoK terrains have another sprite file number in DE (Desert, Old Water, Old Grass and an unused one, `Unused 7`, which DE uses for the Snow Forest); others are renamed only (`Water` is DE's `Water, Shallow`, `Leaves` is `Underbrush`). The restriction tables (which unit class may enter which terrain) are 32 long in AoK. Done: the terrains take their sprite files from DE's terrain at the same index (`take_terrain_art`). Not checked one by one: the four with another sprite file number.

### Effects and attributes the converter drops

The converter handles set, add and multiply effects on hit points, line of sight, speed, range, capacity, bonus-damage resistance, attack, armour, the villager's work rates, and now reload time, train time and cost (attributes 10, 101, 100 and 103 to 106; in AoK these are, for example, the infantry attack speed bonus, the cheaper houses of one civilisation, the Shipwright's cheaper ships and the 25 % cheaper units of another civilisation). What AoK's technologies and civilisation bonuses still use and the converter drops (DE has more of them):

| Dropped | Uses in AoK | What it is | What it would need |
|---|---|---|---|
| attribute 23 | 81 | search radius (how far a unit looks for a target) | **covered:** the simulation looks as far as a unit shoots or sees (`U-COMBAT-7`) |
| attribute 19 | 60 | smart projectiles (Ballistics) | **done in 0.22.3** (`U-COMBAT-15`) |
| effect type 2 | 50 | enable or disable a unit | **covered** by the tech tree and the civilisations' lists (`aok_parity`) |
| effect type 1 | 33 | change a player resource | farm food and population room **done in 0.22.4**; the rest is `U-SLOT-1` |
| effect type 101 | 26 | change a technology's cost | **done in 0.22.2** (per civilisation, `Civ.tech_costs`); the ones with no amount only remove a technology, which the tech tree does |
| effect type 103 | 8 | change a technology's time | all 8 only remove a technology: nothing to do |
| attribute 20 | 5 | minimum range (Murder Holes) | **done in 0.22.3** (`U-COMBAT-14`) |
| attributes 21, 2, 107, 17 | 4, 4, 1, 1 | storage, garrison capacity, most projectiles, icon angle | **done:** population space, garrison capacity and most projectiles; the icon angle is only drawn |
| effect type 3 | 120 | upgrade unit a to unit b | **done:** unit lines turn into the new unit, on the map, in buildings and queues (`U-UPGRADE-1`); a building's looks for each age become effects on it; Chemistry's flaming projectiles are only drawn |
| effects on projectile units | about 120 | Ballistics, the Keep's and Guard Tower's arrows | **done:** carried over to the units that shoot them (smart aiming; the attack of a volley's extra projectiles) |
| capacity of the farmer | 2 | Heavy Plow's +1 food carried from a farm | **done** (`farm_capacity`) |
| effect type 1, resources 50 and the map reveal | 2 | Cartography's shared vision, Spies/Treason | **open:** their buttons say "not implemented yet" |
| work rates of units other than the villager | 49 | | **done in 0.22.4** for builders, buildings and ships; farmer and hunter rates **done in 0.25.4** (`farm_rate`, `hunt_rate`); **open:** the shepherd's (a few uses) |

Each of these changes what some technology or bonus does, so 1.0.0 is not complete until they are mapped or listed here as known differences.

- The Goths' "+3 vs Wild Boar" is not applied: AoK's effect gives the hunter villagers (units 122 and 216) +5 attack against armour class 20, the boar's (the data decides, despite the name). Hunters are not converted as units of their own, so the effect is dropped.

### Player resource slots

AoK's civilisations have 189 resource slots, DE's 601. AoK numbers its slots as DE does for the ones the game has in common; checked in 0.25.3: 36 farm food, 46 tribute fee, 78 market fee, 84 starting villagers, 88 fish trap food and 182 convert chance read the same way. DE's other slots lie beyond 189 and are absent from AoK's list, so the export leaves them out by itself. Done: the Fish Trap holds slot 88's food (it held a farm's before). Not wired in the game: starting villagers come from the map scripts, not from slot 84.

### DE-only inputs

The pairs of units trained in two buildings (`sharedbuildings.json`), the drop-off rules (`dropsites.json`), the hotkey tables and the interface layout are DE files. AoK has one train location per unit and its drop sites in the unit record. Done for the hotkeys and panels: DE's, matched through the DE unit with the same id (16 panels and 25 commands were written). Still to do: the pairs and drop-off files are read only for DE already; AoK's own drop sites are in its unit records and used through them.

### Unit kinds

DE's reader knows kinds 10, 20, 25, 30, 40, 60, 70, 80 and 90. AoK also has 15 (trees) and 50 (fighters that cannot be trained, such as wild animals). Done in the adapter: 15 becomes 10, 50 becomes 70 without a train location.

### Maps

The random map scripts are DE's (`.rms`). AoK makes its maps from the random-map block in its data file and from code. The scripts name DE objects. Done: DE's scripts are copied and their ids resolved through AoK's units (the game started on a generated map). Still to do: list the script objects that AoK lacks; AoK's own map generation is a later difference (`docs/de-unknowns.md`, maps).

### Saves

A save names unit types, technologies and civilisations. Converting to AoK removes the names DE has and AoK lacks. Done: the ruleset is in the save (format 5; a save without one is `de`), each ruleset keeps its own data folder, and a save is refused under the other ruleset with a message that names `--ruleset`. So no DE save breaks, and none runs on the other game's numbers. Not done, and left so for 1.0.0: loading a save picks its ruleset by itself; today you start the game with `--ruleset de` to load a DE save.

## Chosen departures from AoK

Asked for by the user; not to be "fixed" back.

- **A lumberjack's next tree.** AoK's unit AI (`00417a40`) searches with `00414f00`, which takes the nearest candidate from the villager itself and does not look at the drop site. Ours takes the tree closest to the drop site the villager delivers to (Lumber Camp or Town Center), among those it can reach: trees within the search radius of the felled one, and any tree closer to the drop site than the felled one was. Without a drop site, the nearest to the felled tree, as before. Trees only; computer players' villagers too.

