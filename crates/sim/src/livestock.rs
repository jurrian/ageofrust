//! Livestock: a wild sheep joins the player whose unit comes nearest within
//! three tiles (AoK's auto-convert action, `0053d0e0`). Buildings and a few
//! kinds of unit do not count, the others do. The search is every half second
//! (stand-in, see U-ECO-7 in `docs/de-unknowns.md`).

use crate::Sim;
use crate::command::TICKS_PER_SECOND;

/// Tiles around a sheep that its search covers.
const REACH: i32 = 3;

impl Sim {
    /// Gives wild livestock to the nearest player's unit within reach.
    pub(crate) fn convert_livestock(&mut self) {
        if !self.tick.is_multiple_of(u64::from(TICKS_PER_SECOND / 2)) {
            return;
        }
        let mut joins: Vec<(usize, crate::PlayerId)> = Vec::new();
        for (s, sheep) in self.units.iter().enumerate() {
            if sheep.owner.is_some() || sheep.hp == 0 || !self.type_of(sheep).auto_convert {
                continue;
            }
            let at = sheep.pos.tile();
            let nearest = self
                .units
                .iter()
                .filter(|u| {
                    u.owner.is_some()
                        && u.hp > 0
                        && self.type_of(u).footprint.is_none()
                        && !self.type_of(u).auto_convert
                        && (u.pos.tile().ne - at.ne).abs() <= REACH
                        && (u.pos.tile().se - at.se).abs() <= REACH
                })
                .min_by_key(|u| {
                    let d = u.pos - sheep.pos;
                    ((d.ne * d.ne + d.se * d.se).raw(), u.id)
                });
            if let Some(owner) = nearest.and_then(|u| u.owner) {
                joins.push((s, owner));
            }
        }
        for (s, owner) in joins {
            self.units[s].owner = Some(owner);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};

    use crate::command::{PlayerId, TICKS_PER_SECOND};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::UnitId;

    #[test]
    fn a_wild_sheep_joins_the_nearest_player_within_three_tiles() {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        data.unit_types[3].auto_convert = true;
        let at = |owner, t: u16, ne, se| StartUnit {
            owner,
            unit_type: UnitTypeId(t),
            pos: Tile::new(ne, se).center(),
        };
        let mut sim = Sim::new(
            Arc::new(data),
            &GameSetup {
                seed: 1,
                players: 2,
                resources: [0; 4],
                civs: vec![CivId(0); 2],
                map: Map::new(20, 20, TerrainId(0)),
                units: vec![
                    at(None, 3, 5, 5),
                    at(Some(PlayerId(1)), 0, 12, 5),
                    at(Some(PlayerId(0)), 0, 8, 5),
                ],
            },
        )
        .unwrap();
        for _ in 0..2 * TICKS_PER_SECOND {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.unit(UnitId(0)).unwrap().owner, Some(PlayerId(0)));
    }
}
