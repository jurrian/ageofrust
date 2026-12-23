# CLAUDE.md

## The rules and the look come from The Age of Kings

The roadmap is in `docs/roadmap.md`. **1.0.0 plays by the rules of the original *Age of Empires II: The Age of Kings*, with AoK's own assets** (sprites, terrain, sounds, interface, from its `.drs` files; the user decided this on 2026-12-20, replacing DE's assets). **2.0.0 maps DE's rules.** Until 1.0.0 the `0.x` releases move the game from DE's numbers to AoK's, and the AoK numbers come in as soon as possible, with no period of mixed rules.

The game must behave as close to The Age of Kings as possible. AoK's own data (`GAME/DATA/EMPIRES2.DAT`) and its executable (`GAME/EMPIRES2.EXE`, not encrypted) decide every gameplay number, rule and quirk. The install the user supplied is in `~/Downloads/AOE2`, and nothing from it goes into the repository.

- Other sources (DE's and HD's data, openage's notes, wikis and videos) are leads to check against AoK, never the answer. DE's data and assets are the lead for 2.0.0, not for 1.0.0.
- Don't choose a "fairer", "simpler" or "nicer" rule over what AoK does. If AoK's behaviour isn't known, read it in AoK's executable; if it cannot be read, say so, rather than picking one.
- Content and features that AoK lacks (DE's later civilisations, units, technologies and mechanics) stay out of the 1.0.0 game, unless the user asks for them. Where DE differs from AoK, note it in `docs/aok-vs-de.md` for 2.0.0.
- Every rule that isn't settled from AoK's files or executable is listed in `docs/de-unknowns.md` (its name dates from the DE plan; its entries are being re-aimed at AoK), with what the game does in its place. Before building a mechanic, add what the data leaves open there; a stand-in in the code names its entry (`U-…`). An entry is removed only with its source.

## Parallel work: one feature, one branch, one worktree

Several Claude Code sessions may work on this repo at the same time. To keep them from overwriting each other's files, git index or build output:

- **Never develop a feature in the main checkout** (`/home/jurrian/develop/openage_rust`). The main checkout is for reading, reviewing and merging only.
- **Start each feature in its own worktree on its own branch**, created from an up-to-date `main`:
  - Start Claude in one with `claude --worktree <feature>`, or, in a running session, use the EnterWorktree tool. Both create it under `.claude/worktrees/<feature>`.
  - Without Claude: `git worktree add .claude/worktrees/<feature> -b <feature> main`
- **Branch names** follow the milestone style already in use, such as `m1i-all-sounds`, or are a short kebab-case description of the feature.
- **Stay in your own worktree.** Don't edit, build, commit, check out, stash or reset in another worktree or in the main checkout. Another session may be working there.
- **Commit only on your own branch.** Work reaches `main` by a merge or a PR, never by committing to `main` directly.
- **Before you start, check for overlap.** Run `git worktree list` to see what else is in progress. If your feature touches the same files as another branch, such as `crates/game/src/main.rs`, say so up front, so the conflict is planned instead of found at merge time.
- **Finishing a branch is automatic.** When the work on a branch is done, do all of this without waiting to be asked: merge `main` into the branch, make the version bump the change calls for (see Versioning), run the full checks (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`), commit, fast-forward `main` to the branch from the main checkout, do not tag it unless the user asks for a release (see Versioning), and remove the worktree and the branch. Report the result afterwards, including whether the bump was major. Three things still stop and wait for the user: a **major** bump or a change that breaks saves (see Versioning and Savegames), failing checks (fix them first; never merge red), and **pushing** to a remote, which is only done when the user asks.
- **Keep going.** Finishing a branch is not the end of the session's work. After the merge and the report, take the next unfinished item of the roadmap (`docs/roadmap.md`) and start it in a new worktree, then repeat, until the roadmap is done. Don't end your turn to ask "shall I continue?". Choose the next item yourself, in roadmap order, and say which one and why in a line. Stop only at the three stops above, or when an item needs a decision that is the user's (such as a rule AoK's files leave open and that can't be a documented stand-in in `docs/de-unknowns.md`). When you stop, say which stop it is.
- **When the branch is merged, remove the worktree** with `git worktree remove .claude/worktrees/<feature>`, then delete the branch.

### Build notes for worktrees

- Each worktree has its own `target/`, so its first build is a full build. The main `target/` is about 56 GB, so check free disk space before you start several worktrees. Don't point `CARGO_TARGET_DIR` at a shared directory: Cargo locks it, and branches would keep recompiling each other's output.
- Converted game assets are stored outside the repo, under the home directory (see `crates/convert/src/main.rs`), and are found through the `OAR_*` environment variables. They work the same in every worktree, so there is nothing to copy.

## Versioning

- **Version:** `major.minor.patch` in `[workspace.package] version` of the root `Cargo.toml`, the one place; every crate inherits it. The game shows it in its window title and with `oar-game --version`.
- **Build number:** the commits behind the build and the short hash, added as SemVer build metadata, such as `0.1.0+142.8525149`. `crates/game/build.rs` makes it at build time from git; `OAR_BUILD` in the environment overrides it. Never write it into a file.
- **When to bump:**
  - **major:** the only kind of change that may break savegames (see Savegames). Until the first major bump, `1.0.0`, no save ever breaks either: the whole `0.x` series keeps old saves loading. `1.0.0` is the first release that plays by The Age of Kings' rules with AoK's own assets, and where such matches can be played over a direct or local connection across Windows, macOS and Ubuntu (local cross-play). `2.0.0` is planned for mapping DE's own rules. **Never bump major on your own:** stop, tell the user in capitals that it is a MAJOR VERSION and why, and wait for a yes.
  - **minor:** a change that matters a lot to the player: a feature they will notice and use, or the next real part of a milestone, such as garrisons, DE's interface or hunting. Ask: would the player want to read about it first in the release notes?
  - **patch:** everything else the player can see: bugs fixed, and very small features such as one more button, key or label, a placeholder with a tooltip, or a tweak of a number. When in doubt between the two, it is a patch.
  - **A change that invalidates saves is major, whatever its size.** This includes a bug fix: if fixing a bug means saves can no longer be loaded and no migration can be written for them, the fix is a MAJOR VERSION and follows the stop-and-ask rule above and in Savegames. The size rule (minor or patch) only applies to changes that keep every save loading.
  - **Compatibility is separate from the size of the change.** A change to what the simulation does, or to a message or command, raises `PROTOCOL_VERSION` in `crates/net/src/message.rs`, so the lobby refuses the older release; a change to converted data raises `DATA_FORMAT` in `crates/data/src/lib.rs`; a change to what a save holds follows Savegames. These numbers go up whenever they must, with a patch or a minor bump as the size of the change says, and the changelog says so.
  - **none:** docs, CI, tests or refactors that change nothing the player sees. They get no changelog entry either.
- **Changelog:** `CHANGELOG.md`, newest first. Add one line per change under *Unreleased* as you work, in words a player understands, under *Added*, *Changed*, *Fixed* or *Removed*.
- **The version bump is the last step of a branch,** after you have merged `main` into it and before the fast-forward merge:
  1. Pick the bump from `main`'s current version, not the version the branch started from. Two parallel branches would otherwise claim the same number; whoever merges second re-bumps.
  2. Set the new version in the root `Cargo.toml`, and run `cargo check` so `Cargo.lock` follows.
  3. Move the *Unreleased* entries under a new `## [x.y.z] - YYYY-MM-DD` heading.
  4. Run the tests: `version::tests::the_changelog_matches_the_version` fails if the changelog's newest version and the Cargo version differ.
- **Tag** only to mark a release, and only when the user asks: not every version bump is a release. Tag the merge on `main` as `vX.Y.Z` (`git tag vX.Y.Z`), only from `main`. CI runs on every push to `main`. Pushing the tag (which the user does) starts the build, which waits for CI to pass on the tagged commit and then makes a GitHub Release with the archives and the changelog entry as its notes; tag the newest commit of a push, since CI runs only for that one. One successful platform build is enough for the release: a platform that failed to build or got no runner is left out (re-run the failed jobs to add its archive). A real test failure in CI still blocks it.
- **Converter stage versions:** the slow parts of a conversion (sprites, sounds, interface art) are kept while their inputs are unchanged (`crates/convert/src/incremental.rs`; each stage's fingerprint is in `stamps.ron`). When you change what one of those exporters writes, raise its `SPRITES_VERSION`, `SOUNDS_VERSION` or `UI_VERSION` in `crates/convert/src/pipeline.rs`, or kept copies stay as they were. A data format bump alone makes none of them run again.
- **Format numbers:** `REPLAY_FORMAT` (`crates/sim/src/replay.rs`) and `PROTOCOL_VERSION` (`crates/net/src/message.rs`) are bumped by 1 whenever a change makes old replays or other players incompatible, with whichever version bump the size of the change calls for (see When to bump), and the changelog says so.

## Savegames

Saves must keep working across versions. Only a major version may break them. This applies as soon as the save feature exists; `SAVE_FORMAT` and the fixtures below arrive with it.

- **What a save carries:** a format number (`SAVE_FORMAT`) and the game version it was made with. The game loads a save from any version with the same major. A save from a different major is shown as incompatible, with both versions in the warning, and is not loaded. A save from a newer minor or patch is loaded with a warning; one with a newer format number than the game knows is refused, asking to update.
- **Changing what a save holds** (the simulation state, the fog, anything else in the file) means, in the same change:
  1. raise `SAVE_FORMAT` by 1;
  2. keep the previous schema as a frozen module `save/v<N>.rs` (copy it before changing `save/schema.rs`; never edit it afterwards) and add a typed migration from it;
  3. commit a fixture save of the new format in `crates/sim/tests/saves/`;
  4. add a line under *Changed* in the changelog.
- **Data names are part of the format.** Saves refer to unit types, techs, civilisations and terrains by name. Renaming or removing a name in the converted data (the `convert` crate's output; moving the rules to AoK must keep the names that saves hold loadable) or in `assets/sandbox.ron` is a save change: it needs an alias or a migration, or it is a major break (stop and warn the user, as for any break).
- **Fixtures are never edited or deleted.** A test loads every fixture and compares the result with what it recorded. CI fails when a file under `crates/sim/tests/saves/` is modified or deleted.
- **If a migration cannot be written, that is a break:** stop, tell the user in capitals that it is a MAJOR CHANGE that breaks saves and why, and wait for approval. Only after a yes does the branch bump major. This holds when the cause is a bug fix too: a fix that invalidates saves is a major break, not a patch.
- **Before merging a branch or reporting it done,** say whether its version bump is major. Never merge a major bump without the user's yes.

## Models: spend tokens where they matter

When starting a subagent, set its `model` to the cheapest one that does the job well:

- `haiku`: searches, file lookups, summaries of docs or logs.
- `sonnet`: implementing a written plan task by task, routine edits, fixing failing tests, mechanical refactors.
- The session's own model (Opus): design, planning, hard debugging and the final review of a branch.

Never pick a costlier model than the session's own, unless the user asks for it.

## Build and check

```sh
cargo fmt --all --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
