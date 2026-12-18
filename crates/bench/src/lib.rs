//! Heavy, repeatable games for measuring speed: the worst realistic case
//! the game must stay smooth in, on the sandbox data so it runs anywhere.

use std::sync::Arc;

use oar_core::Tile;
use oar_data::{CivId, GameData};
use oar_sim::{Command, CommandPayload, GameSetup, Map, PlayerId, Sim, StartUnit};

/// The sandbox data every scenario is played with.
pub fn sandbox_data() -> Arc<GameData> {
    Arc::new(
        GameData::from_ron(include_str!("../../../assets/sandbox.ron"))
            .expect("the sandbox data loads"),
    )
}

/// How big a scenario is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub players: u8,
    /// Villagers per player.
    pub villagers: u16,
    /// Soldiers per player.
    pub soldiers: u16,
    /// The side of the square map, in tiles.
    pub map: u16,
    /// Trees on the map.
    pub trees: u16,
}

impl Size {
    /// Eight players at full population on a large map: the target.
    pub const FULL: Size = Size {
        players: 8,
        villagers: 50,
        soldiers: 150,
        map: 220,
        trees: 2000,
    };

    /// A small version for tests.
    pub const SMALL: Size = Size {
        players: 2,
        villagers: 5,
        soldiers: 10,
        map: 64,
        trees: 100,
    };
}

/// Where player `p` of `n` starts: evenly spread along a square ring
/// `margin` tiles inside the map's edge.
fn base(p: u8, n: u8, map: i32, margin: i32) -> Tile {
    let side = map - 2 * margin;
    let along = 4 * side * i32::from(p) / i32::from(n.max(1));
    let (ne, se) = match along / side {
        0 => (along, 0),
        1 => (side, along - side),
        2 => (3 * side - along, side),
        _ => (0, 4 * side - along),
    };
    Tile::new(margin + ne, margin + se)
}

/// The setup of a battle of `size`: players in a ring, each with a town
/// centre, villagers next to a forest and an army towards the middle.
pub fn battle(data: &GameData, size: Size) -> GameSetup {
    let id = |name: &str| {
        data.unit_type_id(name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let (villager, town_center, tree) = (id("villager"), id("town_center"), id("tree"));
    let soldiers = [id("militia"), id("archer")];
    let grass = data.terrain_id("grass").expect("grass");
    let map = i32::from(size.map);
    let middle = map / 2;
    let mut units = Vec::new();
    let inside = |t: Tile| Tile::new(t.ne.clamp(0, map - 1), t.se.clamp(0, map - 1));
    for p in 0..size.players {
        let owner = Some(PlayerId(p));
        let at = base(p, size.players, map, map / 8);
        // Towards the middle, across that and away from it.
        let toward = ((middle - at.ne).signum(), (middle - at.se).signum());
        let across = (-toward.1, toward.0);
        let away = (-toward.0, -toward.1);
        let step = |from: Tile, a: (i32, i32), i: i32, b: (i32, i32), j: i32| {
            inside(Tile::new(
                from.ne + a.0 * i + b.0 * j,
                from.se + a.1 * i + b.1 * j,
            ))
        };
        let mut place = |owner: Option<PlayerId>, unit_type, tile: Tile| {
            units.push(StartUnit {
                owner,
                unit_type,
                pos: tile.center(),
            });
        };
        place(owner, town_center, step(at, across, 12, toward, 0));
        for i in 0..i32::from(size.villagers) {
            place(owner, villager, step(at, across, i % 10 - 5, away, i / 10));
        }
        for i in 0..i32::from(size.soldiers) {
            let unit_type = soldiers[(i % 2) as usize];
            place(
                owner,
                unit_type,
                step(at, across, i % 15 - 7, toward, 4 + i / 15),
            );
        }
        let forest = step(at, away, 3 + i32::from(size.villagers) / 10, across, -5);
        for i in 0..i32::from(size.trees / u16::from(size.players.max(1))) {
            place(None, tree, step(forest, across, i % 10, away, i / 10));
        }
    }
    GameSetup {
        seed: 1,
        players: size.players,
        resources: [1000; 4],
        civs: (0..size.players)
            .map(|p| CivId(u16::from(p) % data.civs.len().max(1) as u16))
            .collect(),
        map: Map::new(size.map, size.map, grass),
        units,
    }
}

fn distance2(a: Tile, b: Tile) -> i64 {
    let (dx, dy) = (i64::from(a.ne - b.ne), i64::from(a.se - b.se));
    dx * dx + dy * dy
}

/// The commands a scripted battle gives at `tick`: villagers start
/// gathering at once, and from `fight_at` on, every second, idle soldiers
/// attack the nearest enemy unit.
pub fn script(sim: &Sim, tick: u64, fight_at: u64) -> Vec<Command> {
    let data = sim.data();
    let villager = data.unit_type_id("villager");
    let soldier = |u: &oar_sim::Unit| {
        let t = sim.type_of(u);
        t.attack.is_some() && t.footprint.is_none() && Some(u.unit_type) != villager
    };
    let mut commands = Vec::new();
    let command = |player, payload| Command {
        tick,
        player,
        payload,
    };
    if tick == 0 {
        let trees: Vec<_> = sim
            .units()
            .iter()
            .filter(|u| u.owner.is_none() && u.supply_left.is_some())
            .collect();
        for u in sim
            .units()
            .iter()
            .filter(|u| u.owner.is_some() && Some(u.unit_type) == villager)
        {
            let here = u.pos.tile();
            if let Some(site) = trees.iter().min_by_key(|t| distance2(t.pos.tile(), here)) {
                let payload = CommandPayload::Gather {
                    units: vec![u.id],
                    target: site.id,
                };
                commands.push(command(u.owner.expect("owned"), payload));
            }
        }
    }
    if tick >= fight_at && (tick - fight_at).is_multiple_of(u64::from(oar_sim::TICKS_PER_SECOND)) {
        for u in sim
            .units()
            .iter()
            .filter(|u| soldier(u) && u.task() == oar_sim::Task::Idle)
        {
            let here = u.pos.tile();
            let enemy = sim
                .units()
                .iter()
                .filter(|e| e.owner.is_some() && e.owner != u.owner)
                .min_by_key(|e| distance2(e.pos.tile(), here));
            if let Some(enemy) = enemy {
                let payload = CommandPayload::Attack {
                    units: vec![u.id],
                    target: enemy.id,
                };
                commands.push(command(u.owner.expect("owned"), payload));
            }
        }
    }
    commands
}

/// Ticks a scenario is timed for, and the tick its armies attack.
pub const TICKS: u64 = 1200;
pub const FIGHT_AT: u64 = 200;

#[cfg(test)]
mod tests {
    use oar_sim::Sim;

    use super::{Size, battle, sandbox_data, script};

    #[test]
    fn a_battle_has_every_unit_it_asks_for() {
        let data = sandbox_data();
        let size = Size::SMALL;
        let setup = battle(&data, size);
        assert_eq!(setup.players, size.players);
        let owned = |p: u8| {
            setup
                .units
                .iter()
                .filter(|u| u.owner == Some(oar_sim::PlayerId(p)))
                .count()
        };
        for p in 0..size.players {
            assert_eq!(owned(p), 1 + usize::from(size.villagers + size.soldiers));
        }
        let gaia = setup.units.iter().filter(|u| u.owner.is_none()).count();
        assert!(gaia >= usize::from(size.trees), "trees and resources");
        Sim::new(data, &setup).expect("a valid setup");
    }

    #[test]
    fn the_script_sets_villagers_to_work_then_the_armies_fight() {
        let data = sandbox_data();
        let size = Size::SMALL;
        let mut sim = Sim::new(data.clone(), &battle(&data, size)).unwrap();
        let hp = |sim: &Sim| {
            sim.units()
                .iter()
                .filter(|u| u.owner.is_some())
                .map(|u| u.hp)
                .sum::<u32>()
        };
        let start = hp(&sim);
        let first = script(&sim, 0, 40);
        assert!(!first.is_empty(), "villagers get to work at once");
        for tick in 0..600 {
            let commands = script(&sim, tick, 40);
            sim.step(&commands).unwrap();
        }
        assert!(hp(&sim) < start, "the armies met and fought");
        let carrying = sim.units().iter().filter(|u| u.carrying.is_some()).count();
        assert!(carrying > 0, "villagers gathered");
    }
}
