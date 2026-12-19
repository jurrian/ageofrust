//! The start of a game on converted data: a generated map with each
//! player's town centre, villagers and resources.

use oar_core::Tile;
use oar_data::{CivId, GameData, TerrainId, UnitTypeId};
use oar_sim::{GameSetup, Map, PlayerId, StartUnit};

/// The side of the square map, in tiles.
pub const MAP_SIZE: u16 = 64;

/// Starting food, wood, gold and stone.
const RESOURCES: [u32; 4] = [200, 200, 200, 200];

fn first<T>(names: &[&str], find: impl Fn(&str) -> Option<T>) -> Option<T> {
    names.iter().find_map(|n| find(n))
}

/// Two players in opposite corners of a grass map with a lake, each with a
/// town centre, three villagers, a forest, forage bushes and mines.
pub fn setup(data: &GameData) -> Result<GameSetup, String> {
    let unit = |names: &[&str]| {
        first(names, |n| data.unit_type_id(n)).ok_or_else(|| format!("no unit type {:?}", names[0]))
    };
    let terrain = |names: &[&str]| first(names, |n| data.terrain_id(n));
    let villager = unit(&["villager"])?;
    let town_center = unit(&["town_center"])?;
    let tree = unit(&["tree", "forest_tree", "oak_forest_tree", "pine_forest_tree"])?;
    let forage = unit(&["forage_bush", "berry_bush"])?;
    let gold = unit(&["gold_mine"])?;
    let stone = unit(&["stone_mine"])?;
    let grass = terrain(&["grass"]).ok_or("no grass terrain")?;
    let mut map = Map::new(MAP_SIZE, MAP_SIZE, grass);
    if let Some(water) = terrain(&["water_shallow", "shallows", "water"]) {
        let mid = i32::from(MAP_SIZE) / 2;
        for ne in mid - 5..mid + 5 {
            for se in mid - 5..mid + 5 {
                if (ne - mid).abs() + (se - mid).abs() < 7 {
                    map.set(Tile::new(ne, se), water);
                }
            }
        }
    }
    if let Some(dirt) = terrain(&["dirt", "dirt_3"]) {
        paint_path(&mut map, dirt);
    }
    let civs = if data.civs.len() >= 2 {
        vec![CivId(0), CivId(1)]
    } else {
        vec![CivId(0), CivId(0)]
    };
    let mut units = Vec::new();
    for player in 0..2u8 {
        // Player 0 near the origin, player 1 mirrored into the far corner.
        let at = |ne: i32, se: i32| {
            let far = i32::from(MAP_SIZE) - 1;
            if player == 0 {
                Tile::new(ne, se)
            } else {
                Tile::new(far - ne, far - se)
            }
        };
        let owner = Some(PlayerId(player));
        let mut place = |owner: Option<PlayerId>, unit_type: UnitTypeId, tile: Tile| {
            units.push(StartUnit {
                owner,
                unit_type,
                pos: tile.center(),
            })
        };
        // A town centre covers four tiles from its anchor: mirrored, the
        // anchor is the far corner's mirror.
        place(
            owner,
            town_center,
            if player == 0 { at(10, 10) } else { at(13, 13) },
        );
        for (ne, se) in [(9, 16), (11, 16), (13, 16)] {
            place(owner, villager, at(ne, se));
        }
        for (ne, se) in [(17, 9), (18, 9), (17, 10), (18, 10)] {
            place(None, gold, at(ne, se + 6));
        }
        for (ne, se) in [(20, 6), (21, 6)] {
            place(None, stone, at(ne, se));
        }
        for (ne, se) in [(5, 18), (6, 18), (5, 19), (6, 19), (7, 18)] {
            place(None, forage, at(ne, se + 2));
        }
        for ne in 2..8 {
            for se in 24..28 {
                place(None, tree, at(ne, se));
            }
        }
    }
    Ok(GameSetup {
        seed: 1,
        players: 2,
        resources: RESOURCES,
        civs,
        map,
        units,
    })
}

/// A dirt path from each base towards the lake.
fn paint_path(map: &mut Map, dirt: TerrainId) {
    for i in 16..24 {
        map.set(Tile::new(i, i), dirt);
        let far = i32::from(MAP_SIZE) - 1;
        map.set(Tile::new(far - i, far - i), dirt);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_data::GameData;
    use oar_sim::{PlayerId, Sim};

    use super::setup;

    /// The start works on The Age of Kings' data (trees and bushes go by other
    /// names there) when `OAR_AOK_PATH` names its install.
    #[test]
    fn the_start_builds_a_valid_game_from_the_age_of_kings() {
        let Some(game) = std::env::var_os("OAR_AOK_PATH") else {
            eprintln!("skipped: set OAR_AOK_PATH to the Age of Kings folder");
            return;
        };
        let game = std::path::Path::new(&game);
        let (aok, _) = oar_convert::pipeline::read_aok(game).unwrap();
        let strings = oar_convert::aok::language::strings(
            &std::fs::read(game.join(oar_convert::aok::LANGUAGE_PATH)).unwrap(),
        )
        .unwrap();
        let (mut data, _) = oar_convert::map::convert_with(
            &oar_convert::aok::adapt::to_dat(&aok),
            &strings,
            &[],
            &oar_convert::shared::SharedBuildings::default(),
        );
        data.ruleset = oar_data::Ruleset::Aok;
        let data = Arc::new(data);
        let setup = setup(&data).expect("the start finds its units in The Age of Kings' data");
        Sim::new(data, &setup).expect("a valid setup");
    }

    #[test]
    fn the_start_builds_a_valid_game() {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        let setup = setup(&data).unwrap();
        assert_eq!(setup.players, 2);
        let sim = Sim::new(data.clone(), &setup).expect("a valid setup");
        for player in [PlayerId(0), PlayerId(1)] {
            let own = |name: &str| {
                let id = data.unit_type_id(name).unwrap();
                sim.units()
                    .iter()
                    .filter(|u| u.owner == Some(player) && u.unit_type == id)
                    .count()
            };
            assert_eq!((own("town_center"), own("villager")), (1, 3));
        }
        let gaia = sim.units().iter().filter(|u| u.owner.is_none()).count();
        assert!(gaia > 20, "resources around both players: {gaia}");
    }

    #[test]
    fn data_without_villagers_is_refused() {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        data.unit_types.retain(|t| t.name != "villager");
        assert!(setup(&data).is_err());
    }
}
