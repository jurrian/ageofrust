# Milestone 3b: construction, training and population design

Second half of milestone 3 (economy) of [the main design](2026-12-17-openage-rust-design.md).
The user asked for autonomous progress; the calls below are the builder's.

## Command validity in lockstep

A command is issued against one tick's state and executes a few ticks later, when resources may be spent or (from milestone 4) units dead.
Rejecting the whole tick then would stop every client.
So `Sim::step` errors only for **malformed** commands (wrong tick, unknown player); a command that the **game state** does not allow (unit gone or not owned, cannot afford, area blocked, …) is skipped identically on every machine and reported in `Sim::rejections()` for UI feedback.
Rejections are derived information and not part of the checksum.

## Decisions

- **Starting resources** are part of `GameSetup` (AoE2 standard: 200 of each).
- **Unit type parts** (data): `cost` (food, wood, gold, stone), `create_time` (seconds to train or build), `pop_cost`, `pop_space`, `trains` and `builds` (unit type names, resolved to IDs at load; unknown names fail loading).
- **Population:** used = sum of `pop_cost` of a player's units; cap = sum of `pop_space` of completed own buildings, at most 200.
- **Build:** `Build { units, unit_type, at: Tile }`. Valid if every builder can build the type, the footprint is on passable, unblocked terrain with no unit standing on it, and the player can afford it. Cost is paid on placement. A foundation unit appears at once (blocking its footprint) with construction progress 0. Builders walk next to it; each adds one second of progress per second (linear in builders, simpler than AoE2's 3t/(n+2)). At `create_time` the building completes and its builders go idle.
- **Foundations** are not dropsites, give no population and cannot train.
- **Train:** `Train { building, unit_type }`. Valid if the building is complete, owned, trains that type and the player can afford it; cost is paid on queueing; queues hold at most 15. The front of the queue progresses one second per second; a finished unit waits if the population is full or no tile is free, then appears on the first free passable tile around the building (ring order: same tie order as pathfinding).
- **Unit IDs** come from a counter in the simulation state; never reused.
- **Presentation:** keys `H`/`B` enter placement for a house or barracks with villagers selected, left click places, right click or `Esc` cancels; `V` queues a villager at a selected town centre, `M` a militia at a selected barracks; foundations are drawn dimmed; the bar shows population; the latest rejection reason shows for three seconds.

Out of scope: cancelling queues or foundations (with refunds), rally points, builders auto-gathering after construction, repair.
