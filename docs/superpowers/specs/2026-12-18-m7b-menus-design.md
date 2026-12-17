# Milestone 7b: Menus design

Second part of milestone 7 (presentation polish) of [the main design](2026-12-17-openage-rust-design.md), after [7a](2026-12-17-m7a-fog-minimap-hud-design.md).
The user asked for autonomous progress; the calls below are the builder's.

## Decisions

- **Two app states:** `Menu` and `Playing`.
  - Everything belonging to a game (the `Game` resource, the world, the HUD and the minimap) is created when `Playing` is entered and removed when it is left. This happens through Bevy's `DespawnOnExit`.
  - Leaving a network game closes its connections.
- **Start screen** (`Menu`):
  - the title;
  - a name field;
  - buttons: *Play the sandbox*, *Host a game* (with a port field, default 47000), *Join a game* (with an address field) and *Quit*;
  - a status line that shows why a choice failed, such as a bad port, an unreachable host, or the reason the last game ended.
  - Buttons and fields use Bevy's headless UI widgets (`bevy_ui_widgets`: `Button`, `TextInput`), styled here.
- **In-game menu:**
  - F10 opens it, as does Esc when nothing is being placed. It offers *Resume*, *Leave game* (back to the start screen) and *Quit*.
  - A single-player game pauses while it is open; a network game does not.
- **Command line:**
  - With no options the game opens the start screen.
  - `--host` and `--join` start a network game directly, as before.
  - `--play` starts the sandbox directly; `--exit-at` without `--host` or `--join` also implies it.
  - `--screenshot PATH` without `--exit-at` captures the start screen after one second and quits.
- **Tests:**
  - Turning menu fields into a game mode is a pure function, unit-tested.
  - The button actions are tested in a headless Bevy app: triggering `Activate` on a button changes the state and sets the launch.

Out of scope: settings (resolution, volume, key bindings), a lobby screen with player lists and civilisation choice (it comes with real civilisations in milestone 1), saving and loading games.
