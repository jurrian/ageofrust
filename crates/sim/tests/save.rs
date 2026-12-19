//! A save taken at any tick must continue exactly like the game it came from.

use std::sync::Arc;

use oar_data::GameData;
use oar_sim::replay::Replay;
use oar_sim::save::{ClientSave, FogSave, SaveFile, from_text, to_text};
use oar_sim::{Command, Sim, Tick};

fn data() -> Arc<GameData> {
    Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap())
}

/// Steps `sim` through ticks `from..to` with the commands recorded for them.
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

#[test]
fn golden_replays_continue_after_a_save() {
    let data = data();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/replays");
    let mut files = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let replay: Replay = ron::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        files += 1;
        for split in [1, replay.ticks / 3, replay.ticks / 2, replay.ticks - 1] {
            let name = format!("{} at tick {split}", path.display());
            let mut sim = Sim::new(data.clone(), &replay.setup).unwrap();
            run(&mut sim, &replay.commands, split);

            let file = SaveFile {
                format: oar_sim::save::SAVE_FORMAT,
                version: oar_sim::save::VERSION.into(),
                name: "golden".into(),
                saved_at: 0,
                tick: sim.tick(),
                ruleset: data.ruleset.id().into(),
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
            let file = from_text(&to_text(&file).unwrap()).unwrap();
            let mut back = Sim::from_save(data.clone(), &file.sim).unwrap();
            assert_eq!(back.checksum(), sim.checksum(), "{name}");

            for &(tick, checksum) in replay.checksums.iter().filter(|(t, _)| *t >= split) {
                run(&mut back, &replay.commands, tick);
                assert_eq!(back.checksum(), checksum, "{name}: tick {tick}");
            }
        }
    }
    assert!(files >= 5, "found {files} replays");
}
