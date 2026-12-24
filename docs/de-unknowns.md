# What we don't know about DE yet

> **Re-aimed (2026-12-19).** The rules reference is now *The Age of Kings*, not DE (`docs/roadmap.md`, `CLAUDE.md`). The entries below were written against DE, with their numbers, leads and "measure in DE" steps. Each is being re-read against AoK, whose executable is not encrypted, so most can be answered from its code and data (see "The original Age of Kings as a Rosetta Stone" below). A DE number in an entry is now a lead for 2.0.0 and a note for `docs/aok-vs-de.md`, not an answer. The entry ids (`U-…`) stay, as the code names them.

This is the list of DE rules the game does not know yet. A rule that is guessed gives wrong results. So every rule that is not settled from DE's files, DE's executable or a measurement in DE is listed here, together with what the game does in its place.

## How this list works

- **One entry per rule.** Each entry has an id (`U-…`), and says:
  - **Ours:** what the game does now, with the code that does it. A stand-in is a guess, even when it looks reasonable.
  - **Known:** what DE's files say for sure, with the source.
  - **Leads:** what wikis, openage, older games or memory say. A lead points to where to look; it is never the answer.
  - **Find it:** where the answer may be: a `.dat` field, an XS or JSON file, a place to start in the executable (Ghidra), or a measurement in DE.
- **Code that holds a stand-in names its entry,** for example `// Stand-in, see U-ECO-1 in docs/de-unknowns.md`, so that the guesses can be found with `grep -rn 'U-[A-Z]*-[0-9]'`.
- **New mechanics start here.** Before building a mechanic, list here what DE's data leaves open. If the mechanic cannot wait, build it with a stand-in that is listed here, never with an unlisted guess.
- **An entry leaves the list only with a source:** a file and field, a decompiled function (its address in `AoE2DE_s.exe`), or a measurement in DE (the setup and the result). Write the answer where the rule is used (in the code, `docs/de-hidden-sources.md` or a design doc), then delete the entry.
- **Returning to Ghidra:** pick an entry whose *Find it* names the executable. How to work in Ghidra is in [Working in the executable](#working-in-the-executable) at the end.

---

## Time and speed

### U-TIME-1 Game speed

> **Answered for The Age of Kings (2026-12-19), see `docs/aok-rules.md`:** Normal is 1.5 game seconds per real second (Slow 1.0, Fast 2.0), and the game runs at it since 0.21.0. DE's own value is still not known; the data says 1 for DE until it is.
- **Ours:** one game second is one real second (`TICKS_PER_SECOND` 20); every rate in the data is applied per real second.
- **Leads:** DE's Normal speed runs at 1.7 times real time (from memory). The scout feels slow (TODO).
- **Find it:** measure in DE: time a scout across a known number of tiles, and time a villager trained at the town centre (the `.dat` gives 25 s). Executable: a 1.7 or 1.5 float near the game-speed setting.
- **Affects:** every rate: movement, training, building, gathering, research, decay, reload.

### U-TIME-2 Unit of the decay and lifetime rates
- **Ours:** a stump disappears after 180 s and a dead farm after 180 s; the `.dat` value is read as seconds. A carcass's food rots at the animal's `resource_decay` (food per second, read from `00529640`, which takes `world time step × resource_decay` off every update); the carcass goes when its food is gone. The bones AoK leaves after that (the dead unit, 300 s) are not shown.
- **Find it:** measure in DE after U-TIME-1 is settled.

## Movement

### U-MOVE-1 Units colliding and pushing
- **Read from AoK (`0047a080`, the check whether an object may stand at a place):** every unit is a square of its collision size (`radius_x`, `radius_y`); it may not stand where `|dx| < rx1 + rx2` and `|dy| < ry1 + ry2` of another live object with a size and a height. The search for a route (`004c3cd0` and its helpers) and the search for a free place (`005350a0`, spiralling out tile by tile) ask the same check, so units are obstacles to them. Distance to a unit is measured to its square (`0052b510`).
- **Ours:** the squares and the square distance are AoK's. A group ordered to one point gets spots around it on a lattice one diameter apart. Every tick, two units whose squares overlap are pushed apart by the nearer side, the push shared by weight: idle 4, walking 2, working 1. A fighter on top of a unit that was there before it (the lower id) steps to the nearest free place it can strike from, within about three tiles; a fighter on top of no earlier unit holds still. Where there is no free place (some twenty or more foot soldiers on one unit) it comes to rest overlapping. A unit that shoots at a target it cannot walk to walks to the nearest tile it can shoot from. Workers arrive at one tile next to the target and spread by the push.
- **Not read:** what AoK's moving unit does when another is in its way (wait, find a way round, give up), and how its route search treats moving units. Here walkers pass through each other and are never blocked, and the extra attackers of a full ring overlap, where AoK's cannot.
- **Find it:** the executable: the move action (`00533b00`) and the route search.

### U-MOVE-2 Group movement and formations
- **Ours:** each unit walks at its own speed, on its own path.
- **Leads:** in DE a group in formation walks at the speed of its slowest unit. Slot 66, Allow Formations, is written by the game's code.
- **Find it:** measure in DE.

### U-MOVE-3 Turning
- **Ours:** units turn at once.
- **Known:** the `.dat` has turn speed and yaw fields; the converter parses them and drops them (`docs/de-hidden-sources.md`).
- **Find it:** the executable, to see how the fields are used.

## Combat

### U-COMBAT-1 Damage rounding and the minimum of 1
- **Ours:** the parts are summed in fixed point, rounded to the nearest whole number (halves up), and at least 1 (`damage`, `crates/sim/src/combat.rs`). Hit points are whole numbers.
- **Unknown:** whether DE's hit points and damage keep fractions; whether the minimum of 1 applies before or after bonus damage resistance (`#[ignore]` test in `combat.rs`).
- **Find it:** measure in DE (`docs/de-measurements-armour-classes.md`, A); the damage function in the executable.

### U-COMBAT-2 Effect on an attack class the unit lacks
- **Ours:** the effect is ignored (`Effect::apply`, `crates/data/src/tech.rs`; `#[ignore]` test).
- **Find it:** measurement 7 in `docs/de-measurements-armour-classes.md`.

### U-COMBAT-3 Repeated attack class
- **Ours:** the largest entry is kept (`hits()`, `crates/convert/src/map/units.rs`; `#[ignore]` test).
- **Find it:** measurement 8 in `docs/de-measurements-armour-classes.md`.

### U-COMBAT-4 Bonus damage resistance
- **Ours:** attribute 24, applied only to the classes other than melee and pierce (`damage`; `#[ignore]` test in `crates/convert/src/map/techs.rs`).
- **Find it:** measurement 9 in `docs/de-measurements-armour-classes.md`.

### U-COMBAT-5 Reach of melee attacks
- **Ours:** 0.75 tiles of slack is added to every range, so a unit on a next tile, diagonals included, is in reach (`contact()`, `combat.rs`).
- **Unknown:** how DE measures a range of 0 or 1, from unit edge to unit edge or otherwise.
- **Find it:** the executable, or measure in DE.

### U-COMBAT-6 When the damage lands, and the swing
- **Known (executable):** the attack action (`00401930`, `004015f0`, `00402230`) shows the attack graphic in a loop (the unit's set-graphic, `0048cae0`, does not restart a graphic already shown; the animation is `0041b2c0`). When the reload has passed, it starts the reload again, then strikes when the animation passes the strike frame: half the frame count without a projectile, `frame_delay` with one. After the strike it lets the loop finish (or the reload pass). While it waits, a shooter shows its standing graphic and a melee unit keeps swinging. A melee blow is not checked for range again.
- **Ours:** the same (`swing_at`, `combat.rs`), except that turning to face the target takes no time, a shooter's reload starts with its animation, and a new order to another target drops an armed blow.
- **Not read:** whether anything else restarts the animation in a fight, which would change when melee blows land.
- **Find it:** time a long fight in AoK (two militia, or a villager on a building, counting hits against swings).

### U-COMBAT-7 Choosing targets
- **Ours:** an idle military unit attacks the nearest enemy in its line of sight, with ties going to the lower id. Villagers never seek fights (`seek_enemy`, `combat.rs`). There are no stances.
- **Known:** the `.dat` has `attack_priority`, a search radius and an attack reaction field, parsed and dropped. DE has stances (aggressive, defensive, stand ground, no attack).
- **Find it:** the executable, to see how the fields are used, and the default stance; measure in DE.

### U-COMBAT-8 Splash, rear and flank attacks, charge attacks
- **Ours:** none of these.
- **Known:** blast damage, range and levels, rear and flank modifiers, and charge fields are in the `.dat` (parsed, dropped).
- **Unknown:** how DE applies them (the falloff of blast levels, the angles that count as rear and flank, charge timing).
- **Find it:** the executable; task type 133 ChargeAttack.

### U-COMBAT-9 Hit points gained from research
- **Ours:** units already in play gain the added hit points, so a hurt unit stays hurt by the same amount (`complete_research`, `crates/sim/src/research.rs`).
- **Unknown:** whether DE adds the amount, scales by the ratio, or does something else. The same question applies to multiplied hit points.
- **Find it:** measure in DE (a hurt villager when Loom completes).

### U-COMBAT-10 Defeat (Conquest)
- **Known:** The Age of Kings' help text (strings 9823, 30568, 30651) says Conquest asks to destroy all villagers, military units, boats and buildings, and spares Trade Carts, Trade Cogs, Transport Ships, Fishing Ships, Farms, Fish Traps, relics, Gates and walls (30651 leaves carts, farms, fish traps and gates out of its list).
- **Ours:** a player is defeated when none of their units is left outside AoK's classes 19, 2, 20, 21, 49, 42, 39 and 27, or an animal such as their sheep (`CONQUEST_SPARES`, `crates/sim/src/combat.rs`). Standard's Wonder and relic victories, Time limit and Score are not built. The match is over once at most one player is left (`Sim::is_over`), as AoK's victory check does without teams (`005e68e0`: one side left), and the world then stops (game screen `004db890` stops updating it). A beaten player watches on while two or more others play. The check runs after every death and every conversion.
- **Unknown:** the executable's own check (the classes it reads, whether sheep and units inside a transport or building count); the help texts disagree on carts, farms and gates.
- **Find it:** the defeat check in `EMPIRES2.EXE` (`FUN_00588c00` and `FUN_00589290` list classes 3, 27, 39, 49, 4, 21, 2, 19, 20 but are AI helpers, not the defeat rule).

### U-COMBAT-11 Projectiles and accuracy
- **Ours:** an attack whose unit has a projectile does not hurt at once: the arrow leaves after the attack's launch delay, from the `.dat`'s weapon offset turned toward the target, flies at the projectile's speed, and hurts only if it lands within the target's radius (inside the footprint for a building) (`crates/sim/src/shots.rs`). One roll against the accuracy decides whether it is aimed true; a miss lands in a square around the aim, as wide as the dispersion times the distance. A volley's extra projectiles (and all of a Town Center's) leave and are aimed spread over the spawning area. A shot is dropped if its shooter or target is gone before it leaves; an arrow in flight still hurts after its shooter died. It is drawn in an arc (a negative arc rises by the arc times the distance squared, a positive one by the arc times the distance), pitched by its ground speed and half its climb, with its shadow on the ground (`crates/game/src/arrows.rs`).
- **Known (executable):** the launch (`00434fb0`, `00534940`, `00534c10`), the aim and miss (`004066b0`), the arc and the pitch frame (`00406830`, `00406b70`). The `.dat` gives the arrows no dying graphic and no dead unit, so none stay in the ground.
- **Stand-ins:** the arrow's file stores no frame for due north, so the one before it is used; a unit of height is drawn as half a tile's height (24 px); extra projectiles are aimed 1 unit of height up (half a soldier's), whatever the target; a building turns its weapon offset toward its target as a unit does; the shadow is drawn straight below the missile; a missile is hidden over its target building's footprint instead of stopping at its wall, and is still timed to its centre.
- **Unknown:** AoK's hit test along the flight (ours tests where the shot lands, and the line only for tower arrows and misses), so it may differ which spread arrows hit; whether accuracy also depends on elevation; what happens to an arrow whose shooter is killed before it leaves; what blast width and blast levels do to a landed arrow.
- **Not drawn:** the explosion of a stone or cannon ball where it lands (its dying graphic), and the scatter of a mangonel's extra stones.

### U-COMBAT-12 Buildings that shoot
- **Ours:** a finished building with an attack picks the nearest enemy within its range (not its whole line of sight) and shoots it as a unit does; it never chases a target that leaves its range, and a building under construction does not shoot (`seek_enemy`, `nearest_enemy` and `fight`, `crates/sim/src/combat.rs`).
- **Known:** the `.dat` gives towers, castles and town centres an attack with range, reload and a projectile (watch tower: range 8, reload 2, pierce 5). It also has a minimum range and, for garrisons, extra arrows per unit inside (both parsed, dropped).
- **Unknown:** the minimum range; the extra arrows from garrisoned units (U-GARR-2); how many arrows a town centre or castle fires at once; whether buildings prefer some targets (U-COMBAT-7); whether they shoot at units they only just see.
- **Find it:** the executable; measure in DE.

## Economy

### U-COMBAT-16 The garrison multipliers of a shooting building
- **Known:** the attack of a building or similar unit is multiplied by 1.1 or 1.2 when certain units are garrisoned in it (`00531400`, counters at `+0x1f0` and `+0x1f4`, set by units of class 42 joining and by the owner's flags), and a target of one kind takes 0.909 or 0.833 of that.
- **Ours:** none: no multiplier.
- **Find it:** which class and flag the counters follow; the executable at `00530360` and `00531400`.

### U-COMBAT-17 Blast damage
- **Known (0.29.1, from the executable's blast routine `00536730`):** a unit is hit when its blast defense level is at least the attack's blast level and its edge is within the blast width of where the attack lands; each such unit is hit with the attack's accuracy as its chance; a shot's blast does `(width - distance) / width` of the attack's damage, a melee blast (range 1 or less) the full damage and only to others' units; a shot's blast hurts the attacker's own units too.
- **Ours:** the same. A falloff part of under one hit point counts as one, as our hit points are whole.
- **Unknown:** the halving for two unit ids (239 and 558) and the full blast for two others (527, 528) in that routine: which units they are.

### U-COMBAT-18 Volleys and arrows for what a building holds
- **Known (0.29.2, from the executable):** a building's count starts at its base number (Castle 5, Town Centre and towers 1) and is capped at its most (21, 11, 5). Each unit that goes in adds its strength divided by the building's (`00537510`, `005371a0`, `00537290`), if it is an archer, villager, cavalry archer or hand cannoneer: a villager's strength is 2.5, a shooter's is its melee and pierce attack per second of reload. The shooting (`00534940`) fires the count, capped at the most. Archers and war ships with several projectiles (Chu Ko Nu 3, Longboat 4) shoot them at once.
- **Known:** the first of the count is the first projectile, which the Town Centre has none of, so it shoots one fewer: 0 empty, at most 10 (`00534940`). A unit or building with a secondary projectile has that one's pierce attack per second of reload as its strength (`005371a0`).
- **Ours:** the same, counted when the building shoots.
- **Ours, siege stones:** the further projectiles with no attack are drawn only: scattered over the spawning area around where the damaging stone lands, each with its unit's trail, a puff every `tracking_unit_density` tiles. How AoK spaces the puffs and aims the stones was not read from the executable.
- **Also known (0.29.8, from the data):** the extra projectiles are the secondary projectile unit, with its own attack: the Castle's and the Longboat's are the same as the first, the Chu Ko Nu's bolts do 3 pierce against its own 8, a tower's garrison arrows are the Keep's (5 pierce); the siege counts' secondary projectiles have no attack, so they are debris and hurt nothing. Ours uses each one's attack.
- **Also built (0.29.9):** a volley leaves 1 or 2 projectiles at a time, a batch every 0.05 s, as `00534940` does.

### U-COMBAT-14 Minimum range
- **Known:** the data holds a minimum range (mangonels, trebuchets); Murder Holes adds -1 to it (attribute 20, named `cMinimumRange` in DE's `Constants.xs`).
- **Ours:** a unit inside its minimum range does not shoot and does not back off.
- **Unknown:** what the unit does there in AoK (probably it walks away), and how the minimum is measured (edge to edge or centre).
- **Find it:** the attack and chase code in AoK's executable.

### U-COMBAT-15 Smart projectiles
- **Known:** Ballistics sets attribute 19 to 1 (`cEnableSmartProjectile`).
- **Ours:** a smart shot is aimed at where the target will be, walking its path for the arrow's flight time. Others are aimed where the target is when they leave.
- **Unknown:** which units Ballistics changes in AoK, and how the game predicts the position.
- **Find it:** the projectile code of AoK's executable.

### U-ECO-1 Builders working together
- **Ours:** each builder adds one second of construction per second, so n builders are n times as fast (`construct`, `crates/sim/src/build.rs`).
- **Known:** the builder's Build task (101) has work value 1.0, so one builder adds one second per second, as ours does (the fishing ship's Build task, for fish traps, has 3.57). Slot 195, Construction Rate Modifier, is zero in the `.dat`, so the game's code sets it. How several builders add up is not in the data.
- **Leads:** DE: n builders work as n to the power 0.7 (memory). AoK: the build time is the base time times 3 / (n + 2) (wikis). The executable has no literal 0.7 or power table.
- **Find it:** executable: the code that reads slot 195 or the Build task's work value. Measure in DE: a house with 1, 2 and 4 builders.

### U-ECO-3 Fractions of a load
- **Ours:** a gatherer carries a fractional amount. Whole units leave the site as the carried amount passes them, and only the whole part is deposited, so the fraction is lost (`gather_from` and `deposit`, `crates/sim/src/gather.rs`).
- **Known:** slot 64, Gather Accumulation, is written by the game's code.
- **Find it:** the executable; measure in DE.

### U-ECO-4 Finding the next site and the drop-off
- **Ours:** when a site is gone (used up, rotted, decayed), the gatherer looks, around where the site was, for the nearest site of the same resource, gather group and sort (farm, hunted or herded carcass, other) within its `search_radius` (the villager's is 4 tiles in AoK's data; 10 tiles, `RETARGET_RANGE`, where a unit has none), ties to the lower ID; a hunter or shepherd of a carcass takes the nearest live animal that leaves that carcass type, and kills it. AoK's search (`00414f00`) takes the nearest from the unit's own position; ours measures from the lost site, except for trees, which are ranked by the distance to the drop-off (`docs/aok-compat.md`, chosen departures). A gatherer not yet full goes on to the new site without delivering; a full one delivers first. It delivers to the nearest own drop-off that is reachable, by straight-line distance.
- **Known:** every gather task in the `.dat` has search mode 1 and search time 3.0, and a work range of 0 (0.1 for hunting); the converter drops them. What they mean is not known (lead: seconds between searches for a new site).
- **Find it:** the executable, where the task's search fields are read; measure in DE.

### U-ECO-5 Farms
- **Known:** Farm Food Amount 175 (slot 36, AoK's too). One villager works a farm: AoK's gather action (`00403fc0`, and its target change at `00405510`) fails on a farm (class 49) that already has a worker, and its help text says "Only one villager can work a Farm" (string 26149). A farm has obstruction type 0, so units walk across it. An exhausted farm becomes its dead unit, Dead Farm (357), which lays Farm2 terrain, lasts 180 s, can be built on, and is rebuilt by a right click (string 3930; the builder's task 5 on unit 357). AoK has no reseed queue.
- **Ours:** a second villager sent to a worked farm goes idle; the worker keeps the farm while it takes the food away. A right click on one's dead farm places a new farm over it; any building can be placed over a dead farm, which removes it.
- **Unknown:** what AoK's unit AI does after the failed action (idle, or the nearest free farm); how a farmer's rate is made of the farm action's own timer (the action's constructor at `00403de0` computes one from the farmer's capacity and work rate). The farmer's work rate (0.53) is used as it is.
- **Find it:** the unit AI's handling of a failed action (`00417a40`, notification 0x1f9 or nearby); the farm action's update.

### U-ECO-6 Hunting
- **Ours:** prey runs 8 tiles straight away from the hunter at its walking speed (`FLEE_TILES`, `react` and `flee` in `combat.rs`). A boar never gives up. A deer that is not hit never runs.
- **Known:** the deer's and boar's Graze task (6) has work values 20 and 10; their meaning is not known (lead: how far and how long an animal wanders).
- **Unknown:** the direction, distance, time and speed of fleeing; whether a boar or elk gives up the chase; the exact hits that kill a deer; whether a hunter shoots sheep or strikes them.
- **Find it:** measure in DE. Task types 110 Hunt and 6 Graze in the executable.

### U-ECO-7 Livestock
- **Known:** the drop-offs for livestock (`dropsites.json`).
- **Unknown:** the radius at which gaia livestock joins a player, and the rule when two players are near (slot 97, Dominant Sheep Control, is written by the game's code).
- **Find it:** measure in DE; the executable via slot 97.

### U-ECO-8 Market
- **Known:** Trade Vig Rate 0.3 (slot 78) and Wood Trade Ratio 0.5, or 0.25 for six civilisations (slot 503).
- **Unknown:** the starting prices, how much a trade moves the price, whether prices drift back, and whether the fee is taken from what is paid or from what is received.
- **Find it:** measure in DE (buy and sell 100 and read the prices); the executable.

### U-ECO-9 Tribute
- **Known:** Tribute Inefficiency 0.3 (slot 46); a market is needed (help text).
- **Unknown:** whether the 0.3 is taken from what is sent or added on top.
- **Find it:** measure in DE.

### U-ECO-10 Relics
- **Known:** Relic Gold Production Rate 30 (slot 191).
- **Unknown:** the unit (per minute?), and how more relics add up.
- **Find it:** measure in DE.

### U-ECO-11 Repair
- **Known:** Unit and Building Repair Cost 0.5 (slots 270, 271).
- **Unknown:** the repair rate, how the cost is paid over time, and the effect of several repairers.
- **Known:** the repairer's Repair task (106) has work value 1.0, as the Build task has.
- **Find it:** the executable; measure in DE.

### U-ECO-12 Trade carts and cogs
- **Ours:** no trade.
- **Known:** the trade cart's Trade task (111) has no work values, so the gold formula is in the code.
- **Unknown:** the gold formula by distance (leads on wikis).
- **Find it:** the executable, task type 111; measure in DE.

### U-ECO-14 Builders of a drop site start working
- **Known:** AoK's unit AI (`00417a40`, a finished action) looks for the nearest object of the type it just worked (`00414f00`); the builders of a farm farm it.
- **Ours:** the builders of a drop site that is not the Town Center go to the nearest site of a resource it takes (Lumber Camp trees, Mining Camp gold or stone, Mill and Dock berries or fish), within the villager's search radius (`retarget_kinds`, `gather.rs`); with none, they idle. Units have no order queue yet, so nothing queued is overridden.
- **Unknown:** AoK's exact rule for a camp's builders (data's auto-target fields) and its radius.
- **Find it:** the unit AI after a finished Build action in the executable.

### U-ECO-15 Builders go on to a nearby foundation
- **Ours:** when a building is finished, its builders go on to the nearest unfinished foundation of the same owner within 6 tiles (`NEARBY_BUILD_RADIUS`, `build.rs`), before the resource search of `U-ECO-14`; walls keep their own rule (the nearest unbuilt segment at any distance). One builder of a finished farm farms it; its other builders go on the same way.
- **Unknown:** whether and how far AoK's unit AI looks for another building; the radius is a stand-in.
- **Find it:** the unit AI after a finished Build action in the executable.

### U-ECO-13 Resource slots whose meaning is unknown
- Raiding Productivity 50 (slot 213), Building Housing Rate 20 (slot 62), Tax Gather Rate 32000 (slot 63), Salvage Decay Rate 5 (slot 65). Research Cost and Time Modifiers (slots 85, 86) are written by the game's code.
- **Find it:** the executable: the code that reads each slot.

## Production

### U-PROD-1 Queue length
- **Ours:** 15 per building (`MAX_QUEUE`, `crates/sim/src/train.rs`).
- **Leads:** 15 in DE (memory).
- **Find it:** measure in DE.

### U-PROD-2 Population limit
- **Ours:** 200 (`MAX_POPULATION`).
- **Leads:** 200 by default, set in the lobby in DE.
- **Find it:** DE's lobby settings.

### U-PROD-3 Training when the population is full
- **Ours (0.40.3):** a unit is always queued and paid when ordered (if affordable and the queue has room); it does not start while the population (units alive plus units already in production) has no room for it, see `U-POP-1`.
- **Unknown:** whether AoK refuses at the order or lets it queue and wait (the user asked for queue and wait).
- **Find it:** where `EMPIRES2.EXE` uses strings 3075 and 3046 (the train command handler).

### U-PROD-5 Cancelling a queued item
- **Ours:** clicking a queue icon cancels that item (`CancelProduction`): the whole price comes back, including for the item in progress, whose progress is lost; later items move up. A unit is refunded at the cost of its type now (an upgrade may have changed it since); a technology at its price for the civilisation. AoK's Delete key destroys the building, so there is no cancel hotkey.
- **Unknown:** the exact refund in the executable (known from play to be the full cost).
- **Find it:** the cancel handler of the queue in `EMPIRES2.EXE`.

### U-POP-1 How often the full-population message repeats
- **Known:** `LANGUAGE.DLL` has "You need more houses to continue unit production." (3075), "You have reached your population limit." (3046) and "You need to build more houses." (3005); the population indicator flashes when houses are needed (string 43205).
- **Ours:** a building whose unit is done but has no room tells its player once a second with 3075, or with 3046 at the limit of 200; the population number in the top bar turns red while that message shows (`Rejection::NeedHouses`, `PopulationLimit`).
- **Ours, ordering:** training is queued and paid at the order whatever the room. A queue head that has not started waits at zero progress and the message repeats; when room appears it starts, buildings in id order, each start counting the units admitted before it. One already in progress is never halted; it finishes and waits at the end if houses were lost.
- **Find it:** where `EMPIRES2.EXE` uses these strings, for when and how often; whether a sound plays.

### U-PROD-4 Where a trained unit appears
- **Ours:** on the first free tile in up to 3 rings around the building (`free_tile_around`).
- **Ours, gather point:** a point that cannot be entered (tree, building, wall) sends the unit to the nearest reachable tile within 6 rings of it.
- **Unknown:** DE's side of the building, its order, and what the gather point does exactly when it lies on a resource.
- **Known from AoK:** a point set on an object is the object's own position, kept with its id and type (`005c56b0`), and a new unit is given an order on that object (`00546cc0`), looking for it again if it is gone. Ours keeps only the position: a new unit gathers or builds what stands exactly there, and walks there for anything else. It does not look for another object when that one is gone, and gives no order on animals.
- **Find it:** measure in DE.

### U-ECO-7 Sheep joining
- **Known:** a wild sheep looks at the tiles within 3 around it and joins the nearest player with a unit there that is no building and of no excluded class (AoK's `0053d0e0`).
- **Ours:** it looks every half second, and any unit that is no building counts.
- **Unknown:** the classes that do not count (11, 14, 30, 39, 49, 52, 54, 58 and others in the code).
- **Find it:** the class list in `0053d0e0`.

## Relics

### U-RELIC-1 Gold from relics
- **Known:** relics carried to a Monastery are kept in it (tasks 132 and 136); the player's slot 7 counts them; no gold rate is in the data or was found in the executable.
- **Ours:** each relic in a finished Monastery brings 1 gold every 2 seconds (0.5 a second, the figure that is known of the game from play, not from its files).
- **Find it:** the executable's per-second resource update; whether the rate is a player slot.

### U-RELIC-FLAG-1 The relic flag
- **Known:** a building's garrison graphic (creatable `garrison_graphic`, such as `CRCH3GW`) holds the garrison flag `FLAG_GAR` as a delta at the flag's pixel offset. The data has unit 720 `FLAGM` (graphic `MFLAG`), which no graphic or building refers to.
- **Ours:** a building holding a relic shows `FLAGM`'s standing graphic at the garrison flag's offsets in place of the garrison flag. A relic let out loses its owner and can be lifted by any monk.
- **Find it:** the executable's code that picks the flag of a monastery with a relic.

## Siege

### U-SIEGE-1 Unpacking
- **Known (0.28.3, from the executable):** the unpack action (`0054c3d0`) adds the game's time step times the unit's work rate until it reaches the unit's train time (the field at `+0x17e`, which the building code reads as construction time): the trebuchet unpacks in 50 / 4.5 = 11.1 game seconds. The packed trebuchet takes the attack of the unit it unpacks into (`transform_unit`, the trebuchet 42).
- **Also known (0.29.5):** packing (`00548490`) is the same count up to the unpacked unit's train time, then the unit turns back into its packed form: 11.1 game seconds for the trebuchet too.
- **Ours:** after it stops, a siege weapon waits its unpack time before its first shot; once it has shot, it packs for the same time before it moves.
- **Unknown:** whether a siege weapon that stopped but never shot is unpacked (ours moves off at once then).

## Trade

### U-TRADE-1 The profit of a trade cart or cog
- **Known (from AoK's executable, `0054b2b0` states 100, 8 and 0x65):** the cart is paid once a trip, when it is back at its own building: `2 × (d / W + 0.3) × rate × d / divisor` gold, `d` the distance between its building and the other one (each axis less its own building's size, never below 0.1), `W` the map's width, `rate` the unit's work rate (0.23 for carts and cogs). The gold is added with its fraction.
- **Ours:** the same, with `divisor` 1 (a unit type field, +0xc4, the code divides by) and the gold rounded to a whole, as the stockpiles hold whole numbers.
- **Unknown:** which field the divisor is; whether slots 59 and 60 (trade good quality, market level) matter.

### U-TRADE-2 Trade routes that are broken
- **Known:** a cart trades only with another player's building (state 6 refuses one's own) and finds the nearest one of its own to go home to when it has none. It remembers where the other building stood.
- **Ours:** when the other building is gone on the way home, or its own on the way out has no replacement, the cart stops where it is.
- **Unknown:** what the executable's other states do then (it may finish the trip from the remembered place, or look for another destination).

### U-TRADE-4 Tribute
- **Known:** tribute pays the fee on top of what is sent (`CommandPayload` handler `0058bf30`); the fee fraction is the sender's slot 46. AoK sends tribute from its Diplomacy screen, not from the Market's panel.
- **Ours:** a sender with too little sends what is left after the fee. There is no Diplomacy screen yet: the Market has tribute buttons on the pages after its AoK panel.
- **Unknown:** what the executable does with too little (the decompiled code is unclear), and tribute limits of the interface.

## Player slots (effect type 1)

### U-SLOT-1 The slots that technologies and bonuses change
- **Done (0.22.4):** slot 36 (farm food, Horse Collar, Heavy Plow, Crop Rotation: what a *new* farm holds) and slot 32 (population room, Chinese bonus). Monk slots are in `U-MONK-*`.
- **Done since:** 85 (research cost multiplier: 0.9, 0.85 or 0.8 for some civilisations; whether it covers the ages is not known), 46 (tribute inefficiency) and 78 (the Market's fee), see `U-TRADE-*`. Slot 32 is the unit limit (population room).
- **Not done**, each with the AoK technology that sets it (meanings from DE's `Constants.xs`, a lead): 6 current age; 47 gold bonus, 79 stone bonus, 91 and 92 starting food and wood (no technology names them); 50 writing (Cartography: shared line of sight); 59 trade good quality and 60 trade market level; 66 allow formations; 84 starting villagers; 87 convert boats; 97 dominant sheep control; 183 spies.
- **Unknown:** whether Horse Collar and the others also change farms already standing; what each of the not-done slots does in code.
- **Find it:** the executable's tech-effect switch for type 1, and the code that reads each slot.

## Monks

### U-MONK-1 Conversion
- **Settled for AoK (0.22.0)** from its executable and data: see "Monks" in `docs/aok-rules.md`. What is left open for AoK is **U-MONK-3** and **U-MONK-4**. The text below is DE's, for 2.0.0.
- **Known:** Convert Building Chance 25 (slot 182); Military Convert Chance 38, or 25 for three civilisations (slot 281); range 5 and recharge 6 for three civilisations (slots 280, 282). The `.dat` has the min and max conversion time and chance mods per unit (parsed, dropped). The monk's Convert task (104) has work values 4 and 10 (lead: the shortest and longest time of a conversion, in seconds).
- **Unknown:** the formula. Slots 176 to 181 (min and max adjusts) and 77 (resistance) are written by the game's code.
- **Find it:** the executable, task type 104 Convert; measure in DE.

### U-MONK-2 Healing
- **Settled for AoK (0.22.0):** the rate is the task value times the work rate, 2.5 hit points a second; slot 89 multiplies it (`docs/aok-rules.md`). DE's own values stay open for 2.0.0.
- **Known:** the monk's Heal task (105) has work value 2.0 (its unit is not known).
- **Unknown:** the rate and range (slots 89, 90 are written by the game's code).
- **Find it:** the executable, task type 105; measure in DE.

### U-MONK-3 A new monk's faith
- **Ours:** a monk starts with a whole faith (100), so it can convert at once.
- **Known:** the faith field is at +0x44 and the recharge reads it up to 100. The initial value is set where a unit is created, which has not been read.
- **Find it:** the unit creation code of AoK's executable.

### U-MONK-4 A third criterion of resistance
- **Ours:** a target is resistant if its unit id is 448 or 546 or its class is 2, 20, 21, 22 or 53 (the ones that were readable).
- **Known:** the code also tests a byte of the target's master record at +0x97, with 2 or 10 as the interesting values. Which units have it is not known.
- **Find it:** the same executable function (`005313f3` area), by following what writes that byte.

### U-MONK-5 Idle monks and the heal range
- **Ours:** monks only heal when told to. They have no automatic healing of friends nearby.
- **Known:** slot 90 is read as the distance at which healing stops, and 0.1 is the default slack in the code.
- **Find it:** the executable's idle-unit logic.

## Garrisons

### U-GARR-1 Who goes in where
- **Known (the executable, `00537330`):** a building takes a unit by its garrison type and the unit's class: bit 1 villagers (classes 4, 19), 2 infantry and foot archers (0, 6, 44, 45, 46, 50, 56), 4 cavalry (12, 36, 47, 57), 8 monks (18, 42, 43). The Town Centre and towers have 11, the Castle 15. It takes nothing at a fifth of its hit points or less.
- **Ours:** the same classes. A building at a fifth of its hit points or less still takes units in and keeps them.
- **Unknown:** when a building too damaged to take units lets out those it holds; what a transport ship refuses.
- **Find it:** the executable, `00537330` and its callers.

### U-GARR-2 Inside a building
- **Unknown:** the healing rate (the `.dat` has a rate; its unit is not checked), the extra arrows per unit, and garrison repair (garrison repair rate and firepower are in the `.dat`, parsed, dropped).
- **Find it:** measure in DE.

## Technologies and ages

### U-TECH-1 Age requirements and the shadow techs
- **Ours:** DE's ages (and the make-available techs of buildings and units) need other techs, some "any N of" a list (`Tech::requires_count`). The steps between a building and an age are techs that no building researches: DE's "shadow" techs, such as "Shadow Node for Age Two" (any two of: Mill, Saw Mill, Barracks, Mine...). Our game researches such a tech (`Tech::automatic`) at once when its requirements are met. A finished building gives the tech named by its `research_id` (`UnitType::completes`), buildings that stand at the start count, a civilisation has the markers it owns (`Civ::starting_techs`, such as "Khmer requirement") and every player has the Dark Age. Nothing is taken back when a building is destroyed. The converter leaves out markers that nothing can give (`prune_unreachable`, `crates/convert/src/map/techs.rs`).
- **Known:** the structure is all in the `.dat`: `required_techs` and `required_tech_count` of the age techs (Feudal needs the Dark Age and "Shadow Node for Age Two", which needs 2 of 6 building markers), the building's `research_id`, and the techs' `research_location_id` of -1 for the shadow techs.
- **Unknown:** that DE researches a tech without a location the moment its requirements are met, and gives the building's tech at the end of construction (not when it is placed); whether a destroyed building takes its tech back (our reading: no, from how an age is never lost); how a captured or converted building counts.
- **Find it:** measure in DE (build one Mill and a Lumber Camp and see when Feudal unlocks; destroy one and see if it stays); the executable.

### U-TECH-2 Effects the game leaves out
- **Ours:** the converter reports what it leaves out. Not applied: effects that change a player's resource slots (type 1: farm food amounts of Horse Collar, Heavy Plow and Crop Rotation, the market fee of Guilds, the tribute fee of Banking, Cartography's shared vision), multiplications of resource slots (type 6), enabling units (type 2 with b = 1: those units are gated by their requirements instead), modifying techs (type 8), spawning units at the start (type 7: extra villagers, relics, sheep, the Inca llama), tech costs and times (types 100 to 103: Italians' cheaper ages, Magyars' free Blacksmith techs...), and the unit-specific and DE-only types 10, 11, 12, 15, 18, 200, 201, 202 (Slavic team bonus, Conscription and Masonry on buildings, garrison fire and others).
- **Known:** type names are in `xs/Constants.xs`: `cModResource` 1, `cEnableObject` 2, `cMulResource` 6, `cSpawnUnit` 7, `cModifyTech` 8, `cSetUnitAttribute` 10, `cAddUnitAttribute` 11, `cMulUnitAttribute` 12, `cSetTechCost` 100, `cAddTechCost` 101, `cDisableTech` 102, `cModTechTime` 103. `crates/convert/examples/dump_effects.rs` prints samples of each type with the tech that holds it.
- **Leads (not verified):** in the samples, a type 1 effect with b = 0 sets the slot and b = 1 adds to it (Guilds sets slot 78 to 0.15, which the help text confirms; Horse Collar adds 75 to slot 36); a type 101 with c = 2 and d = 0.85 on the age techs matches the Italians' 15 % cheaper ages; the Magyars' type 101 and 103 with d = 0 on the Blacksmith techs match "free". Whether existing farms get the extra food of the farm techs is not known.
- **Find it:** the executable (the code behind each effect type); measure in DE.

### U-UPGRADE-1 What a unit keeps when an upgrade replaces it
- **Known:** in The Age of Kings a unit line upgrade is effect type 3 (unit a becomes unit b). The data shows it replaces the player's unit *type*, not only the units of type a: the Keep upgrades only the watch tower (79 to 235), yet towers already made guard towers become keeps, and each age upgrades a building from its first look (the dock 45 to 133, 47, 51). Hit points of the looks differ for some buildings (barracks 1200, 1500, 1800).
- **Ours:** researching such a technology turns every unit of the player that is of type a, or of what earlier upgrades made of a, into b: on the map, inside buildings and in the training queues; buttons and orders for a then make b (`Sim::current_form`, `upgrade_units`, `crates/sim/src/research.rs`). A unit keeps its share of hit points (rounded down, at least 1) and goes on with what it was doing. A building's look for the next age, which the game does not convert as a unit of its own, becomes effects on the building: hit points multiplied by the ratio of the two looks, line of sight, armour and attack by their difference (`unit_upgrades`, `crates/convert/src/map/techs.rs`).
- **Unknown:** how the executable carries hit points over (share, same damage, or full), whether a unit's current action survives, what happens to a foundation of the old type, and whether the effects of earlier technologies on the new type are kept exactly as the per-player copies of the executable keep them.
- **Find it:** the executable: the handler of effect type 3 (not found yet in the decompiled code; the effect dispatcher is not a plain `switch`).

### U-TECH-3 Civilisation start bonuses (extra villagers, a horse, bushes, a mule cart, the Polemarch)
- **Ours:** none; the civilisation bonuses that spawn units are left out (the converter reports them as "effect type 7 left out").
- **Known:** the bonuses are civilisation-owned techs with no cost and no research place (`civilization_id` set), for example tech 302 "C-Bonus, Start w/ 6 villagers" (civ 6), 554 "Start w/ 4 villagers" (civ 16), 238 "Start w/ Horse" (civ 17), 857 "Start w/ 2 bushes" (civ 42), 925 "Start w/ mule cart" (civ 45) and 1127 "Spawn first Polemarch" (civ 48). Each has one effect of type 7 (`cSpawnUnit`): unit a, at building b, count c. `xs/Effects.xs` line 136 calls it as `xsEffectAmount(cSpawnUnit, unit, 619, 1, player)`, and the bundle names carry the counts (c = 3 for "6 villagers", c = 1 for "4 villagers", on top of the 3 every civ starts with, slot 84). Building 619 is `RTWC1B`, a part of the start Town Center. Their requirements are techs 639 "Town Center Spawn" and 307 "Shadow TC Annex" (any building with `research_id` 307 gives it: the Town Center's annexes 482, 612, 615 and 619).
- **Unknown:** that the tech researches itself the moment its requirements are met (U-TECH-1), what gives 639 "Town Center Spawn" (probably the game when it places the start units), and so whether a later Town Center would give the bonus again. Where the spawned units stand; what a spawn at building 109 (the Town Center, "First Crusade": 5 units) or 104 (the Monastery, "Free Relic") means exactly.
- **Find it:** measure in DE (start a game as the Chinese and count the villagers; build a second Town Center); the executable, spawn effect.

## Vision

### U-VIS-1 Line of sight
- **Ours:** a circle of the line-of-sight radius; for a building it is measured from its centre, plus half its size (`crates/game/src/fog.rs`).
- **Unknown:** DE's shape, and whether buildings measure from their centre or their edge.
- **Find it:** measure in DE.

### U-VIS-2 What the fog remembers
- **Ours:** another player's (and nobody's) buildings and resources stay as they were when they left sight: dimmed as much as explored ground (0.45), no animation, no health bar; what was destroyed meanwhile stays until its tiles are seen again, then is gone without a fall or a sound (`crates/game/src/fog.rs`, `animate_sprites` in `main.rs`). The minimap and the selection panel still read the live unit, and a save keeps no snapshot: after a load a remembered building looks as it is then, and a destroyed one is gone.
- **Unknown:** AoK's own darkening, which animation frame it keeps, and what the minimap and panel show of a fogged building. The data marks what is remembered (`fog_visibility`).
- **Find it:** the executable (the doppelganger objects and `data\shadow.col`).

## Maps

The open questions about random maps (areas, elevation, cliffs, connections and map size) are listed under "Use a real map from DE" in `docs/TODO.md`. They move here as each is worked on.

### U-MAP-1 Map size
- **Ours:** 64 × 64 (`MAP_SIZE`, `crates/game/src/start.rs`).
- **Leads:** DE's sizes depend on the size setting and the player count.
- **Find it:** DE's map scripts and lobby.

### U-MAP-2 The villagers a player starts with
- **Known:** The Age of Kings' scripts (`std_resources.inc`, `land_resources.inc` in `gamedata.drs`) place one `VILLAGER` a player, and every AoK civilisation has `starting_villagers` 3 in `EMPIRES2.DAT`. A standard AoK game starts with 3 villagers.
- **Ours:** the game adds villagers next to the map's first one until the player has the civ's `starting_villagers` (`start_villagers`, `crates/game/src/content.rs`).
- **Find it:** where `EMPIRES2.EXE` reads player attribute 84 when it places the start units, and where it puts the extra villagers.

### U-MAP-3 What AoK's map generator does with its own scripts
- **Known:** the converter now writes AoK's sixteen scripts from `gamedata.drs` (`crates/convert/src/aok/maps.rs`), and the generator runs them. `cargo run -p oar-maps --example map_report -- DATA_DIR arabia` lists what it leaves out.
- **Ours, left out (Arabia and Black Forest, seed 1):** `<ELEVATION_GENERATION>` and `<CLIFF_GENERATION>`, `create_object.group_variance`, `set_loose_grouping`, `max_distance_to_other_zones`, `create_player_lands.border_fuzziness` and `other_zone_avoidance_distance`, `create_terrain.set_flat_terrain_only` and `create_connect_teams_lands`. Every other placement rule is our own generator's (built for DE's scripts), not AoK's: land growth, clump shapes, the player circle (radius 38% of the map) and the map size (120 without `override_map_size`).
- **Find it:** AoK's `RGE_RANDOM_MAP_MODULE` in `EMPIRES2.EXE` (its log strings are there), one command at a time.

## Art

### U-ART-1 The order of a terrain's tiles
- **Known:** AoK's terrain SLPs (`terrain.drs`) hold n² diamond tiles (n from the frame count: 10, 6 for farms, 8 for ice, 3 for farms being built).
- **Ours:** tile (ne, se) of the pattern is frame `ne + n·se`, unprojected into a square texture (`crates/convert/src/aok/art.rs`).
- **Find it:** the terrain drawing in `EMPIRES2.EXE` (how a map tile picks its frame).

### U-ART-2 Foundations and the farm's look
- **Known:** every AoK building names a foundation terrain (Farm1 for a farm, Foundation for most others), and the farm's own graphic `FARM0NNG` (SLP 419) is not in `graphics.drs`: a farm is drawn as its terrain.
- **Ours:** the foundation is drawn over the building's tiles from the start, and taken away with it; the map's tiles do not change. A farm being built is drawn as Farm Cnst1, 2 or 3 for each third of the work, as AoK lays them (`0052d2e0` at placing, `0052e420` while built); a dead farm is drawn as its own foundation, Farm2. Other buildings have no construction graphics yet: a foundation shows the finished building half clear.
- **Find it:** where `EMPIRES2.EXE` sets a tile's terrain when a building is placed, built or exhausted.

## Interface

### U-HUD-1 Which frame of the command icons is which button
- **Known:** `interfac.drs` resource 50721 holds the command buttons' icons (69 frames of 36 by 36).
- **Ours:** the build menus' buttons use frames 30 (hammer and purse: economic) and 31 (hammer and sword: military), Back 0, Unload 2 and the four stances 11, 10, 9 and 50, matched by looking at the pictures (`COMMAND_ICONS`, `crates/convert/src/aok/art.rs`).
- **Find it:** the command button table in `EMPIRES2.EXE`, which gives each button its frame.

## The data itself

### U-DATA-1 Task kind 109
- **Known:** almost every unit in the `.dat` has a task of kind 109, with search mode 1 and search time 3.0. `xs/Constants.xs` gives no name for 109.
- **Find it:** the executable, a switch on the task kind.

## Interface

### U-UI-1 Order of a building's buttons
- **Ours:** the game's own order (`crates/game/src/hud.rs`), not checked against DE's pages.

### U-UI-2 Panel style per civilisation
- **Ours:** the numbers of the architecture sets mapped to folders are leads (m1k design).

### U-UI-3 A building's attack graphic
- **Ours:** the standing graphic only (`crates/game/src/sprites.rs`).

---

## What the executable can answer: most of it is encrypted

The first night run (2026-12-19) found that `AoE2DE_s.exe` is protected by Arxan (the string `ARXAN` sits next to `TAMPER` and `GAMESPEED` in a telemetry list). On disk, **most large functions are encrypted**: of the 7,582 functions of at least 1 KB listed in `.pdata`, 6,130 (17.7 MB) are random bytes and only 1,452 (3.4 MB) are readable code. Ghidra turns the random ones into 46,000 "functions" of bad data. The game decrypts them while it runs.

What this means for the questions below:

- Static reading reaches only the readable minority: the XS script functions, library code, the interface, and small helpers. The rules that matter (damage, gathering, building, conversion, the game-speed factor) are most likely in the encrypted part. A search that finds nothing does not show that the rule is not in the executable.
- The list below is still the order of importance, but for each entry the first step is to check whether its function is readable at all.
- Getting the encrypted code means either running the game and dumping its memory (needs DE running, Arxan decrypts only what runs and may encrypt it again, and attaching a debugger to a protected game risks the account when online), or undoing Arxan's encryption, which circumvents the game's anti-tamper protection. Neither is done without the user's decision. Measuring in DE answers the same questions without touching the protection.

## What to get from the executable, in order

The order weighs how much of the game a rule touches against how likely the executable is to answer it sooner than a measurement in DE. The `Q` number is the question's file in the night run's results (below).

1. **U-TIME-1 game speed** (Q01). Every rate in the game depends on it. There is no 4-byte float 1.7 anywhere in the executable's data, so the lead is either a double, a value computed at run time, or wrong.
2. **U-ECO-1 builders** (Q02). Every building's construction: how several builders add up, and what slot 195 does.
3. **U-ECO-3 gather accumulation** (Q03). Every resource gathered: slot 64 and what happens to the fraction of a load.
4. **U-COMBAT-1, U-COMBAT-4 damage** (Q05). Every fight: whether hit points keep fractions, where the minimum of 1 applies, and how bonus damage resistance works. U-COMBAT-2 and U-COMBAT-3 are in the same function.
5. **U-DATA-1 and U-ECO-4, the task switch** (Q13). The code that dispatches on the task kind leads to every task's rules, kind 109, and the meaning of the search fields.
6. **U-MONK-1 conversion** (Q04). The formula and slots 176 to 182 and 77.
7. **U-MONK-2 healing** (Q09). Rate and range: task 105, slots 89 and 90.
8. **U-COMBAT-7 choosing targets.** Stances, `attack_priority` and the search radius (no Q yet: find it from the task switch).
9. **U-ECO-8 market and U-ECO-9 tribute** (Q06, Q07). How the 0.3 fees apply and how prices move.
10. **U-ECO-10 relics, U-ECO-11 repair, U-ECO-12 trade** (Q08, Q10, Q11).
11. **U-ECO-13 resource slots of unknown meaning** (Q12).
12. **U-COMBAT-8 splash, rear and flank, charge** (Q05).
13. **U-ECO-7 livestock** (Q14) and **U-ECO-6 grazing and fleeing** (Q15).
14. **U-MOVE-1 to U-MOVE-3 movement** (Q18). Collision and formations are large systems and slow to read statically; measure in DE first.

The rest (U-PROD, U-GARR, U-VIS, U-COMBAT-6, U-COMBAT-9, U-COMBAT-10, U-ECO-5) is quicker to measure in DE than to find in the executable. Q16 (production) and Q17 (defeat) are searched anyway.

## The original Age of Kings as a Rosetta Stone

The user supplied the 1999 *Age of Kings* install (`~/Downloads/AOE2`). Its game executable `GAME/EMPIRES2.EXE` (2.5 MB) runs on the same Genie engine DE still uses, and is **not encrypted**: the CD's SafeDisc only gates running the game (it wraps the entry point; the `SECDRV.SYS` driver checks the disc), while the code section is plaintext. Static disassembly never touches SafeDisc, and the game is not run.

It decompiles cleanly: 7,388 functions in about a minute (`~/oar-re/aok/`, project `proj`, decompiled C in `decomp/`, index in `results/index.tsv`; `import.sh`, `decomp.sh`, `refsto.sh`, `decompat.sh`, `listing.sh` drive Ghidra; reuse `~/oar-re/night/scripts/show.py ADDR results/index.tsv`). It keeps the engine class and method names in debug strings (`RGE_RANDOM_MAP_MODULE::`, `TRIBE_Screen_Options::draw`, `World: new_game`, `diam_map::draw_objects`), the same families DE leaks through RTTI.

**What it is for, and its limit.** AoK gives the unencrypted *shape* of each Genie algorithm and the fields it reads. It is a lead, not the answer (CLAUDE.md): DE rebalanced the engine, so every number and any changed rule is confirmed against DE (its readable code, or a measurement) before it settles an entry. The workflow per rule: read the algorithm in AoK, find DE's version of the same function in the readable DE code (guided by the class names, field offsets and the algorithm shape), read DE's constants there, and measure in DE only for a constant that sits in an encrypted DE function.

**First dig (combat), proof that it works.** The elevation damage multiplier is `FUN_00534700`: 1.25x when the attacker is higher, 0.75x when lower (the famous AoK values; must be confirmed in DE). `FUN_005313f3` combines it with unit-versus-building multipliers held in globals. Both are called through a vtable (slot referenced at `0x627950`), so the full attack-versus-armour damage loop is reached by resolving that vtable: the next focused step.

## The night run

`~/oar-re/night/night.sh` runs unattended (as the user service `oar-ghidra-night`, which keeps the machine from sleeping) and needs no language model:

1. Decompiles all 140,664 functions into `~/oar-re/night/decomp/` (5 processes; resumable).
2. `scripts/finder.py` ranks candidate functions for each question in `~/oar-re/night/results/`: `MORNING.md` (the summary), `Qnn-*.md` (each candidate with its C), `getters.md` (the resource-slot getter, found by the constants passed to it, and the functions that use each slot) and `floats.tsv` (the float constants each function uses, resolved from the data section).
3. Retries the functions that timed out, with 10 minutes each.
4. Runs a longer analysis (4 hours) on a copy of the project, decompiles the functions it adds, and ranks again.

Progress is in `~/oar-re/night/night.log`. `scripts/show.py ADDR` prints one function; `listing.sh OUT ADDR...` prints the machine code of functions (the decompiler hides values returned in float registers). The results are candidates, not answers: each is read and checked before an entry is settled.

**Result of the first night:** pass 1 decompiled 140,123 functions (46,000 of them encrypted, see above). The extended analysis ran out of Java memory after 2 hours, and most of what it would have added is encrypted anyway. The search found no rule. Its candidates for the task switch (`FUN_140de3ee0`) and for game speed were library code (a JSON parser and RPC plumbing). The slot-number searches did not work until the way DE stores slots was found (below).

### Arxan reconnaissance (2026-12-19): cracking is the wrong first move

Probed the protection to judge whether to crack it. Findings:

- **It is a real block cipher, not a weak scheme.** About 35 % of `.text` is high-entropy; a 16 KB encrypted sample has 41 duplicate 16-byte blocks, the signature of an ECB-mode block cipher (AES-class), not a repeating XOR. The decryption key is built at run time by the obfuscated loader (`VirtualProtect`, `VirtualAlloc`, `VirtualQuery` are imported; `IsDebuggerPresent`, `SetUnhandledExceptionFilter` and `bcrypt`/`CryptAcquireContext` too). No call to `VirtualProtect` resolves in the readable code, so the decryptor sits in the obfuscated stubs.
- **Static unpacking: low odds, high effort.** It needs the cipher and the run-time key, and there is no public unpacker for this protection. Weeks of work with no guarantee.
- **Runtime memory dump: more feasible but partial and risky.** The protection heals (re-encrypts) code after it runs and watches for a debugger, so one dump holds only what ran; the executable reports a tamper status to DE's servers, so it is offline-only and may flag an online account. This is the user's decision, not something this project tooling does.
- **The decisive finding: most game logic is already readable.** Of 140,123 functions, 20,777 are real readable logic (>= 200 bytes) spread across the whole image, including 28 substantial functions that manipulate unit types (via the type decode `(*(unit+0x10) - 0x4ef290fb1bb31c56)`, a 16-bit variant `^0x17c0` at `-0x4ef290fb1bb31c1e`). `GamePC::updateFrame` (1 KB) is readable. The encrypted ~35 % is most likely anti-tamper, anti-cheat and networking, not the simulation.
- **Why the first night found nothing:** the search used wrong anchors (it hunted a resource-slot getter that does not exist, because DE reads slots inline with the XOR obfuscation above). The rules are probably in the readable code, not behind the encryption.

**Conclusion: do not crack Arxan.** Re-mine the readable functions with the right anchors (the unit-type and slot decode constants, the engine class names `TRIBE_Master_Combat_Object`, `WorldPlayerBase`, `RGE_*`, and the unit field offsets such as `+0x168`, `+0x90`, `+0x98`). Reach for a runtime dump only if a specific rule turns out to be in an encrypted function, and only with the user's go-ahead. Engine class names and field offsets make the readable code far easier to follow than raw `FUN_` addresses.

### Found in the readable code

- **Player slots (`Civ.resources`) at run time.** The player object comes from `FUN_1416026d0(FUN_140d6c9e0(_DAT_1443552b8), player)`. Its slot count is at `+0x90` and a pointer to the slot array at `+0x98`. Each slot is one encrypted 64-bit value at `array + slot * 8`. Decoding: `((raw ^ 0xa8cf267a3f737c66) + 0xfbd53bd68903310b) ^ 0xa9834b738a7dd167`, then the low 32 bits are a float (the setter reverses it: `((bits ^ 0xa9834b738a7dd167) + 0x042ac42976fccef5) ^ 0xa8cf267a3f737c66`). Only 17 functions in the executable contain these constants, so code that reads slots 195 (construction), 64 (gathering) or 191 (relics) is in the encrypted part. The readable readers are the XS getter and setter (`FUN_14181b610`, `FUN_14181c300`) and users of slot 6 (current age, `FUN_140b49c00`, `FUN_14150a0e0`), 7 and 14 (relics and monuments captured, XS), 82 (`FUN_14155adb0`) and 86 (research time modifier, `FUN_141817370`).
- **Names of slots** come from DE's strings `15000 + slot` (`resources/en/strings/key-value/key-value-strings-utf8.txt`).
- **Not found:** no float 1.7 exists in the data sections (U-TIME-1); the lead may be wrong or the factor is computed.

## Working in the executable

- **Project:** Ghidra 12.2 (needs Java 25) with the project `~/oar-re-proj`. Analysis was run with the constant reference and switch analysers turned off; it stopped at its time limit, so the cross-references are incomplete.
- **Decompiling:** the script `DecompileRefs.java` (in `~/.cache/oar-re/scripts`) decompiles an address range, the functions that refer to an address, or the function at an address.
- **Found so far:** the code behind DE's XS functions is at `0x141815000` to `0x141820000` (138 functions, decompiled to `~/.cache/oar-re/out/xs_range.c`), found through their error messages such as "Unit ID %d is of the incorrect master type" (`0x143311b40`). Unit lookup: `FUN_141616cf0(FUN_140d6c9e0(_DAT_1443552b8), id)`. A unit's type record is `*(unit + 0x10) - 0x4ef290fb1bb31c56`, with the master type at `+8` (70 creatable, 80 building).
- **What makes it slow:** no symbols and no game class names, encrypted fields (`field ^ K1 ^ K2`, `pointer + K`), virtual calls, and functions split into chunks. Count on hours per rule.
- **A good way in:** start from an XS function that reads the value (the 190 XS signatures are in `~/.cache/oar-re/xs_signatures.txt`), or from a resource slot number or task type number used as a constant, then follow the field to the code that uses it.

## U-FELLED-TREE-1: when a tree lies, and what is left

AoK's tree has a dying graphic (the trunk lying, `TREEA_SN`, two still variants) and a dead unit (the stump). The data does not say when a tree changes to the lying graphic. **Stand-in, from the user's description of AoK:** a tree lies felled from the first wood taken off it and until it is empty, drawn with its dying graphic (the left or right variant from the tree's unit id) and no longer blocking: units walk across it, so they can reach the next tree in a forest. When it is empty the tree is gone and only its stump is left, drawn alone, passable, and staying for ever (the data holds no lifetime for it: the user's decision, see `docs/aok-vs-de.md`). Source to read: the executable's resource-depletion and dying-unit code.

## U-BUILD-LINE-1: how a dragged wall is laid out

Walls (unit class 27) are placed by dragging. The game lays a foundation on every tile of a Bresenham line between the tile where the drag starts and the tile where it ends (`line_tiles` in `crates/sim/src/build.rs`), skips tiles where nothing fits without a message, and stops at the first segment the stockpile cannot pay for, so as many segments as are affordable get built. Whether AoK's drag is a straight or diagonal line, whether it snaps to the axes, how it treats a tile that does not fit, and what it does when the money runs out part-way are not read from the executable. The palisade gate is assumed to be class 39 like the other gates (not checked in the data file). Source to read: the executable's wall-placement code.

## U-WALL-LINK-1: which wall graphic a segment shows

AoK's wall graphics (`WALL1NNG` palisade, `WALL2NNW` stone, `WALL3NNW` fortified) have five angles that are not directions: the frames are 0 a run along the north-east tile axis, 1 along the south-east axis, 2 a tall post, 3 a run across the screen, 4 a run up the screen (read by looking at the exported frames). The executable's code that picks the frame from the neighbours is not read. The game (`wall_variant` in `crates/sim/src/build.rs`) looks at the eight tiles around a wall: a wall of the same type or a gate on one of the four lines (both ways of each line) shows that line's frame, an end piece too; two or more lines (a corner, a junction, a cross) or none at all show the post. Foundations count as neighbours, and so do other players' walls. Towers do not join walls. Source to read: the executable's wall-placement code.

## U-HUD-2: panels, buttons and frames of the Age of Kings ruleset

AoK draws its in-game interface as whole background pictures per screen size (`interfac.drs`), which the game's layout (placed panels, sliced buttons) cannot use. The converter draws the panels, button frames, age shields, stat icons and minimap/menu buttons itself in plain bevelled colours (`crates/convert/src/aok/interface.rs`), and takes only the unit, building, technology, resource and command icons and the cursors from AoK's SLPs. Building icons come from SLP 50706 (one of four per-style sets, 50705 to 50708, the others not compared). There is no AoK font file (the original uses system fonts), so the game's default font is used. Source to read: how the original cuts its panel pictures and which fonts it asks for.

Resolved for the game screen: `interfac.drs` holds the in-game interface as whole-screen SLPs with the palette 50500, drawn over the map and transparent elsewhere: 51101 to 51113 at 800 x 600, 51121 to 51133 at 1024 x 768 and 51141 to 51153 at 1280 x 1024, one per civilisation in the data file's order (the civilisation's 1-based position adds to the first id; 51106, the red dragon, is the Chinese and 51113, the knotwork, the Celts; the others were matched by the order only). Each has the resource strip at the top left (five boxes, 388 pixels: wood, food, gold, stone, population, with their icons), the strip's pattern going on to the right, and the bottom panel (145, 175 and 218 pixels high): the dark area of the commands, the parchment and the minimap's diamond. The `.bin` bitmaps 50401, 50402, 50408, 50409 and 50411 are the minimap's diamond masks, not frames. The converter cuts the screens into top and bottom pieces (`ui/aokhud/<width>/<civ>_<piece>.png`); the game stretches the middle of the bottom panel and the strip to the window's width. The positions of the dark area, the parchment and the diamond inside the pictures were measured on the pictures (`crates/game/src/aok_hud.rs`), not read from the executable, and so were the age's name and button places (AoK's own are not known). Still drawn by the converter: the menu, diplomacy and minimap buttons (placeholders), whose original pictures were not found among the SLPs.

## U-HUD-3: villager menus and default keys of the Age of Kings ruleset

The key of each unit, building and technology is the letter in AoK's language file that its data record names. The split of a villager's buildings into the economic and military menus (`ECONOMIC` in `crates/convert/src/aok/hotkeys.rs`; the data file gives each building its slot in the builder's panel, 1 to 13, which the menu's order follows, but the slots of the two menus overlap and nothing in the file names the menu; walls, gate and towers have no one-letter key and are still in the military menu), the keys of the menu buttons (Q, W), repair, stop, garrison, ungarrison, the control group keys (digits, Ctrl and Shift digits) and the idle villager key (.) are the Definitive Edition's menus and AoK's well known defaults, not read from the executable. Source to read: the executable's command panel and hotkey table.

## U-SND-1: sound events and music of the Age of Kings ruleset

Units, graphics and building sounds are found through the data file's sound table and played from `sounds.drs`. The interface and game events (button click, error, age up, civilisation jingle, under attack) are not named in the data file; only `tech_researched` is mapped (to `ready.wav`, by its name). The rest and the sounds of `interfac.drs` (50300 to 50367) wait for the executable's sound table. The music is MP3 in `GAME/SOUND/STREAM`, which the game cannot play yet, so there is none. 35 sound files the table names are not in `sounds.drs`.

How often a sound plays is read from the executable (`0x51ff10`: each file's chance in the data file is a percentage, and the rest is silence). Two things it does are not copied: it fades a sound by its screen distance from the view (`0x52c240`: full within 1000 pixels, then fading; ours is heard up to three view half-widths away), and it takes a graphic's own `replay_delay` (boar 0.5 s, wolf 1 s) into the animation's loop, which ours does not.

## U-DELETE-1: deleting a foundation, a building or a unit

AoK's Delete key kills the player's selected objects. The game sets their hit points to 0 and lets the tick's death clean-up remove them (carcass, garrison ejected, defeat check); no refund is paid, also for a foundation. Whether AoK refunds some of a foundation's cost, and whether the Wonder or other units are barred from deletion, is not read from the executable. Source to read: the executable's delete-object command.

## U-CHEAT-1: the cheat codes and their enabler

**Ours:** the chat line (`crates/game/src/chat.rs`) takes cheat codes only after the player has said `i am weak`; that enabler is the user's decision, not AoK's. Codes work in single-player games only (a multiplayer game refuses them with a message; no lobby option), and the gate is in the game, not the simulation: the simulation runs a `CommandPayload::Cheat` or `Resign` from any peer. Implemented: `cheese steak jimmy's` (+1000 food), `lumberjack` (+1000 wood), `robin hood` and `coinage` (+1000 gold), `rock on` (+1000 stone), `i r winner` (every other player defeated), `black death` (every unit and building of the other players dies), `resign` and `hari kari` (the player resigns), `marco` (the whole map is marked explored on the player's screen) and `polo` (the fog is lifted: everything is seen live); the last two act on the client's fog only, so buildings stay unseen under `marco` until a unit sees them (stand-in). Not implemented: the codes whose effect the game lacks (cars and other units AoK's list has, `aegis`'s instant production, `steroids`, `photon man` and the rest).
**Known:** the strings are not plain in `EMPIRES2.EXE` or `LANGUAGE.DLL` (only the AI's `ri-coinage` was found), so the list and amounts come from memory of the game.
**Find it:** the executable's chat-line handler, where the codes are likely checked by a hash or an obfuscated table.

## U-CHAT-1: who hears a chat line

**Ours:** a chat line goes to every other player and shows as `Player N: text` for 8 seconds in the message area; the sender's colour and the allies-only prefix are not done, and the line is not saved or replayed.
**Find it:** the executable's chat handler and its string table (the team chat prefix).

## U-FARM-RENEW-1: automatic renewal of an emptied farm

Ordered by the user; AoK has no such rule. The game renews a farm at the tick it empties when its owner can pay the farm's whole cost at that moment; the farm takes its full food at once. There is no per-player toggle, and no queue for an owner who lacks the wood later (the farm is dead, as in AoK). DE's exact rule (when it pays, whether it waits for wood) is not read.

## U-AI-1: what AoK's computer player does that ours does not

**Known:** the levels are read from the AI scripts (`gamedata.drs`, the "petersen" `.per` rules) and `EMPIRES2.EXE`: difficulty is 0 (Hardest) to 4 (Easiest); the attack timers, `unit-max`, enemy-sighted response, age, house and upgrade gates in `crates/ai/src/level.rs`; Hardest's 500 of each resource per age (`005904dd`) and over and over in the Imperial Age. Not taken over yet:

- The scripts' random personalities (`rush-control`, `combat-arm`, diplomacy, taunts, resigning, walls, towers, monks, siege, navy, the market).
- `ability-to-dodge-missiles` and `ability-to-maintain-distance` (100 on Easiest down to 0), `sn-consecutive-idle-unit-limit`.
- The executable's unit-level effects: on Easy and Easiest a computer player's unit looks for targets only within a half or a third of a range (`00584b90`), and repairing is scaled by a difficulty byte (`0052dc20`).

**Stand-in:** the AI's own play (`crates/ai`): the villager counts to save for an age (22, 28, 40), gatherer shares, building order and target choice. It also sees the whole map, where AoK's explores, so it never has to scout for what is left of an enemy.

**Attacking (read from the "petersen" attack rules):** waves wait for 10 soldiers at home, 20 against an enemy with more than 10 soldiers, a castle, over two towers or a second town centre, and 30 against one with more than 20, over four towers, a second castle or a third town centre; from a full population 75 in a hundred go; a player without villagers sends everyone after 10 minutes; the waves go on while the town is under attack. Not taken over: the scripts hold attacks back without siege, send 15 in a hundred of the population against a wonder or captured relics or when far superior, and resign when almost wiped out. There is no wonder or relic victory yet, so nothing answers or pursues one.

**Beyond AoK, because the user asked for the computer to go for the victory condition:** soldiers attack only what Conquest asks to destroy (walls and gates only when nothing else can be reached) and only what they can get to; Hard and Hardest go for villagers and the buildings that train before the rest; an enemy with fewer than 5 soldiers and no castle or tower gets every wave whatever its size on Moderate and up, and on Hard and Hardest every idle soldier at once. Whom AoK's executable picks as a target is not read, so these are stand-ins for that too.

**Find it:** the rest of the `.per` files; the three functions named.
- **Ours, town bell:** the computer player rings a Town Center's bell while something of its own within 8 tiles of it is under attack, and calls the villagers out when no enemy that fights is that near. Asked for by the user; AoK's computer player was not checked for it.
- **Ours, resigning:** with no unit that moves and counts for Conquest, nothing in a queue and nothing it can afford to train, it resigns. AoK's computer player resigns too; its exact conditions were not read.

## U-FLEE-1: units that walk away when attacked

**Known** (`EMPIRES2.EXE`): the unit's AI is picked by its class (`00535ee0`); the attacked notification (500) goes to it. A human player's villager (`00585060`): an enemy's blow makes it keep its order on a stack, walk `00416610`'s distance (twice its speed in tiles, away from the sum of the offsets to those that attacked it, with up to 5 tries 3 tiles around where it cannot go) and take the order up again, unless it walks where it was sent (or orders 717 and 718), attacks, or (order 713, gather) is in action states 12 or 15; a gaia attacker is fought instead. Trade carts and cogs (`00586b30`) and fishing ships (`00587470`) walk away only without an order when a human's, with one too when a computer's; transports (`005870b0`) and monks (`00417a40`) only without an order; livestock (class 58) have no unit AI and never move. Computer players' villagers ignore the notification in the unit AI (their tactical AI answers; `00585c50` sends a villager into a Town Center or tower within 10 tiles, else it walks).

**Ours:** the above for a human's units (`crates/sim/src/flee.rs`), and computer players' units take a blow the same way (their AoK reaction is not read). Asked for by the user, beyond AoK: trading carts and fishing ships at work walk away and then go on; livestock walk away from anyone but a gatherer. The villager's order 713 states 12 and 15 are taken to be hunting moves and not modelled. Not built: AoK's idle friends within 3 tiles going for the attacker (`00417250`), and the neighbours that flee with a computer's unit under a warship's fire (`00416610`).

**Find it:** the computer player's handling of notification 0x201; the action states behind vtable slot `0x150`.

## U-SCROLL-1: scrolling with the mouse at the screen's edges

Read in `EMPIRES2.EXE` (the main view's scroll, `005df040`): the pointer scrolls when it is within a margin of the window's edge (program info `+0x8c8`), only while the game is in the foreground and neither mouse button is down; both axes apply at once, at the same speed in screen pixels; the step grows with the elapsed time over the "Scroll Speed" option (`+0x8d4`, 10 to 200) up to a cap (`+0x8d0`). `cursors.slp` has no scroll arrows.

The "Scroll Speed" option runs from 10 to 200 (`0041be90`). The view's centre is kept from 0 to the map size less one on each axis (`004aca30`); built.

Not read: the margin's width, the default speed and the cap (set at run time). Stand-ins: a margin of 4 pixels, and the arrow keys' speed, with no option to change it. The pointer is confined to the window during a match, as the original full screen held it.
