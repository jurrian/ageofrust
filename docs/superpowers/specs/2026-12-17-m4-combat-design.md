# Milestone 4: Combat design

Milestone 4 of [the main design](2026-12-17-openage-rust-design.md): units fight, die and defeat players.
The user asked for autonomous progress; the calls below are the builder's.

## Decisions

- **Data:**
  - `attack: Option<Attack { damage, kind: Melee | Pierce, range, reload }>` (range in tiles, reload in seconds).
  - `armor: Armor { melee, pierce }`.
  - `line_of_sight: Fixed`, used for automatic targeting.
  - New `archer` (ranged) and `archery_range` (trains archers, villagers build it).
- **Damage** per hit is `max(1, damage - armor[kind])`, as in AoE2 without attack bonuses (those come with milestone 5).
- **Hits are instant**, including ranged ones; projectiles and missing are left for later polish. They are deterministic either way.
- **Attack command** `Attack { units, target }`. It is rejected (`CannotAttack`) for units without an attack, and for targets that are gaia or the player's own.
- **Chasing:** an attacker walks toward its target until the gap between them (centre to the target's edge, minus the attacker's radius) is at most its range, then hits whenever its reload has run out. If the target moves more than one tile from where the path ends, the attacker re-paths.
- **Death:** a unit at 0 hp is removed at the end of the tick, along with exhausted sites. Tasks aimed at a removed unit go idle; gatherers move on as before.
- **Automatic attack:** idle military units attack the nearest enemy within their line of sight, ties going to the lower ID. Military means having an attack and not being a gatherer; in AoE2 villagers don't seek fights.
- **Defeat:** a player with no units or buildings left is defeated.
- **Presentation:**
  - Right click on an enemy attacks it.
  - Health bars appear over damaged units.
  - `R` places an archery range, `A` trains an archer.

Out of scope: attack bonuses, projectiles, formations and stances, garrisoning, conversion, towers and town centres shooting, repair.
