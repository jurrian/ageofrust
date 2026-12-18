# Milestone 1g: Sprite polish design

Loose ends of milestones 1c and 1d, taken while sound (1f) waits for the user's decisions. The user is away, so the calls below are the builder's.

## Decisions

- **Villager jobs:** AoE2 shows a villager's job through per-job variants:
  - forager 120, lumberjack 123, gold miner 579, stone miner 124, builder 118;
  - each has idle and walk graphics;
  - its gather command names a work and a carry-walk sprite.
  - Converter: `UnitGraphics` gains `jobs: BTreeMap<String, JobGraphics>` for the villager, keyed `food`, `wood`, `gold`, `stone` and `build`.
    - `JobGraphics { idle, walk, work, carry }`.
    - `work` is the command's work sprite, else the variant's attack graphic.
  - Game:
    - a villager gathering or delivering uses the job of its site's resource or of what it carries;
    - building uses `build`;
    - walking while carrying shows `carry`;
    - working shows `work`.
  - Farming, hunting and fishing (other food variants) are left for later; food uses the forager.
- **Deaths:**
  - When a player's unit disappears from the simulation, the game leaves a corpse that plays the unit's death graphic once, at its last position and facing, then fades over 2 seconds.
  - Gaia resources simply vanish.
  - Corpses are presentation only.
- **Sprite size:**
  - Sheets are written with balanced PNG compression. Measured: the villager's idle sheet goes from 1.5 MB to 0.73 MB, other sheets shrink by about a quarter, at about 0.1 s per large sheet.
  - All 16 angles are kept.
- **Missing sprite files:** the report lists how many graphics have no `.sld` file and how many do not decode. Investigating each is left for later; the affected units keep shapes or the parts they have.
