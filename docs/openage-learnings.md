# Learnings from openage

What openage has worked out that ageofrust could use. For each item: what it is, where ageofrust stands, and a suggestion. The **Decision** column of the summary is left for you to fill in.

Sources, read 2026-12-18:

- openage's reverse-engineering notes: `doc/reverse_engineering/` in [SFTtech/openage](https://github.com/SFTtech/openage), mostly game mechanics and the network protocol.
- openage's engine docs: `doc/code/`, mainly pathfinding and the game simulation.
- openage's ideas docs: `doc/ideas/`.
- The openage blog ([blog.openage.dev](https://blog.openage.dev), source in [SFTtech/openage-blog](https://github.com/SFTtech/openage-blog)): devlogs from 2022-09 to 2025-06, and the design posts.

**DE is the reference.** ageofrust must behave as close to AoE2 DE as possible, quirks included (see `CLAUDE.md`). Most mechanics notes here measure *The Age of Kings* or *The Conquerors*, often from community videos. Every number and rule below is a lead to check against DE2's `.dat` and DE's behaviour. Where DE differs, DE wins.

## Summary

| # | Learning | Area | Effort | Suggestion | Decision |
|---|---|---|---|---|---|
| 1 | Pathfinding with sectors and portals, and only the flow fields a path needs | sim, performance | L | Yes, soon: it fits `m1j-performance` | |
| 2 | One shared flow field per group move, and a cache keyed by target | sim, performance | M | Yes, with or before #1 | |
| 3 | A line-of-sight pass for straight paths at any angle | sim, feel | M | Yes | |
| 4 | Full damage formula: armour classes, minimum 1, elevation | sim, combat | M | Yes: next combat feature | |
| 5 | Build speed `3t / (n + 2)` | sim, economy | S | Yes: quick fix | |
| 6 | Builders switch to gathering after building a drop site | sim, economy | S | Yes | |
| 7 | Keep carried resources unless switching to a different resource | sim, economy | S | Yes, as DE does it | |
| 8 | Repair rates and costs | sim, economy | S | With repair | |
| 9 | Garrison arrow formula, town bell, ram speed | sim | M | With garrisoning | |
| 10 | Accuracy, stray damage, ballistics | sim, combat | M | With projectiles | |
| 11 | Conversion freezes tech level | sim | S | With monks | |
| 12 | Market prices and trade gold | sim | S | With the market | |
| 13 | Small rates: relics, rotting, shepherds, wolves | sim | S | When the feature comes | |
| 14 | Formations | sim, feel | L | Later | |
| 15 | Waypoints, patrol, selection and group rules | game, input | M | Yes, a few at a time | |
| 16 | Attack alarms scoped to a "battle" area | game, audio | S | Yes, small | |
| 17 | Behaviour as a data-driven activity graph, validated at load | sim, data | M | Keep the design; add validation | |
| 18 | One movement grid per movement type (land, water, air) | sim | M | With ships | |
| 19 | Network: AoE2's turns, time sync, sender checks | net | M | Adaptive delay; check senders | |
| 20 | Score categories | sim, UI | S | With an end-of-game screen | |
| 21 | Interface ideas from openage | game | varies | Only where DE has them | |

Effort: S under a day, M a few days, L a week or more.

## Pathfinding and performance

### 1. Sectors, portals and only the flow fields a path needs

**openage:** the grid is split into sectors of 16×16 tiles. Sectors connect through *portals*: each continuous passable stretch of edge between two sectors. Within a sector, portals know which other portals they can reach. A path request then runs in three stages:

1. A* over the portal graph, to find which sectors the path crosses.
2. Flow fields, for only those sectors, built from the target sector back to the start.
3. Waypoints, following the field and adding one at each change of direction.

After optimising, a request takes 0.3 to 2 ms. The high-level A* then takes about half of that time.

**Pitfall openage hit:** a start or target cell can't always reach every portal of its sector, for example on an island. Check what the start and target can reach before searching.

**ageofrust:** `crates/sim/src/pathfinding.rs` integrates the whole map with Dijkstra on every request. The cost grows with map area, and milestone 2 put the portal hierarchy off.

**Suggestion:** do it next to, or as part of, `m1j-performance`. It is the biggest win on large maps.

### 2. One flow field per group move, and caching

**openage:** a flow field to a given target is the same for every unit, because building it is deterministic. A group move to one target can share one field. Fields whose target is a portal are cached and reused by later requests through the same portal. openage also replaced hash maps and deques with flat vectors and arrays for cache-friendly memory access, and got a 2–4× speed-up overall.

**ageofrust:** a move command calls `find_path` once per unit (`crates/sim/src/sim.rs:394`), so 40 selected units run 40 full-map integrations in one tick. We already avoid hash maps in the simulation.

**Suggestion:** first build one integration field per command and let each unit descend it. That is a small change with a large effect. Caching comes with #1.

### 3. A line-of-sight pass for smooth paths

**openage:** a flow field has only 8 directions, so paths come out diamond-shaped, with turns of at least 45°. Before integrating, a line-of-sight pass marks every cell from which the target can be reached in a straight line. Units on those cells walk straight to the target. In a first version, paths still turned sharply at sector edges, until the flags were carried through portals.

**ageofrust:** paths descend an 8-direction field and add a waypoint at every change of direction. A move at any other angle zigzags.

**Suggestion:** yes, so that units move like they do in DE. It is also cheaper than smoothing with string-pulling afterwards. If #1 is built, carry the flags through portals.

### 18. One grid per movement type

**openage:** keeps a separate grid for each movement type, such as land, water and air (birds), and each unit's `Move` ability names its grid.

**Suggestion:** plan for this when ships arrive. Until then, nothing to do.

## Combat

### 4. The full damage formula

```
damage = max(1, (max(0, melee - melee_armour)
               + max(0, pierce - pierce_armour)
               + Σ max(0, bonus[class] - armour[class])) * elevation) * stray
```

- An attack is a list of (armour class, value) pairs. Melee and pierce are only the two classes the interface shows.
- A unit that lacks an armour class counts as having **1000** armour in it, so a bonus applies only to units that have that class. The exceptions are trees, herdables and some wolves.
- `elevation` is ×1.25 for attacks from higher ground or from the top of a cliff, and ×0.75 for attacks from lower ground. Standing at the foot of a cliff removes the malus.
- `stray` is ×0.5 when a missed projectile hits a bystander.

**ageofrust:** only melee and pierce, from `crates/data/src/lib.rs`. This is "attack bonuses", the top item on the open list.

**Suggestion:** yes, as the next combat feature. The DE2 `.dat` stores attack and armour as class lists, so the converter can map them directly.

### 10. Accuracy and projectiles

- Accuracy falls off with distance: 100 % up to 2 tiles, then towards a minimum (80 % for the measured longbowman). A miss lands within `distance × rand(0, accuracy_error_radius)` of the target, and larger targets are easier to hit.
- Before *Ballistics*, units fire at where the target is now. After it, they fire at where it will be.
- Only the onager hurts friendly units.
- **Quirk:** damage is computed when the projectile hits, with the attacker's stats at that moment. A shot from a unit that has since died loses its elevation bonus, and a trebuchet that is packed up while its shot is in the air does 1 damage. **Do what DE does:** measure whether DE still behaves this way, and copy it if it does.

**Suggestion:** use with the projectiles feature. Every random draw must come from the simulation's random generator.

### 11. Conversion

A converted unit keeps the tech level it had, such as HP, damage, speed and attack rate, and doesn't get its new owner's upgrades. Its build, research and train abilities do follow the new owner. Units garrisoned inside a converted building are ejected.

## Economy

### 5. Build speed

```
time = 3 × build_time / (builders + 2)
```

One builder takes the stated time, and every extra builder helps less than the one before. Construction progress is kept separate from the building's HP, so attacking a foundation doesn't slow its construction.

**ageofrust:** each builder adds a full second of progress per second (`crates/sim/src/build.rs`), so *n* builders build *n* times faster.

**Suggestion:** yes. A quick fix with a test.

### 6. Builders switch tasks

When builders finish a drop site, they switch to the resource it accepts and gather the nearest pile of it. At a town centre, they pick whichever resource is closest. They also drop off whatever they carry. After an ordinary building, they look for another unfinished building nearby to build. "Nearby" depends on the building's size and is shaped roughly like a circle (the notes include the ASCII maps).

**ageofrust:** builders go idle after construction.

**Suggestion:** yes. It removes a lot of tedious clicking.

### 7. Carried resources

In HD and later, a villager loses what it carries only when sent to gather a *different* resource. Food stays food whether the villager was a shepherd, hunter, forager or farmer.

**Suggestion:** yes, matching DE exactly.

### 8. Repair

Buildings repair at 750 HP/min, and siege and ships at 25 % of that. Each villager after the first adds 50 % of the base rate. Each HP costs `0.5 × build_cost / max_hp`. **Exception:** a town centre costs twice its wood per HP, and stone only in the Dark Age.

### 12. Market

- **Prices:** one set of prices is shared by all players. Each resource has a base price, which starts at 100 for food and wood and 130 for stone.
  - Buying costs the base price + 30 %, and selling earns the base price − 30 %.
  - Each 100 units sold lowers the base price by 3, and each 100 bought raises it by 3. The base price stays between 20 and 9999.
- **Trade gold:** grows faster than distance does, with the formula `(d/size + 0.3) × d × 0.46 + 0.5` in *The Age of Kings*. The notes leave *The Conquerors*' constants unknown, and DE differs again, so **measure on DE**.
- **Tribute:** costs a fee on top of the amount sent.

### 13. Small rates

- **Relics:** together give 1 gold every `2 / relics` seconds.
- **Sheep and deer:** rot at 1 food every 2 s.
- **Shepherds:** gather 10 food per 12 s.
- **Wolves:** their line of sight depends on difficulty, from 4 tiles on Easiest to 12 tiles from Moderate up. They ignore kings, trade carts, monks, siege, scouts, sheep and a few heavy units until those attack them.

## Garrisoning

### 9. Garrison arrows, town bell and ram speed

- **Arrows:** a building fires `Σ unit_pierce_dps / building_dps` extra arrows, rounded down. A villager counts as 2.5 pierce DPS, and units dealing melee damage add nothing.
  - Default and maximum arrows: town centre 0 → 10, castle 5 → 20, tower 1 → 5. Bombard towers have their own rule.
- **Town bell:** sends villagers within 25 tiles to the nearest garrison that is in the bell's range, within 25 tiles of the villager, and not full. The closest villagers get places first, and ringing the bell again sends them back to work. The notes include an O(n + m) algorithm.
- **Rams:** base speed + 0.05 tiles/s per garrisoned infantry unit. Archers add nothing, and speed modifiers apply only to the base speed.

## Movement, input and feel

### 14. Formations

- **Moving together:** a group moves at its slowest unit's speed, takes one path and arrives together.
- **Subformations:** 4 of them, from front to back: cavalry, melee infantry, ranged, then siege and support. Units are sorted into them by class.
- **Inside a subformation:** units are spaced by the widest and longest unit in it. Mixed unit types alternate along each row. The widest subformation sets the width of the others.
- **Types:**
  - line, the default;
  - staggered, with double spacing;
  - box;
  - flanked, split in the middle;
  - marching, the automatic formation for moves of more than 10 tiles: a narrow column that fits through gaps.
- **Reading:** Dave Pottinger's two Gamasutra articles on coordinated unit movement.

**Suggestion:** later, matching DE's formations, which may differ from these AoC notes. Do #2 and #3 first. A plain "same speed, same path" for groups would be a good first step.

### 15. Waypoints, selection and groups

- **Waypoints:** Shift-right-click queues waypoints with no limit. Patrol and attack-move allow 10, and the 10th starts the move. A building's last waypoint becomes its rally point.
- **Clicking:** a click selects a unit within about one unit's width and height of it. Your own units win over other players' units.
- **Box select:** fills the selection from the top of the box down, up to the limit: 40 in AoK and 60 in HD. DE is probably higher, so check.
- **Double-click:** selects all units of the same *line* visible on screen, oldest first.
- **Control groups:** Ctrl+0–9. Clicking icons in the selection panel with Ctrl, Shift or Ctrl+Shift removes a unit, keeps only that type, or removes that type.

### 16. Attack alarms

An alarm plays once per "battle": a 20×20-tile area centred where you were first attacked. A battle ends after 10 s without fighting there, and fighting elsewhere starts a separate battle. There are separate sounds for military units, for villagers and buildings, for conversion, and for wild animals.

**ageofrust:** a single global cooldown (`crates/game/src/audio.rs:32`).

**Suggestion:** yes, small. With one global cooldown, a second attack elsewhere goes unannounced.

## Engine design

### 17. Behaviour as an activity graph

**openage** models unit behaviour as a node graph per unit. Events, such as commands, move it through the graph. Its nodes check conditions, such as "is the target in range", or apply effects. Its main lesson is that the hard part is not single actions but their combinations: looping (attack until dead), chaining (walk into range, then attack) and both at once (chase). The whole graph is configurable from game data, but openage has **no check** that a graph is valid, so a bad graph can crash the engine.

**ageofrust:** our design already calls for data-driven abilities that follow this idea.

**Suggestion:** keep the design, and check graphs when data loads (reachable nodes, no dead ends, known conditions), as we do for other data.

**Also from openage:** it finds which unit a right-click hit by drawing an off-screen texture of entity IDs. Our picking by sprite bounds plus the click tolerance from #15 avoids that.

### Converter

openage made its converter parallel and cut DE2 conversion from 960 s to 250 s. **ageofrust** already converts sprites on several threads, limited to save memory (`crates/convert/src/main.rs:92`). Nothing to take.

### Replays

AoE2 writes the network action stream almost unchanged into its recordings (`.mgx`). This confirms our design: a replay is the setup, the seed and the list of commands. Nothing to take.

## Network

### 19. AoE2's protocol

- **Transport:** TCP to join a session, then UDP for everything in the game.
- **Turns:** each player sends a sync packet every 120 ms with a turn counter.
- **Time sync:** a time-sync ping every 8 s, with its answer, keeps game time in step.
- **Packets:** player actions travel in their own packet type. Chat is separate.
- **Chat spoofing:** a sender can forge another player's chat. The host or the receiver must check the sender against the connection it came from. **Check that our net layer does this, for chat and for commands.**
- **Reading:** Pottinger's *1500 Archers on a 28.8* explains how AoE adjusts the turn length to latency and frame rate. That is "adaptive input delay" on our open list.

**Suggestion:** use *1500 Archers* as the reference for adaptive delay, and check that senders are verified now.

## Score

### 20. Score categories

The notes describe the AoE1 score in detail, in 5 categories: military, economy, religion, technology and survival or wonders. Points per kill, per 100 gold, per villager and per 3 % of the map explored, plus 25-point bonuses for "most". Ties go to whoever reached the value first, then to the lower player index. The AoE2 section is thinner. **Measure DE** before you build it.

## Interface ideas from openage

### 21. Ideas, only where DE has them

openage's `doc/ideas/` lists improvements over the original game. ageofrust follows DE, so an idea is in only if DE already has it, and the rest stay out unless explicitly asked for. Check each against DE:

- no low limit on selection size, and more than 10 control groups;
- customisable hotkeys for everything, already on our list for the settings menu;
- rally points on moving units;
- an icon above a unit that is being converted;
- a large overview version of the minimap, with symbols for town centres, castles and resources;
- zoom towards the cursor, the screen centre or the selection;
- an after-game statistics timeline: villagers per resource over time, kills apart from friendly fire;
- asset hot reload for modders. Bevy gives us this; making unit stats reload too is the harder part.

The game modes in `ideas/gameplay.md` (weather, day and night, zombie survival and others) are outside our goal of playing AoE2 DE as it is.
