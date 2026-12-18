# Measuring unit collision in AoE2 DE

This runs ten small tests in DE by itself and records where every test unit stands, many times a second, so Age of Rust can copy how DE keeps units apart. It takes about 5 minutes and needs no clicking during the run.

## Once

1. Copy `collision_test.xs` into DE's XS folder:
   `C:\Users\<you>\Games\Age of Empires 2 DE\<long number>\resources\_common\xs\`
   (create the `xs` folder if it isn't there).

## Make the scenario

2. Start DE, open the **Scenario Editor** and choose **New Scenario**.
3. **Map** tab: size **Medium (144)** or larger, terrain **Grass**, nothing else on it.
4. **Players** tab: 2 players. Leave diplomacy as it is (players 1 and 2 are enemies). No starting units are needed.
5. **Map** tab (or **Options**, depending on the DE version): set **Script Filename** to `collision_test`.
6. **Options** tab: note whether **Collide & Correcting** is ticked. Leave it as it is.
7. Save the scenario as `collide_default`.

## Run it

8. Test the scenario (or play it from **Single Player > Scenario**).
9. A chat line says "collision_test: running". Don't select or order anything. You may watch.
10. After about 2 minutes of game time, chat says **"collision_test: done"**. Then quit.

If DE shows a script error when the scenario starts, send a screenshot of the error instead; the script needs a fix.

## Second run (optional, worth it)

11. Open the scenario again, flip **Collide & Correcting** (on if it was off, off if it was on), save it as `collide_flipped`, and run it the same way.

## Send back

12. In `C:\Users\<you>\Games\Age of Empires 2 DE\<long number>\profile\` there is a file per run named after the scenario, ending in `.xsdat` (`collide_default.xsdat`, `collide_flipped.xsdat`). Send those files, plus:
    - whether **Collide & Correcting** was ticked in the first run,
    - the DE build number (main menu, bottom corner).
