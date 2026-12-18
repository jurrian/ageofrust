# Milestone 9a: Skirmish AI design

First part of milestone 9 (skirmish AI) of [the main design](2026-12-17-openage-rust-design.md): play against the computer. The user is away, so the calls below are the builder's.

## Decisions

- **New crate `oar-ai`:** no floats, no hash maps, no randomness.
  - It is one pure function, `think(sim, player) -> Vec<CommandPayload>`, so its commands are the same wherever it runs, and it keeps no state between calls.
  - It runs every 10 ticks (half a second).
- **It finds things by name:** `villager`, `town_center`, `house`, `barracks`, `archery_range`, `militia`, `archer` and `feudal_age`, which the sandbox and the converted data share. Gathering finds resources through their supply kind. Missing names simply switch off that behaviour.
- **Economy:**
  - **Idle villagers gather:** each goes to the nearest supply of the resource furthest below its target share (food 45 %, wood 35 %, gold 15 %, stone 5 %), counted from what villagers gather now.
  - **Town centre:** trains villagers while it has none queued, there is population room, the food is there and the AI has fewer than 30 villagers.
  - **Houses:** when population room is 2 or less, the nearest villager builds a house, unless one is already being built.
  - **Barracks:** at 12 villagers.
  - **Feudal Age:** at 20 villagers when it can research it.
  - **Placement:** buildings go near the town centre: the first tile on a square spiral, from 4 to 15 tiles out, where `Sim::can_place` allows the building.
- **Army:**
  - Training: idle barracks train militia, idle archery ranges archers, when there is room and resources, keeping 10 food for villagers when villagers are below 30.
  - **Defence:** enemy units within 10 tiles of its town centre are attacked by all soldiers.
  - **Attack:** with 8 or more soldiers, idle soldiers attack the nearest enemy building, else the nearest enemy unit.
- **Game:**
  - In single-player games, player 2 is the AI; `--no-ai` turns it off.
  - Its commands enter the same tick's step as the player's.
  - Network games have no AI yet; that comes with a lobby setting for computer players.
- **Proof:**
  - Unit tests on the sandbox: villagers gather, the town centre trains, a house gets built, soldiers attack.
  - A test plays AI against AI on the sandbox, in seeds and ticks, until one side is defeated or a time limit passes; the AIs must grow their economy and fight.
  - A screenshot.
