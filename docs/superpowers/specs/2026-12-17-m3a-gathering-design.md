# Milestone 3a: gathering design

First half of milestone 3 (economy) of [the main design](2026-12-17-openage-rust-design.md): resources, resource sites, villagers gathering and dropping off.
Construction, training and population follow in 3b.
The user asked for autonomous progress; the calls below are the builder's.

## Decisions

- **Everything is a unit type**, like AoE2 and openage's game entities: trees, mines, bushes and town centres are unit types with optional parts. Immobile ones have no `speed`.
- **Resource kinds** are AoE2's fixed four: food, wood, gold, stone.
- **Unit type parts** (all optional):
  - `speed`: tiles per second; none means immobile.
  - `footprint`: side length in tiles of a square that blocks movement, anchored at the tile the unit stands on (its west corner tile).
  - `supply`: resource kind and amount a site holds.
  - `gatherer`: carry capacity and gather rate per resource kind, in resource per second.
  - `dropsite`: resource kinds that can be deposited there.
- **Gaia:** nature belongs to no player: `owner: Option<PlayerId>`, `None` is gaia.
- **Stockpiles:** each player holds whole amounts of the four resources; deposits add the carried amount rounded down.
- **Gather cycle** (per villager, AoE2 style): walk to a tile next to the site → gather `rate / TICKS_PER_SECOND` per tick until full or the site is empty → walk next to the nearest own dropsite accepting the kind → deposit → walk back. When the site is exhausted, continue with the nearest site of the same kind within 10 tiles, else go idle.
- **Exhausted sites** are removed, freeing their tiles.
- **Pathfinding** takes the unit footprints into account and can target "any tile next to this footprint", seeding the integration field with all of them.
- **Distance for "nearest"**: squared distance between positions, ties broken by unit ID.
- **Commands:** `Gather { units, target }`; units that are not gatherers or a target without supply reject the command (`CommandError::CannotGather`). `Move` cancels gathering.
- **Presentation:** footprint units are drawn as diamonds sized to their footprint, sites coloured by resource kind; right click on a site gathers; a resource bar shows the local player's stockpile.

Out of scope for 3a: building, training, population, resource carrying visuals, gather animations.
