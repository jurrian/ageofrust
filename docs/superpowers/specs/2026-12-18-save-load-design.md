# Save and load design

Saved games for single-player games: a versioned file format that keeps working across game versions, named slots, and loading a game from the command line, paused. It is the base of the later update button (save, rebuild, relaunch, load paused); the slot screens in the menu come after `m1k-de-interface` has merged.

## Intent

- **Players** want to stop a game and continue it later, in named slots, and to find their saves working after the game has been updated.
- **The developer** wants to fix a bug in a running game and see the fix in the same game: save, rebuild, load paused. That is the update button, which comes next and needs this.
- The user's rule: **only a major version may break savegames.** Until the first major bump (`1.0.0`) no save ever breaks. See "Savegames" in `CLAUDE.md`.

## Goals

- Save and load a single-player game completely: it continues as if never interrupted.
- Saves survive game versions: every save from any version of the same major loads in every later version of that major. Each change to what a save holds comes with a migration.
- A save records its format number and the game version. A save from another major is shown as incompatible, with both versions named, and not loaded.
- Named slots: save under a name, list slots newest first with name, version, tick and time, load one, overwrite, delete.
- `oar-game --load SLOT` starts the game with a saved game, paused. `--save SLOT` together with `--exit-at TICK` writes a slot at that tick.
- Data fixes show after a load: unit stats are recomputed from the data the game runs with, not copied from the save.

## Non-goals

- The slot screens in the menu (a follow-up after `m1k-de-interface`), and the update button.
- Multiplayer saves, autosave timers, quick-save hotkeys (DE has none), thumbnails, compression, cloud sync.
- Loading saves of a different major, or of a format newer than the game knows.
- Camera, selection and control groups beyond what the "client" part below lists.

## Anti-goals

- A save that loads but silently differs from the saved game.
- A save that breaks when simulation internals are refactored, or when a DE update renumbers the converted data.
- Losing an existing save because a save, an overwrite or a crash was interrupted.
- Any panic on a corrupt, truncated or hand-edited file: every failure is an error with a message.
- Floating point in anything the save stores or restores: values are stored exactly (`Fixed` as its raw integer), so a save written on one OS loads identically on another.

## Constraints

- Rust 2024, no new dependencies: `serde` and `ron` are already in. Text RON, like `settings.ron` and the converted data.
- No `HashMap` or `HashSet` iteration; restored units keep their order and IDs.
- Simulation crates never depend on Bevy. The save format lives in `oar-sim` (module `save`), so it is tested headless, with its fixtures in `crates/sim/tests/saves/` (the path `CLAUDE.md` names).
- Singleplayer only: a game with a network session (`Net` other than `Offline`) cannot be saved.
- DE is the reference: nothing here changes a gameplay rule.

## Approaches

| Approach | Trade-off | Decision |
|---|---|---|
| **A. A separate, versioned save schema:** plain data structures written by `Sim::to_save` and read by `Sim::from_save`; things referenced by name; old formats upgraded by migrations | A second description of the state to keep in step, and a migration per change; internals stay free to change and the promise is testable | **Chosen** by the user |
| B. Derive serialisation on the simulation's own types | Least code; every refactor silently changes the file format, so it cannot back the promise | Rejected |
| C. Replay-style saves (setup plus commands) | Any simulation fix replays differently, so it survives no version change | Rejected |

## Design

### The file

One RON file per slot: `SaveFile { format, version, name, saved_at, tick, data, state, sim, client }`.

- `format`: `SAVE_FORMAT`, starting at 1.
- `version`: the full game version with build number of the saving build, such as `0.2.0+160.abc1234`.
- `name`: the slot's name as the player typed it. `saved_at`: seconds since the Unix epoch, as an integer. `tick`: the game's tick, so slots can be listed without reading the simulation.
- `data`: checksum of the game data in use. `state`: `Sim::checksum()` at the save. Both are informational: a rebuilt game may legitimately differ. A difference is logged, never an error.
- `sim`: the simulation (below). `client`: what the game keeps around it (below).
- **Text:** pretty RON with `\n` line ends on every system, so the same save is the same bytes everywhere.
- **Peeking:** `save::peek(text) -> Result<Header>` reads only the header, so listing slots does not parse whole games.

### The simulation part (`SimSave`)

Everything in `Sim` that counts toward its checksum is saved, exactly:

- tick, random generator state, `next_id`, defeated flags, stockpiles;
- per player: civilisation and the researched techs **in the order they were researched**. `PlayerState` gains the research order for this. The player's unit types are not saved: they are rebuilt from the current data by applying the civilisation's bonuses and then the researched techs in order, so data fixes show up. Research also adds its HP gain to existing units, and the saved HP already contains that, so the rebuild changes the types only and never touches a unit's HP;
- the map: width, height and terrain per tile;
- every unit: ID, owner, type, position, HP, supply left, carried resource, cooldown, construction progress, task, path, production queue and progress.

Not saved, because they are rebuilt: blocked tiles, the path field cache, the spatial buckets.

- **By name, not number:** unit types, techs, civilisations and terrains are stored by their names in the data, and resolved to IDs on load. A name the running game lacks is an error that names it and the save's version. A DE data update that renumbers things therefore breaks nothing.
- **Exact values:** `Fixed` is stored as its raw integer. Tasks and queues are plain enums and structs defined in the save module, not the simulation's types.
- **Validation on load:** every reference (owner, unit IDs inside tasks, tile indices, player count) is checked, so a corrupt file is an error, not a panic.

### The client part (`ClientSave`)

What a player would notice missing: the local player; for each player the computer plays; the fog (explored tiles and the seen buildings and resources of the local player); how many units the game started with (the audio code tells trained units from starting ones by ID); the camera position and zoom; the selection and the control groups, if the game has them; pending orders are not kept (the game is paused when saved). Stored compactly: the explored tiles as a bit grid in a short string.

### Compatibility (`save::compat`)

`check(save_version, running_version, format) -> Compat`:

- same major, same or older version: `Ok`;
- same major, newer minor or patch: `Warn` ("saved in a newer version, may not load fully") and it loads;
- different major: `Incompatible { saved, running }`, not loaded;
- `format` above `SAVE_FORMAT`: `TooNew`, not loaded, with "update the game".

### Migrations

`SAVE_FORMAT` is the format the game writes. **Each older format stays in the code as a frozen schema module** (`save/v1.rs`, `save/v2.rs`, ...), with a typed migration from it to the next one, chained up to the current schema (`save/schema.rs`). The compiler then checks every migration. The first format is 1 and `schema.rs` is it, so no frozen module and no migration exist yet; the dispatch on the format number, the tests and the rules are in place from the start. To change what a save holds: copy `schema.rs` to `v<N>.rs` and never touch it again, change `schema.rs`, raise `SAVE_FORMAT`, and write `v<N>` to current.

*My earlier call was to migrate on generic RON values so old types need not be kept. It does not work: `ron::Value` cannot represent enums (a task such as `Gather(site: 3)` reads back as a plain map and cannot be converted back), and the save holds enums.*

### Slots (`oar-game`)

- Saves go in the `saves` folder next to the settings (`<settings folder>/ageofrust/saves/`, found as `settings_path` finds its folder).
- The file name is made from the name: letters, digits, `-`, `_` and spaces kept, other characters replaced, at most 60 characters, compared without regard to case so Windows and macOS agree. The name inside the file is the player's.
- Writes go to a temporary file in the same folder and are renamed over the slot, so a crash never leaves half a save and an overwrite never loses the old one before the new one is complete.
- `slots() -> Vec<SlotInfo>`: name, version, compat, tick, saved_at; unreadable files are listed as broken with their error, not skipped.
- `save_slot`, `load_slot`, `delete_slot`.

### Loading into the game

- `--load SLOT` starts a single-player game from the save: the data currently loaded, the simulation restored, the fog and camera restored, `menu_open` true so the game is paused (the existing single-player pause).
- `--save SLOT` with `--exit-at TICK` writes the slot when that tick is reached.
- A `Warn` is logged and shown as the existing feedback line; `Incompatible`, `TooNew` and every error stop the launch with the message.

### Tests

- **The core guarantee:** run each golden replay to a middle tick, save, restore into a new `Sim`, finish the replay with the remaining commands, and compare every recorded checksum. This covers every field of the state, queues, paths and cooldowns included, with no hand-written list.
- **Round trip:** `to_save` then `from_save` gives an equal checksum; a text round trip does too.
- **Fixtures:** each format has a committed `crates/sim/tests/saves/format-N.save.ron` made from the sandbox data. A test loads every fixture through the migration chain and checks facts about its game that are written down by hand (unit counts, stockpiles, tick, researched techs), then steps 100 ticks. `SAVE_FORMAT` must equal the highest fixture number. Fixtures are never edited or deleted.
- **Compatibility:** each `check` outcome, using version strings.
- **Errors:** unknown names, out-of-range references, truncated and empty files, a wrong format, all give errors, none panic.
- **Slots:** names to file names, collisions, overwrite is atomic (a failed write leaves the old save), listing order, broken files.
- **Data fix:** a save loaded with unit stats changed in the data shows the new stats and keeps the units' HP.

### CI

A step on pull requests and branches fails when a file under `crates/sim/tests/saves/` is modified or deleted relative to `main` (`git diff --diff-filter=MD`, which needs the full history to be fetched). This backs the rule in `CLAUDE.md`; the rule itself says to stop and warn the user first.

### Versioning of this work

The feature is a minor bump. It ships `SAVE_FORMAT` 1 and no migration, so it breaks nothing. It builds on `versioning`: the branch starts from it and merges after it.

## Calls made after the builder check

These are the builder's open questions that I settled; the user can overturn any of them.

- **Rebuilding unit types gives the live state exactly,** because units hold no stats of their own (only HP, which is saved) and research applies its effects in a recorded order. The golden-replay test proves it.
- **HP when a data fix changes the maximum:** the saved HP is kept, capped at the new maximum if that is lower. A raised maximum does not heal.
- **Loaded games record nothing:** no replay and no desync report, as both exist for multiplayer and saves are single player. The loaded `Game` gets a `setup` rebuilt from the save (players, civilisations, map, and the starting unit count) so code that reads it keeps working.
- **Version comparison ignores the build number:** only `major.minor.patch` is compared, as numbers. A build without git information (`+unknown`) is fine.
- **Rebuilt or dropped on load:** unit interpolation state, the building being placed, the fog's current sight (recomputed), recentring. The benchmark script mode cannot be saved: `--save` is refused there.
- **Flags:** `--load` excludes `--host`, `--join`, `--play`, `--map`, `--seed`, `--no-ai` and `--bench`, each an error like the existing "exclude each other" ones; the AI players come from the save. `--sandbox` and `--data DIR` still choose which data the save is loaded against. `--save` needs `--exit-at` and an offline game.
- **When `--save` writes:** the moment the `--exit-at` tick is reached, after the checksum is logged and before the screenshot and the five-second linger.
- **Which tick a save holds:** the state after N whole steps, between ticks: commands for tick N have not been applied, and orders waiting in `pending` are dropped. The golden-replay test applies the commands of ticks before N to the first simulation and those from N on to the restored one.

## Left to the builder

- Exact structure and field names of the save module, the error type and its messages.
- How the fog bit grid and the control groups are encoded, and what "control groups" are if the game has none yet.
- File name rules beyond what is written above, as long as two names never collide on any of the three systems.
- Whether `peek` and the full load share one parser.
- How `PlayerState` records the research order.
