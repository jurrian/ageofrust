# What The Age of Kings does: rules found and the coverage audit

The reference for the 1.0.0 rules is the original game (`docs/roadmap.md`). Its executable is not encrypted, so its rules can be read. This is what has been read so far, what it says, and where the game stands against it. Nothing here is copied from the game: each entry is a rule, a number and where it was found. The decompiled code stays outside the repository (`~/oar-re/aok`: the Ghidra project, the decompiled C and the search scripts `aokfind.py` and `ctx.py`), because the repository is public.

Addresses are those of `GAME/EMPIRES2.EXE` (the disc version, data version 11.5).

## How much is in the code, and how much in the data

The executable holds 405 distinct floating-point constants. Almost all are data-format version checks (9.01 to 11.49), trigonometry tables and screen layout. Only a handful are gameplay rules. **The rules of the original game are mostly in its data file**, which the converter already reads; the hard-coded part is short. So covering the data covers most of the game, and the audit below is about the short hard-coded list and about the mechanics the data only names.

## Rules found in the code

| Rule | The original game | Found at | Our game |
|---|---|---|---|
| Game speed | Three settings: Slow 1.0, Normal 1.5, Fast 2.0 (labels from the language file, strings 13101 to 13103); a game starts at Normal; the speed is changed with a synchronised command. The data's times are game seconds, and game seconds pass at this many per real second. | `004e3140`, `004fd4a0`, `0051d500`, `005acdd0`, `0058df50` | Done in 0.21.0 at Normal (1.5): `GameData::game_speed`. The multiplication itself was not read in code; the labels and the values are. Slow and Fast are not offered. |
| Elevation damage | Damage is multiplied by 1.25 when the attacker stands higher than the target and by 0.75 when lower. | `00534700` | Not done: our maps have no elevation. |
| Attacker and target state multipliers | A further 1.1 or 1.2 on the attacker's damage, by a state of the attacker, and, against buildings, the same state of the target divides by the same number (0.909, 0.833). | `005313f3` (the numbers are at `0x621494`, `0x623e70`, `0x6277bc`, `0x6277c0`) | Not done, and the meaning of the two states (object fields at +0x1f0 and +0x1f4) is not known yet. Open entry below. |

The two multiplier functions are called through a virtual table, so the routine that adds up attack against armour and applies them has not been reached yet. It is the next thing to read.

## Coverage audit: task kinds

A unit's data lists the tasks it can do. These are the kinds AoK's units use (the census is `cargo run -p oar-convert --example aok_tasks -- <AoK folder>`), with what our simulation does with each.

| Task | Meaning | Units | Our game |
|---|---|---|---|
| 3 | garrison | 159 | partly (who enters where is `U-GARR-1`) |
| 5 | gather, rebuild | 13 | yes |
| 7 | combat | 168 | yes |
| 13 | guard | 130 | no |
| 101 | build | 3 | yes (builders add up linearly, `U-ECO-1`) |
| 110 | hunt | 8 | yes |
| 6 | graze (animals) | 10 | prey flees by a stand-in (`U-ECO-6`) |
| 104 | convert | 6 | yes (0.22.0, see "Monks" below) |
| 105 | heal | 5 | yes (0.22.0, see "Monks") |
| 106 | repair | 2 | buildings yes (0.22.1, see below); ships and siege no |
| 107 | get auto-converted (livestock, relics) | 2 | livestock yes (0.25.1, `U-ECO-7`) |
| 111 | trade | 6 | yes (0.23.0, see "Trade") |
| 131 | trade off the map | 4 | **no** (the carts have it; unread) |
| 120 | wonder victory | 1 | **no** |
| 125 | unpack and attack (trebuchets, siege) | 5 | yes (0.24.2), the time is a stand-in (`U-SIEGE-1`) |
| 132, 135, 136 | pick up, take, drop a unit (relics) | 3, 4, 11 | 132 and 136 yes (0.25.0, gold rate a stand-in, `U-RELIC-1`); 135 (kidnap, for scouts and light cavalry) **no** |
| 12 | unload a ship | 3 | yes (0.24.0): transports carry units; fishing, fish and ship combat on water are **not** checked yet |
| 21, 121 | make (farms) | 2 | partly (farms, no reseed) |
| 122 | loot | 6 | **no** |
| 109, 10, 11 | not named in the data | 177, 2, 6 | not known |

So the answer to "is everything important covered" is **no**. The economy, the fight and (since 0.22.0) conversion and healing are covered; repair, trade, relics, siege unpacking and ships are not.

## Trade

Read from the executable: the trade action (`0054b2b0`), the buy and sell commands (`0058d400`, `0058d3c0`, routines `005a4c50`, `005a4b70`), the price step (`005ce560`), the world's prices and their limits (`005c85d0`, `005ce280`, `005ce3f0`), the Market's panel (`004e6c30`, `004e1850`, `004e7e40`) and tribute (`0058bf30`). A lot is 100. The prices are the game's, shared by all players: food and wood start at 1.0, stone at 1.3, each purchase raises a price by 0.03, each sale lowers it, between 0.2 and 99.99, and it returns to its start when they balance. Buying costs `100 × price × (1 + fee)` gold, at least 25, selling pays `100 × price × (1 − fee)`, fee being the trader's slot 78 (30 %). The panel's second row is "Sell:" and then wood, food, stone; the third "Buy:" and the same. A click trades one lot: the handler has no Shift-click for more. Trade carts and cogs trade only with another player's Market or Dock and are paid `2 × (d / W + 0.3) × rate × d` when back at their own. Tribute adds slot 46's fee on top. The open points are `U-TRADE-1`, `U-TRADE-2` and `U-TRADE-4`.

## Town bell and back to work

Read from the executable (command `0x7f`, `005a38c0` ring and `005a3c10` call off; `0x80`, `005a3e70` back to work; `00537880`, `00538150`, `00538200` the remembered work).

- **Ring** (a Town Center's button, hotkey B). Takes the player's villagers (class 4) and finished Town Centers, towers (class 52) and Castles in a square of 25 tiles around that Town Center, in that order of buildings. In rounds of squared distance 5, 10, … 625, each villager is sent into the nearest building with room as soon as it is within the round; who is further than 25 tiles from every building with room stays. Each building in the square is marked as rung.
- **Remembered work.** A villager sent into a Town Center, tower or Castle, by the bell or by hand, remembers what it worked on, else where it stood. Any other order, or unloading it, forgets this.
- **Call off** (the same button on a rung building). Villagers with remembered work in the buildings of the square come out, and they and those still on the way take it up again.
- **Back to work** (hotkey W, shown on a Town Center, tower or Castle with villagers inside) lets that building's villagers out and returns them to their work.
- **Looks and sound.** Command icons (SLP 50721) 49 (bell), 61 (bell rung) and 64 (back to work); sounds 50357 and 50358 of `interfac.drs`. AoK plays them at each building for whoever sees it; we play one, for the owner.

## Damage

Read from the executable (`004356f0`, the damage of an attack on a unit; `00533ff0` applies it). A hit is, for each attack class listed, `(attack − armour) × m`, where armour is the target's value for that class or its default armour; only classes with a positive result count; the results are added and, if there was any attack and the sum is below 1, it is 1. Hit points are fractions (a float), so nothing is rounded. Our rule is the same, and rounds only where a multiplier makes a fraction (there is none yet). `m` is 1 times an elevation factor (1.25 from higher ground, 0.75 from lower; our maps have no height) and a factor from what is garrisoned in a shooting building (`U-COMBAT-16`).

## Repair

Read from `00548bc0` (the action's update) and `0052dc20` (the building's repair). A builder adds hit points at the task's value (1.0) times the repairing villager's work rate (12.5) a second, never above the maximum. Each hit point costs, of every resource in the building's price, price / (2 × maximum hit points), so a full repair costs half the price. The repair stops when the player cannot pay. The executable also scales the rate by a difficulty byte for computer players, which is not modelled.

## Monks

Read from AoK's executable (class tables `0x628368` convert and `0x6287cc` heal; the begin check `0053f670`, the chant update `0053fe60`, the faith recharge `005336c0`, the heal tick `00542e00`) and from the data. The numbers are AoK's own, read from `EMPIRES2.DAT` by the converter. "Slot" is a number in the player's attribute table; AoK and DE number them alike.

- **Faith.** A monk has faith from 0 to 100 and converts only at 100. Its owner's slot 35 recharges it each second (1.6 in the data; Illumination sets 3.0). A successful conversion resets it to 0. A new monk starts with a whole faith (U-MONK-3).
- **Who may convert.** The owner needs slot 67, which the "Conversion enabler" sets to 1 for every player as soon as the Dark Age has set it to 0 (the converter writes that technology as an automatic step since 0.22.0; it has no research building). Converting monks needs slot 27 (Atonement), buildings, towers and siege need slot 28 (Redemption). Never convertible: Town Centres, Castles, Monasteries, Fish Traps, some other buildings, walls, gates and livestock.
- **The chant.** One round per monk reload (1 s; 0.5 s against buildings and siege). Before the shortest chant it always fails. The shortest is the task's work value (4 s) plus slot 176 of the owner plus slot 178 of the target's owner. After the longest (12 s plus slots 177 and 179) it always succeeds. In between each round succeeds if a roll of 0 to 100, times the target's resistance, is at most the monk's accuracy (25). The resistance is 3 for scouts, light cavalry, ships and a few others, plus slot 77 of the target's owner when set. Buildings and towers use slots 180 and 181 for the times (15 and 25 s) and slot 182 for the chance (20).
- **Healing.** A monk heals 2.5 hit points a second (the heal task's value 2 times the monk's work rate), times the owner's slot 89 where that is above 0 (Byzantines: 3). Range is contact. Buildings and siege are not healed.
- **Conversion changes the owner.** A converted building lets everyone inside out; its queue is dropped.

## Coverage audit: what the player can build, train and research

Measured with `cargo run -p oar-convert --example aok_parity -- <AoK folder>` against AoK's own data (the tech tree, the train and build locations, the hidden enabling techs).

| Check | Result |
|---|---|
| Buildings a villager builds | AoK's tech tree lists 28 buildings. 26 are in our villager's list. The other two are not builder buildings: the starting Town Centre (109; the buildable one is 621, which is in the list) and the Fish Trap (built by the fishing ship). Nothing is in our list that AoK's data does not give the villager. |
| Unique units | Each of the 13 civilisations has exactly its own unique unit and no one else's. |
| Town Centre | **Was wrong, fixed in 0.21.1:** the Town Centre a villager builds trained and researched nothing, as only the starting one (109) did. The data makes them one family through the head unit (621); a family now shares what it trains and researches. The same holds for the gates and other variants that name a head unit. |
| Enabling technologies | **Was wrong, fixed in 0.21.1:** Hand Cannon, Bombard Cannon, Scorpion and Cannon Galleon, technologies that only enable a unit, were not converted, so the units behind them could not be unlocked (the Hand Cannoneer needed the Turks' free Chemistry). Of the 107 technologies AoK lets a player research, all 107 are now in our data. |
| Unit availability by age and technology | Each trainable unit requires the technology the tree names. Several of those technologies carry odd names (AoK's hidden steps are named by the chat taunts their string numbers point to); they work, the names are noise. |
| Per-civilisation disabling | Applied from each civilisation's tech tree bundle. Only the unique units were checked against known facts; a full per-civilisation comparison of buildings, units and technologies is still to do. |

## Coverage audit: the engine's classes

The executable has 156 classes (virtual tables) with 1,911 distinct virtual methods. Every one now has a decompiled body (about half were never defined as functions, among them the damage helper; `~/oar-re/aok/scripts/vtables.py` finds the tables and `DecompileList.java` decompiles the methods, outside the repository). Sorting them automatically did not work: the graphics, sound and network calls are not named in the decompiled code, so 45 classes came out as interface by their strings and 111 stayed unclassified. So the guarantee "no function is missing" cannot be had by counting functions; it has to come from the lists the data and the engine name outright, which are complete by construction. Those are in the tables of this file: task kinds, unit classes, effects, commands, availability.

### Unit classes

The classes AoK's units have (`cargo run -p oar-convert --example aok_classes -- <AoK folder>`). Our simulation reads a class only for farms (49), trees (15), prey (9), boars (10), livestock (58), buildings (3) and towers (52); everything else it does through tasks. The classes that carry a mechanic we do not have:

| Class | Units | Mechanic | Our game |
|---|---|---|---|
| 18 | monks | convert, heal, pick up relics | yes (0.22.0, 0.25.0) |
| 43 | monks carrying a relic | the relic walks to a monastery (task 136) | **no** |
| 19, 2 | trade cart, trade cog | trade (tasks 111, 131) | **no** |
| 20 | transport ship | carries units (task 12) | **no** |
| 21, 22, 53, 55 | fishing ship, warships, other ships | ships, fishing | no ships at all |
| 51, 54 | packed and unpacked trebuchet | unpack and attack (task 125) | **no** |
| 36 | cavalry archers and other mounted ranged units | firing on the move | partly |
| 59 | king | regicide victory | **no** |
| 37, 30, 14 | doppelganger, flags, rubble | scenery | not needed |

The other classes (infantry, archers, cavalry, siege, buildings, walls, gates) are covered by the data and the combat rules.

## Coverage audit: effects

`docs/aok-compat.md` lists the technology effects the converter maps and the ones it still drops (smart projectiles, search radius, minimum range, enabling units, resource and technology cost changes).

## What to do about it

Before 1.0.0 (the user's permission is given once the gaps are closed):

1. **The effects** in `docs/aok-compat.md`.
2. **The animation length** against the rules' timing (`docs/aok-compat.md`).
3. **The slot export** switched off for AoK (`docs/aok-compat.md`).
4. **The mechanics the audit shows missing,** in the order they matter to a game: conversion and healing (monks), repair, relics, trade and the market, siege unpacking, ships. Each is read from the executable before it is built, and listed in `docs/de-unknowns.md` until then.
5. **The attack-against-armour routine and the two state multipliers,** read to the end.

Items 4 and 5 are large. Whether 1.0.0 waits for all of item 4 or only for the part a first match needs is the user's call.

## What 1.0.0 still differs in (0.25.6)

Everything below is known, listed, and carries a stand-in or is left out. None of it is a guess hidden in the game.

**Left out, not in the standard game or not played by the user's rules**
- The king and Regicide (a game type), the guard command (task 13), looting (122), kidnapping (135), and the unnamed task kinds 109, 10 and 11, which are idle, flying and bookkeeping tasks the executable uses without a rule of their own.
- The shepherd's rate (a few effects), and repair of ships and siege.
- Elevation (our maps are flat) and the garrison multipliers of shooting buildings (`U-COMBAT-16`).

**Stand-ins, each with an entry in `docs/de-unknowns.md`:** siege unpacking time (`U-SIEGE-1`), relic gold (`U-RELIC-1`), trade profit divisors and price limits (`U-TRADE-1` to `U-TRADE-4`), monk details (`U-MONK-3` to `U-MONK-5`), minimum range and smart shots (`U-COMBAT-14`, `U-COMBAT-15`), sheep search classes (`U-ECO-7`), and the player slots of `U-SLOT-1`.

**Not AoK's own, by design**
- The pathfinder is ours (`docs/roadmap.md`).
- Random maps come from DE's scripts; AoK's own map generator is a later difference.
- Sprites, sounds, icons and the interface are DE's; the hotkeys are DE's panels matched by unit id.
- A save of the other ruleset must be loaded with `--ruleset`.
