//! Golden replays: committed recordings that must reproduce bit-identically
//! on every platform. CI runs this on Windows, macOS and Ubuntu.
//!
//! After an intentional simulation change, re-record with
//! `OAR_BLESS=1 cargo test -p oar-sim --test golden` and commit the files.

use std::path::PathBuf;
use std::sync::Arc;

use oar_core::{Phys2, Tile};
use oar_data::{CivId, GameData, TechId, TerrainId, UnitTypeId};
use oar_sim::replay::{Replay, record, verify};
use oar_sim::{Command, CommandPayload, GameSetup, Map, PlayerId, Sim, StartUnit, Tick, UnitId};

struct Case {
    name: &'static str,
    setup: GameSetup,
    ticks: Tick,
    commands: Vec<Command>,
}

fn data() -> Arc<GameData> {
    Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap())
}

fn c(ne: i32, se: i32) -> Phys2 {
    Tile::new(ne, se).center()
}

fn mv(tick: Tick, player: u8, units: &[u32], target: Phys2) -> Command {
    Command {
        tick,
        player: PlayerId(player),
        payload: CommandPayload::Move {
            units: units.iter().map(|&u| UnitId(u)).collect(),
            target,
        },
    }
}

/// Four players in the corners of a 32×32 map with a lake, shallows and a forest strip.
fn four_corners() -> GameSetup {
    let mut map = Map::new(32, 32, TerrainId(0));
    for ne in 12..20 {
        for se in 12..20 {
            map.set(Tile::new(ne, se), TerrainId(4));
        }
        map.set(Tile::new(ne, 11), TerrainId(3));
    }
    for se in 4..10 {
        map.set(Tile::new(16, se), TerrainId(2));
    }

    let corners = [(2, 2), (29, 2), (2, 26), (29, 26)];
    let mut units = Vec::new();
    for (player, (ne, se)) in (0u8..).zip(corners) {
        for (offset, unit_type) in (0..).zip([0u16, 1, 2]) {
            units.push(StartUnit {
                owner: Some(PlayerId(player)),
                unit_type: UnitTypeId(unit_type),
                pos: c(ne, se + offset),
            });
        }
    }
    GameSetup {
        seed: 0x0A0E2DE,
        players: 4,
        resources: [0; 4],
        civs: vec![CivId(0); 4],
        map,
        units,
    }
}

/// One player's town centre (unit 0), four villagers (1-4), trees (5-8),
/// berry bushes (9-10) and a gold mine (11) on a 24×24 map.
fn economy() -> GameSetup {
    let unit = |owner: Option<u8>, unit_type: u16, ne, se| StartUnit {
        owner: owner.map(PlayerId),
        unit_type: UnitTypeId(unit_type),
        pos: c(ne, se),
    };
    let mut units = vec![unit(Some(0), 7, 10, 10)];
    for se in 9..13 {
        units.push(unit(Some(0), 0, 8, se));
    }
    for ne in 4..8 {
        units.push(unit(None, 3, ne, 4));
    }
    units.push(unit(None, 6, 15, 8));
    units.push(unit(None, 6, 15, 9));
    units.push(unit(None, 4, 16, 15));
    GameSetup {
        seed: 42,
        players: 1,
        resources: [0; 4],
        civs: vec![CivId(0); 1],
        map: Map::new(24, 24, TerrainId(0)),
        units,
    }
}

fn gather(tick: Tick, units: &[u32], target: u32) -> Command {
    Command {
        tick,
        player: PlayerId(0),
        payload: CommandPayload::Gather {
            units: units.iter().map(|&u| UnitId(u)).collect(),
            target: UnitId(target),
        },
    }
}

fn economy_commands() -> Vec<Command> {
    vec![
        gather(5, &[1, 2], 5),
        gather(5, &[3], 9),
        gather(5, &[4], 11),
    ]
}

#[test]
fn economy_case_gathers_every_ordered_kind() {
    let mut sim = Sim::new(data(), &economy()).unwrap();
    let commands = economy_commands();
    for tick in 0..2400 {
        let now: Vec<Command> = commands
            .iter()
            .filter(|c| c.tick == tick)
            .cloned()
            .collect();
        sim.step(&now).unwrap();
    }
    let [food, wood, gold, _] = sim.stockpile(PlayerId(0));
    assert!(
        food > 0 && wood > 0 && gold > 0,
        "food {food}, wood {wood}, gold {gold}"
    );
}

/// One player's town centre (unit 0) and three villagers (1-3) with 500 of
/// each resource; they build a house (4) and a barracks (5), the town centre
/// trains villagers, then the barracks militia.
fn build_and_train() -> GameSetup {
    let unit = |unit_type: u16, ne, se| StartUnit {
        owner: Some(PlayerId(0)),
        unit_type: UnitTypeId(unit_type),
        pos: c(ne, se),
    };
    GameSetup {
        seed: 7,
        players: 1,
        resources: [500; 4],
        civs: vec![CivId(0); 1],
        map: Map::new(24, 24, TerrainId(0)),
        units: vec![
            unit(7, 10, 10),
            unit(0, 8, 9),
            unit(0, 8, 10),
            unit(0, 8, 11),
        ],
    }
}

fn order(tick: Tick, payload: CommandPayload) -> Command {
    Command {
        tick,
        player: PlayerId(0),
        payload,
    }
}

fn build_and_train_commands() -> Vec<Command> {
    let build = |units: &[u32], unit_type, ne, se| CommandPayload::Build {
        units: units.iter().map(|&u| UnitId(u)).collect(),
        unit_type: UnitTypeId(unit_type),
        at: Tile::new(ne, se),
    };
    let train = |building, unit_type| CommandPayload::Train {
        building: UnitId(building),
        unit_type: UnitTypeId(unit_type),
    };
    vec![
        order(5, build(&[1], 8, 4, 4)),
        order(5, build(&[2, 3], 9, 3, 15)),
        order(5, train(0, 0)),
        order(5, train(0, 0)),
        order(1200, train(5, 1)),
    ]
}

#[test]
fn build_and_train_case_builds_and_trains() {
    let mut sim = Sim::new(data(), &build_and_train()).unwrap();
    let commands = build_and_train_commands();
    for tick in 0..3000 {
        let now: Vec<Command> = commands
            .iter()
            .filter(|c| c.tick == tick)
            .cloned()
            .collect();
        sim.step(&now).unwrap();
        assert!(
            sim.rejections().is_empty(),
            "tick {tick}: {:?}",
            sim.rejections()
        );
    }
    assert!(sim.unit(UnitId(5)).unwrap().is_complete());
    assert_eq!(sim.population(PlayerId(0)), (6, 10));
    assert_eq!(
        sim.stockpile(PlayerId(0)),
        [500 - 100 - 60, 500 - 25 - 175, 500 - 20, 500]
    );
}

/// Player 0: three militia (0-2) and two archers (3-4) in the west;
/// player 1: three militia (5-7) and a scout (8) in the east.
fn battle() -> GameSetup {
    let unit = |owner: u8, unit_type: u16, ne, se| StartUnit {
        owner: Some(PlayerId(owner)),
        unit_type: UnitTypeId(unit_type),
        pos: c(ne, se),
    };
    GameSetup {
        seed: 13,
        players: 2,
        resources: [0; 4],
        civs: vec![CivId(0); 2],
        map: Map::new(24, 24, TerrainId(0)),
        units: vec![
            unit(0, 1, 4, 10),
            unit(0, 1, 4, 11),
            unit(0, 1, 4, 12),
            unit(0, 10, 2, 10),
            unit(0, 10, 2, 12),
            unit(1, 1, 18, 10),
            unit(1, 1, 18, 11),
            unit(1, 1, 18, 12),
            unit(1, 2, 19, 11),
        ],
    }
}

fn battle_commands() -> Vec<Command> {
    let attack = CommandPayload::Attack {
        units: (0..5).map(UnitId).collect(),
        target: UnitId(6),
    };
    vec![order(5, attack)]
}

#[test]
fn battle_case_ends_with_a_defeat() {
    let mut sim = Sim::new(data(), &battle()).unwrap();
    let commands = battle_commands();
    for tick in 0..1500 {
        let now: Vec<Command> = commands
            .iter()
            .filter(|c| c.tick == tick)
            .cloned()
            .collect();
        sim.step(&now).unwrap();
    }
    let defeated = [sim.is_defeated(PlayerId(0)), sim.is_defeated(PlayerId(1))];
    assert_eq!(defeated.iter().filter(|&&d| d).count(), 1, "{defeated:?}");
}

/// One player's town centre (unit 0), three villagers (1-3) and trees
/// (4-6); the villagers cut wood while the town centre researches loom and
/// then the Feudal Age.
fn research() -> GameSetup {
    let unit = |owner: Option<u8>, unit_type: u16, ne, se| StartUnit {
        owner: owner.map(PlayerId),
        unit_type: UnitTypeId(unit_type),
        pos: c(ne, se),
    };
    GameSetup {
        seed: 19,
        players: 1,
        resources: [600, 100, 100, 100],
        civs: vec![CivId(0); 1],
        map: Map::new(24, 24, TerrainId(0)),
        units: vec![
            unit(Some(0), 7, 10, 10),
            unit(Some(0), 0, 8, 9),
            unit(Some(0), 0, 8, 10),
            unit(Some(0), 0, 8, 11),
            unit(None, 3, 4, 9),
            unit(None, 3, 4, 10),
            unit(None, 3, 4, 11),
        ],
    }
}

fn research_commands() -> Vec<Command> {
    let research = |tech| CommandPayload::Research {
        building: UnitId(0),
        tech: TechId(tech),
    };
    vec![
        order(5, research(0)),
        order(5, research(1)),
        order(
            5,
            CommandPayload::Gather {
                units: vec![UnitId(1), UnitId(2), UnitId(3)],
                target: UnitId(4),
            },
        ),
    ]
}

#[test]
fn research_case_reaches_the_feudal_age() {
    let mut sim = Sim::new(data(), &research()).unwrap();
    let commands = research_commands();
    for tick in 0..3200 {
        let now: Vec<Command> = commands
            .iter()
            .filter(|c| c.tick == tick)
            .cloned()
            .collect();
        sim.step(&now).unwrap();
        assert!(
            sim.rejections().is_empty(),
            "tick {tick}: {:?}",
            sim.rejections()
        );
    }
    assert!(sim.has_researched(PlayerId(0), TechId(0)));
    assert!(sim.has_researched(PlayerId(0), TechId(1)));
    assert_eq!(sim.unit(UnitId(1)).unwrap().hp, 40, "loom");
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "research",
            setup: research(),
            ticks: 3200,
            commands: research_commands(),
        },
        Case {
            name: "battle",
            setup: battle(),
            ticks: 1500,
            commands: battle_commands(),
        },
        Case {
            name: "build_and_train",
            setup: build_and_train(),
            ticks: 3000,
            commands: build_and_train_commands(),
        },
        Case {
            name: "economy",
            setup: economy(),
            ticks: 2400,
            commands: economy_commands(),
        },
        Case {
            name: "basic",
            setup: four_corners(),
            ticks: 600,
            commands: vec![
                mv(10, 0, &[0, 1, 2], c(29, 29)),
                mv(10, 3, &[9, 10], c(3, 3)),
                Command {
                    tick: 100,
                    player: PlayerId(2),
                    payload: CommandPayload::Resign,
                },
                mv(200, 1, &[3, 4, 5], c(5, 24)),
                mv(200, 0, &[2], c(16, 2)),
            ],
        },
    ]
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/replays")
        .join(format!("{name}.ron"))
}

#[test]
fn golden_replays_reproduce() {
    let bless = std::env::var("OAR_BLESS").is_ok_and(|v| v == "1");
    for case in cases() {
        let file = path(case.name);
        if bless {
            let replay = record(data(), case.setup, case.ticks, case.commands).unwrap();
            let pretty = ron::ser::PrettyConfig::default().compact_arrays(true);
            let text = ron::ser::to_string_pretty(&replay, pretty).unwrap();
            std::fs::write(&file, text + "\n").unwrap();
            continue;
        }

        let text = std::fs::read_to_string(&file)
            .unwrap_or_else(|e| panic!("{}: {e}; record it with OAR_BLESS=1", file.display()));
        let replay: Replay = ron::from_str(&text).unwrap();
        assert_eq!(
            replay.setup, case.setup,
            "{}: setup differs from its case",
            case.name
        );
        assert_eq!(
            replay.ticks, case.ticks,
            "{}: tick count differs from its case",
            case.name
        );
        assert_eq!(
            replay.commands, case.commands,
            "{}: commands differ from its case",
            case.name
        );
        if let Err(e) = verify(data(), &replay) {
            panic!("{}: {e}", case.name);
        }
    }
}

#[test]
fn every_replay_file_has_a_case() {
    let names: Vec<&str> = cases().iter().map(|c| c.name).collect();
    for entry in std::fs::read_dir(path("x").parent().unwrap()).unwrap() {
        let file = entry.unwrap().path();
        let stem = file.file_stem().unwrap().to_str().unwrap().to_owned();
        assert!(
            names.contains(&stem.as_str()),
            "{} has no golden case",
            file.display()
        );
    }
}
