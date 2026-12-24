//! The AI's tests, on the sandbox data.

use std::sync::Arc;

use oar_core::Tile;
use oar_data::{CivId, GameData};
use oar_sim::{
    Command, CommandPayload, Difficulty, GameSetup, Map, PlayerId, Sim, StartUnit, Task,
};

use super::{THINK_EVERY, think, thinks_at};

#[test]
fn players_think_on_their_own_ticks() {
    use oar_sim::PlayerId;

    for p in 0..8 {
        let ticks: Vec<u64> = (0..30).filter(|&t| thinks_at(PlayerId(p), t)).collect();
        assert_eq!(ticks.len(), 3, "once every {THINK_EVERY} ticks");
        assert!(ticks.windows(2).all(|w| w[1] - w[0] == THINK_EVERY));
    }
    for t in 0..THINK_EVERY {
        let thinking = (0..8).filter(|&p| thinks_at(PlayerId(p), t)).count();
        assert!(thinking <= 1, "tick {t}: {thinking} players think at once");
    }
}

fn data() -> GameData {
    GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap()
}

/// Two players in opposite corners of a 48-tile map, each with a town
/// centre, three villagers and resources; `extra` adds units.
fn sim_with(data: GameData, extra: &[(Option<u8>, &str, i32, i32)]) -> Sim {
    sim_of(data, extra, [200, 200, 100, 100])
}

/// [`sim_with`], with `resources` for every player at the start.
fn sim_of(data: GameData, extra: &[(Option<u8>, &str, i32, i32)], resources: [u32; 4]) -> Sim {
    let data = Arc::new(data);
    let unit = |n: &str| data.unit_type_id(n).unwrap_or_else(|| panic!("no {n}"));
    let mut units = Vec::new();
    let mut put = |owner: Option<u8>, name: &str, ne: i32, se: i32| {
        units.push(StartUnit {
            owner: owner.map(PlayerId),
            unit_type: unit(name),
            pos: Tile::new(ne, se).center(),
        });
    };
    for (p, base) in [(0u8, 4), (1u8, 36)] {
        put(Some(p), "town_center", base, base);
        for i in 0..3 {
            put(Some(p), "villager", base + i, base + 5);
        }
        for i in 0..6 {
            put(None, "tree", base + 8 + i % 3, base - 2 + i / 3);
        }
        put(None, "gold_mine", base - 3, base + 8);
        put(None, "stone_mine", base + 8, base + 8);
        for i in 0..3 {
            put(None, "berry_bush", base - 3 + i, base + 2);
        }
    }
    for &(owner, name, ne, se) in extra {
        put(owner, name, ne, se);
    }
    let grass = data.terrain_id("grass").unwrap();
    let setup = GameSetup {
        seed: 3,
        players: 2,
        resources,
        civs: vec![CivId(0), CivId(0)],
        map: Map::new(48, 48, grass),
        units,
    };
    Sim::new(data, &setup).unwrap()
}

fn sim() -> Sim {
    sim_with(data(), &[])
}

fn mine(sim: &Sim, player: u8, name: &str) -> Vec<oar_sim::UnitId> {
    let id = sim.data().unit_type_id(name).unwrap();
    sim.units()
        .iter()
        .filter(|u| u.owner == Some(PlayerId(player)) && u.unit_type == id)
        .map(|u| u.id)
        .collect()
}

#[test]
fn idle_villagers_gather_and_the_town_centre_trains() {
    let sim = sim();
    let commands = think(&sim, PlayerId(1));
    let gathering: Vec<_> = commands
        .iter()
        .flat_map(|c| match c {
            CommandPayload::Gather { units, .. } | CommandPayload::Build { units, .. } => {
                units.clone()
            }
            _ => Vec::new(),
        })
        .collect();
    let mut villagers = mine(&sim, 1, "villager");
    let mut gathering = gathering;
    villagers.sort();
    gathering.sort();
    assert_eq!(gathering, villagers, "every idle villager works");
    let villager = sim.data().unit_type_id("villager").unwrap();
    assert!(
        commands.iter().any(
            |c| matches!(c, CommandPayload::Train { unit_type, .. } if *unit_type == villager)
        ),
        "{commands:?}"
    );
}

#[test]
fn houses_are_built_when_room_runs_low() {
    let sim = sim();
    // 3 villagers in 5 room: 2 left.
    let house = sim.data().unit_type_id("house").unwrap();
    let commands = think(&sim, PlayerId(0));
    let build = commands.iter().find_map(|c| match c {
        CommandPayload::Build {
            unit_type,
            at,
            units,
        } if *unit_type == house => Some((*at, units.clone())),
        _ => None,
    });
    let (at, builders) = build.expect("a house");
    assert!(sim.can_place(house, at));
    assert_eq!(builders.len(), 1);
}

/// The sandbox data with every player starting in the Feudal Age.
fn feudal() -> GameData {
    let mut data = data();
    let tech = data.tech_id("feudal_age").unwrap();
    for civ in &mut data.civs {
        civ.starting_tech_ids.push(tech);
    }
    data
}

/// Plays `player` at `difficulty`, from the first tick on.
fn at_level(mut sim: Sim, player: u8, difficulty: Difficulty) -> Sim {
    sim.step(&[Command {
        tick: 0,
        player: PlayerId(player),
        payload: CommandPayload::SetComputer { difficulty },
    }])
    .unwrap();
    sim
}

/// Player 1 with `soldiers` militia at home.
fn army(data: GameData, soldiers: i32) -> Sim {
    army_against(data, soldiers, &[])
}

/// [`army`], with `others` added too.
fn army_against(data: GameData, soldiers: i32, others: &[(Option<u8>, &str, i32, i32)]) -> Sim {
    let mut extra: Vec<(Option<u8>, &str, i32, i32)> = (0..soldiers)
        .map(|i| (Some(1), "militia", 30 + i % 4, 30 + i / 4))
        .collect();
    extra.extend_from_slice(others);
    sim_with(data, &extra)
}

/// Runs the game, player 1 thinking, until the first order to attack or
/// `ticks` have passed; how many soldiers that order sends.
fn attackers_within(sim: &mut Sim, ticks: u64) -> usize {
    for _ in 0..ticks {
        let tick = sim.tick();
        let mut commands = Vec::new();
        if thinks_at(PlayerId(1), tick) {
            commands = think(sim, PlayerId(1));
        }
        let sent: usize = commands
            .iter()
            .map(|c| match c {
                CommandPayload::Attack { units, .. } => units.len(),
                _ => 0,
            })
            .sum();
        if sent > 0 {
            return sent;
        }
        let commands: Vec<Command> = commands
            .into_iter()
            .map(|payload| Command {
                tick,
                player: PlayerId(1),
                payload,
            })
            .collect();
        sim.step(&commands).unwrap();
    }
    0
}

#[test]
fn the_level_decides_when_and_how_many_attack() {
    // The enemy keeps five militia at home, so it is not yet beaten.
    let defenders: Vec<_> = (0..5).map(|i| (Some(0), "militia", 2 + i, 12)).collect();
    let sent = |difficulty, soldiers| {
        let mut sim = at_level(army_against(feudal(), soldiers, &defenders), 1, difficulty);
        attackers_within(&mut sim, 130 * 20)
    };
    // Hard attacks every two minutes from the Feudal Age, with ten or more.
    assert_eq!(sent(Difficulty::Hard, 12), 12);
    assert_eq!(sent(Difficulty::Hard, 8), 0, "not enough for a wave");
    // Moderate waits for the Castle Age, Easiest for half an hour.
    assert_eq!(sent(Difficulty::Moderate, 12), 0);
    assert_eq!(sent(Difficulty::Easiest, 12), 0);
    // An enemy without soldiers or castle is finished off with what there is.
    let mut sim = at_level(army(feudal(), 3), 1, Difficulty::Hard);
    assert_eq!(attackers_within(&mut sim, 130 * 20), 3);
}

#[test]
fn soldiers_go_for_what_they_can_reach_and_conquest_asks_for() {
    // By the soldier: a farm, which Conquest spares, and a house walled in
    // by trees. The town centre across the map can be reached.
    let mut extra: Vec<(Option<u8>, &str, i32, i32)> = vec![
        (Some(1), "militia", 8, 22),
        (Some(0), "farm", 8, 26),
        (Some(0), "house", 16, 22),
    ];
    for i in 0..8 {
        for (ne, se) in [(13, 19 + i), (20, 19 + i), (13 + i, 19), (13 + i, 26)] {
            extra.push((None, "tree", ne, se));
        }
    }
    let mut data = with_farm();
    let farm = data.unit_type_id("farm").unwrap();
    data.unit_types[usize::from(farm.0)].class = 49;
    let sim = sim_with(data, &extra);
    let soldier = mine(&sim, 1, "militia")[0];
    let centre = mine(&sim, 0, "town_center")[0];
    assert!(
        think(&sim, PlayerId(1)).iter().any(|c| matches!(c,
            CommandPayload::Attack { units, target } if units[..] == [soldier] && *target == centre)),
        "{:?}",
        think(&sim, PlayerId(1))
    );
}

#[test]
fn easy_computers_follow_the_human_into_the_next_age() {
    let mut extra: Vec<(Option<u8>, &str, i32, i32)> = (0..22)
        .map(|i| (Some(1), "villager", 28 + i % 8, 42 + i / 8))
        .collect();
    extra.push((Some(1), "house", 30, 36));
    let researches = |difficulty| {
        let sim = at_level(sim_of(data(), &extra, [2000; 4]), 1, difficulty);
        think(&sim, PlayerId(1))
            .iter()
            .any(|c| matches!(c, CommandPayload::Research { .. }))
    };
    assert!(researches(Difficulty::Moderate));
    assert!(
        !researches(Difficulty::Easy),
        "the human is in the Dark Age"
    );
}

#[test]
fn a_foundation_left_alone_gets_a_builder() {
    let mut sim = sim();
    let house = sim.data().unit_type_id("house").unwrap();
    let villager = mine(&sim, 1, "villager")[0];
    let order = |payload| Command {
        tick: 0,
        player: PlayerId(1),
        payload,
    };
    sim.step(&[order(CommandPayload::Build {
        units: vec![villager],
        unit_type: house,
        at: Tile::new(30, 30),
    })])
    .unwrap();
    let site = mine(&sim, 1, "house")[0];
    sim.step(&[Command {
        tick: 1,
        player: PlayerId(1),
        payload: CommandPayload::Delete {
            units: vec![villager],
        },
    }])
    .unwrap();
    assert!(
        think(&sim, PlayerId(1))
            .iter()
            .any(|c| matches!(c, CommandPayload::Repair { target, .. } if *target == site))
    );
}

#[test]
fn soldiers_answer_an_enemy_at_home_in_the_share_of_the_level() {
    let responders = |difficulty| {
        let mut extra: Vec<(Option<u8>, &str, i32, i32)> = (0..8)
            .map(|i| (Some(1), "militia", 30 + i % 4, 30 + i / 4))
            .collect();
        extra.push((Some(0), "militia", 30, 38));
        let sim = at_level(sim_with(data(), &extra), 1, difficulty);
        let intruder = mine(&sim, 0, "militia")[0];
        think(&sim, PlayerId(1))
            .iter()
            .filter(|c| matches!(c, CommandPayload::Attack { target, .. } if *target == intruder))
            .count()
    };
    assert_eq!(responders(Difficulty::Hard), 8);
    assert_eq!(responders(Difficulty::Easiest), 1);
}

#[test]
fn villagers_gather_close_to_a_drop_site() {
    // A tree next to the villagers but far from the town centre, and the
    // forest next to the town centre.
    let extra = [(None, "tree", 20, 41)];
    let mut sim = sim_with(data(), &extra);
    let far = sim.units().last().unwrap().id;
    let commands = think(&sim, PlayerId(1));
    assert!(
        commands
            .iter()
            .all(|c| !matches!(c, CommandPayload::Gather { target, .. } if *target == far))
    );
    let villager = mine(&sim, 1, "villager")[0];
    assert_eq!(sim.unit(villager).unwrap().task(), Task::Idle);
    sim.step(&[]).unwrap();
}

#[test]
fn the_ai_is_deterministic_and_commands_only_its_own() {
    let sim = sim();
    let a = think(&sim, PlayerId(1));
    assert_eq!(a, think(&sim, PlayerId(1)));
    let own = |id: &oar_sim::UnitId| sim.unit(*id).unwrap().owner == Some(PlayerId(1));
    for c in &a {
        match c {
            CommandPayload::Gather { units, .. }
            | CommandPayload::Build { units, .. }
            | CommandPayload::Attack { units, .. }
            | CommandPayload::Convert { units, .. }
            | CommandPayload::Heal { units, .. }
            | CommandPayload::Repair { units, .. }
            | CommandPayload::PickUp { units, .. }
            | CommandPayload::Deposit { units, .. }
            | CommandPayload::Delete { units }
            | CommandPayload::Move { units, .. } => {
                assert!(units.iter().all(own), "{c:?}")
            }
            CommandPayload::Train { building, .. }
            | CommandPayload::CancelProduction { building, .. }
            | CommandPayload::Research { building, .. } => assert!(own(building)),
            CommandPayload::Reseed { farm } => assert!(own(farm)),
            CommandPayload::Garrison { units, .. } => assert!(units.iter().all(own)),
            CommandPayload::Ungarrison { building }
            | CommandPayload::TownBell { building, .. }
            | CommandPayload::BackToWork { building } => assert!(own(building)),
            CommandPayload::SetGatherPoint { buildings, .. } => {
                assert!(buildings.iter().all(own))
            }
            CommandPayload::Buy { .. }
            | CommandPayload::Sell { .. }
            | CommandPayload::Tribute { .. } => {}
            CommandPayload::Trade { units, .. } => assert!(units.iter().all(own)),
            CommandPayload::SetStance { units, .. } => assert!(units.iter().all(own)),
            CommandPayload::Resign
            | CommandPayload::SetComputer { .. }
            | CommandPayload::Cheat(_)
            | CommandPayload::BuildLine { .. } => {
                panic!("the AI never resigns or lays walls")
            }
        }
    }
}

/// The sandbox data with a farm: a villager-built 3-tile field of 175 food.
fn with_farm() -> GameData {
    with_farm_of(175)
}

/// The sandbox data with a farm holding `food`.
fn with_farm_of(food: u32) -> GameData {
    let mut data = data();
    let mut farm = data
        .unit_types
        .iter()
        .find(|t| t.name == "house")
        .unwrap()
        .clone();
    farm.name = "farm".into();
    farm.pop_space = 0;
    farm.footprint = Some(3);
    farm.supply = Some(oar_data::Supply {
        kind: oar_data::ResourceKind::Food,
        amount: food,
    });
    data.unit_types.push(farm);
    for t in data.unit_types.iter_mut().filter(|t| t.name == "villager") {
        t.builds.push("farm".into());
    }
    // Through RON so that names resolve to ids again.
    GameData::from_ron(&ron::ser::to_string(&data).unwrap()).unwrap()
}

/// One player with a town centre, three villagers and no wild food.
fn sim_without_food(data: GameData) -> Sim {
    let data = Arc::new(data);
    let unit = |n: &str| data.unit_type_id(n).unwrap();
    let mut units = vec![StartUnit {
        owner: Some(PlayerId(0)),
        unit_type: unit("town_center"),
        pos: Tile::new(10, 10).center(),
    }];
    for i in 0..3 {
        units.push(StartUnit {
            owner: Some(PlayerId(0)),
            unit_type: unit("villager"),
            pos: Tile::new(10 + i, 16).center(),
        });
    }
    let setup = GameSetup {
        seed: 1,
        players: 1,
        resources: [200, 300, 0, 0],
        civs: vec![CivId(0)],
        map: Map::new(32, 32, data.terrain_id("grass").unwrap()),
        units,
    };
    Sim::new(data, &setup).unwrap()
}

/// The sandbox data with a deer that flees, a boar that fights back, a
/// carcass, and villagers that hunt.
fn with_hunting() -> GameData {
    let mut data = with_farm();
    let villager = data
        .unit_types
        .iter()
        .position(|t| t.name == "villager")
        .unwrap();
    let mut hunt = data.unit_types[villager].attack.clone().unwrap();
    hunt.ranged = true;
    hunt.range = oar_core::Fixed::from_int(3);
    data.unit_types[villager].gatherer.as_mut().unwrap().hunt = Some(hunt);
    let tree = data
        .unit_types
        .iter()
        .find(|t| t.name == "tree")
        .unwrap()
        .clone();
    let animal = |name: &str, kind: oar_data::Animal| oar_data::UnitType {
        name: name.into(),
        supply: None,
        footprint: None,
        speed: Some(oar_core::Fixed::from_ratio(3, 4)),
        animal: Some(kind),
        leaves: Some("carcass".into()),
        ..tree.clone()
    };
    data.unit_types
        .push(animal("deer", oar_data::Animal::Flees));
    data.unit_types
        .push(animal("boar", oar_data::Animal::FightsBack));
    data.unit_types.push(oar_data::UnitType {
        name: "carcass".into(),
        footprint: None,
        lifetime: Some(oar_core::Fixed::from_int(300)),
        ..tree
    });
    GameData::from_ron(&ron::ser::to_string(&data).unwrap()).unwrap()
}

#[test]
fn villagers_hunt_prey_that_flees_and_leave_boars_alone() {
    let data = Arc::new(with_hunting());
    let unit = |n: &str| data.unit_type_id(n).unwrap();
    let mut units = vec![StartUnit {
        owner: Some(PlayerId(0)),
        unit_type: unit("town_center"),
        pos: Tile::new(10, 10).center(),
    }];
    for i in 0..3 {
        units.push(StartUnit {
            owner: Some(PlayerId(0)),
            unit_type: unit("villager"),
            pos: Tile::new(10 + i, 16).center(),
        });
    }
    for (name, ne, se) in [("deer", 20, 14), ("boar", 12, 18)] {
        units.push(StartUnit {
            owner: None,
            unit_type: unit(name),
            pos: Tile::new(ne, se).center(),
        });
    }
    let setup = GameSetup {
        seed: 1,
        players: 1,
        resources: [200, 300, 0, 0],
        civs: vec![CivId(0)],
        map: Map::new(32, 32, data.terrain_id("grass").unwrap()),
        units,
    };
    let sim = Sim::new(data.clone(), &setup).unwrap();
    let (deer, boar) = (sim.units()[4].id, sim.units()[5].id);
    let commands = think(&sim, PlayerId(0));
    let targets: Vec<_> = commands
        .iter()
        .filter_map(|c| match c {
            CommandPayload::Gather { target, .. } => Some(*target),
            _ => None,
        })
        .collect();
    assert!(
        !targets.is_empty(),
        "the idle villagers go to work: {commands:?}"
    );
    assert!(
        targets.iter().all(|&t| t == deer),
        "only the deer: {targets:?}"
    );
    assert!(!targets.contains(&boar));
    let farm = sim.data().unit_type_id("farm").unwrap();
    assert!(
        !commands
            .iter()
            .any(|c| matches!(c, CommandPayload::Build { unit_type, .. } if *unit_type == farm)),
        "no farm while there is prey"
    );
}

#[test]
fn farms_are_built_when_wild_food_runs_out_and_worked() {
    let mut sim = sim_without_food(with_farm());
    let farm = sim.data().unit_type_id("farm").unwrap();
    let commands = think(&sim, PlayerId(0));
    assert!(
        commands
            .iter()
            .any(|c| matches!(c, CommandPayload::Build { unit_type, .. } if *unit_type == farm)),
        "{commands:?}"
    );
    // Once the farm stands, idle villagers work it.
    for tick in 0..2000u64 {
        let commands: Vec<Command> = if tick % THINK_EVERY == 0 {
            think(&sim, PlayerId(0))
                .into_iter()
                .map(|payload| Command {
                    tick,
                    player: PlayerId(0),
                    payload,
                })
                .collect()
        } else {
            Vec::new()
        };
        sim.step(&commands).unwrap();
    }
    let farms: Vec<oar_sim::UnitId> = mine(&sim, 0, "farm");
    assert!(!farms.is_empty(), "a farm stands");
    let working = sim
        .units()
        .iter()
        .filter(|u| matches!(u.task(), oar_sim::Task::Gather { site } if farms.contains(&site)))
        .count();
    assert!(working >= 1, "villagers work the farms");
    assert!(
        sim.stockpile(PlayerId(0))[0] > 0 || mine(&sim, 0, "villager").len() > 3,
        "food comes in"
    );
}

#[test]
fn a_farm_that_runs_dry_is_reseeded() {
    let mut sim = sim_without_food(with_farm_of(20));
    let mut reseeded = 0;
    for tick in 0..6000u64 {
        let commands: Vec<Command> = if tick % THINK_EVERY == 0 {
            think(&sim, PlayerId(0))
                .into_iter()
                .map(|payload| Command {
                    tick,
                    player: PlayerId(0),
                    payload,
                })
                .collect()
        } else {
            Vec::new()
        };
        reseeded += commands
            .iter()
            .filter(|c| matches!(c.payload, CommandPayload::Reseed { .. }))
            .count();
        sim.step(&commands).unwrap();
    }
    assert!(reseeded > 0, "an emptied farm is paid for and filled again");
    // Reseeding is cheaper than a new farm each time and keeps the food coming.
    assert!(sim.stockpile(PlayerId(0))[0] > 0 || mine(&sim, 0, "villager").len() > 3);
}

#[test]
fn missing_names_and_defeat_do_not_break_it() {
    let mut data = data();
    data.unit_types
        .retain(|t| t.name != "barracks" && t.name != "house");
    for t in &mut data.unit_types {
        t.builds.retain(|b| b != "barracks" && b != "house");
    }
    let _ = think(&sim_with(data, &[]), PlayerId(0));
    let mut sim = sim();
    sim.step(&[Command {
        tick: 0,
        player: PlayerId(1),
        payload: CommandPayload::Resign,
    }])
    .unwrap();
    assert!(
        think(&sim, PlayerId(1)).is_empty(),
        "a defeated AI is quiet"
    );
}

#[test]
fn two_ais_grow_their_economies() {
    let mut sim = sim();
    for tick in 0..3000u64 {
        let mut commands = Vec::new();
        if tick % 10 == 0 {
            for p in [PlayerId(0), PlayerId(1)] {
                commands.extend(think(&sim, p).into_iter().map(|payload| Command {
                    tick,
                    player: p,
                    payload,
                }));
            }
        }
        sim.step(&commands).unwrap();
    }
    for p in 0..2 {
        let villagers = mine(&sim, p, "villager").len();
        assert!(
            villagers >= 8,
            "player {p} has {villagers} villagers after 150 s"
        );
        assert!(
            !mine(&sim, p, "house").is_empty(),
            "player {p} built a house"
        );
    }
}

/// A long AI-against-AI game; run with `--ignored --nocapture` in release.
#[test]
#[ignore = "slow: twenty minutes of game time"]
fn two_ais_fight_it_out() {
    // Each base gets a forest, more berries and more gold.
    let mut extra: Vec<(Option<u8>, &str, i32, i32)> = Vec::new();
    for (base, side) in [(4, 1), (36, -1)] {
        for i in 0..60 {
            extra.push((
                None,
                "tree",
                base + side * (14 + i % 6),
                base + side * (i / 6) - side * 4,
            ));
        }
        for i in 0..24 {
            extra.push((
                None,
                "berry_bush",
                base + side * (i % 6),
                base + side * (10 + i / 6),
            ));
            if i < 8 {
                extra.push((None, "gold_mine", base + side * 12, base + side * (i % 4)));
            }
        }
    }
    let mut sim = sim_with(data(), &extra);
    for tick in 0..24_000u64 {
        let mut commands = Vec::new();
        if tick % THINK_EVERY == 0 {
            for p in [PlayerId(0), PlayerId(1)] {
                commands.extend(think(&sim, p).into_iter().map(|payload| Command {
                    tick,
                    player: p,
                    payload,
                }));
            }
        }
        sim.step(&commands).unwrap();
        if tick % 2000 == 0 || sim.is_defeated(PlayerId(0)) || sim.is_defeated(PlayerId(1)) {
            let line: Vec<String> = (0..2u8)
                .map(|p| {
                    let army = sim
                        .units()
                        .iter()
                        .filter(|u| {
                            u.owner == Some(PlayerId(p))
                                && sim.type_of(u).attack.is_some()
                                && sim.type_of(u).name != "villager"
                        })
                        .count();
                    format!(
                        "p{p}: {} villagers, {} soldiers, {} barracks, {:?} stock, defeated {}",
                        mine(&sim, p, "villager").len(),
                        army,
                        mine(&sim, p, "barracks").len(),
                        sim.stockpile(PlayerId(p)),
                        sim.is_defeated(PlayerId(p))
                    )
                })
                .collect();
            eprintln!("tick {tick}: {}", line.join(" | "));
            if sim.is_defeated(PlayerId(0)) || sim.is_defeated(PlayerId(1)) {
                return;
            }
        }
    }
    // Without farms the food runs out before anyone wins on this map;
    // the economies and armies must still have grown.
    for p in 0..2u8 {
        let army = sim
            .units()
            .iter()
            .filter(|u| {
                u.owner == Some(PlayerId(p))
                    && sim.type_of(u).attack.is_some()
                    && sim.type_of(u).name != "villager"
            })
            .count();
        assert!(
            mine(&sim, p, "villager").len() >= 20 && army >= 3,
            "player {p}"
        );
    }
}

#[test]
fn an_attack_by_the_town_centre_rings_its_bell_until_the_enemy_is_gone() {
    let text = include_str!("../../../assets/sandbox.ron").replace(
        "cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8,",
        "cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8, garrison: (capacity: 10, accepts: [\"villager\"]),",
    );
    let data = GameData::from_ron(&text).unwrap();
    let mut sim = sim_with(data, &[(Some(0), "militia", 35, 41)]);
    let militia = mine(&sim, 0, "militia")[0];
    let villager = mine(&sim, 1, "villager")[0];
    let centre = mine(&sim, 1, "town_center")[0];
    let rung = |sim: &Sim, ring: bool| {
        think(sim, PlayerId(1)).iter().any(|c| {
            *c == CommandPayload::TownBell {
                building: centre,
                ring,
            }
        })
    };
    assert!(!rung(&sim, true), "nobody is attacked yet");
    let order = |sim: &mut Sim, player: u8, payload| {
        let command = Command {
            tick: sim.tick(),
            player: PlayerId(player),
            payload,
        };
        sim.step(&[command]).unwrap();
    };
    order(
        &mut sim,
        0,
        CommandPayload::Attack {
            units: vec![militia],
            target: villager,
        },
    );
    assert!(rung(&sim, true));
    order(
        &mut sim,
        1,
        CommandPayload::TownBell {
            building: centre,
            ring: true,
        },
    );
    assert!(!rung(&sim, true), "once is enough");
    assert!(!rung(&sim, false), "the enemy is still there");
    order(
        &mut sim,
        0,
        CommandPayload::Delete {
            units: vec![militia],
        },
    );
    assert!(rung(&sim, false));
}

#[test]
fn a_computer_that_can_no_longer_fight_or_train_resigns() {
    let mut sim = sim_with(data(), &[(Some(1), "house", 30, 30)]);
    let resigns = |sim: &Sim| think(sim, PlayerId(1)).contains(&CommandPayload::Resign);
    assert!(!resigns(&sim));
    let mut gone = mine(&sim, 1, "villager");
    gone.extend(mine(&sim, 1, "town_center"));
    let command = Command {
        tick: sim.tick(),
        player: PlayerId(1),
        payload: CommandPayload::Delete { units: gone },
    };
    sim.step(&[command]).unwrap();
    assert!(!sim.is_over(), "Conquest still asks for the house");
    assert!(resigns(&sim));
}
