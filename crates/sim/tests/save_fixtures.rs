//! Every committed save fixture must keep loading and playing. Fixtures are
//! never edited or deleted; a new save format adds a new one.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use oar_data::GameData;
use oar_sim::replay::Replay;
use oar_sim::save::{
    ClientSave, FogSave, SAVE_FORMAT, SaveFile, SimSave, from_text, peek, to_text,
};
use oar_sim::{Command, Sim, Tick};

fn data() -> Arc<GameData> {
    Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap())
}

fn saves_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/saves")
}

fn fixture_path(n: u32) -> PathBuf {
    saves_dir().join(format!("format-{n}.save.ron"))
}

/// What a fixture is known to contain, typed by hand.
struct Facts {
    tick: u64,
    units: usize,
    stockpile0: [u32; 4],
    researched0: &'static [&'static str],
    has_path: bool,
    has_queue: bool,
    has_carry: bool,
}

/// One row per fixture. An unknown format panics so a new fixture needs a row.
fn facts(n: u32) -> Facts {
    match n {
        1 => FACTS_1,
        _ => panic!("no facts for fixture format-{n}; add a row to facts()"),
    }
}

const FACTS_1: Facts = Facts {
    tick: 595,
    units: 7,
    stockpile0: [100, 100, 50, 100],
    researched0: &["loom"],
    has_path: true,
    has_queue: true,
    has_carry: true,
};

fn fixture_numbers() -> Vec<u32> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(saves_dir()).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if let Some(n) = name
            .strip_prefix("format-")
            .and_then(|r| r.strip_suffix(".save.ron"))
        {
            found.push(n.parse::<u32>().expect("fixture number"));
        }
    }
    found.sort();
    found
}

#[test]
fn every_fixture_loads_and_plays() {
    let data = data();
    let numbers = fixture_numbers();
    assert!(!numbers.is_empty());
    for n in numbers {
        let text = std::fs::read_to_string(fixture_path(n)).unwrap();
        assert_eq!(peek(&text).unwrap().format, n, "format-{n}");
        let file = from_text(&text).unwrap();
        let f = facts(n);
        assert_eq!(file.tick, f.tick, "format-{n} tick");
        assert_eq!(file.sim.units.len(), f.units, "format-{n} units");
        assert_eq!(file.sim.stockpiles[0], f.stockpile0, "format-{n} stockpile");
        assert_eq!(
            file.sim.players[0].researched, f.researched0,
            "format-{n} researched"
        );
        assert_eq!(
            file.sim.units.iter().any(|u| !u.path.is_empty()),
            f.has_path
        );
        assert_eq!(
            file.sim.units.iter().any(|u| !u.queue.is_empty()),
            f.has_queue
        );
        assert_eq!(
            file.sim.units.iter().any(|u| u.carrying.is_some()),
            f.has_carry
        );

        let mut sim = Sim::from_save(data.clone(), &file.sim).unwrap();
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
    }
}

#[test]
fn the_current_format_has_a_fixture() {
    let numbers = fixture_numbers();
    assert_eq!(numbers.last().copied(), Some(SAVE_FORMAT));
    let all: Vec<u32> = (1..=SAVE_FORMAT).collect();
    assert_eq!(numbers, all);
}

#[test]
fn a_fixture_is_never_rewritten() {
    let path = std::env::temp_dir().join(format!("oar-fixture-{}.save.ron", std::process::id()));
    let _ = std::fs::remove_file(&path);
    write_new(&path, "first").unwrap();
    let err = write_new(&path, "second").unwrap_err();
    assert!(err.contains("already exists"), "{err}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
    std::fs::remove_file(&path).unwrap();
}

/// Writes `text` to `path`, refusing to replace an existing file.
fn write_new(path: &Path, text: &str) -> Result<(), String> {
    if path.exists() {
        return Err(format!(
            "{} already exists; fixtures are never rewritten",
            path.display()
        ));
    }
    std::fs::write(path, text).map_err(|e| e.to_string())
}

fn run(sim: &mut Sim, commands: &[Command], to: Tick) {
    while sim.tick() < to {
        let now: Vec<Command> = commands
            .iter()
            .filter(|c| c.tick == sim.tick())
            .cloned()
            .collect();
        sim.step(&now).unwrap();
    }
}

fn rich(s: &SimSave) -> bool {
    !s.players[0].researched.is_empty()
        && s.units.iter().any(|u| !u.path.is_empty())
        && s.units.iter().any(|u| !u.queue.is_empty())
        && s.units.iter().any(|u| u.carrying.is_some())
}

#[test]
#[ignore = "writes the fixture for SAVE_FORMAT once"]
fn write_fixture_for_the_current_format() {
    let path = fixture_path(SAVE_FORMAT);
    if path.exists() {
        panic!(
            "{} already exists; fixtures are never rewritten",
            path.display()
        );
    }
    let data = data();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/replays");
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    names.sort();
    for p in names {
        let replay: Replay = ron::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let mut sim = Sim::new(data.clone(), &replay.setup).unwrap();
        loop {
            if rich(&sim.to_save()) {
                let file = SaveFile {
                    format: SAVE_FORMAT,
                    version: "0.1.0".into(),
                    name: "fixture".into(),
                    saved_at: 0,
                    tick: sim.tick(),
                    data: data.checksum(),
                    state: sim.checksum(),
                    sim: sim.to_save(),
                    client: ClientSave {
                        player: 0,
                        ai: Vec::new(),
                        start_units: 0,
                        fog: FogSave {
                            width: 0,
                            height: 0,
                            explored: String::new(),
                            seen: Vec::new(),
                        },
                        camera: [0.0, 0.0, 1.0],
                        selected: Vec::new(),
                    },
                };
                write_new(&path, &to_text(&file).unwrap()).unwrap();
                println!("fixture from {} at tick {}", p.display(), file.tick);
                return;
            }
            if sim.tick() >= replay.ticks {
                break;
            }
            let t = sim.tick() + 1;
            run(&mut sim, &replay.commands, t);
        }
    }
    panic!("no replay tick has a path, a queue, research and a carried resource");
}
