//! The terrain grid of a game.

use oar_core::{Hasher, StateHash, Tile};
use oar_data::TerrainId;
use serde::{Deserialize, Serialize};

/// A rectangular grid of terrain tiles, row-major by SE then NE.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Map {
    width: u16,
    height: u16,
    tiles: Vec<TerrainId>,
}

impl Map {
    /// Creates a `width` (NE) × `height` (SE) map filled with one terrain.
    pub fn new(width: u16, height: u16, fill: TerrainId) -> Map {
        Map {
            width,
            height,
            tiles: vec![fill; usize::from(width) * usize::from(height)],
        }
    }

    /// A map from row-major tiles; `tiles` must hold `width * height` entries.
    pub(crate) fn from_tiles(width: u16, height: u16, tiles: Vec<TerrainId>) -> Map {
        debug_assert_eq!(tiles.len(), usize::from(width) * usize::from(height));
        Map {
            width,
            height,
            tiles,
        }
    }

    /// The terrain of every tile, row-major.
    pub(crate) fn tiles(&self) -> &[TerrainId] {
        &self.tiles
    }

    /// Size along the NE axis.
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Size along the SE axis.
    pub fn height(&self) -> u16 {
        self.height
    }

    /// Index of a tile in row-major order, or `None` outside the map.
    pub fn index(&self, t: Tile) -> Option<usize> {
        let ne = u16::try_from(t.ne).ok().filter(|&v| v < self.width)?;
        let se = u16::try_from(t.se).ok().filter(|&v| v < self.height)?;
        Some(usize::from(se) * usize::from(self.width) + usize::from(ne))
    }

    /// The terrain of a tile, or `None` outside the map.
    pub fn get(&self, t: Tile) -> Option<TerrainId> {
        self.index(t).map(|i| self.tiles[i])
    }

    /// Sets the terrain of a tile.
    ///
    /// # Panics
    /// If the tile is outside the map.
    pub fn set(&mut self, t: Tile, terrain: TerrainId) {
        let i = self
            .index(t)
            .unwrap_or_else(|| panic!("{t:?} is outside the map"));
        self.tiles[i] = terrain;
    }
}

impl StateHash for Map {
    fn hash_state(&self, h: &mut Hasher) {
        self.width.hash_state(h);
        self.height.hash_state(h);
        self.tiles.hash_state(h);
    }
}
