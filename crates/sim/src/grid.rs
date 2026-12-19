//! What can be walked on: terrain plus the footprints of units such as trees and buildings.

use oar_core::Tile;
use oar_data::GameData;

use crate::map::Map;

/// Movement costs of a map with unit footprints blocked.
#[derive(Clone, Copy)]
pub struct Grid<'a> {
    map: &'a Map,
    data: &'a GameData,
    blocked: &'a [bool],
    /// Fields already computed for these costs, if searches may share them.
    pub(crate) fields: Option<&'a crate::pathfinding::FieldCache>,
    /// Whether the costs are the sea's, for ships, and not the land's.
    naval: bool,
    /// The player owning the gate on each tile (0 for none, else player + 1),
    /// and the player whose units may walk through those gates.
    gates: Option<(&'a [u8], u8)>,
}

impl<'a> Grid<'a> {
    /// Combines terrain and blocked tiles (row-major, as [`Map::index`]).
    ///
    /// # Panics
    /// If `blocked` does not have one entry per tile.
    pub fn new(map: &'a Map, data: &'a GameData, blocked: &'a [bool]) -> Grid<'a> {
        assert_eq!(
            blocked.len(),
            usize::from(map.width()) * usize::from(map.height()),
            "one blocked flag per tile"
        );
        Grid {
            map,
            data,
            blocked,
            fields: None,
            naval: false,
            gates: None,
        }
    }

    /// The same grid, with searches sharing the fields kept in `fields`.
    /// The cache must be emptied whenever the costs change.
    pub fn with_fields(self, fields: &'a crate::pathfinding::FieldCache) -> Grid<'a> {
        Grid {
            fields: Some(fields),
            ..self
        }
    }

    /// The same grid for the units of `player`, who walk through their own gates.
    pub fn through_gates_of(self, gates: &'a [u8], player: u8) -> Grid<'a> {
        Grid {
            gates: Some((gates, player + 1)),
            ..self
        }
    }

    /// The same grid for ships (`true`) or for land units.
    pub fn for_ships(self, naval: bool) -> Grid<'a> {
        Grid { naval, ..self }
    }

    /// The map.
    pub fn map(&self) -> &Map {
        self.map
    }

    /// Cost of leaving a tile, or `None` if it cannot be entered.
    pub fn cost(&self, t: Tile) -> Option<u32> {
        let i = self.map.index(t)?;
        if self.blocked[i] && !self.gates.is_some_and(|(g, own)| g[i] == own) {
            return None;
        }
        let terrain = self.data.terrain(self.map.get(t)?);
        if self.naval {
            terrain.sea.map(u32::from)
        } else {
            terrain.cost.map(u32::from)
        }
    }
}

/// The tiles of a square footprint anchored at its west-corner tile.
pub fn footprint_tiles(anchor: Tile, size: u8) -> impl Iterator<Item = Tile> {
    let size = i32::from(size);
    (0..size).flat_map(move |se| (0..size).map(move |ne| Tile::new(anchor.ne + ne, anchor.se + se)))
}

#[cfg(test)]
mod tests {
    use super::footprint_tiles;
    use oar_core::Tile;

    #[test]
    fn footprint_covers_the_square() {
        let tiles: Vec<Tile> = footprint_tiles(Tile::new(3, 4), 2).collect();
        assert_eq!(
            tiles,
            vec![
                Tile::new(3, 4),
                Tile::new(4, 4),
                Tile::new(3, 5),
                Tile::new(4, 5)
            ]
        );
    }
}
