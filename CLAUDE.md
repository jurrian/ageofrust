# CLAUDE.md

## AoE2 DE is the reference

The game must behave as close to Age of Empires II: Definitive Edition as possible. DE's own data (`.dat`) and its behaviour in game decide every gameplay number, rule and quirk.

- Other sources (openage's notes, which mostly describe *The Age of Kings*, *The Conquerors* or HD, as well as wikis and videos of older versions) are leads to check against DE, never the answer.
- Don't choose a "fairer", "simpler" or "nicer" rule over what DE does. If DE's behaviour isn't known, say that it must be measured on DE, rather than picking one.
- Features DE doesn't have stay out, unless the user asks for them.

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
- **When the branch is merged, remove the worktree** with `git worktree remove .claude/worktrees/<feature>`, then delete the branch.

### Build notes for worktrees

- Each worktree has its own `target/`, so its first build is a full build. The main `target/` is about 56 GB, so check free disk space before you start several worktrees. Don't point `CARGO_TARGET_DIR` at a shared directory: Cargo locks it, and branches would keep recompiling each other's output.
- Converted game assets are stored outside the repo, under the home directory (see `crates/convert/src/main.rs`), and are found through the `OAR_*` environment variables. They work the same in every worktree, so there is nothing to copy.

## Models: spend tokens where they matter

When starting a subagent, set its `model` to the cheapest one that does the job well:

- `haiku`: searches, file lookups, summaries of docs or logs.
- `sonnet`: implementing a written plan task by task, routine edits, fixing failing tests, mechanical refactors.
- The session's own model (Opus): design, planning, hard debugging and the final review of a branch.

Never pick a costlier model than the session's own, unless the user asks for it.

## Build and check

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
