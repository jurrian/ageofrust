# TODO

Things the user asked for that are not done yet. Remove an item when it is done.

The DE rules the game does not know yet, and the stand-ins it uses meanwhile, are listed in `docs/de-unknowns.md`.

- Fewer tests (asked 2026-12-20; 787 `#[test]` now: sim 233, game 215, convert 185). New work adds one test per behaviour; pruning the existing ones (merging cases into table tests, dropping tests of plain wiring) is a separate branch.
- Farms show no graphic in the game (seen 2026-12-20, AoK ruleset): DE has no file for the farm's graphic `FARM0NNG` (DE draws farms as the `Farm1` terrain). Solved by AoK's own assets (roadmap phase 2b).
- Icons missing in the command panel (seen 2026-12-20): the "economic buildings" and "military buildings" menu buttons, the back button and the unload button. Map every button that still shows text or nothing to its icon, not only these: from AoK's `interfac.drs` with roadmap phase 2b.
- Maps for The Age of Kings: the game runs AoK's own sixteen scripts from `gamedata.drs` since the `aok-maps` branch. What AoK's generator does differently from ours is listed under U-MAP in `docs/de-unknowns.md`.
- Hotfix while playing for fun: when I find a bug or problem, I want to fix it immediately, rebuild and hot load the new version. While that happens the game must pause with a message that the game is being fixed.
  - In multiplayer, the host pauses the game and propagates the new version. The clients fetch it from GitHub and build it themselves. The game continues when all clients are on the new version.
- (Done for The Age of Kings in 0.21.0: its Normal speed is 1.5, found in its executable; the DE ruleset stays at 1 until DE's value is known.) The scout seems slow. Finding so far: its speed in the converted data is 1.2 tiles per second, the same as DE's `.dat`, and the simulation applies it as tiles per real second. But the game has no game-speed factor. DE's Normal speed is (from memory, a lead, not verified) 1.7 times real time for everything: movement, training, gathering, building. If so, everything here is 1.7 times too slow. Must be measured on DE: time a scout across a known number of tiles, and a training or gather cycle, at Normal speed.
- Attack swing (done in 0.7.0 as the user described it, not yet checked on DE): after a hit the attacker finishes its attack animation before it chases a target that moved away. Check on DE: that the attacker really stands still for the whole animation (the length is the attack graphic's frames times the time per frame, at most the reload), that the damage lands at the start and not at the `frame_delay` frame of the animation (our hit lands at the start), and what a new order does to a swing (ours: the order takes effect at once).
- Use a real map from DE. The current map looks generated, and the user wants one that is actually original. For now one map, later more.
  - What our Arabia leaves out of DE's script (measured with `--seed 1` on 0.3.0; the start itself has 7 gold, 5 stone, forage, trees and hunt within 18 tiles of the town centre): `avoid_actor_area` (1141 uses: objects keep apart by area, so clusters can overlap or crowd), `actor_area` and its radius, terrain masks and beaches, `<ELEVATION_GENERATION>` (hills, which the renderer would also need) and `<CLIFF_GENERATION>`, `min_distance_to_map_edge`, `avoid_forest_zone` and `avoid_cliff_zone`, `set_circular_placement`, `require_path`, and 85 object types that were not converted. One tree variant (`tree_1350`) is requested 1000 times and never fits.
  - Tried and not kept (0.3.2): `avoid_actor_area` with marks around placed objects, `actor_area_to_place_in`, and invisible placeholder objects that mark areas. Every variant, even avoidance among real objects alone, cut a start from 7 gold and 5 stone mines near the town centre to 2 gold and no stone, so the generator's area rules are not what DE does and the start resources would suffer. DE's start scripts (`includes/starting_resources.inc`, `empire_gold.inc`) chain many area ids: placeholders define areas such as 200 "Primary Gold", and the real objects are placed in them. This needs the exact rules (what a mark covers, whether a group's members check areas, how a missing area counts), which must be measured on DE, and a way to compare a start with a DE start. Only `min_distance_to_map_edge` was kept.
  - To settle first (leads, not verified): most DE maps are random map scripts (`.rms`, which the game already runs, so the result is generated per seed), while fixed maps are scenarios and campaign maps. Find out which of these the user means, and what the converter can read of a fixed map. Check how close our result of running a script is to DE's own output for the same seed.
  - Black Forest (`--map black_forest`) runs: the player land percentage is divided among the players and the connections cut a path between the starts. Still left out, to settle on DE first (leads, not verified): `layer_to_place_on`, `avoid_forest_zone`, `max_distance_to_other_zones` and `actor_area` for the neutral gold and stone (about 100 gold and 70 stone mines are placed, 16 tiles apart; whether DE places that many is not known), `terrain_mask` layers, the elevation section (hills), `create_connect_teams_lands` (needs teams), what an unlisted terrain costs in a connection (taken as 1), and how DE picks which players to connect (here each joins the nearest joined player).
- Animals, in steps (from DE's data; the user asked for them in this order, then milestone 4c, projectiles). Step 1 (stumps) is done in 0.9.0.
  - Step 2, hunting: done in 0.10.0 (arrow cosmetic). Left to measure on DE, or to build:
    - How prey flees: direction, distance, duration and speed (ours: 8 tiles straight away from the shooter at its walking speed, a stand-in), and whether a deer that is not hit ever runs from a hunter coming near.
    - Whether a boar or elk gives up its chase (ours: never), and what a boar does to a hunter that stands still (ours: attacks it until one is dead).
    - The hunter's capacity and the exact hit that kills a deer (ours: 3 damage a shot from the data, 2 shots).
    - Hunter animations, the animals' death animation and the AI hunting are done in 0.12.0.
    - Carcasses of different animals decay in different times in DE's data (a deer's is 300 s, some are 60 s); we use each one's own.
  - Step 3, livestock: hunted like prey since 0.12.0, standing still when hit (a stand-in). Not built, and DE's rules not measured: DE gaia livestock joins the first player whose unit comes near (the radius is unknown), after which only the owner may kill it; whether DE's hunter shoots sheep or strikes them; herding to a mill.
  - Trees: DE's data gives a falling animation (the tree's dying graphic, such as 1699) before the stump; we show the stump at once. Whether stumps really vanish after 180 s in DE (the data's decay time) must be checked on DE; the unit of the decay rate is assumed to be seconds, which the game-speed question (1.7 times?) may change.
- Projectiles (4c part 1 is done in 0.13.0; the open rules are U-COMBAT-11 in `docs/de-unknowns.md`). Left out: stray hits, friendly fire, blast and splash, minimum range, leading targets, the arc's height, projectile sprites, buildings that shoot, and fractional hit points (part 2).
- DE interface, features for later (their buttons are placeholders with the tooltip "Not implemented yet" for now): the scores in the player list (it shows names and civilisations now), minimap toggles (flare, player colours, filter, colour mode), diplomacy, chat, objectives, settings dialog, tech tree, control groups, collapsing the command panel, the idle villager button's cycling, the age-up button.
- Verify the civ to panel style mapping against DE (see the m1k design: `icon_set` 4, 7 and 11, and how the newer civs get their own folders).
- The start screen could offer a civ too (`--civ NAME` exists for single player).
- Check on DE how a building shows its attack: we draw only the standing graphic while it shoots (its attack graphic in the data is a single overlay layer), so the arrow and fire overlay is not shown yet.
- Economy rules to measure on DE: builders (U-ECO-1), farms (U-ECO-5), market (U-ECO-8) and game speed (U-TIME-1), in `docs/de-unknowns.md`.
- Garrisons, to check on DE (the data decides what it can; the rest is unknown): which kinds each building takes. DE's help text confirms ranged soldiers and villagers garrison in town centres and castles, and infantry in castles; whether cavalry and monks enter towers, the town centre or the castle, and what a garrison type's bits mean, is not known, so every unit type with a garrison task enters except siege and monks. Not done yet: garrisoned units firing extra arrows, healing inside (the data has a rate, its unit is unchecked), and the dock and ship garrisons.
- Hotkeys, what is not done (DE's data has them): the economic and military menu buttons show text, not DE's icons; the game-wide hotkeys that are still missing (see U-UI-4 for the control groups and jumps that are done: pause (F3), speed, flare, minimap modes, the game time and health toggles and click-drag scroll), unit commands such as stop, garrison and unload by key, and the other schemes (classic, high definition, left handed) with a choice in the settings.

## Milestone 5, what is left (all of it waits on a rule in `docs/de-unknowns.md`)

- Tech cost and time effects (Italians' cheaper ages, Magyars' free Blacksmith techs, the tech tree's time changes): types 100 to 103 and the modify-tech cost and time attributes, U-TECH-2.
- Resource slot effects (farm upgrades, Guilds, Banking, Cartography, Coinage's other half): type 1 and 6, U-TECH-2, with U-ECO-5, U-ECO-8 and U-ECO-9.
- Civilisation start bonuses that spawn units, and the other civilisation techs that research themselves: U-TECH-3.
- Unit-specific effects (types 10, 11, 12, 15, 200 to 202: Slavic team bonus, Masonry and Architecture on buildings, garrison fire): U-TECH-2.
- Technologies of buildings and ships that are not converted (11 techs without a converted research building, 773 effects on units that are not converted).
- Team bonuses need teams; the player setup has none yet.

## DE's hidden numbers, to implement

Read from the player resource slots of `empires2_x2_p1.dat` (slot `i` is named by string `15000 + i`; the table and how to dump it are in `docs/de-hidden-sources.md`). They are DE's own start values, so unlike the "measure on DE" items they can be used as they are. The sim has none of these mechanics yet. Each item needs the mechanic, the number from the data, and a check that the way the number is applied (for example whether 0.3 is a fee on what is sent or on what arrives) matches DE; where the data does not say that, measure it on DE.

- The civ resource slots are exported (`oar_data::Civ::resources`, by DE's own name, and `Civ::starting_scout`); the starting scout is used (data format 9); nothing reads the resource slots yet.
- Tribute: Tribute Inefficiency 0.3 (slot 46). Needs the tribute command and the market requirement (help text: "You need a Market to pay tribute").
- Market: Trade Vig Rate 0.3 (slot 78), Wood Trade Ratio 0.5 and 0.25 for 6 civs (slot 503). Techs lower the fee through effects on the same slot (Guilds to 15 %, Grand Trunk Road to 10 %).
- Relics: Relic Gold Production Rate 30 (slot 191; assumed per minute, to check): a relic garrisoned in a monastery gives gold.
- Conversion: Convert Building Chance 25 (slot 182); Military Convert Chance 38, or 25 for Achaemenids, Athenians and Spartans (slot 281), with range 5 and recharge 6 for Macedonians, Thracians and Puru (slots 280, 282).
- Repair: Unit and Building Repair Cost 0.5 (slots 270, 271): the share of the cost a repair uses.
- Farms and fish traps: Farm Food Amount 175 (slot 36), Fish Trap Food Amount 700 (slot 88). Check that the game's farm and fish trap hold these amounts.
- Pastures (new DE civs): Pasture Food Amount 345, Animal Count 3, Herder Count 2 (slots 288 to 290; 0 for Macedonians, Thracians and Puru).
- Starting villagers: Starting Villagers 3 (slot 84); the map scripts place the start villagers now. Check whether DE's count comes from the script or from this slot (the starting scout is done).
- Raiding Productivity 50 (slot 213), Building Housing Rate 20 (slot 62), Tax Gather Rate 32000 (slot 63) and Salvage Decay Rate 5 (slot 65): names only, meaning not known yet. Find what they do before using them (the executable, once decompiled, or DE).
- Scripted civ effects: `xs/Effects.xs` gives the source of the `EffectFunctionN` bonuses (for example the Malian, Portuguese, Polish and Shu/Athenian second-resource gatherer bonuses at 0.01 per unit, and the Saracen and Celtic auras). Check that the converter's treatment of attribute 33 matches it.
- Task types: `xs/Constants.xs` lists DE's task types (Housing, Pack, Stinger, HPTransform, Refund, Shear, MovementDamage, Aura and others; see `docs/de-hidden-sources.md`). Check which ones the converter and sim handle for the units in the data, and which are skipped.
- Dropped `.dat` fields with rules in them (list in `docs/de-hidden-sources.md`): splash (blast) damage, bonus damage resistance, rear and flank attack modifiers, charge attacks, conversion time mods, garrison repair rate and firepower, and the task fields (`work_value1`, `work_value2`, `work_range`, `search_time`). Export each when its mechanic is built (the misnamed fields are renamed after genieutils).
- Rules the data leaves to code (all zero in the `.dat`): conversion (U-MONK-1), healing (U-MONK-2), construction rate (U-ECO-1) and gather accumulation (U-ECO-3) in `docs/de-unknowns.md`.
- Livestock drop-off: `dropsites.json` lists the Town Center, Mill, Settlement and Greek command tent as taking livestock (object group 58, state 5); use it for the Animals step 3 above. The takeover radius of gaia livestock is not in it.

## Low priority: left over from milestone 1j (performance)

- Measure video memory of the eight-player benchmark. Only RAM is known (1.2 GB peak).
- Palette-indexed sprite textures, with the player colour in the shader. Sheets are kept once per player now, which costs video memory on a low-spec GPU. Converter and renderer change.
- Batched unit rendering: one draw per sprite sheet instead of one entity per sprite part. Only worth it if a real low-spec machine needs it: the CPU side is about 2.5 ms per frame on the fast machine.
- A low graphics setting for weak machines (lower render resolution, no smooth zoom).
- Measure on a real i5-8250U / UHD 620 laptop, the reference machine. The Radeon 610M with 8 cores is only a stand-in.

## Left over from save and load

- Save and load screens in the in-game menu: a list of slots (name, version, tick, time, incompatible ones marked) with save, overwrite, load and delete. The slot functions in `crates/game/src/saves.rs` (`list_slots`, `delete_slot`) wait for it.
- The update button: save, rebuild the latest version, relaunch and load the save paused; later also for the other players in a multiplayer game.
- Lobby, what is left: the seed, more maps than Arabia and Black Forest (the ones that are known to run), colours and teams, kicking a player, a chat, computer players in a network game, and picking a save to host from the lobby (today `--load SLOT --host PORT`).
- Multiplayer saves, what is left: choosing which player each joiner takes over (they take the next free place), and desync reports of a game that continued a save: the report holds the commands from the saved tick on, but not the saved state, so it cannot be replayed from the start.
- Deferred review notes on save and load (low priority):
  - Tests to add: a valid far-edge unit position; more than 255 players and `Deliver`/`Build` task references; slot listing with a directory, invalid UTF-8, an empty file and long Unicode names; `capture` checks of header, camera and fog; the loaded-game test checks `Net::Offline`, AI players and selection; `--save` writes only once and its failure path.
  - Hardening: `from_text` parses the text twice (revisit with the first migration); file names that are not valid UTF-8 are left out of the slot list; names that differ only after 60 characters share a slot silently (the menu needs an overwrite confirmation anyway); no directory sync after the rename; listing slots reads whole files to read a header.
