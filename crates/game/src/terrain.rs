//! Terrain drawn in chunks: one mesh per square of tiles and terrain, its
//! fog in the vertex colours, instead of an entity per tile.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use oar_core::Tile;
use oar_sim::Map;

use crate::fog::TileFog;
use crate::view;

/// The side of a chunk, in tiles.
pub const CHUNK: i32 = 16;

/// Tiles that repeat one terrain texture, along each axis, unless the
/// converted `terrain/textures.ron` says otherwise (AoK's cover 10).
pub const TEXTURE_TILES: i32 = 8;

/// The tiles of one terrain in one chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkTiles {
    pub terrain: usize,
    pub tiles: Vec<Tile>,
}

/// The map's tiles by chunk and terrain, chunk by chunk.
pub fn chunks(map: &Map) -> Vec<ChunkTiles> {
    let (width, height) = (i32::from(map.width()), i32::from(map.height()));
    let mut out = Vec::new();
    for top in (0..height).step_by(CHUNK as usize) {
        for left in (0..width).step_by(CHUNK as usize) {
            let mut by_terrain: std::collections::BTreeMap<usize, Vec<Tile>> = Default::default();
            for se in top..(top + CHUNK).min(height) {
                for ne in left..(left + CHUNK).min(width) {
                    let t = Tile::new(ne, se);
                    let terrain = usize::from(map.get(t).expect("tile on map").0);
                    by_terrain.entry(terrain).or_default().push(t);
                }
            }
            out.extend(
                by_terrain
                    .into_iter()
                    .map(|(terrain, tiles)| ChunkTiles { terrain, tiles }),
            );
        }
    }
    out
}

/// The colour a tile's fog state gives its texture.
pub fn fog_color(fog: TileFog) -> [f32; 4] {
    match fog {
        TileFog::Visible => [1.0, 1.0, 1.0, 1.0],
        TileFog::Explored => [0.45, 0.45, 0.45, 1.0],
        TileFog::Unexplored => [0.02, 0.02, 0.03, 1.0],
    }
}

/// The tint of a sprite drawn in the fog, as dim as explored ground. Linear,
/// as the ground's vertex colours are.
pub fn fogged_tint() -> Color {
    let [r, g, b, a] = fog_color(TileFog::Explored);
    Color::linear_rgba(r, g, b, a)
}

/// A mesh of `tiles`, placed relative to `origin` in world units, each tile
/// coloured by `color`, its texture repeating every `repeat` tiles.
pub fn chunk_mesh(
    tiles: &[Tile],
    origin: Vec2,
    repeat: i32,
    color: impl Fn(Tile) -> [f32; 4],
) -> Mesh {
    let corners = [(0, 0), (1, 0), (1, 1), (0, 1)];
    let repeat = repeat.max(1);
    let t = repeat as f32;
    let mut positions = Vec::with_capacity(tiles.len() * 4);
    let mut uvs = Vec::with_capacity(tiles.len() * 4);
    let mut colors = Vec::with_capacity(tiles.len() * 4);
    let mut indices = Vec::with_capacity(tiles.len() * 6);
    for (k, &tile) in tiles.iter().enumerate() {
        let (ne, se) = (tile.ne.rem_euclid(repeat), tile.se.rem_euclid(repeat));
        let tile_color = color(tile);
        for &(dn, ds) in &corners {
            let p = view::phys_to_screen((tile.ne + dn) as f32, (tile.se + ds) as f32) - origin;
            positions.push([p.x, p.y, 0.0]);
            uvs.push([(ne + dn) as f32 / t, (se + ds) as f32 / t]);
            colors.push(tile_color);
        }
        let base = u32::try_from(k * 4).expect("chunk fits u32");
        indices.extend([0, 2, 1, 0, 3, 2].map(|i| base + i));
    }
    let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

/// A drawn chunk: its tiles, its mesh and the fog it shows.
#[derive(Component)]
pub struct TerrainChunk {
    pub tiles: Vec<Tile>,
    mesh: Handle<Mesh>,
    shown: Vec<TileFog>,
}

impl TerrainChunk {
    /// The chunk's terrain and what to spawn for it, its tiles under `fog`.
    pub fn spawn(
        chunk: ChunkTiles,
        repeat: i32,
        fog: &crate::fog::Fog,
        meshes: &mut Assets<Mesh>,
    ) -> (usize, (TerrainChunk, Mesh2d, Transform)) {
        let first = chunk.tiles[0];
        let corner = Tile::new(
            first.ne.div_euclid(CHUNK) * CHUNK,
            first.se.div_euclid(CHUNK) * CHUNK,
        );
        let origin = view::phys_to_screen(corner.ne as f32, corner.se as f32);
        let shown: Vec<TileFog> = chunk.tiles.iter().map(|&t| fog.tile(t)).collect();
        let mesh = meshes.add(chunk_mesh(&chunk.tiles, origin, repeat, |t| {
            fog_color(fog.tile(t))
        }));
        let drawn = TerrainChunk {
            tiles: chunk.tiles,
            mesh: mesh.clone(),
            shown,
        };
        (
            chunk.terrain,
            (
                drawn,
                Mesh2d(mesh),
                Transform::from_translation(origin.extend(0.0)),
            ),
        )
    }

    /// Recolours the chunk if `fog` shows any of its tiles differently.
    pub fn show(&mut self, fog: &crate::fog::Fog, meshes: &mut Assets<Mesh>) {
        let now: Vec<TileFog> = self.tiles.iter().map(|&t| fog.tile(t)).collect();
        if now == self.shown {
            return;
        }
        if let Some(mut mesh) = meshes.get_mut(&self.mesh) {
            let colors: Vec<[f32; 4]> = now.iter().flat_map(|&f| [fog_color(f); 4]).collect();
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        }
        self.shown = now;
    }
}

#[cfg(test)]
mod tests {
    use bevy::math::Vec2;
    use bevy::mesh::{Mesh, VertexAttributeValues};
    use oar_core::Tile;
    use oar_data::TerrainId;
    use oar_sim::Map;

    use super::{CHUNK, chunk_mesh, chunks, fog_color};
    use crate::fog::TileFog;

    #[test]
    fn chunks_cover_every_tile_once_and_hold_one_terrain_each() {
        let mut map = Map::new(40, 35, TerrainId(0));
        for i in 0..300 {
            map.set(
                Tile::new((i * 7) % 40, (i * 11) % 35),
                TerrainId((i % 3) as u16 + 1),
            );
        }
        let chunks = chunks(&map);
        let mut seen = std::collections::BTreeSet::new();
        for chunk in &chunks {
            let first = chunk.tiles[0];
            let square = (first.ne.div_euclid(CHUNK), first.se.div_euclid(CHUNK));
            for &t in &chunk.tiles {
                assert_eq!(usize::from(map.get(t).unwrap().0), chunk.terrain);
                assert_eq!(
                    (t.ne.div_euclid(CHUNK), t.se.div_euclid(CHUNK)),
                    square,
                    "one square"
                );
                assert!(seen.insert((t.ne, t.se)), "{t:?} in two chunks");
            }
        }
        assert_eq!(seen.len(), 40 * 35, "every tile");
        assert!(
            chunks.len() < 40 * 35 / 20,
            "far fewer chunks than tiles: {}",
            chunks.len()
        );
    }

    #[test]
    fn fog_dims_explored_tiles_and_darkens_unexplored_ones() {
        assert_eq!(fog_color(TileFog::Visible), [1.0, 1.0, 1.0, 1.0]);
        let explored = fog_color(TileFog::Explored);
        assert!((explored[0] - 0.45).abs() < 1e-6 && explored[3] == 1.0);
        let unexplored = fog_color(TileFog::Unexplored);
        assert!(unexplored[0] < 0.05 && unexplored[3] == 1.0);
    }

    #[test]
    fn a_chunk_mesh_has_a_quad_per_tile_in_its_colour() {
        let tiles = [Tile::new(0, 0), Tile::new(3, 1)];
        let mesh = chunk_mesh(&tiles, Vec2::ZERO, super::TEXTURE_TILES, |t| {
            if t.ne == 0 {
                [1.0; 4]
            } else {
                [0.5, 0.5, 0.5, 1.0]
            }
        });
        assert_eq!(mesh.count_vertices(), 8);
        assert_eq!(mesh.indices().unwrap().len(), 12);
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("vertex colours");
        };
        assert_eq!(colors[0], [1.0; 4]);
        assert_eq!(colors[7], [0.5, 0.5, 0.5, 1.0]);
    }
}
