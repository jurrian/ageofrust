# Where DE keeps mechanics that are not in the unit and tech data

Found by reading the install (see CLAUDE.md: DE decides every number). Paths are
relative to the game folder. Only `empires2_x2_p1.dat` and `hotkeys.json` are
read by the converter today.

## Player resource slots in the `.dat` (`Civ.resources`)

The converter already parses each civ's resource array (`crates/convert/src/dat/units.rs`)
but does not export it. Slot `i` is named by string `15000 + i`. Many slots are
hidden mechanics, and the `.dat` holds their start values.
`cargo run --release -p oar-convert --example dump_civ_resources -- GAME_DIR` prints them.

Values read from the `.dat` (the first real civ, unless noted):

| Slot | Name | Value | Notes |
| --- | --- | --- | --- |
| 36 | Farm Food Amount | 175 | gaia 0 |
| 46 | Tribute Inefficiency | 0.3 | tribute fee |
| 62 | Building Housing Rate | 20 | |
| 63 | Tax Gather Rate | 32000 | |
| 65 | Salvage Decay Rate | 5 | |
| 78 | Trade Vig Rate | 0.3 | market fee; help text: Guilds 15 %, Grand Trunk Road 10 % |
| 84 | Starting Villagers | 3 | |
| 88 | Fish Trap Food Amount | 700 | |
| 182 | Convert Building Chance | 25 | |
| 191 | Relic Gold Production Rate | 30 | |
| 213 | Raiding Productivity | 50 | |
| 270, 271 | Unit and Building Repair Cost | 0.5 | |
| 281 | Military Convert Chance | 38 (25 for Achaemenids, Athenians, Spartans) | |
| 288 | Pasture Food Amount | 345 | |
| 289, 290 | Pasture Animal and Herder Count | 3 and 2 (0 for Macedonians, Thracians, Puru) | |
| 503 | Wood Trade Ratio | 0.5 (0.25 for 6 civs) | |
| 263 | Starting Scout ID | 448 (others: 751, 1755, 2550) | |

Not in the data, so they live in code: how builders combine, the gather
accumulator, and conversion resistance beyond its start value.

## Scripted effects: `resources/_common/xs/Effects.xs`

The `.dat` names scripted effects only as `EffectFunctionN` (attribute 33). The
source is readable. Examples: Malian, Portuguese, Polish and Shu/Athenian
gatherer bonuses add a second resource at 0.01 per unit gathered
(`cTaskTypeAdditionalResource`); Saracen Bimaristan is an aura (work value 75,
range 5); Celtic Stronghold an aura (30, range 7); Tuntian trickles food at
0.01. `Constants.xs` has the attribute and class ids.

## What `xs/Constants.xs` defines

DE's script constants are the engine's own names for the numbers in the data.

- **Effect types** (`cSetAttribute` 0, `cEnableObject` 2, `cUpgradeUnit` 3, `cAddAttribute` 4, `cMulAttribute` 5, `cMulResource` 6, `cSpawnUnit` 7, `cModifyTech` 8, `cSetPlayerData` 9, `cSetUnitAttribute` 10, `cAddUnitAttribute` 11, `cMulUnitAttribute` 12, `cEnableSmartProjectile` 19, `cSetTechCost` 100, `cAddTechCost` 101, `cDisableTech` 102, `cAddArmorType` 160, `cAddAttackType` 161).
- **Task types** the `.dat` can hold: MoveTo 1, Follow 2, Garrison 3, Explore 4, GatherRebuild 5, Graze 6, Combat 7, Shoot 8, Attack 9, Fly 10, UnloadBoatLike 12, Guard 13, UnloadOverWall 14, Make 21, Build 101, MakeUnit 102, MakeTech 103, Convert 104, Heal 105, Repair 106, GetAutoConverted 107, DiscoveryArtifact 108, Hunt 110, Trade 111, GenerateWonderVictory 120, LootGather 122, Housing 123, Pack 124, UnpackAndAttack 125, OffMapTrade 131, PickupUnit 132, ChargeAttack 133, TransformUnit 134, KidnapUnit 135, DepositUnit 136, Shear 149, GenerateResources 151, MovementDamage 152, MovableDropsite 153, Loot 154, Aura 155, ExtraSpawn 156, Stinger 157, HPTransform 158, Amphibious 159, HPModifier 160, Refund 161, AdditionalResource 164. Check the converter and sim handle (or deliberately skip) each one a unit in the data uses.
- **Task attributes** (the fields a script edits): WorkValue1 and 2, WorkRange, SearchWaitTime, CombatLevelFlag, OwnerType, ProductivityResource, ResourceIn and Out, AutoSearch, CarryCheck, BuildingPick, GatherType, EnableTargeting, TaskType, ObjectId and ObjectClass.
- **Resource slots set by code, not by the `.dat`** (all zero in the data, so the engine writes them at game start, and the rules behind them sit in the executable): Convert Min and Max Adjust (176, 177), Convert Resist Min and Max Adjust (178, 179), Convert Building Min and Max (180, 181), Conversion Resistance (77), Heal Rate Modifier (89), Healing Range (90), Construction Rate Modifier (195), Research Cost and Time Modifier (85, 86), Gather Accumulation (64), Allow Formations (66), Can Convert (67), Boarding Recharge Rate (83), Dominant Sheep Control (97). The conversion formula is therefore not in the data.

## Drop-off rules: `resources/_common/dat/dropsites.json`

Town Center, Mill, Settlement and the Greek command tent take livestock
(`accepts_livestock`); sheep (object group 58, state 5) and hunted animals
(group 9, state 5, forced return state 2) go to the TC and Mill. Farms take only
villagers 214 and 259. Mule Carts take everything but livestock and farms.

## Other tables

`objreplacement.json` (50 % male or female villager), `linkedUnits.json`,
`linkedTechs.json`, `sharedbuildings.json`, `unitlines.json`,
`unitcategories.json`, `airesourcetypes.json`. The AI scripts under `ai/` are
strategy and give almost no rules.

## The executable and the benchmark save

- `AoE2DE_s.exe` stores object members encrypted (`field ^ K1 ^ K2`, `pointer + K`)
  and splits functions into chunks. No literal 0.7 or n^0.7 table exists. A
  decompiler with constant propagation (Ghidra 12.2, which needs Java 25) is the
  way in.
- `resources/_common/performance/benchmark.aoe2spgame` is a raw-deflate (`wbits -15`)
  save, 22 MB inflated: about 1.2 MB of AI memory per player, then map arrays at
  about 10.6 MB, then variable-length object records.

## `.dat` fields the converter parses but drops

`Tools_Builds/docs/Source.7z` holds the source of genieutils (GPL), whose
`src/dat` names DE's fields. Compared with `crates/convert/src/dat/units.rs`:

- **Train locations are split wrongly.** DE stores `count x {train time i16, building i16, button u8, hotkey i32}`. We read the first location's first five bytes as `creation_time`, `train_location_id` and `creation_button_id`, then `count - 1` "variants" whose `unknown_0` and `unknown_1` are the previous location's hotkey and whose `unknown_2` to `unknown_4` are the next location's time, building and button; `unknown_de2_6` and `_7` are the last hotkey. 18 units have a second building (`dump_train_locations` example): Pikeman, Halberdier and Serjeant also at the Donjon (1665), Petard and Konnik also at the Krepost (1251), Temple Guard at the Barracks (28 s) and building 104 (25 s), Serjeant 12 s at the Castle but 16 s at the Donjon.
- **Misnamed:** `heal_timer` is RearAttackModifier; `min_convert_mod` and `max_convert_mod` are Min and Max Conversion Time Mod; `charge_cost` is ChargeEvent.
- **Named by genieutils:** `unknown_de2_0` to `_4` (combat) are DamageReflection, FriendlyFireDamage, InterruptFrame, GarrisonFirepower, AttackGraphic2; `unknown_de2_8` to `_15` (creatable) are IdleAttackGraphic, ChargeTarget, ChargeProjectileUnit, AttackPriority, InvulnerabilityLevel (an `f32`, read as `i32`), then ButtonIconID `i16`, ButtonShortTooltipID `i32`, ButtonExtendedTooltipID `i32`, ButtonHotkeyAction `i16` (same 12 bytes we read as three `i32`); the task's `unknown_de2` is Enabled.
- **Gameplay fields dropped** (parsed, never used): blast damage, range and levels (splash), bonus damage resistance, rear and flank attack modifiers, charge fields (DE charge attacks), conversion time and chance mods, garrison repair rate, garrison firepower, damage reflection, friendly fire, attack reaction, search radius, turn speed and yaw rates, transform unit, and every task field beyond kind and target (`work_value1` and `2`, `work_range`, `search_time`, `gather_type`, `owner_type`, `combat_level_flag`, `carry_check`), which carry per-task rates such as heal and aura values.
