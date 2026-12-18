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
