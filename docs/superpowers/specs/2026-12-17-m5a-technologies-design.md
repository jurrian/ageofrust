# Milestone 5a: Technologies and ages design

First half of milestone 5 (civilizations and technologies) of [the main design](2026-12-17-openage-rust-design.md).
Civilizations (bonuses, restricted tech trees) follow in 5b and build on this.
The user asked for autonomous progress; the calls below are the builder's.

## Decisions

- **Techs are data.** A tech has:
  - a `name`, a `cost` and a `research_time`;
  - `researched_at`: building type names;
  - `requires`: tech names;
  - `effects`.
- **Ages are ordinary techs** (`feudal_age`, `castle_age`) that other techs, units and buildings require. Unit types also get a `requires` list.
- **Effects:**
  - Shape: `Effect { units, attribute, op, value }`, where `units` names the unit types it applies to.
  - Attributes: `hp`, `speed`, `damage`, `range`, `melee_armor`, `pierce_armor`, `line_of_sight`, `capacity`, `gather_rate(kind)`.
  - Ops: `add` and `multiply`, with a fixed-point value. Integer attributes round to the nearest whole number, because decimal factors such as 1.2 are not exact in fixed point.
  - When hp rises, existing units gain the same amount, as in AoE2.
- **Per-player unit types:**
  - Each player has its own copy of the unit types, with its researched effects applied. Gaia uses the base data.
  - All simulation rules read a unit's type through its owner. This is also where 5b's civilization bonuses will plug in.
- **Research:**
  - `Research { building, tech }` is paid when queued.
  - It shares the building's production queue with training; the queue holds units or techs.
  - A tech can be queued once per player, only at a complete building that researches it, and only once its requirements are researched.
  - When research finishes, its effects apply at once.
- **Requirements:** training a unit or placing a building whose type requires an unresearched tech is rejected (`NotResearched`).
- **Checksum:** covers researched techs and queues. The per-player types are derived from those, so they aren't hashed.
- **Sandbox content** (AoE2-like values):

  | Tech | Researched at | Requires | Effect |
  |---|---|---|---|
  | loom | town centre | – | villager +15 hp, +1 melee, +2 pierce armor |
  | feudal_age | town centre | – | food 500, 130 s |
  | wheelbarrow | town centre | feudal | villager speed ×1.1, capacity +3 |
  | double_bit_axe | town centre | feudal | wood rate ×1.2 |
  | forging | blacksmith | feudal | militia and scout +1 damage |
  | fletching | blacksmith | feudal | archer +1 damage, +1 range, +1 line of sight |
  | scale_mail | blacksmith | feudal | militia +1/+1 armor |

  The archery range and the new blacksmith (3×3, wood 150) require the Feudal Age.
- **Presentation:** with a building selected, the bar lists the techs it can research now. Number keys 1–9 queue them. The bar shows the local player's age.

Out of scope: civilizations (5b), tech tree UI, cancelling research, unit upgrades (militia to man-at-arms), building requirements for ages (AoE2 needs two Dark Age buildings for Feudal).
