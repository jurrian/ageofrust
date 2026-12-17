# Milestone 5b: Civilizations design

Second half of milestone 5 of [the main design](2026-12-17-openage-rust-design.md).
It builds on 5a's per-player unit types.
The user asked for autonomous progress; the calls below are the builder's.

## Decisions

- **Civs are data:** `Civ { name, bonuses: Vec<Effect>, disabled: Vec<String> }`.
  - Bonuses are 5a effects, applied to the player's unit types when the game starts.
  - `disabled` names techs and unit types the civ cannot get. Names resolve on load: an unknown name fails, and a name that is both a tech and a unit type fails as ambiguous.
- **Setup:** `GameSetup.civs: Vec<CivId>` gives one civ per player. A wrong count or an unknown civ is a `SetupError`. Replays carry it, so the replay format goes up to 5.
- **Disabled things:**
  - Researching a disabled tech fails `can_research`.
  - Training or placing a disabled unit type is rejected as `NotAvailable`.
  - The UI lists neither.
- **Checksum:** covers each player's civ. The unit types follow from civ plus research.
- **Sandbox civs** are placeholders until milestone 1 converts the real DE civilizations:

  | Civ | Bonus | Disabled |
  |---|---|---|
  | generic | – | – |
  | britons | archer +1 range | – |
  | franks | scout hp ×1.2 | fletching |

  The sandbox plays britons against franks.
- **Presentation:** the bar shows the local civ.

Out of scope: team bonuses, unique units and techs, cost and speed bonuses for techs or buildings (they need effect kinds beyond unit attributes); all come with real DE data.
