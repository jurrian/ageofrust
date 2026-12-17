//! Golden replays: committed recordings that must reproduce bit-identically
//! on every platform. CI runs this on Windows, macOS and Ubuntu.
//!
//! After an intentional simulation change, re-record with
//! `OAR_BLESS=1 cargo test -p oar-sim --test golden` and commit the files.

use std::path::PathBuf;
use std::sync::Arc;

use oar_core::{Phys2, Tile};
use oar_data::{GameData, TerrainId, UnitTypeId};
use oar_sim::replay::{Replay, record, verify};
use oar_sim::{Command, CommandPayload, GameSetup, Map, PlayerId, StartUnit, Tick, UnitId};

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
        map,
        units,
    }
}

fn cases() -> Vec<Case> {
    vec![Case {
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
    }]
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
