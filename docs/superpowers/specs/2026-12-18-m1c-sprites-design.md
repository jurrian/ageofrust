# Milestone 1c: Sprites design

Third part of milestone 1 (converter), after [1b](2026-12-18-m1b-data-mapping-design.md). The user chose graphics before playing the converted data.
The calls below are the builder's.

## Intent

Turn AoE2 DE's `.sld` sprites into sprite sheets the game can draw, and show them in a viewer to browse units, which is milestone 1's stated result.

## Facts from the installed game

- **Files:** sprites are `resources/_common/drs/graphics/<graphic filename>.sld`, 7,743 files, 8.5 GB.
- **Format:** decoded as in openage's `sld.pyx` and `doc/media/sld-files.md`:
  - Layers come in this order, by bits of the frame type, lowest first:
    1. main colour (BC1);
    2. shadow (BC4);
    3. outline, which is skipped;
    4. damage mask (BC1);
    5. player colour mask (BC4).
  - Drawing: commands skip or draw 4×4 blocks.
  - Reuse: when bit `0x80` of a layer's first flag is set, skipped blocks copy the previous frame's block at the same canvas position.
  - Alignment: layers are padded to 4 bytes.
- **Angles:** a unit graphic holds all 16 angles. The file has `frames × angles + 1` frames (the villager's idle: 60 × 16 + 1 = 961), angle by angle; the last frame is extra and ignored.
- **Building composition:** buildings are made of a graphic plus deltas, other graphics drawn at an offset. The town centre is a back part and 7 deltas.

## Decisions

- **Decoder:** `oar-convert/src/sld.rs`. It decodes main, shadow and player colour layers per frame; damage and outline layers are skipped by length.
  - Errors name the frame and offset.
  - A file whose layers do not add up is an error, never a panic.
- **What is exported:** the graphics of the converted unit types (1b):
  - idle, walk, attack and death for units;
  - idle, with its deltas, for buildings and resources.
- **Sprite sheets:**
  - **One sheet per graphic:**
    - `sprites/<filename>.png`, RGBA. The shadow is baked in as black with the shadow's alpha where the main layer is transparent.
    - `sprites/<filename>_mask.png`, 8-bit grey, when the graphic has a player colour mask.
  - **Packing:** frames are cropped to their drawn pixels and packed in rows, at most 4096 pixels wide.
  - **Manifest:** `sprites.ron` holds, per graphic:
    - angles, frames per angle and seconds per frame;
    - per frame, its rectangle and anchor (the hotspot);
    - deltas, as graphic filename and offset.
  - **Unit list:** `units.ron` maps each converted unit name to its graphics by role.
  - **Size:** the sheets keep only frames that are actually used, and keep every angle.
    - If the whole export goes over 2 GB, the measurement is reported and the next step is decided then.
    - Ruling space for the builder: drop to 8 angles if the size is unreasonable.
  - **Speed:** decoding runs on all cores with `std::thread::scope`.
- **Command:** `oar-convert convert` also writes the sprites, unless `--no-sprites` is given; `--sprites-only` skips the data.
- **Viewer:** a second binary in the game crate, `oar-viewer [--data DIR]`.
  - It shows one unit at a time, animated, on the terrain colour.
  - Keys:
    - ←/→ switch units;
    - ↑/↓ switch animations;
    - Q/E turn the angle;
    - 1–8 pick the player colour;
    - the mouse wheel zooms.
  - Its title bar names the unit, animation, angle and frame.
  - Player colour is applied in a shader from the mask (`Material2d` with sheet, mask and colour), as the main design says.
- **Tests:**
  - Block decoders: on the worked examples in openage's documentation.
  - Command array: the documentation's example.
  - Previous-frame copy: a built two-frame file.
  - Packing: unit tests.
  - With `OAR_DE2_PATH`: the villager's idle decodes 961 frames with pixels in each, and converting one unit's graphics writes sheets that load back with the size the manifest gives.
  - Viewer: a screenshot of the villager and of the town centre, checked by eye.

Out of scope: drawing sprites in the game itself (1d with the switch to converted data), terrain textures and sounds (1e), damage overlays, outlines and higher resolutions (`_x2`).
