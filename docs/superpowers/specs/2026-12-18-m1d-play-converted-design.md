# Milestone 1d: Playing the converted data design

Fourth part of milestone 1, after [1c](2026-12-18-m1c-sprites-design.md). The user asked to play the converted data in the game.
The calls below are the builder's.

## Decisions

- **Which data:**
  - `oar-game` plays the converted data when `data.ron` exists in the default folder (`<user data dir>/ageofrust/de2`) or in `--data DIR`.
  - `--sandbox` plays the hand-written sandbox as before.
  - Without converted data, the sandbox is played and the start screen says how to convert.
  - In a network game every peer must use the same data; the handshake's data checksum already refuses a mismatch.
- **Start for converted data:**
  - A generated 64×64 grass map, with a lake in the middle and dirt paths.
  - Two players: the first two civilisations of the file, the British and the French.
  - Each player starts with a town centre and three villagers. Around them:
    - a forest clump;
    - forage bushes;
    - a gold mine and a stone mine.
  - The start resources are 200 of each.
  - Gaia resources are looked up by name among a few candidates (`forage_bush`/`berry_bush`, `tree`), so the same code also serves the sandbox data in tests.
- **Sprites:**
  - When `sprites.ron` exists, units are drawn with their sprites instead of coloured shapes.
  - Animation by what the unit does:
    - walk while its position changes;
    - attack while attacking;
    - idle otherwise.
  - Units remember their facing.
  - **Facing:** the 16 angles run clockwise on screen from east, 22.5° apart. Angle 0 faces right, 4 towards the viewer, 8 left, 12 away; this was measured in the viewer.
  - **Buildings:** drawn with their annexes and deltas, as in the viewer. Buildings under construction are drawn half transparent.
  - **Player colour:** sheets are tinted on the CPU per player and cached, as in the viewer. The code is shared with the viewer.
  - **Draw order:** lower on screen is in front, as now.
  - Selection rings, health bars and the HUD stay as they are.
- **Not yet:**
  - death animations (dead units disappear at once, as now);
  - terrain textures and sounds (1e);
  - a shader for player colour;
  - random maps (milestone 8).
