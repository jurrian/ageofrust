//! The sandbox scenario, until random maps and lobbies exist.

use oar_core::Tile;
use oar_data::GameData;
use oar_sim::{GameSetup, Map, PlayerId, StartUnit};

/// The player this client controls.
pub const LOCAL_PLAYER: PlayerId = PlayerId(0);

/// A 48×48 map with a lake ringed by shallows. Player 0 has a town centre,
/// villagers and a scout next to a forest, berries, gold and stone; player 1
/// has militia across the lake.
pub fn setup(data: &GameData) -> GameSetup {
    let civ = |name| {
        data.civ_id(name)
            .unwrap_or_else(|| panic!("sandbox needs civilization {name:?}"))
    };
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
    for ne in 2..16 {
        map.set(Tile::new(ne, 16), terrain("dirt"));
    }

    let start = |owner, unit_type, ne, se| StartUnit {
        owner,
        unit_type,
        pos: Tile::new(ne, se).center(),
    };
    let me = Some(LOCAL_PLAYER);
    let mut units = vec![
        start(me, unit("town_center"), 8, 8),
        start(me, unit("villager"), 6, 9),
        start(me, unit("villager"), 6, 10),
        start(me, unit("villager"), 6, 11),
        start(me, unit("villager"), 13, 9),
        start(me, unit("scout"), 10, 14),
        start(Some(PlayerId(1)), unit("militia"), 40, 40),
        start(Some(PlayerId(1)), unit("militia"), 41, 40),
        start(Some(PlayerId(1)), unit("militia"), 42, 40),
        start(Some(PlayerId(1)), unit("archery_range"), 36, 42),
        start(Some(PlayerId(1)), unit("archer"), 40, 42),
        start(Some(PlayerId(1)), unit("archer"), 41, 42),
    ];
    // A forest to the north-west of the town centre, with a few gaps.
    for ne in 1..6 {
        for se in 1..6 {
            if (ne * 7 + se * 3) % 5 != 0 {
                units.push(start(None, unit("tree"), ne, se));
            }
        }
    }
    for (ne, se) in [(14, 4), (15, 4), (14, 5), (15, 5), (16, 5)] {
        units.push(start(None, unit("berry_bush"), ne, se));
    }
    units.push(start(None, unit("gold_mine"), 15, 12));
    units.push(start(None, unit("gold_mine"), 16, 12));
    units.push(start(None, unit("stone_mine"), 3, 13));
    units.push(start(None, unit("stone_mine"), 3, 14));

    GameSetup {
        seed: 1,
        players: 2,
        resources: [1000; 4],
        civs: vec![civ("britons"), civ("franks")],
        map,
        units,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_data::GameData;
    use oar_sim::{Command, CommandPayload, Sim, UnitId};

    #[test]
    fn villagers_can_gather_every_resource_in_the_sandbox() {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        let mut sim = Sim::new(data.clone(), &super::setup(&data)).unwrap();
        let site = |name: &str| {
            let id = data.unit_type_id(name).unwrap();
            sim.units().iter().find(|u| u.unit_type == id).unwrap().id
        };
        let orders = [
            (1, site("tree")),
            (2, site("berry_bush")),
            (3, site("stone_mine")),
            (4, site("gold_mine")),
        ];
        let commands: Vec<Command> = orders
            .into_iter()
            .map(|(villager, target)| Command {
                tick: 0,
                player: super::LOCAL_PLAYER,
                payload: CommandPayload::Gather {
                    units: vec![UnitId(villager)],
                    target,
                },
            })
            .collect();
        sim.step(&commands).unwrap();
        for _ in 0..2000 {
            sim.step(&[]).unwrap();
        }
        let stockpile = sim.stockpile(super::LOCAL_PLAYER);
        assert!(stockpile.iter().all(|&n| n > 0), "{stockpile:?}");
    }

    #[test]
    fn villagers_can_build_a_house_in_the_sandbox() {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        let mut sim = Sim::new(data.clone(), &super::setup(&data)).unwrap();
        let house = data.unit_type_id("house").unwrap();
        let build = Command {
            tick: 0,
            player: super::LOCAL_PLAYER,
            payload: CommandPayload::Build {
                units: vec![UnitId(1), UnitId(2)],
                unit_type: house,
                at: oar_core::Tile::new(10, 3),
            },
        };
        sim.step(&[build]).unwrap();
        assert!(sim.rejections().is_empty(), "{:?}", sim.rejections());
        for _ in 0..1000 {
            sim.step(&[]).unwrap();
        }
        assert!(
            sim.units()
                .iter()
                .any(|u| u.unit_type == house && u.is_complete())
        );
        assert_eq!(sim.population(super::LOCAL_PLAYER).1, 10);
    }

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
