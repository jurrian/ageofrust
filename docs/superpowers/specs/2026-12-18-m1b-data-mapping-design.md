# Milestone 1b: DE2 data to game data design

Second part of milestone 1 (converter), after [1a](2026-12-18-m1a-dat-reader-design.md).
The user asked for autonomous progress; the calls below are the builder's.

## Intent

Turn the records read in 1a into the game's own `GameData` (RON), so that the simulation can play with AoE2 DE's real units, technologies and civilisations.

The schema stays as it is in this part.
Whatever it cannot express is left out and counted in a report, so later milestones know what to add.

## Decisions

- **Command:** `oar-convert convert [--game PATH] [--out DIR]`.
  - It writes `data.ron` and `report.txt` to `DIR`.
  - The default `DIR` is `<user data dir>/ageofrust/de2`:
    - Linux: `$XDG_DATA_HOME` or `~/.local/share`;
    - macOS: `~/Library/Application Support`;
    - Windows: `%APPDATA%`.
- **Names:**
  - Each unit and technology gets its English name from `resources/en/strings/key-value/key-value-strings-utf8.txt`, by its language id, in snake case: "Scout Cavalry" → `scout_cavalry`.
  - Without a string it falls back to the internal name, lowercased.
  - A name taken twice gets `_<id>` on the later one.
- **Which units:**
  - Every unit and building in the tech tree.
  - The villager (83).
  - Gaia resources: trees (class 15), gold mines (32), stone mines (8), berry bushes (7), prey (9) and herdables (58).
  - Everything else, such as campaign heroes, decorations and the villager's per-task variants, is left out.
  - Units are taken from civilisation 1's copy; other civilisations differ through their bonuses.
- **Unit fields:**
  - Read directly: hit points, speed, line of sight, cost (food, wood, gold and stone), creation time, and radius from `radius_x`.
  - Footprint (buildings): the clearance size, rounded.
  - Population:
    - cost: a resource storage of type 11;
    - space: one of type 4.
  - Supply (gaia): its first resource storage of food, wood, gold or stone.
  - Attack:
    - damage: the larger of the melee (class 4) and pierce (class 3) attacks;
    - kind: pierce when the unit fires a projectile;
    - range and reload: from the weapon range and attack speed.
  - Armour: class 4 is melee, class 3 is pierce. Other attack and armour classes (bonus damage) are counted in the report and left out.
- **Units that act:**
  - Gathering: the villager gathers at the work rates of its per-task variants:
    - forager 120 for food;
    - lumberjack 123 for wood;
    - gold miner 579 and stone miner 124.
  - The villager's carry capacity is `resource_capacity`.
  - Drop sites: a building takes a resource when that resource's gatherer variant lists it among its drop sites.
  - Training: buildings train the included units whose train location they are.
  - Building: the villager builds the included buildings whose train location is a villager.
- **Technologies:**
  - Those in the tech tree and the ages (101, 102, 103), with their English name, cost, research time and research location.
  - Requirements:
    - When every listed requirement is needed, all are kept.
    - When the file asks for any N of them, only the age requirement is kept. The schema has no "any of", so this is counted in the report.
  - Units: a unit's `requires` is the technology that enables it in the tech tree. A unit reached by an upgrade (effect 3) requires the upgrading technology; the older unit stays trainable.
  - Effects:
    - The relative (4) and multiply (5) attribute effects map to `Add` and `Multiply` for:
      - hit points (0);
      - line of sight (1);
      - speed (5);
      - armour (8) and attack (9), class 3 or 4 only, where the class is the value's high byte;
      - range (12);
      - carry capacity (14);
      - work rate (13), for villagers only, as a gather rate per resource.
    - Targets are a unit, or every included unit of a class.
    - Everything else is counted in the report.
- **Civilisations:**
  - Every civilisation but Gaia (0).
  - `disabled`: from the civilisation's tech tree bundle:
    - effect 102 names a technology;
    - effect 2 with b = 0 names a unit.
  - `bonuses`:
    - the mappable effects of its tech tree and team bonus bundles;
    - the effects of free technologies of that civilisation: no cost, no research location, no requirement beyond the Dark Age.
- **Proof:**
  - Unit tests on small built `Dat` values.
  - With `OAR_DE2_PATH`:
    - converting the installed game gives data that `GameData::from_ron` accepts;
    - the data holds `villager` (25 hp), `archer` and `loom`, and the British have archer range or another bonus;
    - a simulation with two villagers and a town centre each runs 600 ticks.

Out of scope for 1b: playing the converted data in the game window (it needs maps and sprites), upgrades as replacements, bonus damage classes, set-value effects and "any of" requirements.
