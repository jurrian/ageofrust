//! Golden replays: committed recordings that must reproduce bit-identically
//! on every platform. CI runs this on Windows, macOS and Ubuntu.
//!
//! After an intentional simulation change, re-record with
//! `OAR_BLESS=1 cargo test -p oar-sim --test golden` and commit the files.

use std::path::PathBuf;

use oar_sim::replay::{Replay, record, verify};
use oar_sim::{Command, CommandPayload, GameSetup, PlayerId, Tick};

struct Case {
    name: &'static str,
    setup: GameSetup,
    ticks: Tick,
    commands: Vec<Command>,
}

fn cases() -> Vec<Case> {
    vec![Case {
        name: "basic",
        setup: GameSetup {
            seed: 0x0A0E2DE,
            players: 4,
        },
        ticks: 600,
        commands: vec![Command {
            tick: 100,
            player: PlayerId(2),
            payload: CommandPayload::Resign,
        }],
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
            let replay = record(case.setup, case.ticks, case.commands).unwrap();
            let text =
                ron::ser::to_string_pretty(&replay, ron::ser::PrettyConfig::default()).unwrap();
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
        if let Err(e) = verify(&replay) {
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
