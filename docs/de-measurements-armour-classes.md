# DE measurements for armour classes and bonus damage

These nine measurements settle what the milestone 4b converter could only mark as unconfirmed ([design](superpowers/specs/2026-12-18-m4b-armour-classes-design.md)). DE is the reference: if a measurement differs from the expected value, DE wins and the code changes, not the measurement.

## Setup

Scenario Editor → new scenario on a small flat map. Player 1 and Player 2 enemies, both **Byzantines**, **Dark Age**, no technologies, unless a row says otherwise. Place one attacker (Player 1) next to one target (Player 2), make it attack, select the target and read its HP. Record **HP lost per hit** over 2–3 hits, not the absolute HP.

Ranged attackers can miss: count only arrows that hit.

## A. Damage formula (expected values come from DE's `.dat` and the formula)

| # | Attacker | Target | Expected per hit | What it checks |
|---|---|---|---|---|
| 1 | Militia | Militia | 4 | sanity |
| 2 | Archer | Spearman | 7 | bonus +3 against spearmen |
| 3 | Spearman | Knight | 16 | bonus +15 against cavalry |
| 4 | Militia | House | 6 | negative armour adds damage |
| 5 | Archer | Battering Ram | 1 | minimum of 1 |
| 6 | Scout Cavalry | Monk | 9 | bonus +6 against monks |

## B. Rules the converter only marked as unconfirmed

| # | Setup | Result means | Code to change |
|---|---|---|---|
| 7 | **Effect on a class the unit lacks.** DE's Varangians team bonus gives Knights +1 attack against infantry, but a Knight's attack list has no infantry class. Put a Player 1 **Knight** on a team with a **Varangians** player, and let it hit a Player 2 **Militia** (infantry armour 0, melee 0). Measure HP lost per hit. If Varangians isn't available, report that and skip. | **10** = DE ignores the effect when the class is missing (what we do now). **11** = DE adds the class. | `Effect::apply` in `crates/data/src/tech.rs`: create the entry when missing. |
| 8 | **Repeated attack class.** DE's data lists the Huskarl's archer bonus twice, 6 then 0. Measure a **Huskarl** hitting an **Archer**, then hitting a **Villager**, in the same conditions (both have melee 0 and pierce 0 armour). Subtract the two results. | **6** = the largest entry applies (what we do now). **0** = the last entry wins. | `hits()` in `crates/convert/src/map/units.rs`. |
| 9 | **Bonus damage resistance.** Some civilisation bonuses give 25% resistance to bonus damage: "Elephant resistance" (elephant units) and "Citadels" (castles). Take a **Pikeman** hitting a **War Elephant** of a civilisation that has the bonus, then the same of a civilisation without it. Note both results. | The bonus part should be reduced by 25% and the base melee part not. We implement exactly that, rounded to a whole number. | The resistance rule in `crates/sim/src/combat.rs`, and whether attribute 24 is the right attribute. |

## Report back

A table: test #, measured HP lost per hit, matches expected (yes/no), anything odd. Close the scenario without saving.

When the results are in, update the "Results" section of the design doc, switch the matching `#[ignore]` placeholder tests on, and fix any code a result contradicts.
