# Roadmap: The Age of Kings rules in 1.0.0, DE's rules in 2.0.0

Decided by the user on 2026-12-19. The reference for the rules changes from Definitive Edition to the original *Age of Empires II: The Age of Kings*, and the DE rules become the next major release.

## Why

- DE's executable is protected by Arxan: most of its large functions are encrypted on disk (see `docs/de-unknowns.md`), so the rules that matter cannot be read from it. The DE `.dat` has only part of them.
- AoK's executable (`GAME/EMPIRES2.EXE`, 2.5 MB) is **not encrypted** (the CD's SafeDisc only stops the game from running; it does not touch the code), and Ghidra decompiles all of it in a minute. Its data file (`GAME/DATA/EMPIRES2.DAT`, version 5.7) is small and plain. Every rule can be read from the source of truth instead of measured by playing.
- DE is the same engine (Genie) grown over 26 years: 62 civilisations, 438 unit types and 469 technologies against AoK's 13 civilisations, plus a rewritten pathfinder, new mechanics and constant rebalancing. Matching all of that is a much larger and less certain job than matching AoK.

## The two releases

- **1.0.0: AoK's rules, DE's assets.**
  - AoK's own executable and data decide every gameplay number, rule and quirk.
  - The look and sound stay DE's: sprites, terrain, sounds, the interface. The work already done on them is kept.
  - What DE has and AoK lacks (civilisations, units, technologies, mechanics) is left out of the game.
  - The `0.x` series is the way there. Minor releases deliver the change, as the player sees a lot of it.
- **2.0.0: DE's rules.** Map all of DE: its data, its mechanics and every difference from AoK, as the next major release. The differences found on the way are collected in `docs/aok-vs-de.md` (to be started), so that 2.0.0 begins from a list.

## What is known about AoK against DE

- AoK in `~/Downloads/AOE2` is the 1999 disc version (`.dat` header `VER 5.7`, 13 civilisations, before *The Conquerors*). The exact patch level is not recorded yet (see the open decisions).
- 254 of the 356 sprite families named in AoK's data also exist in DE's data under the same name, so most unit art maps by name. The missing 102 are mostly effects (explosions, rubble, debris), terrain, fish and campaign heroes. This is name evidence only; the unit ids and the look are not checked yet.
- The elevation damage multiplier (1.25 high, 0.75 low) is in AoK's code (`FUN_00534700`) and in DE's documented rules. The shape of other formulas is assumed to be shared and has to be checked per rule.
- Known to differ: DE replaced the short pathfinder, and conversion timing differs between AoK, HD and DE. DE rebalances numbers on every update.

## Phases

1. **Read AoK.**
   - A reader for the version 5.7 `.dat` in the `convert` crate (the DE reader parses version 9 only), with the AoK units, civilisations, technologies, terrains and graphics.
   - Decompile and map AoK's executable per rule (`~/oar-re/aok/`, outside the repo). Write what is found in `docs/aok-rules.md`, each rule with the function it came from.
   - Re-aim the entries of `docs/de-unknowns.md` at AoK: most can now be answered by reading AoK's code. The order there (game speed, builders, gathering, damage, the task switch) still stands.
2. **Convert the AoK ruleset with DE's assets.**
   - The converter writes AoK's units, technologies, civilisations and numbers, and attaches DE's sprites and sounds to each AoK unit by name. Where DE has no art for an AoK unit, record it.
   - Saves must keep loading in `0.x`, so names that exist now but not in AoK are not simply dropped (see the open decisions).
3. **Make the sim follow AoK.** Each rule in the order of the unknowns list, with the AoK function or number named in the code comment, in place of the `U-…` stand-in.
4. **Stabilise.** Play-test, fix, and close every `U-…` entry or move it to `docs/aok-vs-de.md` as a 2.0.0 item.
5. **1.0.0.** Released when the criteria in `CLAUDE.md` (Versioning) are met and the user says yes. The version bump to a major is never made without the user.
6. **2.0.0: map DE.** Start from `docs/aok-vs-de.md`.

## Open decisions (for the user)

1. **Which AoK build is the reference?** The disc as installed (v1.0), or the final *Age of Kings* patch (1.0c), whose balance differs? Record the build of the install in use.
2. **Saves in `0.x` and DE-only names.** The current data has DE names (civilisations, units, technologies) that AoK lacks, and saves refer to them by name. Dropping them breaks saves, and only a major may do that. Either keep them in the data but not offered (preferred, so saves keep loading), or accept a break and say so.
3. **AoK's quirks and its pathfinder.** CLAUDE.md says to follow the reference, even where it is odd. AoK's original pathfinding is a known weak spot. Decide whether 1.0.0 reproduces it, or keeps the current pathfinder as a listed difference.
4. **The 1.0.0 criteria.** `CLAUDE.md` names online play across Windows, macOS and Ubuntu as the extra condition for 1.0.0. It now reads AoK-rules matches; confirm that is meant.
5. **Mixed rules in the meantime.** Until phase 2 is done, the game still runs DE's numbers for the units that are already converted. Say whether that is acceptable for the `0.x` releases in between.
