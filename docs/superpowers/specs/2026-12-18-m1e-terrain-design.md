# Milestone 1e: Terrain textures design

Fifth part of milestone 1, after [1d](2026-12-18-m1d-play-converted-design.md). The user is away and asked for autonomous progress, so the calls below are the builder's.
Sounds are a separate part (1f), because DE's Wwise banks need research of their own.

## Facts

- Terrain textures are `resources/_common/terrain/textures/2x/<terrain filename>.dds`, 85 files.
- Formats: 77 DXT1 and 2 DXT5, at 2048×2048 with mipmaps; 5 DX10 and 1 unknown.
- They are seamless, top-down ground textures, such as grass with patches.

## Decisions

- **Converter:** each enabled terrain with a DXT1 or DXT5 texture is converted.
  - The top mip is decoded: BC1, or for DXT5 the colour half of each 16-byte block.
  - It is reduced to 512×512 by averaging 4×4 pixels.
  - It is written to `terrain/<filename>.png`.
  - Terrains gain `texture: Option<String>` in the game data. DX10 and unknown formats are counted in the report and keep their colour.
- **Game:**
  - Each tile is a diamond mesh whose UVs are its map coordinates divided by `TEXTURE_TILES` (8), so textures repeat seamlessly across tiles and lie flat on the isometric ground.
  - The texture sampler repeats.
  - Fog tints: white where visible, ×0.45 where explored, black where unexplored, as now.
  - Terrains without a texture keep their colour.
- **Not in this part:** blending between terrains (DE's `blends/` masks) and animated water. Tiles show hard edges for now.
- **Proof:**
  - The DXT5 colour decoding and the 4×4 averaging are unit-tested.
  - With `OAR_DE2_PATH`, converting grass writes a 512×512 PNG.
  - A game screenshot shows textured grass, water and forest.
