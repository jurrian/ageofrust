//! Every committed save fixture must keep loading and playing. Fixtures are
//! never edited or deleted; a new save format adds a new one.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use oar_data::GameData;
use oar_sim::Difficulty;
use oar_sim::replay::Replay;
use oar_sim::save::{
    ClientSave, FogSave, SAVE_FORMAT, SaveFile, ShotPhaseSave, ShotSave, SimSave, from_text, peek,
    to_text,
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
    players: usize,
    map: (u16, u16),
    /// (id, owner, unit type, hp, queue length, carried raw amount)
    unit_list: &'static [UnitFacts<'static>],
    /// Units inside buildings, `(building, unit)`.
    inside: &'static [(u32, u32)],
    /// Shots waiting or in the air.
    shots: usize,
}

type UnitFacts<'a> = (u32, Option<u8>, &'a str, u32, usize, Option<i64>);

/// One row per fixture. An unknown format panics so a new fixture needs a row.
fn facts(n: u32) -> Facts {
    match n {
        1 => FACTS_1,
        2 => FACTS_2,
        3 => FACTS_3,
        4 => FACTS_4,
        5 => FACTS_5,
        6 => FACTS_6,
        7 => FACTS_6,
        8 => FACTS_6,
        9 => FACTS_6,
        10 => FACTS_6,
        11 => FACTS_6,
        12 => FACTS_6,
        13 => FACTS_6,
        14 => FACTS_6,
        15 => FACTS_6,
        16 => FACTS_16,
        17 => FACTS_16,
        18 => FACTS_16,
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
    players: 1,
    map: (24, 24),
    unit_list: &[
        (0, Some(0), "town_center", 2400, 1, None),
        (1, Some(0), "villager", 40, 0, Some(642331)),
        (2, Some(0), "villager", 40, 0, Some(655360)),
        (3, Some(0), "villager", 40, 0, Some(642331)),
        (4, None, "tree", 20, 0, None),
        (5, None, "tree", 20, 0, None),
        (6, None, "tree", 20, 0, None),
    ],
    inside: &[],
    shots: 0,
};

/// Format 2: the same game with one villager inside the town centre.
const FACTS_2: Facts = Facts {
    tick: 595,
    units: 6,
    stockpile0: [100, 100, 50, 100],
    researched0: &["loom"],
    has_path: true,
    has_queue: true,
    has_carry: true,
    players: 1,
    map: (24, 24),
    unit_list: &[
        (0, Some(0), "town_center", 2400, 1, None),
        (1, Some(0), "villager", 40, 0, Some(642331)),
        (2, Some(0), "villager", 40, 0, Some(655360)),
        (4, None, "tree", 20, 0, None),
        (5, None, "tree", 20, 0, None),
        (6, None, "tree", 20, 0, None),
    ],
    inside: &[(0, 3)],
    shots: 0,
};

/// Format 3: the same game; units now carry a decay timer, none decaying here.
const FACTS_3: Facts = FACTS_2;

/// Format 4: the same game with an arrow waiting to leave and one in the air.
const FACTS_4: Facts = Facts {
    shots: 2,
    ..FACTS_2
};

/// Format 5: the same game, and the rules it is played by are written down.
const FACTS_5: Facts = FACTS_4;

/// Format 6: the same game; units now carry a monk's faith and healing, and
/// tasks include converting and healing, none of which this game has.
const FACTS_6: Facts = FACTS_5;

/// Format 16: melee swings, none here; written a tick sooner into the game.
const FACTS_16: Facts = Facts {
    tick: 594,
    unit_list: &[
        (0, Some(0), "town_center", 2400, 1, None),
        (1, Some(0), "villager", 40, 0, Some(607852)),
        (2, Some(0), "villager", 40, 0, Some(655360)),
        (4, None, "tree", 20, 0, None),
        (5, None, "tree", 20, 0, None),
        (6, None, "tree", 20, 0, None),
    ],
    ..FACTS_6
};

/// Parses `format-N.save.ron` with N a plain number without leading zeros.
fn parse_fixture_name(name: &str) -> Result<u32, String> {
    let digits = name
        .strip_prefix("format-")
        .and_then(|r| r.strip_suffix(".save.ron"))
        .ok_or_else(|| format!("unexpected file in tests/saves: {name}"))?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || digits.starts_with('0') {
        return Err(format!("unexpected file in tests/saves: {name}"));
    }
    digits
        .parse()
        .map_err(|_| format!("unexpected file in tests/saves: {name}"))
}

fn fixture_numbers() -> Vec<u32> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(saves_dir()).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        found.push(parse_fixture_name(&name).unwrap_or_else(|e| panic!("{e}")));
    }
    found.sort();
    found
}

#[test]
fn fixture_names_are_strict() {
    assert_eq!(parse_fixture_name("format-3.save.ron"), Ok(3));
    for bad in [
        "notes.txt",
        "format-1.save.ron.bak",
        "format-2.ron",
        "format-01.save.ron",
        "format-x.save.ron",
        "format-0.save.ron",
    ] {
        assert!(parse_fixture_name(bad).is_err(), "{bad}");
    }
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
        if n == SAVE_FORMAT {
            // The current schema must write its own fixture byte for byte.
            // Serde reads a missing optional field as None and ignores unknown
            // fields, so without this a changed schema could pass unnoticed.
            // `trim_end` only forgives a trailing newline an editor may add.
            assert_eq!(
                to_text(&file).unwrap().trim_end(),
                text.trim_end(),
                "the current schema no longer writes fixture format-{n} byte for byte, so the save format changed: follow CLAUDE.md, Savegames"
            );
        }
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
            f.has_path,
            "format-{n} path"
        );
        assert_eq!(
            file.sim.units.iter().any(|u| !u.queue.is_empty()),
            f.has_queue,
            "format-{n} queue"
        );
        assert_eq!(
            file.sim.units.iter().any(|u| u.carrying.is_some()),
            f.has_carry,
            "format-{n} carry"
        );
        assert_eq!(file.sim.players.len(), f.players, "format-{n} players");
        assert_eq!(
            (file.sim.map.width, file.sim.map.height),
            f.map,
            "format-{n} map"
        );
        let got: Vec<UnitFacts<'_>> = file
            .sim
            .units
            .iter()
            .map(|u| {
                (
                    u.id,
                    u.owner,
                    u.unit_type.as_str(),
                    u.hp,
                    u.queue.len(),
                    u.carrying.map(|c| c.1),
                )
            })
            .collect();
        assert_eq!(got, f.unit_list, "format-{n} unit facts");
        let inside: Vec<(u32, u32)> = file
            .sim
            .units
            .iter()
            .flat_map(|b| b.garrisoned.iter().map(move |g| (b.id, g.id)))
            .collect();
        assert_eq!(inside, f.inside, "format-{n} garrisons");
        assert_eq!(file.sim.shots.len(), f.shots, "format-{n} shots");
        assert_eq!(
            file.ruleset, "de",
            "format-{n}: every save is a Definitive Edition game, the sandbox's or made before there were rulesets"
        );
        assert_eq!(
            peek(&text).unwrap().ruleset,
            file.ruleset,
            "format-{n} header"
        );

        let mut sim = Sim::from_save(data.clone(), &file.sim).unwrap();
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
    }
}

#[test]
fn a_format_1_save_is_migrated_to_the_current_format() {
    let text = std::fs::read_to_string(fixture_path(1)).unwrap();
    let file = from_text(&text).unwrap();
    assert_eq!(
        file.format, SAVE_FORMAT,
        "the migrated save is a current one"
    );
    assert!(
        file.sim.units.iter().all(|u| u.garrisoned.is_empty()),
        "nothing was ever inside a building"
    );
    assert_eq!(file.sim.units.len(), FACTS_1.units, "no unit was lost");
}

#[test]
fn a_format_2_save_is_migrated_to_the_current_format() {
    let text = std::fs::read_to_string(fixture_path(2)).unwrap();
    let file = from_text(&text).unwrap();
    assert_eq!(file.format, SAVE_FORMAT);
    assert!(
        file.sim.units.iter().all(|u| u.decay.is_none()),
        "nothing was ever decaying"
    );
    assert_eq!(file.sim.units.len(), FACTS_2.units, "no unit was lost");
    assert_eq!(
        file.sim.units[0].garrisoned.len(),
        1,
        "the garrison survives the migration"
    );
}

#[test]
fn a_format_3_save_is_migrated_to_the_current_format() {
    let text = std::fs::read_to_string(fixture_path(3)).unwrap();
    let file = from_text(&text).unwrap();
    assert_eq!(file.format, SAVE_FORMAT);
    assert!(file.sim.shots.is_empty(), "no arrow was ever in the air");
    assert_eq!(file.sim.units.len(), FACTS_3.units, "no unit was lost");
}

#[test]
fn a_format_4_save_is_migrated_and_is_a_definitive_edition_game() {
    let text = std::fs::read_to_string(fixture_path(4)).unwrap();
    assert!(!text.contains("ruleset"), "format 4 knew no rulesets");
    assert_eq!(
        peek(&text).unwrap().ruleset,
        "de",
        "the header of an old save says it is DE's"
    );
    let file = from_text(&text).unwrap();
    assert_eq!(file.format, SAVE_FORMAT);
    assert_eq!(file.ruleset, "de");
    assert_eq!(file.sim.shots.len(), FACTS_4.shots, "the arrows survive");
    assert_eq!(file.sim.units.len(), FACTS_4.units, "no unit was lost");
}

#[test]
fn a_format_5_save_is_migrated_without_faith_or_healing() {
    let text = std::fs::read_to_string(fixture_path(5)).unwrap();
    assert!(!text.contains("faith"), "format 5 knew no faith");
    let file = from_text(&text).unwrap();
    assert_eq!(file.format, SAVE_FORMAT);
    assert_eq!(file.ruleset, "de", "the ruleset it was saved with is kept");
    assert!(
        file.sim
            .units
            .iter()
            .all(|u| u.faith == 0 && u.heal_progress == 0),
        "no monk had any"
    );
    assert_eq!(file.sim.units.len(), FACTS_5.units, "no unit was lost");
    assert_eq!(file.sim.shots.len(), FACTS_5.shots, "the arrows survive");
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
                // One villager goes inside the town centre, so that the
                // fixture holds a garrison.
                let mut save = sim.to_save();
                let at = save
                    .units
                    .iter()
                    .position(|u| u.id == 3)
                    .expect("villager 3");
                let villager = save.units.remove(at);
                save.units[0].garrisoned.push(villager);
                // An archer's arrow waits to leave and another flies.
                let arrow = |phase| ShotSave {
                    shooter: 1,
                    target: 2,
                    owner: Some(0),
                    unit_type: "archer".into(),
                    hunting: false,
                    extra: false,
                    missed: false,
                    phase,
                };
                let at = sim.tick();
                save.shots = vec![
                    arrow(ShotPhaseSave::Waiting { launch_at: at + 5 }),
                    arrow(ShotPhaseSave::Flying {
                        from: [5 << 16, 5 << 16],
                        aim: [9 << 16, 5 << 16],
                        launched: at - 3,
                        arrives: at + 9,
                    }),
                ];
                // The computer plays the first player.
                save.players[0].computer = Some((Difficulty::Hardest, Some(at + 100)));
                let state = Sim::from_save(data.clone(), &save).unwrap().checksum();
                let file = SaveFile {
                    format: SAVE_FORMAT,
                    version: "0.1.0".into(),
                    name: "fixture".into(),
                    saved_at: 0,
                    tick: sim.tick(),
                    ruleset: data.ruleset.id().into(),
                    data: data.checksum(),
                    state,
                    sim: save,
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
