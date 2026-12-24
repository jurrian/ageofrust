//! Named save slots: one `<name>.save.ron` file per slot in the saves folder.

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use oar_data::{GameData, UnitTypeId};
use oar_sim::save::{self, ClientSave, Compat, Header, SAVE_FORMAT, SaveError, SaveFile};
use oar_sim::{PlayerId, Sim, StartUnit, UnitId};

use crate::fog::Fog;
use crate::net::Net;
use crate::{FEEDBACK_TIME, Game};

/// Captures `game` for a save slot. Network games and benchmark runs cannot
/// be saved.
pub fn capture(
    game: &Game,
    camera: [f32; 3],
    name: &str,
    saved_at: u64,
) -> Result<SaveFile, String> {
    // A network game is saved the same way: every player has the same state.
    if !matches!(game.net, Net::Offline | Net::Playing(_)) {
        return Err("A game can be saved once it has started.".to_string());
    }
    if game.script {
        return Err("A benchmark run cannot be saved.".to_string());
    }
    let start_units = u32::try_from(game.setup.units.len())
        .map_err(|_| "The game has too many starting units to save.".to_string())?;
    Ok(SaveFile {
        format: SAVE_FORMAT,
        version: crate::version::full(),
        name: name.to_string(),
        saved_at,
        tick: game.sim.tick(),
        ruleset: game.data.ruleset.id().to_string(),
        data: game.data.checksum(),
        state: game.sim.checksum(),
        sim: game.sim.to_save(),
        client: ClientSave {
            player: game.player.0,
            ai: game.ai.iter().map(|p| p.0).collect(),
            start_units,
            fog: game.fog.to_save(),
            camera,
            selected: game.selected.iter().map(|id| id.0).collect(),
        },
    })
}

/// The message for a save that cannot be restored, with the version that made it.
pub fn describe_load_error(error: &SaveError, saved_version: &str) -> String {
    match error {
        SaveError::UnknownName { kind, name } => format!(
            "this save uses the {kind} `{name}`, which this version does not have (saved in version {saved_version})"
        ),
        SaveError::WrongRuleset { saved, running } => {
            let title = |id: &str| {
                oar_data::Ruleset::parse(id)
                    .map_or_else(|| id.to_string(), |r| r.title().to_string())
            };
            format!(
                "this save was made under the rules of {}, and this game is playing {}; start the game with `--ruleset {saved}` to load it (saved in version {saved_version})",
                title(saved),
                title(running)
            )
        }
        other => format!("{other} (saved in version {saved_version})"),
    }
}

/// Most starting units a save may claim, checked before anything is allocated.
const MAX_START_UNITS: u32 = 100_000;

/// Builds the game a save continues: on the same map, with the fog and
/// selection as saved. It starts paused (the in-game menu is open), unless
/// `stop_at` is given (`--exit-at`): then it runs unpaused until that tick, so
/// scripted continue-and-save runs work. Its `setup` is rebuilt from the save,
/// with placeholder start units so that code counting them still works.
///
/// Not saved: orders waiting in `Game.pending` and the building being placed
/// (`placing`); a loaded game starts without them.
pub fn loaded_game(
    data: Arc<GameData>,
    file: &SaveFile,
    stop_at: Option<u64>,
    feedback: Option<String>,
) -> Result<Game, SaveError> {
    // A save is played by the rules it was made under, never by another's:
    // it would load by names and then run on other numbers.
    if file.ruleset != data.ruleset.id() {
        return Err(SaveError::WrongRuleset {
            saved: file.ruleset.clone(),
            running: data.ruleset.id().to_string(),
        });
    }
    let sim = Sim::from_save(data.clone(), &file.sim)?;
    let client = &file.client;
    if client.start_units > MAX_START_UNITS {
        return Err(SaveError::Invalid(format!(
            "{} starting units are more than the limit of {MAX_START_UNITS}",
            client.start_units
        )));
    }
    let player = PlayerId(client.player);
    let players = u8::try_from(file.sim.players.len())
        .map_err(|_| SaveError::Invalid("too many players".to_string()))?;
    if player.0 >= players {
        return Err(SaveError::Invalid(format!(
            "the local player {} is not one of the {players} players",
            player.0
        )));
    }
    let mut seen_ai = BTreeSet::new();
    for &id in &client.ai {
        if id >= players {
            return Err(SaveError::Invalid(format!(
                "the computer player {id} is not one of the {players} players"
            )));
        }
        if id == client.player {
            return Err(SaveError::Invalid(format!(
                "the computer would play for the local player {id}"
            )));
        }
        if !seen_ai.insert(id) {
            return Err(SaveError::Invalid(format!(
                "the computer player {id} is listed twice"
            )));
        }
    }
    let fog = Fog::from_save(&client.fog, sim.map().width(), sim.map().height())?;
    let placeholder = StartUnit {
        owner: None,
        unit_type: UnitTypeId(0),
        pos: oar_core::Phys2::default(),
    };
    let setup = oar_sim::GameSetup {
        seed: 0,
        players,
        resources: [0; 4],
        civs: (0..players).map(|i| sim.civ(PlayerId(i))).collect(),
        map: sim.map().clone(),
        units: vec![placeholder; client.start_units as usize],
    };
    let selected: BTreeSet<UnitId> = client
        .selected
        .iter()
        .map(|&id| UnitId(id))
        .filter(|id| sim.unit(*id).is_some())
        .collect();
    Ok(Game {
        data,
        setup,
        player,
        net: Net::Offline,
        recenter: false,
        stop_at,
        fog,
        fog_tick: None,
        previous: crate::positions(&sim),
        sim,
        accumulator: Duration::ZERO,
        pending: Vec::new(),
        selected,
        inspected: None,
        action_page: 0,
        build_menu: None,
        focus: None,
        focus_after: None,
        placing: None,
        placing_line: None,
        feedback: feedback.map(|m| (m, FEEDBACK_TIME)),
        menu_open: stop_at.is_none(),
        chat: crate::chat::Chat::default(),
        ai: client.ai.iter().map(|&p| PlayerId(p)).collect(),
        script: false,
    })
}

/// Registers everything the save options need: the `--save` writer, the
/// camera restore and the `--load` game. Fails with the message to print.
pub fn add(
    app: &mut App,
    options: &crate::net::Options,
    data: &Arc<GameData>,
) -> Result<(), String> {
    app.insert_resource(SaveAtExit {
        name: options.save.clone(),
        dir: saves_dir(),
        failed: false,
    })
    .add_systems(
        OnEnter(crate::AppState::Playing),
        restore_camera.after(crate::start_game),
    );
    if let Some(slot) = &options.load {
        let dir = saves_dir();
        let pending = prepare_load(dir.as_deref(), slot, data, options.exit_at)?;
        app.insert_resource(pending);
    }
    Ok(())
}

/// A game restored from `--load`, waiting for the game to start.
#[derive(Resource)]
pub struct PendingLoad {
    game: Option<Game>,
    camera: Option<[f32; 3]>,
}

impl PendingLoad {
    /// The restored game, once.
    pub fn take_game(&mut self) -> Option<Game> {
        self.game.take()
    }
}

/// Reads the slot `name` and restores its game. The error is the message to
/// show the player.
pub fn prepare_load(
    dir: Option<&Path>,
    name: &str,
    data: &Arc<GameData>,
    stop_at: Option<u64>,
) -> Result<PendingLoad, String> {
    let dir = dir.ok_or("There is no saves folder on this system.")?;
    let (file, compat) = load_slot(dir, name, &crate::version::full())
        .map_err(|e| format!("could not load the save \"{name}\": {e}"))?;
    let feedback = match compat {
        Compat::Warn { saved, running } => {
            let message = format!(
                "This save was made by the newer version {saved}; version {running} may lose some of it."
            );
            warn!("{message}");
            Some(message)
        }
        _ => None,
    };
    if let Some(stop) = stop_at
        && stop <= file.tick
    {
        return Err(format!(
            "--exit-at {stop} is not after tick {} of the save \"{name}\"",
            file.tick
        ));
    }
    let game = loaded_game(data.clone(), &file, stop_at, feedback).map_err(|e| {
        format!(
            "could not load the save \"{name}\": {}",
            describe_load_error(&e, &file.version)
        )
    })?;
    Ok(PendingLoad {
        game: Some(game),
        camera: Some(file.client.camera),
    })
}

/// Moves the camera to the saved place when a loaded game starts.
pub fn restore_camera(
    pending: Option<ResMut<PendingLoad>>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<Camera2d>>,
) {
    let Some(camera_saved) = pending.and_then(|mut p| p.camera.take()) else {
        return;
    };
    let Some((mut transform, mut projection)) = cameras.iter_mut().next() else {
        return;
    };
    transform.translation.x = camera_saved[0];
    transform.translation.y = camera_saved[1];
    if let Projection::Orthographic(ortho) = &mut *projection {
        ortho.scale = camera_saved[2];
    }
}

/// `--save`: the slot to write when the `--exit-at` tick is reached.
#[derive(Resource)]
pub struct SaveAtExit {
    pub name: Option<String>,
    pub dir: Option<PathBuf>,
    /// Whether writing the save failed.
    pub failed: bool,
}

/// The camera as a save keeps it: x, y and zoom.
pub fn camera_of(transform: &Transform, projection: &Projection) -> [f32; 3] {
    let zoom = match projection {
        Projection::Orthographic(o) => o.scale,
        _ => 1.0,
    };
    [transform.translation.x, transform.translation.y, zoom]
}

impl SaveAtExit {
    /// Writes the save, if one was asked for; failures are logged.
    pub fn write(&mut self, game: &Game, camera: [f32; 3]) {
        let Some(name) = &self.name else { return };
        let saved_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let result = capture(game, camera, name, saved_at).and_then(|file| {
            let dir = self.dir.as_deref().ok_or("There is no saves folder.")?;
            save_slot(dir, &file)
        });
        match result {
            Ok(()) => info!("saved the game to slot {name:?}"),
            Err(e) => {
                error!("could not save the game to slot {name:?}: {e}");
                self.failed = true;
            }
        }
    }
}

/// Largest save file that is read, so a huge file cannot exhaust memory.
const MAX_SAVE_BYTES: u64 = 256 * 1024 * 1024;

/// Reads a save file, refusing one larger than `cap` bytes.
fn read_capped(path: &Path, cap: u64) -> Result<String, std::io::Error> {
    let len = fs::metadata(path)?.len();
    if len > cap {
        return Err(std::io::Error::other(format!(
            "the file is {len} bytes, more than the limit of {cap}"
        )));
    }
    fs::read_to_string(path)
}

const EXTENSION: &str = ".save.ron";
const MAX_STEM: usize = 60;

/// The `saves` folder next to the settings file.
pub fn saves_dir() -> Option<PathBuf> {
    Some(crate::settings::settings_path()?.parent()?.join("saves"))
}

fn is_reserved(stem: &str) -> bool {
    let s = stem.trim().to_lowercase();
    matches!(s.as_str(), "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"]
            .iter()
            .any(|p| matches!(s.strip_prefix(p), Some(d) if d.len() == 1 && matches!(d.as_bytes()[0], b'1'..=b'9')))
}

/// The file name for a slot name. Two names with the same result are the same
/// slot. The result never contains a path separator.
pub fn slot_file_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("The save name is empty.".to_string());
    }
    let mut stem = String::new();
    let mut last_space = false;
    for c in name.chars() {
        if c == ' ' {
            if !last_space {
                stem.push(' ');
            }
            last_space = true;
            continue;
        }
        last_space = false;
        if c.is_alphanumeric() || c == '-' || c == '_' {
            stem.push(c);
        } else {
            stem.push('_');
        }
    }
    let stem: String = stem.to_lowercase().chars().take(MAX_STEM).collect();
    let stem = stem.trim_end_matches(['.', ' ']).to_string();
    if stem.is_empty() {
        return Err("The save name has no usable characters.".to_string());
    }
    let before_dot = name.split('.').next().unwrap_or("");
    let stem = if is_reserved(&stem) || is_reserved(before_dot) {
        format!("_{stem}")
    } else {
        stem
    };
    Ok(format!("{stem}{EXTENSION}"))
}

/// One entry of the save list.
#[derive(Clone, Debug)]
pub struct SlotInfo {
    pub file: String,
    pub header: Result<Header, String>,
    pub compat: Option<Compat>,
}

/// Every `*.save.ron` in the folder, newest first. Broken files are listed
/// with their error. A missing folder is an empty list.
pub fn list_slots(dir: &Path, running_version: &str) -> Vec<SlotInfo> {
    list_slots_capped(dir, running_version, MAX_SAVE_BYTES)
}

fn list_slots_capped(dir: &Path, running_version: &str, cap: u64) -> Vec<SlotInfo> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut slots: Vec<SlotInfo> = entries
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            if !file.ends_with(EXTENSION) || !e.path().is_file() {
                return None;
            }
            let header = read_capped(&e.path(), cap)
                .map_err(|err| format!("The save file could not be read: {err}"))
                .and_then(|text| save::peek(&text).map_err(|err| err.to_string()));
            let compat = header
                .as_ref()
                .ok()
                .map(|h| save::check(h.format, &h.version, running_version));
            Some(SlotInfo {
                file,
                header,
                compat,
            })
        })
        .collect();
    let key = |s: &SlotInfo| s.header.as_ref().map_or(0, |h| h.saved_at);
    slots.sort_by(|a, b| key(b).cmp(&key(a)).then_with(|| a.file.cmp(&b.file)));
    slots
}

/// Writes a save to its slot: a temporary file in the same folder, then a
/// rename over the slot, so a failed write keeps the old save.
pub fn save_slot(dir: &Path, file: &SaveFile) -> Result<(), String> {
    let slot = slot_file_name(&file.name)?;
    let text = save::to_text(file).map_err(|e| e.to_string())?;
    fs::create_dir_all(dir).map_err(|e| format!("Could not create the saves folder: {e}"))?;
    let target = dir.join(&slot);
    let tmp = dir.join(format!("{slot}.tmp"));
    if tmp.is_file() {
        fs::remove_file(&tmp)
            .map_err(|e| format!("Could not remove a stale temporary file: {e}"))?;
    }
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        });
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Could not write the save: {e}"));
    }
    fs::rename(&tmp, &target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Could not replace the save: {e}")
    })
}

/// Loads a slot. Refuses saves of another major version and of newer formats;
/// a newer minor version loads and is returned as `Compat::Warn`.
pub fn load_slot(
    dir: &Path,
    name: &str,
    running_version: &str,
) -> Result<(SaveFile, Compat), String> {
    load_slot_capped(dir, name, running_version, MAX_SAVE_BYTES)
}

fn load_slot_capped(
    dir: &Path,
    name: &str,
    running_version: &str,
    cap: u64,
) -> Result<(SaveFile, Compat), String> {
    let path = dir.join(slot_file_name(name)?);
    let text = read_capped(&path, cap).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "there is no such save".to_string()
        } else {
            format!("The save file could not be read: {e}")
        }
    })?;
    let header = save::peek(&text).map_err(|e| e.to_string())?;
    let compat = save::check(header.format, &header.version, running_version);
    match &compat {
        Compat::Incompatible { saved, running } => Err(format!(
            "This save was made by version {saved} and cannot be loaded by version {running}: \
             a different major version may break saves."
        )),
        Compat::TooNew { format } => Err(format!(
            "This save uses format {format}, which is newer than this game understands. \
             Please update the game. (saved in version {})",
            header.version
        )),
        _ => Ok((save::from_text(&text).map_err(|e| e.to_string())?, compat)),
    }
}

/// Deletes one slot.
#[allow(
    dead_code,
    reason = "the save menu of the interface branch lists and deletes slots"
)]
pub fn delete_slot(dir: &Path, name: &str) -> Result<(), String> {
    fs::remove_file(dir.join(slot_file_name(name)?))
        .map_err(|e| format!("Could not delete the save: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use oar_core::Checksum;
    use oar_sim::save::{ClientSave, FogSave, MapSave, SAVE_FORMAT, SimSave};
    use std::sync::atomic::{AtomicU32, Ordering};

    fn game() -> Game {
        use crate::fog::Fog;
        use oar_data::{CivId, GameData, TerrainId, UnitTypeId};
        use oar_sim::{GameSetup, Map, PlayerId, Sim, StartUnit};
        use std::collections::BTreeSet;
        use std::sync::Arc;
        use std::time::Duration;

        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        let units = (0..3)
            .map(|i| StartUnit {
                owner: Some(PlayerId(0)),
                unit_type: UnitTypeId(0),
                pos: oar_core::Tile::new(5 + i, 5).center(),
            })
            .collect();
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [0; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(20, 20, TerrainId(0)),
            units,
        };
        let sim = Sim::new(data.clone(), &setup).unwrap();
        let mut fog = Fog::new(20, 20);
        fog.update(&sim, PlayerId(0));
        Game {
            data,
            setup,
            player: PlayerId(0),
            net: Net::Offline,
            recenter: true,
            stop_at: None,
            fog,
            fog_tick: None,
            previous: crate::positions(&sim),
            sim,
            accumulator: Duration::ZERO,
            pending: Vec::new(),
            selected: BTreeSet::new(),
            inspected: None,
            action_page: 0,
            build_menu: None,
            focus: None,
            focus_after: None,
            placing: None,
            placing_line: None,
            feedback: None,
            menu_open: false,
            chat: crate::chat::Chat::default(),
            ai: vec![PlayerId(1)],
            script: false,
        }
    }

    #[test]
    fn capture_refuses_online_and_script_games() {
        let mut g = game();
        g.net = Net::Ended("gone".into());
        assert!(capture(&g, [0.0; 3], "x", 1).is_err());
        let mut g = game();
        g.script = true;
        assert!(capture(&g, [0.0; 3], "x", 1).is_err());
    }

    #[test]
    fn capture_then_restore_keeps_the_simulation() {
        let mut g = game();
        g.selected.insert(oar_sim::UnitId(2));
        g.selected.insert(oar_sim::UnitId(0));
        let file = capture(&g, [1.0, 2.0, 3.0], "slot", 99).unwrap();
        assert_eq!(file.client.selected, vec![0, 2]);
        assert_eq!(file.client.player, 0);
        assert_eq!(file.client.ai, vec![1]);
        assert_eq!(file.client.start_units, 3);
        let text = save::to_text(&file).unwrap();
        let back = save::from_text(&text).unwrap();
        assert_eq!(back, file);
        let sim = oar_sim::Sim::from_save(g.data.clone(), &back.sim).unwrap();
        assert_eq!(sim.checksum(), g.sim.checksum());
        assert_eq!(back.state, g.sim.checksum());
    }

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Dir {
            let n = COUNTER.fetch_add(1, Ordering::SeqCst);
            let p = std::env::temp_dir().join(format!("oar-saves-test-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            Dir(p.join("saves"))
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    fn save_file(name: &str, version: &str, saved_at: u64) -> SaveFile {
        SaveFile {
            format: SAVE_FORMAT,
            version: version.to_string(),
            name: name.to_string(),
            saved_at,
            tick: 7,
            ruleset: "de".to_string(),
            data: Checksum(1),
            state: Checksum(2),
            sim: SimSave {
                tick: 7,
                rng: [1, 2, 3, 4],
                next_id: 1,
                defeated: vec![false],
                stockpiles: vec![[0; 4]],
                players: vec![],
                map: MapSave {
                    width: 0,
                    height: 0,
                    terrains: vec![],
                    tiles: vec![],
                },
                units: vec![],
                shots: vec![],
            },
            client: ClientSave {
                player: 0,
                ai: vec![],
                start_units: 0,
                fog: FogSave {
                    width: 0,
                    height: 0,
                    explored: String::new(),
                    seen: vec![],
                },
                camera: [0.0, 0.0, 1.0],
                selected: vec![],
            },
        }
    }

    #[test]
    fn file_names() {
        assert_eq!(slot_file_name("My game").unwrap(), "my game.save.ron");
        for bad in ["../x", "a/b", "C:\\x", "..\\..\\y", "/etc/passwd"] {
            let dir = Path::new("/base/saves");
            let f = slot_file_name(bad).unwrap();
            assert!(!f.contains(['/', '\\', ':']), "{f}");
            assert_eq!(dir.join(&f).parent().unwrap(), dir, "{bad}");
        }
        for r in ["CON", "nul.txt", "COM1", "lpt9", "Aux"] {
            assert!(slot_file_name(r).unwrap().starts_with('_'), "{r}");
        }
        assert!(!slot_file_name("com10").unwrap().starts_with('_'));
        assert!(!slot_file_name("Game.").unwrap().contains(".."));
        assert!(
            !slot_file_name("Game.")
                .unwrap()
                .trim_end_matches(EXTENSION)
                .ends_with('.')
        );
        for n in ["ÄÖ", "🙂"] {
            let f = slot_file_name(n).unwrap();
            assert!(f.ends_with(EXTENSION) && f.len() > EXTENSION.len());
        }
        assert_eq!(slot_file_name("ÄÖ").unwrap(), "äö.save.ron");
        let long = slot_file_name(&"x".repeat(500)).unwrap();
        assert!(long.len() - EXTENSION.len() <= 60);
        assert_eq!(slot_file_name("A").unwrap(), slot_file_name("a").unwrap());
        assert_eq!(slot_file_name("a  b").unwrap(), "a b.save.ron");
        assert!(slot_file_name("").is_err());
        assert!(slot_file_name("   ").is_err());
    }

    #[test]
    fn save_then_load_round_trips() {
        let d = Dir::new();
        let f = save_file("One", "0.1.0", 10);
        save_slot(&d.0, &f).unwrap();
        let (loaded, compat) = load_slot(&d.0, "one", "0.1.0+5.abc").unwrap();
        assert_eq!(loaded, f);
        assert_eq!(compat, Compat::Fine);
    }

    #[test]
    fn overwrite_replaces_the_slot() {
        let d = Dir::new();
        save_slot(&d.0, &save_file("One", "0.1.0", 10)).unwrap();
        save_slot(&d.0, &save_file("ONE", "0.1.0", 20)).unwrap();
        let list = list_slots(&d.0, "0.1.0");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].header.as_ref().unwrap().saved_at, 20);
    }

    #[test]
    fn a_failed_write_keeps_the_old_save() {
        let d = Dir::new();
        save_slot(&d.0, &save_file("One", "0.1.0", 10)).unwrap();
        let slot = d.0.join("one.save.ron");
        let old = fs::read_to_string(&slot).unwrap();
        fs::create_dir(d.0.join("one.save.ron.tmp")).unwrap();
        assert!(save_slot(&d.0, &save_file("One", "0.1.0", 99)).is_err());
        assert_eq!(fs::read_to_string(&slot).unwrap(), old);
    }

    #[test]
    fn a_stale_tmp_file_is_replaced() {
        let d = Dir::new();
        fs::create_dir_all(&d.0).unwrap();
        fs::write(d.0.join("one.save.ron.tmp"), "junk").unwrap();
        save_slot(&d.0, &save_file("One", "0.1.0", 10)).unwrap();
        assert!(!d.0.join("one.save.ron.tmp").exists());
    }

    #[test]
    fn list_is_newest_first_and_includes_broken_files() {
        let d = Dir::new();
        save_slot(&d.0, &save_file("old", "0.1.0", 1)).unwrap();
        save_slot(&d.0, &save_file("new", "0.1.0", 3)).unwrap();
        save_slot(&d.0, &save_file("mid", "0.1.0", 2)).unwrap();
        fs::write(d.0.join("broken.save.ron"), "garbage").unwrap();
        fs::write(d.0.join("x.save.ron.tmp"), "half").unwrap();
        let list = list_slots(&d.0, "0.1.0");
        let files: Vec<_> = list.iter().map(|s| s.file.as_str()).collect();
        assert_eq!(
            files,
            [
                "new.save.ron",
                "mid.save.ron",
                "old.save.ron",
                "broken.save.ron"
            ]
        );
        assert!(list[3].header.is_err() && list[3].compat.is_none());
        assert_eq!(list[0].compat, Some(Compat::Fine));
    }

    #[test]
    fn load_refuses_another_major_and_names_both_versions() {
        let d = Dir::new();
        save_slot(&d.0, &save_file("One", "2.0.0", 1)).unwrap();
        let e = load_slot(&d.0, "One", "1.0.0+3.abc").unwrap_err();
        assert!(e.contains("2.0.0") && e.contains("1.0.0"), "{e}");
    }

    #[test]
    fn load_refuses_a_newer_format() {
        let d = Dir::new();
        let mut f = save_file("One", "0.1.0", 1);
        f.format = SAVE_FORMAT + 1;
        save_slot(&d.0, &f).unwrap();
        assert!(
            load_slot(&d.0, "One", "0.1.0")
                .unwrap_err()
                .contains("update")
        );
    }

    #[test]
    fn load_warns_for_a_newer_minor() {
        let d = Dir::new();
        save_slot(&d.0, &save_file("One", "0.2.0", 1)).unwrap();
        let (_, compat) = load_slot(&d.0, "One", "0.1.0").unwrap();
        assert!(matches!(compat, Compat::Warn { .. }));
    }

    #[test]
    fn a_missing_folder_lists_nothing() {
        let d = Dir::new();
        assert!(list_slots(&d.0, "0.1.0").is_empty());
        assert!(load_slot(&d.0, "nope", "0.1.0").is_err());
    }

    #[test]
    fn delete_removes_only_that_slot() {
        let d = Dir::new();
        save_slot(&d.0, &save_file("a", "0.1.0", 1)).unwrap();
        save_slot(&d.0, &save_file("b", "0.1.0", 2)).unwrap();
        delete_slot(&d.0, "A").unwrap();
        let list = list_slots(&d.0, "0.1.0");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].file, "b.save.ron");
        assert!(delete_slot(&d.0, "a").is_err());
    }

    #[test]
    fn an_unknown_name_is_reported_with_its_name_and_the_saved_version() {
        let e = SaveError::UnknownName {
            kind: "unit type",
            name: "x".into(),
        };
        assert_eq!(
            describe_load_error(&e, "0.1.0"),
            "this save uses the unit type `x`, which this version does not have (saved in version 0.1.0)"
        );
        let other = describe_load_error(&SaveError::Invalid("bad".into()), "0.2.1");
        assert!(other.contains("bad") && other.ends_with("(saved in version 0.2.1)"));
    }

    #[test]
    fn a_save_is_not_loaded_under_the_rules_of_another_game() {
        let g = game();
        let mut file = capture(&g, [0.0; 3], "x", 1).unwrap();
        assert_eq!(file.ruleset, "de", "the sandbox is a DE game");
        assert!(loaded_game(g.data.clone(), &file, None, None).is_ok());
        file.ruleset = "aok".into();
        let e = loaded_game(g.data.clone(), &file, None, None)
            .err()
            .unwrap();
        assert_eq!(
            e,
            SaveError::WrongRuleset {
                saved: "aok".into(),
                running: "de".into()
            }
        );
        let said = describe_load_error(&e, "0.20.0");
        assert!(
            said.contains("The Age of Kings")
                && said.contains("Definitive Edition")
                && said.contains("--ruleset aok"),
            "{said}"
        );
    }

    #[test]
    fn a_huge_start_unit_count_is_refused_before_allocating() {
        let g = game();
        let mut file = capture(&g, [0.0; 3], "x", 1).unwrap();
        file.client.start_units = 4_000_000_000;
        assert!(matches!(
            loaded_game(g.data.clone(), &file, None, None),
            Err(SaveError::Invalid(_))
        ));
        file.client.start_units = MAX_START_UNITS;
        assert!(loaded_game(g.data.clone(), &file, None, None).is_ok());
    }

    #[test]
    fn load_failures_name_the_slot() {
        let d = Dir::new();
        let data = game().data;
        let missing = prepare_load(Some(&d.0), "Nope", &data, None).err().unwrap();
        assert_eq!(
            missing,
            "could not load the save \"Nope\": there is no such save"
        );
        fs::create_dir_all(&d.0).unwrap();
        fs::write(d.0.join(slot_file_name("Bad").unwrap()), "garbage").unwrap();
        let bad = prepare_load(Some(&d.0), "Bad", &data, None).err().unwrap();
        assert!(
            bad.starts_with("could not load the save \"Bad\": "),
            "{bad}"
        );
        assert!(!bad.contains("os error"));
    }

    #[test]
    fn a_too_new_format_names_the_saved_version() {
        let d = Dir::new();
        let mut f = save_file("One", "0.1.0", 1);
        f.format = SAVE_FORMAT + 1;
        save_slot(&d.0, &f).unwrap();
        assert_eq!(
            load_slot(&d.0, "One", "0.1.0").unwrap_err(),
            format!(
                "This save uses format {}, which is newer than this game understands. Please update the game. (saved in version 0.1.0)",
                SAVE_FORMAT + 1
            )
        );
    }

    fn invalid_ai(ai: Vec<u8>) -> bool {
        let g = game();
        let mut file = capture(&g, [0.0; 3], "x", 1).unwrap();
        file.client.ai = ai;
        matches!(
            loaded_game(g.data.clone(), &file, None, None),
            Err(SaveError::Invalid(_))
        )
    }

    #[test]
    fn the_ai_players_of_a_save_are_checked() {
        assert!(invalid_ai(vec![9]), "out of range");
        assert!(invalid_ai(vec![2]), "one past the last player");
        assert!(invalid_ai(vec![0]), "the local player");
        assert!(invalid_ai(vec![1, 1]), "duplicate");
        assert!(!invalid_ai(vec![1]));
        assert!(!invalid_ai(vec![]));
    }

    #[test]
    fn a_loaded_game_is_paused_unless_it_runs_to_an_exit_tick() {
        let g = game();
        let file = capture(&g, [0.0; 3], "x", 1).unwrap();
        let paused = loaded_game(g.data.clone(), &file, None, None).unwrap();
        assert!(paused.menu_open);
        let running = loaded_game(g.data.clone(), &file, Some(50), None).unwrap();
        assert!(!running.menu_open);
    }

    #[test]
    fn an_exit_tick_not_after_the_save_is_refused() {
        let d = Dir::new();
        let g = game();
        let mut file = capture(&g, [0.0; 3], "t", 1).unwrap();
        file.tick = 10;
        save_slot(&d.0, &file).unwrap();
        for stop in [0, 10] {
            let e = prepare_load(Some(&d.0), "t", &g.data, Some(stop))
                .err()
                .unwrap();
            assert!(e.contains(&stop.to_string()) && e.contains("10"), "{e}");
        }
        assert!(prepare_load(Some(&d.0), "t", &g.data, Some(11)).is_ok());
        assert!(prepare_load(Some(&d.0), "t", &g.data, None).is_ok());
    }

    #[test]
    fn a_file_over_the_size_cap_is_refused_and_listed_as_broken() {
        let d = Dir::new();
        save_slot(&d.0, &save_file("One", "0.1.0", 1)).unwrap();
        let size = fs::metadata(d.0.join("one.save.ron")).unwrap().len();
        assert!(load_slot_capped(&d.0, "One", "0.1.0", size).is_ok());
        let e = load_slot_capped(&d.0, "One", "0.1.0", size - 1).unwrap_err();
        assert!(e.contains("limit"), "{e}");
        let list = list_slots_capped(&d.0, "0.1.0", size - 1);
        assert!(list[0].header.as_ref().unwrap_err().contains("limit"));
        assert!(list_slots_capped(&d.0, "0.1.0", size)[0].header.is_ok());
    }
}
