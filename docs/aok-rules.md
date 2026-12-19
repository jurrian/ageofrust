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
| 104 | convert | 6 | **no**: monks cannot convert |
| 105 | heal | 5 | **no** |
| 106 | repair | 2 | **no** |
| 107 | get auto-converted (livestock, relics) | 2 | **no** |
| 111 | trade | 6 | **no**: no market trade, no trade carts |
| 131 | trade off the map | 4 | **no** |
| 120 | wonder victory | 1 | **no** |
| 125 | unpack and attack (trebuchets, siege) | 5 | **no**: siege does not unpack |
| 132, 135, 136 | pick up, take, drop a unit (relics) | 3, 4, 11 | **no** |
| 12 | unload a ship | 3 | **no**: no ship garrisons |
| 21, 121 | make (farms) | 2 | partly (farms, no reseed) |
| 122 | loot | 6 | **no** |
| 109, 10, 11 | not named in the data | 177, 2, 6 | not known |

So the answer to "is everything important covered" is **no**. The economy and the fight are, the rest of the game is not: monks, healing, repair, trade, relics, siege unpacking and ships.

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

The executable has 156 virtual tables (classes) with 1,911 distinct virtual methods; the gameplay classes are the objects by unit kind (scenery, trees, moving, working, fighting, projectiles, trainable, buildings), the action classes behind the task kinds above, and the player, technology and effect handling. They are listed by `~/oar-re/aok/scripts/vtables.py` (outside the repository). They are not yet sorted into gameplay, interface, network, sound and graphics, and each gameplay method has not been compared with the simulation. That comparison is the remaining work of the audit; until it is done, **"no function is missing" is not established**, and the task and effect tables in this file are the part that has been measured.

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
