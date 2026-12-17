//! The sandbox scenario, until random maps and lobbies exist.

use oar_core::Tile;
use oar_data::GameData;
use oar_sim::{GameSetup, Map, PlayerId, StartUnit};

/// The player this client controls.
pub const LOCAL_PLAYER: PlayerId = PlayerId(0);

/// A 48×48 map with a lake ringed by shallows and a forest wall; player 0
/// starts with villagers and a scout, player 1 with militia.
pub fn setup(data: &GameData) -> GameSetup {
    let terrain = |name| {
        data.terrain_id(name)
            .unwrap_or_else(|| panic!("sandbox needs terrain {name:?}"))
    };
    let unit = |name| {
        data.unit_type_id(name)
            .unwrap_or_else(|| panic!("sandbox needs unit type {name:?}"))
    };

    let mut map = Map::new(48, 48, terrain("grass"));
    for ne in 18..32 {
        for se in 18..32 {
            let edge = ne == 18 || ne == 31 || se == 18 || se == 31;
            map.set(
                Tile::new(ne, se),
                terrain(if edge { "shallows" } else { "water" }),
            );
        }
    }
    for se in 4..30 {
        map.set(Tile::new(12, se), terrain("forest"));
    }
    for ne in 30..40 {
        map.set(Tile::new(ne, 8), terrain("dirt"));
    }

    let start = |owner, unit_type, ne, se| StartUnit {
        owner,
        unit_type,
        pos: Tile::new(ne, se).center(),
    };
    let units = vec![
        start(Some(LOCAL_PLAYER), unit("villager"), 5, 5),
        start(Some(LOCAL_PLAYER), unit("villager"), 6, 5),
        start(Some(LOCAL_PLAYER), unit("villager"), 7, 5),
        start(Some(LOCAL_PLAYER), unit("scout"), 5, 8),
        start(Some(PlayerId(1)), unit("militia"), 40, 40),
        start(Some(PlayerId(1)), unit("militia"), 41, 40),
        start(Some(PlayerId(1)), unit("militia"), 42, 40),
    ];
    GameSetup {
        seed: 1,
        players: 2,
        map,
        units,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_data::GameData;
    use oar_sim::Sim;

    #[test]
    fn sandbox_runs() {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        let mut sim = Sim::new(data.clone(), &super::setup(&data)).unwrap();
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
    }
}
