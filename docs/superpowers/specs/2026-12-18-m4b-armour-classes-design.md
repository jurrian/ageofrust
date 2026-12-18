# Milestone 4b: Armour classes and bonus damage design

Second part of milestone 4 (combat) of [the main design](2026-12-17-openage-rust-design.md). It follows [4: Combat](2026-12-17-m4-combat-design.md), whose damage `max(1, damage - armor)` knows only melee and pierce.

## Intent

Fights must play out as they do in AoE2 DE. In DE, every attack and every armour is a list of classes. A spearman beats a knight through its bonus against the *cavalry* class, siege wrecks buildings through bonuses against *building* classes, and many technologies and civilisation bonuses change these classes. ageofrust already reads all of this from DE's `.dat`, but throws away everything except melee and pierce. The last conversion report counts:

- 1458 attack entries and 1040 armour entries on other classes;
- 203 tech effects that add to other classes;
- 288 effects that multiply attack;
- 633 "set" effects (effect type 0), many of them on attack or armour.

**DE is the reference** (see `CLAUDE.md`). Every rule below follows DE's data and behaviour. Where the doc says "check on DE", the builder measures it or reads it from DE's data, rather than choosing a rule.

## Goals

- Units carry DE's attack and armour classes and amounts unchanged, including DE's per-unit default armour for classes a unit doesn't list.
- Damage follows DE's formula over all classes.
- Technology and civilisation effects on attack and armour classes convert and apply as in DE, including the set and multiply operations.
- The HUD shows attack and armour as DE's unit panel does.
- The sandbox's hand-written data uses the same model.

## Non-goals

- Elevation and cliff bonuses: the maps have no heights yet.
- Projectiles, accuracy, stray hits and area damage: those come in the next part (4c).
- Buildings that shoot, garrisoning, stances and conversion: later parts.
- New effect types beyond what attack and armour classes need. The other dropped effects stay in the report.

## Anti-goals

- A matchup whose damage differs from DE's with the same data.
- Melee and pierce handled as special cases next to the class list. In DE they are ordinary classes: 4 is base melee and 3 is base pierce.
- Floating point anywhere in the simulation (main design).

## Approaches

| Approach | Trade-off | Decision |
|---|---|---|
| **Classes as DE stores them:** attack and armour are lists of (class, amount), plus a default armour | Matches DE's data and effects one to one; melee and pierce lose their own fields, so every user of them changes | **Chosen** by the user |
| Keep `melee`/`pierce` fields and add a bonus list next to them | Smaller change today; every tech effect on melee or pierce then needs special cases, and the model doesn't match DE's data | Rejected |

## Design

### Data (`crates/data`)

- **Armour classes as named entries.** `GameData` gains a list of armour classes, each with a name and DE's class number. RON refers to classes by name, and loading resolves the names to dense IDs (`ArmourClassId`), as for units and techs.
- **Attack:**
  - `Attack` keeps `range` and `reload`.
  - `damage` and `kind` are replaced by `hits: Vec<(class, amount)>`, with `amount` a signed integer.
  - `ranged: bool` replaces `kind` for "fires missiles". The converter sets it from DE's projectile unit (`projectile_id0 >= 0`), as it does now.
- **Armour:** `armour: Vec<(class, amount)>`, with signed amounts, because DE armour can go negative. Also `default_armour: i32`, DE's `default_armor`, used for every class the unit doesn't list. DE's `.dat` sets it to **10000** for every unit checked: the militia, spearman, knight, archer, skirmisher, villager, scout, camel, mangonel, battering ram, house, town centre, barracks, archery range, watch tower and monk. openage's notes say 1000, from older games. The converter copies the value, whatever it is.
- **Bonus damage resistance:** `bonus_damage_resistance: Fixed`, DE's per-unit fraction (`bonus_damage_resistance` in the `.dat`).
- **Sorting:** lists are sorted by class ID on load, so lookups and checksums are stable.
- **Effects:**
  - `Attribute::Damage`, `MeleeArmor` and `PierceArmor` become `Attack(ArmourClassId)` and `Armour(ArmourClassId)`.
  - `Op` gains `Set`, for every attribute the converter maps: HP, speed and range as well, not only attack and armour, because DE's set effects apply to all of them.
  - **Check on DE:** what an effect does to a class the unit doesn't list. Does *add* or *set* create the entry? (A value of 0 matters, because it beats the default of 1000.) And how does DE's *multiply* on attribute 9 (attack) pick its classes: from the encoded class, or all classes? openage's converter (`openage/convert/processor/conversion/de2/` and the shared AoC processors) decodes these effects and is a good lead. DE's behaviour decides.
- **Checksum:** `GameData::checksum` covers the new fields.

### Damage (`crates/sim/src/combat.rs`)

```
for each (class, attack) in attacker.hits:
    armour = target.armour[class], or target.default_armour if not listed
    part   = max(0, attack - armour)
    if class is not base melee (4) or base pierce (3):
        part = part × (1 - target.bonus_damage_resistance)
damage = max(1, Σ part)
```

- The same formula applies to every attacker against every target, buildings included.
- **Check on DE:** whether DE still deals the minimum of 1 against targets whose default armour cancels every class. Also how DE combines resistance with the minimum of 1. For rounding until 4c, see *Fractional damage: later*.

### Converter (`crates/convert`)

- **Units:** `map/units.rs::classes` maps every `HitType` instead of only classes 3 and 4. It also copies `default_armor` and `bonus_damage_resistance`. The "attack/armour classes other than melee and pierce" report lines go.
- **Effects:** `map/techs.rs::effect` maps attributes 8 (armour) and 9 (attack) for every class and for add, multiply and set (effect types 4, 5 and 0, and the civ-bonus and team-bonus variants that the converter already handles for other attributes). The class is decoded as now (`class_and_amount`).
- **Class names:** a table in the converter names the DE classes, following openage's DE2 armour-class lookup and checked against DE (1 *infantry*, 3 *pierce*, 4 *melee*, 8 *cavalry*, 11 *all buildings*, 15 *archers*, 27 *spearmen*, and so on). A class the table doesn't know is named `class_<N>`, so nothing is lost. Names are labels only. The class number is what carries meaning.

### Presentation (`crates/game/src/hud.rs`)

- The unit panel shows what DE's panel shows:
  - attack: the amount for base melee or base pierce, whichever the attack has;
  - armour: `melee/pierce`, from classes 4 and 3.
- **Check on DE** whether its panel shows anything else, such as bonuses, before adding more.

### Sandbox (`assets/sandbox.ron`, `crates/convert/src/map/sample.rs`)

- Units list explicit `melee` and `pierce` armour (0 where they had none). With DE's default of 1000, a missing class makes a unit immune to it.
- To exercise bonuses in the sandbox, add DE's spearman (with its bonus against cavalry) and give the scout the cavalry class, using DE's values.

### Tests

- **Data:** names resolve, and an unknown class name is a load error. Lists are sorted, and the checksum changes with a class amount.
- **Damage, from the formula:**
  - several bonuses add up;
  - an unlisted class uses the default armour;
  - negative armour adds damage;
  - the result is at least 1;
  - resistance applies only to bonus classes.
- **Effects:** add, multiply and set on a class, including on a class the unit doesn't list, giving DE's result.
- **DE matchups**, in `crates/convert/tests/de2.rs` against the real `.dat` when `OAR_DE2_PATH` is set: a handful of well-known matchups computed from converted data. Choose ones whose DE outcome is documented by DE's own numbers, such as spearman against knight, archer against spearman, and militia against a house.
- **Report:** after converting, the class lines are gone and the effect lines for attributes 8 and 9 shrink to what is truly unsupported.

## Facts read from DE's `.dat`

Units of civilisation 1, as `(class, amount)`:

- **Negative armour exists:** a house has melee armour −2, and a battering ram −3.
- **Negative and zero attack entries exist:** a knight has `(39, −3)`, and many units list attack 0 against several classes.
  - **Check on DE** whether each class is clamped at 0 separately, as the formula above does.
- **Class 31** appears on nearly every unit, at 0 or 1 armour.

## Settling the "check on DE" items

- **Sources, in order:**
  1. DE's `.dat`.
  2. Measurements in DE.
  3. DE's published numbers, such as its patch notes and the tech-tree site's damage calculator.
  4. openage's DE2 converter, as a lead only.
- **What can't be settled** ships marked *unconfirmed*: a line in the converter report, and a test marked `#[ignore]` that names the measurement needed. The milestone doesn't wait for it.
- **Measurements:** the user, or a Claude desktop session with computer use, checks these matchups in DE's scenario editor. Setup: Byzantines against Byzantines, Dark Age, no technologies. The number to read is the HP lost per hit.

  | # | Attacker | Target | Expected | Checks |
  |---|---|---|---|---|
  | 1 | Militia | Militia | 4 | sanity |
  | 2 | Archer | Spearman | 7 | bonus +3 against spearmen |
  | 3 | Spearman | Knight | 16 | bonus +15 against cavalry |
  | 4 | Militia | House | 6 | negative armour adds damage |
  | 5 | Archer | Battering Ram | 1 | minimum of 1 |
  | 6 | Scout Cavalry | Monk | 9 | bonus +6 against monks |

  The expected values are computed from DE's `.dat` with the formula above. A mismatch changes the formula, not the test.

## Fractional damage: later

DE keeps HP as a decimal. ageofrust keeps whole-number HP (`u32`) in this milestone, as the user decided. The switch to fixed-point HP comes with projectiles (4c), where stray hits (×0.5) and later elevation (×1.25 and ×0.75) make fractions common.

Until then:

- **Where fractions appear:** only bonus damage resistance makes damage fractional here. In DE's data, that is 4 Chronicles units (Sannahya, Elite Sannahya, Porus and Alexander's Sannahya, all 0.5) and about 20 effects that set attribute 24. Attack and armour amounts are whole numbers per class.
- **Temporary rounding (builder's call):** compute the parts in fixed point, add them up, round the sum to the nearest whole number (halves up, as `Op::on_int` does), then apply the minimum of 1. The code and the report mark this as temporary, to be replaced in 4c.
- **Max-HP effects:** they keep rounding to whole numbers, as now. 238 DE effects multiply max HP, so those units can be off from DE by up to half a hit point until 4c.

## Left to the builder

- Exact type and field names, and whether classes in RON are written as tuples or maps.
- How effect variants for civs and teams flow, following the existing code.
- Which DE matchups to test, as long as their DE results are known.

## Results

- Six matchups computed from the converted real `.dat` with the formula:
  militia vs militia 4, archer vs spearman 7, spearman vs knight 16, militia vs
  house 6, archer vs battering ram 1, scout cavalry vs monk 9. They match the
  expectations. They are NOT yet measured in the DE game.
- R4, repeated attack class: DE's `.dat` lists one class twice in 9 units' attacks
  (huskarl: archer 6, then archer 0; every later duplicate is 0). The converter
  keeps the largest amount (one entry, first place). Unconfirmed in DE.
- Real report after reconverting: 150 effects on classes a unit lacks, 19 bonus
  damage resistance roundings, 9 repeated attack classes. No lines left for
  attack or armour classes beyond melee and pierce, nor for attributes 8, 9 or 24.
- The "check on DE" items stay unconfirmed until the scenario-editor
  measurements in the table are done; each has an ignored placeholder test.
