# Roadmap: The Age of Kings rules in 1.0.0, DE's rules in 2.0.0

Decided by the user on 2026-12-19. The reference for the rules changes from Definitive Edition to the original *Age of Empires II: The Age of Kings*, and the DE rules become the next major release.

## Why

- DE's executable is protected by Arxan: most of its large functions are encrypted on disk (see `docs/de-unknowns.md`), so the rules that matter cannot be read from it. The DE `.dat` has only part of them.
- AoK's executable (`GAME/EMPIRES2.EXE`, 2.5 MB) is **not encrypted** (the CD's SafeDisc only stops the game from running; it does not touch the code), and Ghidra decompiles all of it in a minute. Its data file (`GAME/DATA/EMPIRES2.DAT`, version 5.7) is small and plain. Every rule can be read from the source of truth instead of measured by playing.
- DE is the same engine (Genie) grown over 26 years: 62 civilisations, 438 unit types and 469 technologies against AoK's 13 civilisations, plus a rewritten pathfinder, new mechanics and constant rebalancing. Matching all of that is a much larger and less certain job than matching AoK.

## The two releases

- **1.0.0: AoK's rules and AoK's assets.**
  - AoK's own executable and data decide every gameplay number, rule and quirk.
  - The look and sound are AoK's too (the user, 2026-12-20, replacing "DE's assets"): sprites, terrain, sounds and the interface come from AoK's `graphics.drs`, `terrain.drs`, `sounds.drs` and `interfac.drs` (on the CD inside `GAME/EMPIRES2.CAB`), not from DE. DE's assets are kept for 2.0.0.
  - What DE has and AoK lacks (civilisations, units, technologies, mechanics) is left out of the game.
  - Matches are played over a direct or local connection, across Windows, macOS and Ubuntu (local cross-play).
  - The `0.x` series is the way there. The AoK numbers come in as soon as possible, with no period of mixed rules.
- **2.0.0: DE's rules.** Map all of DE: its data, its mechanics and every difference from AoK, as the next major release. The differences found on the way are collected in `docs/aok-vs-de.md` (to be started), so that 2.0.0 begins from a list.

## What is known about AoK against DE

- AoK in `~/Downloads/AOE2` is the 1999 disc version (`.dat` header `VER 5.7`, 13 civilisations, before *The Conquerors*). The exact patch level is not recorded yet (see the open decisions).
- 254 of the 356 sprite families named in AoK's data also exist in DE's data under the same name, so most unit art maps by name. The missing 102 are mostly effects (explosions, rubble, debris), terrain, fish and campaign heroes. This is name evidence only; the unit ids and the look are not checked yet.
- The elevation damage multiplier (1.25 high, 0.75 low) is in AoK's code (`FUN_00534700`) and in DE's documented rules. The shape of other formulas is assumed to be shared and has to be checked per rule.
- **Measured with the AoK reader (2026-12-19).** AoK's file holds 14 civilisations (Gaia and 13), 426 technologies, 32 terrains, 5,024 graphics and 574 units for the British. Comparing the British units that both files hold under the same id and internal name (462 of 569 shared ids; run `cargo run -p oar-convert --example compare_aok_de -- ~/Downloads/AOE2 <DE folder> -v`):
  - hit points differ for 76 units, cost for 55, train time for 51, speed for 48, reload for 69, line of sight for 29, accuracy for 25, range for 17 and the attack frame for 42;
  - attack values differ for 67 units and armour values for 67, and DE added or dropped whole attack classes on another 107 (attack) and 102 (armour);
  - examples: the Archer trains in 27 s in AoK and 35 s in DE and has attack frame 5 against 15; the Castle has 4,500 hit points in AoK and 4,800 in DE; the Teutonic Knight costs 40 gold in AoK and 30 in DE.
  - So a real minority of the shared units differ, and every column is affected: the AoK numbers cannot be had by leaving DE's in place.
- Known to differ: DE replaced the short pathfinder, and conversion timing differs between AoK, HD and DE. DE rebalances numbers on every update.

## Phases

**1.0.0 was released on 2026-12-24** at the user's word. Left open for later: the entries of `docs/de-unknowns.md`, hills and cliffs (elevation), and Standard's Wonder and relic victories.

The order matters: the AoK numbers come first (phases 1 and 2), because the user wants no period in which the game runs DE's numbers for some units and AoK's for others.

0. **Status (2026-12-19, release 0.20.0):** phases 1 and 2 are built and run: AoK's file is read, converted to its own ruleset folder with DE's art, and played by default (`docs/aok-compat.md` has what is left). Phase 3 (the sim following AoK's formulas, not only its numbers) and phase 4 (stabilising) are next; 1.0.0 waits for the user's yes.

1. **Read AoK.**
   - **Done:** a reader for the version 5.7 `.dat` (`crates/convert/src/aok/`; `AokDat::read`). It reads the whole file, every byte belonging to a record, and gives the units (with their tasks, attacks, armour, costs and train times), civilisations, technologies, effect bundles, tech tree, terrains and restrictions, graphics, sounds and random maps. `cargo run -p oar-convert --example dump_aok -- ~/Downloads/AOE2 83 4` prints a summary and units; the real-file test runs with `OAR_AOK_PATH=~/Downloads/AOE2`.
   - Decompile and map AoK's executable per rule (`~/oar-re/aok/`, outside the repo). Write what is found in `docs/aok-rules.md`, each rule with the function it came from.
   - Re-aim the entries of `docs/de-unknowns.md` at AoK: most can now be answered by reading AoK's code. The order there (game speed, builders, gathering, damage, the task switch) still stands.
2. **Convert the AoK ruleset with DE's assets.**
   - The converter writes AoK's units, technologies, civilisations and numbers, and attaches DE's sprites and sounds to each AoK unit by name. Where DE has no art for an AoK unit, record it.
   - Saves must keep loading in `0.x`, so names that exist now but not in AoK are not simply dropped (see the open decisions).
2b. **AoK's assets** (decision 6). Step 1, sprites and terrain from `graphics.drs` and `terrain.drs`, is done in 0.34.0; sounds, icons and the interface panels are next. A reader for AoK's `.drs` archives and SLP sprites with its palettes, from an install or from `EMPIRES2.CAB`; sprites, terrain textures, sounds and the interface (panel, buttons, icons) of the AoK ruleset come from them. It also fixes what DE's art lacks for AoK, such as the farm (`FARM0NNG` has no DE file) and the missing command icons.
3. **Make the sim follow AoK.** Each rule in the order of the unknowns list, with the AoK function or number named in the code comment, in place of the `U-…` stand-in.
4. **Stabilise.** Play-test, fix, and close every `U-…` entry or move it to `docs/aok-vs-de.md` as a 2.0.0 item.
5. **1.0.0.** Released when the criteria in `CLAUDE.md` (Versioning) are met and the user says yes. The version bump to a major is never made without the user.
6. **2.0.0: map DE.** Start from `docs/aok-vs-de.md`.

## What 1.0.0 means (the user, 2026-12-19)

Version 1 is The Age of Kings, in every function and interaction: the buildings a villager can build, every civilisation's tech tree, all the mechanics, exactly as in the original game. Only the assets may be DE's. So 1.0.0 is gated by the audits in `docs/aok-rules.md` and `docs/aok-compat.md` showing nothing missing, not only by the gaps listed there today.

## Permission for 1.0.0

The user said on 2026-12-19: **1.0.0 may be released once the gaps are closed.** The gaps are the ones in `docs/aok-compat.md` (effects, animation length, resource slots) and the missing mechanics in `docs/aok-rules.md` (conversion and healing, repair, relics, trade, siege unpacking, ships), as far as the user then says they are needed. This is a MAJOR VERSION, so the session that makes the bump still says so in capitals and checks that the gaps are closed, but does not need to ask again.

## The rule groups are a requirement for 1.0.0 (the user, 2026-12-19)

Every rule field of AoK's data that our converter does not carry yet must be investigated and built before 1.0.0. The audit (`aok_unread_fields`, `docs/aok-unread-fields.md`) lists them, and `docs/aok-rule-groups.md` tracks them in groups, each with a status. 1.0.0 needs:

- every group in `docs/aok-rule-groups.md` at **done**: built from AoK's data and the algorithm read in its executable, with the entry in `docs/de-unknowns.md` removed with its source. A group at *stand-in* or *not started* blocks 1.0.0. A group that turns out not to be a rule (only a look) is moved out with its reason written down.
- the fields in the audit's *cosmetic* pile that decide a rule (such as `fog_visibility`, `obstruction_class`, `obstruction_type`, `clearance_size`, `can_burn`) looked at and put in a group or ruled out with a reason.
- the audit re-run before the release, with every remaining unread field explained, so that nothing the data switches on is missing without a reason.

This is on top of the gaps above; it does not replace them. Behaviour that lives only in the executable (not in a data field) is listed in `docs/de-unknowns.md` and is also needed.

## Decisions

Decided by the user on 2026-12-19:

1. **The AoK build is the install as it is** (`~/Downloads/AOE2`, the 1999 disc version, `.dat` `VER 5.7`).
2. **DE content stays in the converted data** (civilisations, units, technologies and names that AoK lacks) so that saves keep loading, but it is not offered in the 1.0.0 game. It is the start of 2.0.0.
3. **AoK's quirks and its pathfinder:** see "Pathfinding" below (the user asked for an investigation).
4. **1.0.0 is AoK rules with local cross-play** (direct connection between Windows, macOS and Ubuntu).
5. **No mixed rules in between:** use the AoK numbers as soon as possible.
6. **AoK's assets for 1.0.0** (the user, 2026-12-20): stop using DE's sprites, terrain, sounds and interface art for the AoK ruleset; read AoK's own `.drs` files (SLP sprites, WAV sounds, the interface SLPs and palettes). This is the next roadmap item: phase 2b below.

## Pathfinding

Question: should 1.0.0 reproduce AoK's own pathfinder, or keep ours (a deterministic flow field over the tile grid) and match AoK's movement *rules*?

What was found (2026-12-19):

- **AoK's algorithm is not documented online.** Searches found no technical description of the original pathfinder. What exists is forum reports (units that turn away from a briefly blocked choke point, trouble with gates and walls) and DE patch notes: DE "replaced the legacy short path finder" ([Update 95810](https://www.ageofempires.com/news/preview-age-of-empires-ii-definitive-edition-update-95810/)), which says the original has a short-range and a longer-range layer. A forum reply says that units moving out of the way of a blocked unit is a *new* feature of DE (not confirmed as an official statement), and DE's scenario editor has a "Collide & Correcting" option for it. So in AoK units most likely block each other and do not make room.
- **AoK's pathfinder has not been found in its executable yet.** It has no path strings and was not reachable by name. The one 8-direction offset table I found (`0x65e4cc`) belongs to the terrain-border blending (`FUN_005d8b30`), not to paths. It needs a search by structure (heap or open-list code, terrain-restriction lookups) and may take hours.
- **Ours** (`crates/sim/src/pathfinding.rs`): a flow field with Dijkstra over the whole map per request, 8 directions, units keep apart only at rest and groups spread around their target; walking units still pass through each other (`U-MOVE-1`, a stand-in; issue #2).

Decision, to be revisited after reading AoK's code:

- **Keep our route finder for 1.0.0, and match AoK's movement rules instead.** What decides where a unit can stand and how long it takes is data and rules, not the shape of the search: terrain restrictions, building footprints, unit sizes, units blocking each other (and not shuffling aside), gates and walls, speeds. Those are entries in `docs/de-unknowns.md` and are read from AoK. Cross-play only needs both sides to run our simulation identically, so exact AoK routes are not needed for sync.
- **Why not reproduce the pathfinder now:** it is not located, is probably tied to AoK's unit obstruction and re-pathing, and only differs from a good route finder in crowded or odd cases. The biggest fidelity gap today is unit collision, not the algorithm.
- **This is a deliberate exception** to "follow the reference, even where odd" in `CLAUDE.md`, and is listed as a known difference. A bounded attempt (a few hours) to locate and read AoK's pathing code comes in phase 1. If it turns out small and clear, port it; if not, the exception stands.
