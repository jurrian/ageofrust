# Milestone 1h: Food design

Found while building the AI (9a): long games run out of food. The user is away, so the calls below are the builder's.

## Facts

- **Animals:** sheep (100 food), deer (140) and boar (340) are trainable units (type 70) in the game file. The converter skipped supplies on type 70 to keep villagers from having one, so animals have no food.
- **Farms:** the farm holds 15 food in the file. DE raises it to 175 at game start through a civilisation resource the schema has no place for.
- **Gather rules:** the simulation lets villagers gather from any unit with a supply, including enemy farms and unfinished ones.

## Decisions

- **Converter:**
  - Gaia units of the resource classes have their supply whatever their type. Predators (class 10, the boar) join those classes; wolves hold no food and get none.
  - Farms (class 49) supply 175 food.
- **Simulation:** a gather target must be Gaia's or the gatherer's own, and complete. Otherwise the command is rejected with `CannotGather`. This is a rule change, but no golden replay gathers from a player's unit.
- **AI:**
  - It gathers its own farms as food.
  - When no Gaia food is left within 12 tiles of its town centre and it has fewer farms than half its villagers, it builds a farm near its town centre or mill.
- **Not yet:** herding (sheep follow their finder), hunting with a fight (boar), farm reseeding and fishing. Animals are gathered where they stand.
