# Where the game departs from The Age of Kings (or where DE differs)

## Felled trees stay (user's decision, 2026-12-22)

AoK leaves a stump (which decays) when a tree is chopped down; the trunk lies a short while. The game lays a tree down felled while it still holds wood (passable), and leaves only its stump, passable and never decaying, when it is empty (`U-FELLED-TREE-1` in `docs/de-unknowns.md`). Revisit for strict AoK rules.

## A farm that runs empty is renewed (user's decision, 2026-12-22)

In AoK an emptied farm becomes a dead farm, and the player rebuilds or reseeds it by hand. The game renews it by itself when its owner has the wood for a new farm: it pays the farm's cost (`current_form`), restores the farm on the same tiles with full food, and its farmers keep working it. Without the wood the farm dies as in AoK. See `U-FARM-RENEW-1` in `docs/de-unknowns.md`.
