# Milestone 1k: the DE interface

The game's interface should look and feel like Age of Empires II: Definitive Edition, built from DE's own art and layout files. The user's reference screenshots (a Vietnamese player in a DE match) show: a red-framed top bar with resource slots, a population slot, an idle-villager button, an age shield and an age bar; at bottom left a dark command grid and a parchment selection panel with portrait and stat icons; at bottom right the minimap in a diamond frame with four corner buttons and the player scores above it; at top right five round menu buttons and the tech tree button.

Features DE has that the game does not yet have become placeholder buttons whose tooltip says "Not implemented yet" (the user's ruling). They are listed in `docs/TODO.md`.

## How DE lays its interface out (measured from the install)

- Layout files are `widgetui/*.json`. Their coordinates are for a **3840 x 2160** canvas: the menu panel is anchored at x = 3840, the map panel's origin is (3839, 2159).
- Each widget has `xorigin`, `yorigin`, `width`, `height` and an `alignment` (`TopLeft`, `CentreCentre`, ...) that says what the origin means.
- Panels are full images per civ style in `textures/ingame/panels/<STYLE>/`: `topbar`, `resource-panel` (1750 x 276), `command-panel_extended` and `_collapsed` (660 x 413), `single-selection-panel` (1368 x 413), `map-panel` (860 x 413), `menu-panel` (756 x 276), `bottombar`, and the age shields `shield_<age>_age_<style>_<state>`.
- Positions (design pixels):
  - Resource panel: wood (57,57), food (257,57), gold (457,57), stone (657,57), population (856,57), each slot 84 x 84 centred, its number label 51 to the right at y = 60; idle button (1080,57) 70 x 70, age-up button (1200,62) 141 x 122, age bar (1250,57) 378 x 52.
  - Menu panel: menu (673,56), settings (586,56), diplomacy (500,56), chat (413,56), objectives (325,56), each 64 x 64; tech tree (166,56) 104 x 104.
  - Map panel (relative to its 860 x 413 background): corner buttons 69 x 69 at (185,129), (776,129), (185,318), (776,318); map view 720 x 400 centred at (472,216).
  - Command panel: 80 x 80 buttons in a grid with 94 spacing, five columns, three rows.

## Scaling

The interface is authored in **720p units**, which is the 4K design size divided by 3, and the whole UI is scaled with `UiScale = window height / 720`. The existing start screen and menus are already authored for 720p, so they keep their look at 720p and scale up with the window.

## Civ styles

A civ uses one of 16 panel styles (`AFRI ANDE ASIA GREEK MACEDONIAN MEDI MESO NOMAD NORD ORIE PERSIAN PURU SEAS SLAV THRACIAN WEST`). The `.dat` gives each civ an `icon_set`: 2 Western (British, French, Celts, Burgundians, Saxons), 3 East Asian (Chinese, Japanese, Koreans, Mongols, Vietnamese, ...), 4 Middle Eastern, 5 Meso-American, 6 Mediterranean, 7 Indian, 8 Slavic, 9 African, 10 Southeast Asian, 11 Steppe, 12 Andean, 13 Nordic.

- Confirmed by the user's screenshot: a Vietnamese player (icon set 3) has the red East Asian look, matching DE's material name `CivAsiaResourcePanel`. So 3 is `ASIA`.
- The other sets follow DE's architecture sets by name. The numbers to folders are **leads, not verified**: 2 `WEST`, 5 `MESO`, 6 `MEDI`, 8 `SLAV`, 9 `AFRI`, 10 `SEAS`, 12 `ANDE`, 13 `NORD`; and 4 `ORIE`, 7 `ORIE`, 11 `NOMAD` are the least certain. The newer civs with their own folders (`GREEK`, `MACEDONIAN`, `THRACIAN`, `PURU`, `PERSIAN`) share their `icon_set` with older ones (6 and 4), so DE decides them some other way. Check each against DE.
- The converter writes `ui/civ_styles.ron` (civ name to style folder), so the game needs no table of civs.

## Order of work

1. Scaling, the civ styles in the converter, and the style choice in the game.
2. The top bar: resource panel, with the idle villager, the age shield and the age bar.
3. Bottom left: command panel grid, and the selection panel with portrait and stat icons (also the TODO about stats of clicked things).
4. Bottom right: the framed minimap, corner buttons, and the player scores.
5. Top right: the menu buttons.
Each step ends with a screenshot compared with the user's reference.

## Not in scope

The features behind the placeholder buttons: flare, show-player-colours and filter toggles on the minimap, scores, diplomacy, chat, objectives, settings dialogs, the tech tree, control groups, and the collapse and expand of the command panel.
