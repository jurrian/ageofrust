# Milestone 7a: Fog of war, minimap and HUD design

First part of milestone 7 (presentation polish) of [the main design](2026-12-17-openage-rust-design.md).
7b adds menus: a start screen for single player, hosting and joining.
Audio waits for milestone 1, which brings the game's own sounds.
The user asked for autonomous progress; the calls below are the builder's.

## Decisions

- **Fog of war is presentation only.**
  - Each client computes what its own player sees from the simulation's state. The simulation is unchanged: it already limits automatic targeting to each unit's line of sight.
  - Tiles are *unexplored* (black), *explored* (dimmed terrain) or *visible*.
  - A tile is visible while a unit of the player has its centre within line of sight. For buildings, half the footprint is added to the range.
  - Visibility is recomputed after each simulated tick, in integer tile math.
- **What the fog hides:**
  - Own units always show.
  - Other players' moving units show only on visible tiles.
  - Buildings and resources show once seen, for as long as they exist. They are remembered at the place they were seen, as in AoE2.
  - Hidden units cannot be selected, targeted or hovered, and their health bars are not drawn.
  - A defeated player sees everything.
- **Minimap:** a diamond in the bottom-right corner, shaped like the map.
  - It shows terrain under the fog, the player-coloured units the fog shows, and a frame for the camera's view.
  - Clicking or dragging on it moves the camera there.
  - Clicks on any HUD element never reach the world below it.
- **HUD:**
  - Top bar: resources, population, civilization and age.
  - Bottom-left panel: the selection. A single unit shows its name, hp, attack, armour, what it carries and its production queue with progress. Several units show counts by type.
  - Bottom-centre panel: what the selection can do, with hotkeys and costs (build, train, research).
  - Centred messages: refusals, the network state, victory or defeat.
- **Screenshots for checking visuals:** `--screenshot PATH` saves the window at the `--exit-at` tick as a PNG. This is a developer option.

Out of scope: unit and building art (milestone 1), audio, menus (7b), teams and allied vision, last-seen ghosts of destroyed buildings.
