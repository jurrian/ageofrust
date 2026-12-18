# Milestone 4b: Armour classes and bonus damage Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Units fight with DE's attack and armour classes, and technologies change them as DE does.

**Architecture:**
- `oar-data` replaces the melee/pierce fields with lists of named classes, resolved to dense IDs on load.
- `oar-sim` computes DE's damage formula over those lists.
- `oar-convert` maps every class and the add, multiply and set effects on them from the `.dat`.
- The HUD reads the base melee and pierce classes.

**Tech Stack:** Rust 2024, serde and RON, Bevy (`game` only), and fixed point from `oar-core`.

**Spec:** `docs/superpowers/specs/2026-12-18-m4b-armour-classes-design.md`

## Global Constraints

- DE's `.dat` and DE's behaviour decide every rule. Anything unconfirmed ships marked: a report line plus an `#[ignore]` test naming the measurement.
- No floating point in `sim`, `core` or `data` runtime (`#![deny(clippy::float_arithmetic)]` in `oar-data`).
- No `HashMap`/`HashSet` iteration in the simulation. Class lists are sorted by class ID.
- HP stays `u32`. Fractional damage rounds to nearest (halves up), then the minimum of 1 applies. This is temporary until 4c.
- Spelling in code follows the existing `armor` (`Armor…`, `armor`, `default_armor`). Prose says armour.
- Every task ends with `cargo clippy --workspace --all-targets -- -D warnings` clean for the crates it touched.

## Review Focus

1. **An effect on a class the unit doesn't list:** the unit stays unchanged (unconfirmed in DE). It must never create an entry, which would drop that class from 10000 to near 0. Tested in Task 1.
2. **Negative encoded effect values**, such as −1025 (class 4, −1): they must decode as sign-and-magnitude. Today's decoder yields class −4. Tested in Task 4.
3. **Multiply on attack with a low byte over 127**, such as 1280 + 150 (×1.5): the percentage must read as unsigned. Tested in Task 4.
4. **A sandbox or old RON unit without melee or pierce armour:** with the default of 10000 it becomes immune. Validation rejects a unit that can be attacked if it lists neither class 3 nor class 4. Tested in Task 1.
5. **An attack whose every class is cancelled:** the damage must still be 1 (archer against ram). Tested in Task 3.

---

### Task 1: Classes in the data model

**Files:**
- Modify: `crates/data/src/lib.rs` (types, `GameData`, `resolve`, `validate`, `checksum`, `hash_effects`, tests)
- Modify: `crates/data/src/tech.rs` (`Attribute`, `Op`, `Effect`, `apply`, tests)
- Modify: `assets/sandbox.ron`

**Interfaces:**
- Produces:
  - `pub struct ArmorClassId(pub u16)`, which derives `Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize`, and has a `StateHash` impl.
  - `pub struct ArmorClass { pub name: String, pub number: u16 }`, where `number` is DE's class number.
  - `pub const MELEE: u16 = 4; pub const PIERCE: u16 = 3;`, DE's base classes.
  - `pub struct Hit { pub class: String, pub amount: i32, #[serde(skip)] pub class_id: ArmorClassId }`.
  - `Attack { pub hits: Vec<Hit>, pub ranged: bool, pub range: Fixed, pub reload: Fixed }`. `Attack` is no longer `Copy`.
  - `UnitType` drops `armor: Armor` and gains:
    - `#[serde(default)] pub armor: Vec<Hit>`;
    - `#[serde(default = "default_armor")] pub default_armor: i32`, which is 10000;
    - `#[serde(default)] pub bonus_damage_resistance: Fixed`.
  - `GameData` gains `#[serde(default)] pub armor_classes: Vec<ArmorClass>`.
  - `DamageKind` and `Armor` are removed.
  - Methods:
    - `GameData::armor_class(id: ArmorClassId) -> &ArmorClass`
    - `GameData::armor_class_id(name: &str) -> Option<ArmorClassId>`
    - `GameData::armor_class_by_number(number: u16) -> Option<ArmorClassId>`
    - `UnitType::armor_against(class: ArmorClassId) -> i32`, which returns the listed amount or `default_armor`
    - `Attack::amount(class: ArmorClassId) -> Option<i32>`
  - `Attribute`:
    - `Damage`, `MeleeArmor` and `PierceArmor` are replaced by `Attack`, `Armor` and `BonusDamageResistance`;
    - `Effect` gains `#[serde(default)] pub class: Option<String>` and `#[serde(skip)] pub class_id: Option<ArmorClassId>`.
  - `Op` gains `Set`.

- [ ] **Step 1: Write the failing tests** in `crates/data/src/lib.rs` tests:

```rust
#[test]
fn armor_classes_resolve_and_sort() {
    let data = sandbox();
    let spear = t(&data, "spearman");
    let cavalry = data.armor_class_id("cavalry").unwrap();
    assert_eq!(data.armor_class(cavalry).number, 8);
    let hits = &spear.attack.as_ref().unwrap().hits;
    assert!(hits.windows(2).all(|w| w[0].class_id < w[1].class_id), "sorted by class");
    assert_eq!(spear.attack.as_ref().unwrap().amount(cavalry), Some(15));
    assert_eq!(spear.armor_against(cavalry), 10000, "unlisted class uses the default");
}

#[test]
fn unknown_or_missing_classes_are_errors() {
    // a hit naming "dragon" → DataError::Invalid naming the unit
    // an effect with attribute Attack and no class → DataError::Invalid naming the tech
    // an effect with attribute Hp and a class → DataError::Invalid naming the tech
    // a unit with hp and armor: [] (no class 3 or 4 listed) → DataError::Invalid
    //   ("lists neither melee nor pierce armor")
    // an attack without any positive amount → DataError::Invalid
}

#[test]
fn checksum_covers_classes() {
    // changing one Hit amount, default_armor, bonus_damage_resistance
    // or an ArmorClass number each changes GameData::checksum()
}
```

In `crates/data/src/tech.rs` tests:

```rust
#[test]
fn class_effects_add_multiply_and_set() {
    // archer pierce 4: Add 1 → 5; Multiply 1.25 → 6 (5 × 1.25 = 6.25, rounds to 6);
    // Set 3 → 3; Armor(melee) Add 1 on militia → 1
    // BonusDamageResistance Set 0.25 → Fixed::from_ratio(1, 4)
    // Hp Set 50 → 50
}

#[test]
fn class_effects_leave_unlisted_classes_alone() {
    // Attack(cavalry) Add 3 on archer (no cavalry hit) → archer unchanged
    // Armor(cavalry) Add 1 on archer (no cavalry armor) → archer unchanged,
    // armor_against(cavalry) still 10000
}
```

Update the existing tests that used `Damage`, `MeleeArmor`, `PierceArmor`, `armor.melee`, `armor.pierce` and `DamageKind` to the new names, with the same expected values.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p oar-data`
Expected: compile errors for the missing types and methods.

- [ ] **Step 3: Implement**
  - **Resolving:** `resolve` turns every `Hit::class` and `Effect::class` into an ID. An unknown name is `DataError::Invalid` with the owner's name.
  - **Sorting:** `resolve` sorts `hits` and `armor` by `class_id`. Two entries for the same class is an invalid error.
  - **`apply`:** for `Attack` and `Armor`, it changes the entry whose `class_id` matches and does nothing if there is none. `on_int` becomes signed: `fn on_i32(self, current: i32, value: Fixed) -> i32` rounds to nearest, halves up, with no clamp at 0. Armour can be negative.
  - **`Op::Set`:** `on` returns `value`.
  - **Checksum:** `checksum` hashes `armor_classes` (name and number), every unit's hits (class ID, amount), `ranged`, `range`, `reload`, armour, `default_armor` and `bonus_damage_resistance`. `hash_effects` adds the class ID and gives `Set` its own `op` byte.
- [ ] **Step 4: Update `assets/sandbox.ron`**
  - `armor_classes`: `infantry` 1, `pierce` 3, `melee` 4, `cavalry` 8, `building` 21, `spearman` 27.
  - Every unit that has hp lists `melee` and `pierce` armour, at 0 where it had none.
  - Militia and spearman add `infantry` 0, spearman adds `spearman` 0, and scout adds `cavalry` 0.
  - Buildings add `building` 0. Trees and mines keep `default_armor: 0`, so attacks on them work as before.
  - Attacks use hits: melee units `melee`, archer `pierce` plus `spearman` 3, and `ranged: true` on the archer.
  - Add a `spearman`, with DE's values from `.dat` unit 93:
    - hp 45, speed 1.0, radius 0.2;
    - cost: food 35, wood 25; create time 22; pop cost 1; line of sight 4; requires `feudal_age`;
    - attack: `melee` 3, `cavalry` 15, `building` 1, reload 3;
    - armour: `melee` 0, `pierce` 0, `infantry` 0, `spearman` 0;
    - `barracks` trains it.
  - Techs: `forging` → `Attack` class `melee`, `fletching` → `Attack` class `pierce`, `loom` → `Armor` classes `melee` and `pierce`.
- [ ] **Step 5: Run the tests**

Run: `cargo test -p oar-data && cargo clippy -p oar-data --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 6: Commit** with the message `data: attack and armour as DE's classes, and the set operation`.

### Task 2: Converter maps every class

**Files:**
- Create: `crates/convert/src/map/armor.rs` (the class-name table and `armor_classes`)
- Modify: `crates/convert/src/map/mod.rs` (`pub mod armor`, and fill `GameData::armor_classes`)
- Modify: `crates/convert/src/map/units.rs:238-250,326-362` and its tests
- Modify: `crates/convert/src/map/sample.rs`, if the fixture needs `default_armor`

**Interfaces:**
- Consumes: Task 1's `Hit`, `Attack`, `ArmorClass`, `UnitType` fields.
- Produces:
  - `armor::class_name(number: u16) -> String`;
  - `armor::armor_classes(types: &[UnitType], techs: &[Tech], civs: &[Civ]) -> Vec<ArmorClass>`: every class name used, sorted by number;
  - `armor::number(name: &str) -> Option<u16>`: the table's inverse, with `class_<N>` parsed.

- [ ] **Step 1: Write the failing tests**
  - `units.rs`: rename `soldiers_fight_with_melee_and_pierce_classes_only` to `soldiers_keep_every_class`, which asserts that the fixture militia has:
    - exactly two hits, `melee` 4 and `building` 2, in that order: melee (class 4) before building (class 21);
    - armour `melee` 0, `pierce` 1;
    - `ranged == false`;
    - `default_armor` copied from the fixture;
    - and `report.count("attack classes other than melee and pierce") == 0`.
  - `armor.rs`:
    - `class_name(8) == "cavalry"`, `class_name(31) == "anti_leitis"`, `class_name(99) == "class_99"`;
    - `number("class_99") == Some(99)` and `number("cavalry") == Some(8)`.
- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p oar-convert map::`
Expected: FAIL or compile errors.

- [ ] **Step 3: Implement**
  - **The name table** in `armor.rs`. It follows openage's DE2 lookup, which extends AoC and HD. The values are snake_case:

    | Numbers | Names |
    |---|---|
    | 0–5 | `wonder`, `infantry`, `turtle_ship`, `pierce`, `melee`, `war_elephant` |
    | 8 | `cavalry` |
    | 11 | `building_no_port` |
    | 13–40 | `stone_defense`, `animal_predator`, `archer`, `ship_camel_saboteur`, `ram`, `tree`, `unique_unit`, `siege_weapon`, `building`, `wall`, `gunpowder`, `boar`, `monk`, `castle`, `spearman`, `cavalry_archer`, `eagle_warrior`, `camel`, `anti_leitis`, `condottiero`, `anti_gunpowder`, `fishing_ship`, `mameluke`, `hero`, `siege_ballista`, `skirmisher`, `camel_rider`, `class_40` |

    Anything else is `class_<N>`.
  - **`classes`:** maps every `HitType` to `Hit { class: class_name(...), amount: i32::from(amount), .. }`.
  - **The unit:** `ranged = projectile_id0 >= 0`, and the attack exists when any amount is above 0. `default_armor = i32::from(combat.default_armor)` and `bonus_damage_resistance = fixed(tail.bonus_damage_resistance)`.
  - **Units without a combat part** get `armor: vec![]` and `default_armor: 10000`.
  - **Old report lines go:** the two "classes other than melee and pierce" notes.
  - **`convert` in `mod.rs`:** sets `armor_classes` from `armor::armor_classes(...)`.
- [ ] **Step 4: Run the tests**

Run: `cargo test -p oar-convert && cargo clippy -p oar-convert --all-targets -- -D warnings`
Expected: PASS. The DE tests are skipped without `OAR_DE2_PATH`. Converted data must still load: `GameData` resolves inside the tests that call `convert`.

- [ ] **Step 5: Commit** with the message `convert: keep every attack and armour class from the dat`.

### Task 3: Damage over classes, and the HUD

**Files:**
- Modify: `crates/sim/src/combat.rs:1-10,118-130` and its tests
- Modify: `crates/sim/src/lib.rs`, to export `damage`
- Modify: `crates/sim/src/research.rs:209`, `crates/sim/src/civ.rs:115` (field renames)
- Modify: `crates/game/src/hud.rs:88-104`
- Modify: `crates/ai/src/lib.rs`, only if it fails to compile (it uses `attack.is_some()`)

**Interfaces:**
- Consumes: Task 1's `UnitType::armor_against`, `Attack::hits`, `GameData::armor_class` and `MELEE`/`PIERCE`.
- Produces: `pub fn damage(data: &GameData, attack: &Attack, target: &UnitType) -> u32` in `combat.rs`, re-exported from `oar_sim`. Task 5 uses it.

- [ ] **Step 1: Write the failing tests** in `combat.rs`. They build `UnitType`s from the sandbox and edit them:

```rust
#[test]
fn bonuses_add_up() { /* spearman vs scout: max(0,3-0) + max(0,15-0) = 18 */ }
#[test]
fn unlisted_classes_use_default_armor() { /* spearman's building hit vs scout: ignored (10000) */ }
#[test]
fn negative_armor_adds_damage() { /* militia 4 melee vs target with melee -2 → 6 */ }
#[test]
fn damage_is_at_least_one() { /* every class cancelled → 1 */ }
#[test]
fn resistance_scales_bonus_classes_only() {
    // target bonus_damage_resistance 0.5: spearman (3 melee, 15 cavalry) vs scout →
    // 3 + 7.5 = 10.5 → rounds to 11; base melee part not reduced
}
#[test]
#[ignore = "unconfirmed in DE: measure whether the minimum of 1 applies before or after resistance"]
fn resistance_and_minimum_match_de() {}
```

The existing combat tests keep their expected values: militia 4 against a villager, archer 3 against militia, and 1 per hit against a town centre.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p oar-sim combat`
Expected: compile errors for `damage`.

- [ ] **Step 3: Implement `damage`.** It sums the parts in `Fixed`:
  - each part is `max(0, attack − armor_against)`;
  - a class whose `number` is neither `MELEE` nor `PIERCE` is multiplied by `1 − bonus_damage_resistance`.

  Round the sum to nearest, halves up, then take `max(1)`. Comment the rounding as temporary until 4c, where HP becomes fixed point. `hit` calls `damage`. Update the module doc comment to the new formula.
- [ ] **Step 4: Update the HUD.**
  - The attack line is the amount for `MELEE`, or for `PIERCE` when `ranged`, plus `melee`/`pierce` and the range as now.
  - The armour line is `Armour {melee}/{pierce}`, from `armor_against` of the classes numbered 4 and 3.
- [ ] **Step 5: Run the tests**

Run: `cargo test -p oar-sim -p oar-ai && cargo build -p oar-game && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 6: Commit** with the message `sim: damage over DE's armour classes`.

### Task 4: Effects on every class, and set

**Files:**
- Modify: `crates/convert/src/map/techs.rs:17-22,174-260` and its tests
- Modify: `crates/convert/src/map/mod.rs`, for the report line on unlisted classes

**Interfaces:**
- Consumes: Task 1's `Attribute::{Attack, Armor, BonusDamageResistance}`, `Op::Set`, `Effect::class`; Task 2's `armor::class_name`.
- Produces: no new public API.

- [ ] **Step 1: Write the failing tests** in `techs.rs`:

```rust
#[test]
fn class_values_decode_sign_and_magnitude() {
    assert_eq!(class_and_amount(1025.0), (4, 1));
    assert_eq!(class_and_amount(-1025.0), (4, -1));
    assert_eq!(class_and_amount(-2819.0), (11, -3));
    assert_eq!(class_and_amount(15365.0), (60, 5));
}

#[test]
fn attack_and_armor_effects_map_on_every_class() {
    // fixture effects: type 4 attr 9 value 27*256+2 → Attack class "spearman" Add 2;
    // type 4 attr 8 value -(3*256+1) → Armor class "pierce" Add -1;
    // type 5 attr 9 value 4*256+125 → Attack class "melee" Multiply 1.25;
    // type 5 attr 9 value 4*256+150 → Multiply 1.5 (low byte unsigned);
    // type 0 attr 24 value 0.25 → BonusDamageResistance Set 0.25;
    // type 0 attr 0 value 50 → Hp Set 50
}
```

Update `effects_on_units_and_classes_map_to_attributes` to the new attribute names.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p oar-convert map::techs`
Expected: FAIL.

- [ ] **Step 3: Implement**
  - **Effect types:** `SET: u8 = 0` is mapped next to `ADD` and `MULTIPLY`.
  - **`class_and_amount`:** returns `(u16, i32)` by sign and magnitude. For `MULTIPLY` on attributes 8 and 9, the value is `Fixed::from_ratio(low byte as unsigned, 100)`.
  - **Attribute 24** maps to `BonusDamageResistance`, with value `fixed(attr_d)`.
  - **Attributes 8 and 9** map to `Armor` and `Attack` for every class, with `class: Some(class_name(..))`.
  - **Old report lines go:** "armour and attack effects on other classes left out" is removed.
  - **New report lines** in `mod.rs`, after converting:
    - `report.note("attack and armour effects on classes a unit lacks: left unchanged (unconfirmed in DE)")`, once per (effect, unit) pair whose unit doesn't list the class;
    - `report.note("bonus damage resistance rounded to whole damage until 4c")`, once per unit or effect with a resistance above 0.
- [ ] **Step 4: Run the tests**

Run: `cargo test -p oar-convert && cargo clippy -p oar-convert --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit** with the message `convert: attack, armour and resistance effects on every class`.

### Task 5: DE matchups and the real conversion

**Files:**
- Modify: `crates/convert/tests/de2.rs`
- Modify: `docs/superpowers/specs/2026-12-18-m4b-armour-classes-design.md`, only to record results

**Interfaces:**
- Consumes: Task 3's `oar_sim::damage`, and the converted `GameData` from `converted()` in `de2.rs`.

- [ ] **Step 1: Write the test** `de_matchups_follow_the_formula` in `de2.rs`. It is skipped without `OAR_DE2_PATH`, like the others. The converted unit names come from DE's strings: look them up in the converted data, and fix the names below if they differ. Each line is attacker, target, expected damage:

  - militia → militia: 4
  - archer → spearman: 7
  - spearman → knight: 16
  - militia → house: 6
  - archer → battering ram: 1
  - scout cavalry → monk: 9

  Also add `#[ignore = "unconfirmed in DE: measure in the scenario editor (spec table)"] fn de_measured_matchups()` as a placeholder, to be switched on once the measurements are in.
- [ ] **Step 2: Run against the real game**

Run: `OAR_DE2_PATH="$(ls -d ~/snap/steam/common/.local/share/Steam/steamapps/common/AoE2DE 2>/dev/null || ls -d ~/.steam/steam/steamapps/common/AoE2DE)" cargo test -p oar-convert --test de2 -- --nocapture`
Expected: PASS. If a matchup fails, check the converted classes first; the formula only changes if DE's data disagrees.
- [ ] **Step 3: Reconvert and check the report**

Run: `cargo run --release -p oar-convert -- convert` then `grep -E 'class|resistance|effects on attribute (8|9|24)' ~/.local/share/ageofrust/de2/report.txt`

Expected:
- no "classes other than melee and pierce" lines;
- the "classes a unit lacks" and "resistance" lines present;
- no lines for attributes 8, 9 or 24.
- [ ] **Step 4: Run everything**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS.
- [ ] **Step 5: Commit** with the message `convert: test DE matchups against the real dat`.
