//! What the game plays: converted AoE2 DE data with its sprites, or the
//! hand-written sandbox.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::prelude::Resource;
use oar_data::{DataError, GameData, Ruleset, SoundManifest, SpriteManifest};
use oar_sim::GameSetup;

use crate::net;

/// The hand-written sandbox data.
const SANDBOX: &str = include_str!("../../../assets/sandbox.ron");

/// Where the content came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Converted data in this folder.
    Converted(PathBuf),
    /// The sandbox, with the reason converted data was not used, if any.
    Sandbox(Option<String>),
}

/// Converted sprites: the sheets' folder and their manifest.
#[derive(Debug)]
pub struct Sprites {
    pub dir: PathBuf,
    pub manifest: SpriteManifest,
}

/// Converted sounds: their folder and their manifest.
#[derive(Debug)]
pub struct Sounds {
    pub dir: PathBuf,
    pub manifest: SoundManifest,
}

/// The data, sprites and sounds to play.
#[derive(Resource, Clone)]
pub struct Content {
    pub data: Arc<GameData>,
    pub sprites: Option<Arc<Sprites>>,
    pub sounds: Option<Arc<Sounds>>,
    /// DE's default hotkeys, when the converted data has them.
    pub hotkeys: Option<Arc<oar_data::hotkeys::Hotkeys>>,
    pub origin: Origin,
}

impl Content {
    /// How a game on this content starts: converted data on the random map
    /// script `map` (falling back to a generated start), the sandbox on its
    /// own map.
    pub fn setup(&self, map: &str, seed: u64) -> GameSetup {
        self.setup_for(map, seed, 2).unwrap_or_else(|e| {
            bevy::log::warn!("random map {map:?} not used: {e}");
            match &self.origin {
                Origin::Converted(_) => {
                    crate::start::setup(&self.data).expect("checked when loading")
                }
                Origin::Sandbox(_) => crate::sandbox::setup(&self.data),
            }
        })
    }

    /// The most players a lobby offers: DE's maps are for up to 8, the
    /// sandbox has its own two.
    pub fn max_players(&self) -> u8 {
        match &self.origin {
            Origin::Converted(_) => 8,
            Origin::Sandbox(_) => 2,
        }
    }

    /// The maps a host can choose from: the random map scripts that run in
    /// the game, where the converted data has them.
    pub fn maps(&self) -> Vec<String> {
        match &self.origin {
            Origin::Converted(dir) => {
                // Every converted script, named in lower case, as `--map`
                // does; Arabia, the default, comes first.
                let mut maps: Vec<String> = std::fs::read_dir(dir.join("maps"))
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|e| e == "rms"))
                    .filter_map(|p| Some(p.file_stem()?.to_string_lossy().to_lowercase()))
                    .collect();
                maps.sort_by_key(|m| (m != "arabia", m.clone()));
                maps
            }
            Origin::Sandbox(_) => Vec::new(),
        }
    }

    /// A start for `players` on the random map script `map`, or why there is
    /// none.
    pub fn setup_for(&self, map: &str, seed: u64, players: u8) -> Result<GameSetup, String> {
        match &self.origin {
            Origin::Converted(dir) => random_map(&dir.join("maps"), map, &self.data, seed, players),
            Origin::Sandbox(_) if players == 2 => Ok(crate::sandbox::setup(&self.data)),
            Origin::Sandbox(_) => Err("the sandbox is for two players".into()),
        }
    }

    /// A message for the start screen when converted data was wanted but not used.
    pub fn notice(&self) -> Option<String> {
        match &self.origin {
            Origin::Sandbox(Some(reason)) => Some(format!(
                "Playing the sandbox: {}. Convert AoE2 DE with: cargo run --release -p oar-convert -- convert",
                reason.trim_end_matches('.')
            )),
            _ => None,
        }
    }
}

/// A two-player start on the random map script `name` in `dir`.
pub fn random_map(
    dir: &std::path::Path,
    name: &str,
    data: &GameData,
    seed: u64,
    players: u8,
) -> Result<GameSetup, String> {
    let ids: oar_maps::MapIds = ron::from_str(
        &std::fs::read_to_string(dir.join("ids.ron")).map_err(|e| format!("no map ids: {e}"))?,
    )
    .map_err(|e| format!("bad map ids: {e}"))?;
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("no maps in {}: {e}", dir.display()))?;
    let file = entries
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_stem()
                .is_some_and(|s| s.to_string_lossy().to_lowercase() == name)
                && p.extension().is_some_and(|e| e == "rms")
        })
        .ok_or_else(|| format!("no map script {name:?}"))?;
    let text = format!(
        "#include_drs random_map.def\n{}",
        std::fs::read_to_string(&file).map_err(|e| e.to_string())?
    );
    let loader = |include: &str| std::fs::read_to_string(dir.join(include)).ok();
    let script = oar_maps::script::Script::parse(
        &text,
        &oar_maps::script::Context::standard(players),
        &mut oar_core::Rng::new(seed),
        &loader,
    )
    .map_err(|e| e.to_string())?;
    let generated =
        oar_maps::generate::generate(&script, &ids, data, players, &mut oar_core::Rng::new(seed))?;
    // The first two civilisations take turns until the players choose.
    let civs = (0..usize::from(players))
        .map(|i| oar_data::CivId(u16::from(data.civs.len() >= 2 && i % 2 == 1)))
        .collect();
    Ok(GameSetup {
        seed,
        players,
        resources: [200; 4],
        civs,
        map: generated.map,
        units: generated.units,
    })
}

/// The sandbox, with why converted data was not used.
pub fn sandbox(reason: Option<String>) -> Content {
    let data = GameData::from_ron(SANDBOX).expect("the sandbox data is valid");
    Content {
        data: Arc::new(data),
        sprites: None,
        sounds: None,
        hotkeys: None,
        origin: Origin::Sandbox(reason),
    }
}

/// Where `oar-convert convert` writes by default: the folder for the ruleset
/// and the data format of this build, so builds of other formats, and the
/// other ruleset, keep their own.
pub fn default_dir(ruleset: Ruleset) -> Option<PathBuf> {
    oar_convert::paths::data_dir(std::env::consts::OS, |k| std::env::var(k).ok(), ruleset)
}

/// How long one simulation tick lasts in real time: the tick of game seconds
/// divided by the game speed (the data's, 1.5 at The Age of Kings' Normal).
pub fn tick_duration(data: &GameData) -> std::time::Duration {
    let speed = f64::from(data.game_speed.to_f32()).max(0.01);
    std::time::Duration::from_secs_f64(1.0 / (f64::from(oar_sim::TICKS_PER_SECOND) * speed))
}

/// The message for a civilisation name the data does not have, with some
/// names that it does.
pub fn unknown_civ(data: &GameData, name: &str) -> String {
    let known: Vec<&str> = data.civs.iter().map(|c| c.name.as_str()).take(10).collect();
    format!(
        "unknown civilisation {name:?}; some are: {}",
        known.join(", ")
    )
}

/// Gives `player` the civilisation named `name`.
pub fn choose_civ(
    setup: &mut GameSetup,
    data: &GameData,
    name: &str,
    player: oar_sim::PlayerId,
) -> Result<(), String> {
    let Some(id) = data.civ_id(name) else {
        return Err(unknown_civ(data, name));
    };
    if let Some(slot) = setup.civs.get_mut(usize::from(player.0)) {
        *slot = id;
    }
    Ok(())
}

/// Gives each player the scout of their civilisation, as DE does: its
/// `objreplacement.json` replaces the Scout with the player's "Scout ID"
/// (the civ's `starting_scout`), so the Aztecs start with an Eagle Scout.
/// A player's start unit is replaced when its type is any civ's starting
/// scout; with no `starting_scout` (the sandbox) nothing changes.
pub fn civ_start_units(setup: &mut GameSetup, data: &GameData) {
    let scout_of = |civ: &oar_data::Civ| {
        civ.starting_scout
            .as_deref()
            .and_then(|name| data.unit_type_id(name))
    };
    let scouts: std::collections::BTreeSet<_> = data.civs.iter().filter_map(scout_of).collect();
    for unit in &mut setup.units {
        let Some(owner) = unit.owner else { continue };
        if !scouts.contains(&unit.unit_type) {
            continue;
        }
        let civ = setup
            .civs
            .get(usize::from(owner.0))
            .and_then(|&c| data.civs.get(usize::from(c.0)));
        if let Some(scout) = civ.and_then(scout_of) {
            unit.unit_type = scout;
        }
    }
    start_villagers(setup, data);
}

/// Gives each player as many villagers as their civilisation's
/// `starting_villagers` (3 in every civ of The Age of Kings), next to the
/// first villager the map placed for them: AoK's scripts place one villager
/// a player. Where AoK's executable makes the others is not read yet; this
/// is the stand-in of `U-MAP-2` in `docs/de-unknowns.md`. A player with more
/// villagers, or a civilisation without the value, keeps what the map gave.
fn start_villagers(setup: &mut GameSetup, data: &GameData) {
    let Some(villager) = data.unit_type_id("villager") else {
        return;
    };
    for (player, &civ) in setup.civs.iter().enumerate() {
        let Some(wanted) = data
            .civs
            .get(usize::from(civ.0))
            .and_then(|c| c.resource("starting_villagers"))
        else {
            continue;
        };
        let owner = Some(oar_sim::PlayerId(player as u8));
        let theirs: Vec<_> = setup
            .units
            .iter()
            .filter(|u| u.owner == owner && u.unit_type == villager)
            .map(|u| u.pos)
            .collect();
        let Some(&first) = theirs.first() else {
            continue;
        };
        let wanted = usize::try_from(wanted.raw() / oar_core::Fixed::ONE.raw()).unwrap_or(0);
        // Beside the first, a tile apart: east, south, then the next ring.
        let steps = [
            (1, 0),
            (0, 1),
            (1, 1),
            (-1, 0),
            (0, -1),
            (-1, 1),
            (1, -1),
            (-1, -1),
        ];
        for &(ne, se) in steps
            .iter()
            .cycle()
            .take(wanted.saturating_sub(theirs.len()))
        {
            setup.units.push(oar_sim::StartUnit {
                owner,
                unit_type: villager,
                pos: oar_core::Phys2::new(
                    first.ne + oar_core::Fixed::from_int(ne),
                    first.se + oar_core::Fixed::from_int(se),
                ),
            });
        }
    }
}

/// What came of making sure the default data folder is current.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prepared {
    /// The folder already held current data.
    Ready,
    /// Out of date or missing, and converted again from the game install.
    Converted,
    /// Could not be made current; play the sandbox and show this warning.
    Fallback(String),
}

/// Makes sure `dir` holds current converted data. Old or missing data is
/// converted again from `source`, the game install, if there is one; without a
/// source, or when converting fails, the answer is a warning to fall back
/// with. `convert` does the conversion of the install at the first path into
/// the folder at the second.
pub fn prepare(
    dir: &Path,
    source: Option<PathBuf>,
    convert: &mut dyn FnMut(&Path, &Path) -> Result<(), String>,
) -> Prepared {
    use oar_convert::pipeline::{Freshness, freshness};
    let state = freshness(dir);
    if state == Freshness::Current {
        return Prepared::Ready;
    }
    let why = match &state {
        Freshness::Stale(reason) => format!(
            " The converted data in {} is out of date: {reason}.",
            dir.display()
        ),
        _ => format!(" There is no converted data in {} either.", dir.display()),
    };
    let Some(source) = source else {
        return Prepared::Fallback(format!(
            "No Age of Empires II: Definitive Edition install was found to convert the game data from, so the sandbox is played instead.{why}"
        ));
    };
    match convert(&source, dir) {
        Ok(()) => Prepared::Converted,
        Err(e) => Prepared::Fallback(format!(
            "Converting {} failed ({e}), so the sandbox is played instead.{why}",
            source.display()
        )),
    }
}

/// Whether the first start has to ask for The Age of Kings: its converted
/// data is missing or out of date, and no copy of the game is known (no
/// `OAR_AOK_PATH`, nothing remembered).
pub fn needs_aok(ruleset: Ruleset) -> bool {
    use oar_convert::pipeline::{Freshness, freshness};
    let Some(dir) = default_dir(ruleset) else {
        return false;
    };
    ruleset == Ruleset::Aok
        && freshness(&dir) != Freshness::Current
        && dir.parent().is_none_or(|root| {
            oar_convert::paths::find_aok(root, std::env::var_os("OAR_AOK_PATH").map(PathBuf::from))
                .is_none()
        })
}

/// Checks that `chosen` (a folder or an `.iso` file) holds The Age of Kings,
/// remembers it for the next starts, and converts it into the default data
/// folder; progress lines go to `say`.
pub fn convert_chosen_aok(chosen: &Path, say: &mut dyn FnMut(String)) -> Result<(), String> {
    if !oar_convert::aok::source::has_game(chosen) {
        return Err(format!(
            "{} does not hold The Age of Kings: it has no {}. Choose the folder the game is installed in, the CD's folder, or an ISO file of the disc.",
            chosen.display(),
            oar_convert::aok::DAT_PATH
        ));
    }
    let dir = default_dir(Ruleset::Aok).ok_or("no data folder found for the converted game")?;
    if let Some(root) = dir.parent() {
        oar_convert::paths::remember_aok(root, chosen)
            .map_err(|e| format!("cannot remember the choice in {}: {e}", root.display()))?;
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let de = home.and_then(|h| oar_convert::game::find(&h)).ok_or(
        "The Age of Kings was found, but the converter still needs the art of an installed Age of Empires II: Definitive Edition, which was not found",
    )?;
    let install = oar_convert::pipeline::Install {
        ruleset: Ruleset::Aok,
        de: &de,
        aok: Some(chosen),
    };
    oar_convert::pipeline::convert_install(&install, &dir, true, true, say)?;
    if let Some(root) = dir.parent() {
        oar_convert::paths::tidy(root, oar_data::DATA_FORMAT, Ruleset::Aok);
    }
    Ok(())
}

/// Makes the default data folder current before the game starts, converting
/// the installed game again if it is out of date; progress goes to the
/// console, since the window is not open yet. `None` when the folder is
/// current or was just converted; else the warning to show with the sandbox.
pub fn prepare_default(ruleset: Ruleset) -> Option<String> {
    let dir = default_dir(ruleset)?;
    // DE data made before the folders were numbered, of the right format,
    // moves into this build's folder rather than being converted again.
    if ruleset == Ruleset::De
        && let Some(root) = dir.parent()
        && oar_convert::paths::adopt_legacy(root, oar_data::DATA_FORMAT)
    {
        eprintln!(
            "Moved the game data in {} to {}.",
            root.join("de2").display(),
            dir.display()
        );
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let source = home.and_then(|h| oar_convert::game::find(&h));
    // The Age of Kings' rules need its own install too; DE's art is still used.
    let aok = (ruleset == Ruleset::Aok)
        .then(|| {
            let root = dir.parent()?;
            oar_convert::paths::find_aok(root, std::env::var_os("OAR_AOK_PATH").map(PathBuf::from))
        })
        .flatten();
    if ruleset == Ruleset::Aok
        && aok.is_none()
        && oar_convert::pipeline::freshness(&dir) != oar_convert::pipeline::Freshness::Current
    {
        let warning = format!(
            "The Age of Kings was not found to convert its rules from, so the sandbox is played instead. Convert it once with `oar-convert convert --aok FOLDER` (the folder with GAME/DATA/EMPIRES2.DAT in it; the game remembers it), or set OAR_AOK_PATH. `--ruleset de` plays the Definitive Edition rules instead. There is no converted data in {} either.",
            dir.display()
        );
        eprintln!("{warning}");
        return Some(warning);
    }
    let result = prepare(&dir, source, &mut |game, out| {
        eprintln!(
            "The game data in {} is missing or out of date. Converting {} ({}): this takes a few minutes.",
            out.display(),
            game.display(),
            ruleset.title()
        );
        let install = oar_convert::pipeline::Install {
            ruleset,
            de: game,
            aok: aok.as_deref(),
        };
        oar_convert::pipeline::convert_install(&install, out, true, true, &mut |line| {
            eprintln!("{line}");
        })
        .map(|_| ())
    });
    let tidy = |dir: &Path| {
        // Old formats' folders hold several GB each: only this build's and
        // the newest other one are kept.
        if let Some(root) = dir.parent() {
            for gone in oar_convert::paths::tidy(root, oar_data::DATA_FORMAT, ruleset) {
                eprintln!("Removed the old game data in {}.", gone.display());
            }
        }
    };
    match result {
        Prepared::Ready => {
            tidy(&dir);
            None
        }
        Prepared::Converted => {
            eprintln!("Conversion done.");
            tidy(&dir);
            None
        }
        Prepared::Fallback(warning) => {
            eprintln!("{warning}");
            Some(warning)
        }
    }
}

/// The content the options ask for.
pub fn load(choice: &net::Content, ruleset: Ruleset) -> Content {
    match choice {
        net::Content::Sandbox => sandbox(None),
        net::Content::Dir(dir) => load_from(Some(dir.clone())),
        net::Content::Default => load_from(default_dir(ruleset)),
    }
}

/// Converted data from `dir`, or the sandbox with the reason it could not be used.
pub fn load_from(dir: Option<PathBuf>) -> Content {
    let Some(dir) = dir else {
        return sandbox(Some("no data folder found".into()));
    };
    let path = dir.join("data.ron");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => return sandbox(Some(format!("no converted data in {}", dir.display()))),
    };
    // Data converted since format numbers exist says which one it has; older
    // folders have no file and are tried as they are.
    if let Ok(found) = std::fs::read_to_string(dir.join("format.txt")) {
        match oar_data::parse_format(&found) {
            Some(n) if n == oar_data::DATA_FORMAT => {}
            Some(n) => {
                return sandbox(Some(format!(
                    "the converted data in {} has format {n}, this game needs format {}; run oar-convert convert again",
                    dir.display(),
                    oar_data::DATA_FORMAT
                )));
            }
            None => {
                return sandbox(Some(format!(
                    "the format file in {} is unreadable ({:?}), this game needs format {}; run oar-convert convert again",
                    dir.display(),
                    found.trim(),
                    oar_data::DATA_FORMAT
                )));
            }
        }
    }
    let data = match GameData::from_ron(&text) {
        Ok(data) => data,
        Err(e) => {
            let hint = if matches!(e, DataError::Parse(_)) {
                "\nconverted data is from an older version; run oar-convert convert again"
            } else {
                ""
            };
            return sandbox(Some(format!(
                "{} does not load: {e:?}{hint}",
                path.display()
            )));
        }
    };
    if let Err(e) = crate::start::setup(&data) {
        return sandbox(Some(format!("{} cannot start a game: {e}", path.display())));
    }
    let sprites = std::fs::read_to_string(dir.join("sprites.ron"))
        .ok()
        .and_then(|text| ron::from_str::<SpriteManifest>(&text).ok())
        .map(|manifest| {
            Arc::new(Sprites {
                dir: dir.join("sprites"),
                manifest,
            })
        });
    let sounds = std::fs::read_to_string(dir.join("sounds.ron"))
        .ok()
        .and_then(|text| ron::from_str::<SoundManifest>(&text).ok())
        .map(|manifest| {
            Arc::new(Sounds {
                dir: dir.join("sounds"),
                manifest,
            })
        });
    let hotkeys = std::fs::read_to_string(dir.join("hotkeys.ron"))
        .ok()
        .and_then(|text| ron::from_str::<oar_data::hotkeys::Hotkeys>(&text).ok())
        .map(Arc::new);
    Content {
        data: Arc::new(data),
        sprites,
        sounds,
        hotkeys,
        origin: Origin::Converted(dir),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Origin, Prepared, choose_civ, load_from, prepare};

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oar-content-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const SANDBOX: &str = include_str!("../../../assets/sandbox.ron");

    fn folder(tag: &str, converted: bool) -> PathBuf {
        let d = dir(&format!("prep-{tag}"));
        if converted {
            std::fs::write(d.join("data.ron"), "x").unwrap();
            std::fs::write(d.join("format.txt"), oar_data::format_text()).unwrap();
            std::fs::create_dir_all(d.join("ui")).unwrap();
        }
        d
    }

    #[test]
    fn current_data_is_left_alone() {
        let d = folder("current", true);
        let mut converted = false;
        let result = prepare(&d, Some(PathBuf::from("/game")), &mut |_, _| {
            converted = true;
            Ok(())
        });
        assert_eq!(result, Prepared::Ready);
        assert!(!converted, "nothing to convert");
    }

    #[test]
    fn old_data_is_converted_again_from_the_install() {
        let d = folder("old", true);
        std::fs::write(d.join("format.txt"), "1\n").unwrap();
        let mut seen = None;
        let result = prepare(&d, Some(PathBuf::from("/game")), &mut |from, to| {
            seen = Some((from.to_path_buf(), to.to_path_buf()));
            Ok(())
        });
        assert_eq!(result, Prepared::Converted);
        assert_eq!(seen, Some((PathBuf::from("/game"), d)));
    }

    #[test]
    fn missing_data_is_converted_too() {
        let d = folder("missing", false);
        let result = prepare(&d, Some(PathBuf::from("/game")), &mut |_, _| Ok(()));
        assert_eq!(result, Prepared::Converted);
    }

    #[test]
    fn without_an_install_old_data_falls_back_with_a_warning_that_says_why() {
        let d = folder("nosource", true);
        std::fs::write(d.join("format.txt"), "1\n").unwrap();
        let mut asked = false;
        let result = prepare(&d, None, &mut |_, _| {
            asked = true;
            Ok(())
        });
        let Prepared::Fallback(warning) = result else {
            panic!("no source, no conversion")
        };
        assert!(!asked);
        assert!(warning.contains("No Age of Empires II"), "{warning}");
        assert!(
            warning.contains("sandbox"),
            "falling back is said: {warning}"
        );
        assert!(
            warning.contains("format 1"),
            "and the data's age: {warning}"
        );
    }

    #[test]
    fn without_an_install_or_data_it_falls_back_too() {
        let d = folder("nothing", false);
        let Prepared::Fallback(warning) = prepare(&d, None, &mut |_, _| Ok(())) else {
            panic!("nothing to play")
        };
        assert!(warning.contains("No Age of Empires II") && warning.contains("sandbox"));
    }

    #[test]
    fn a_conversion_that_fails_falls_back_with_its_error() {
        let d = folder("failing", false);
        let Prepared::Fallback(warning) = prepare(&d, Some(PathBuf::from("/game")), &mut |_, _| {
            Err("cannot read the dat".to_string())
        }) else {
            panic!("a failed conversion falls back")
        };
        assert!(
            warning.contains("cannot read the dat") && warning.contains("sandbox"),
            "{warning}"
        );
    }

    #[test]
    fn a_player_can_be_given_another_civ_by_name() {
        let data = oar_data::GameData::from_ron(SANDBOX).unwrap();
        let mut setup = crate::sandbox::setup(&data);
        let franks = data.civ_id("franks").unwrap();
        choose_civ(&mut setup, &data, "franks", crate::sandbox::LOCAL_PLAYER).unwrap();
        assert_eq!(setup.civs[0], franks);
        assert_eq!(setup.civs[1], franks, "the other player is as it was");
    }

    #[test]
    fn each_player_starts_with_the_scout_of_their_civ() {
        // DE's data gives most civs the scout and some another one; here the
        // Franks start with a militia in its place.
        let text = SANDBOX
            .replace(
                "(name: \"britons\",",
                "(name: \"britons\", starting_scout: \"scout\",",
            )
            .replace(
                "name: \"franks\",",
                "name: \"franks\", starting_scout: \"militia\",",
            );
        let data = oar_data::GameData::from_ron(&text).unwrap();
        let id = |n: &str| data.unit_type_id(n).unwrap();
        let mut setup = crate::sandbox::setup(&data);
        setup.civs = vec![
            data.civ_id("britons").unwrap(),
            data.civ_id("franks").unwrap(),
        ];
        let at = oar_core::Tile::new(1, 1).center();
        let unit = |owner, unit_type| oar_sim::StartUnit {
            owner,
            unit_type,
            pos: at,
        };
        let (p0, p1) = (Some(oar_sim::PlayerId(0)), Some(oar_sim::PlayerId(1)));
        setup.units = vec![
            unit(p0, id("scout")),
            unit(p1, id("scout")),
            unit(None, id("scout")),
            unit(p1, id("villager")),
        ];
        super::civ_start_units(&mut setup, &data);
        let types: Vec<_> = setup
            .units
            .iter()
            .map(|u| data.unit_type(u.unit_type).name.as_str())
            .collect();
        assert_eq!(types, ["scout", "militia", "scout", "villager"]);
    }

    #[test]
    fn each_player_gets_the_villagers_of_their_civ() {
        // AoK's scripts place one villager; the civ's data says 3.
        let text = SANDBOX.replace(
            "(name: \"britons\",",
            "(name: \"britons\", resources: {\"starting_villagers\": 3.0},",
        );
        let data = oar_data::GameData::from_ron(&text).unwrap();
        let villager = data.unit_type_id("villager").unwrap();
        let mut setup = crate::sandbox::setup(&data);
        setup.civs = vec![
            data.civ_id("britons").unwrap(),
            data.civ_id("franks").unwrap(),
        ];
        let at = oar_core::Tile::new(5, 5).center();
        let (p0, p1) = (Some(oar_sim::PlayerId(0)), Some(oar_sim::PlayerId(1)));
        setup.units = [p0, p1]
            .map(|owner| oar_sim::StartUnit {
                owner,
                unit_type: villager,
                pos: at,
            })
            .to_vec();
        super::civ_start_units(&mut setup, &data);
        let count = |p| setup.units.iter().filter(|u| u.owner == p).count();
        assert_eq!(count(p0), 3);
        assert_eq!(count(p1), 1, "a civ without the value keeps the map's");
    }

    #[test]
    fn a_tick_lasts_less_real_time_at_a_higher_game_speed() {
        let mut data = super::sandbox(None).data.as_ref().clone();
        let normal = super::tick_duration(&data);
        assert_eq!(
            normal,
            std::time::Duration::from_secs(1) / oar_sim::TICKS_PER_SECOND,
            "speed 1 is one game second per real second"
        );
        data.game_speed = oar_core::Fixed::from_ratio(3, 2);
        let fast = super::tick_duration(&data);
        let ratio = normal.as_secs_f64() / fast.as_secs_f64();
        assert!((ratio - 1.5).abs() < 1e-3, "{ratio}");
    }

    #[test]
    fn without_starting_scouts_the_start_units_stay() {
        let data = oar_data::GameData::from_ron(SANDBOX).unwrap();
        let mut setup = crate::sandbox::setup(&data);
        let before = setup.units.clone();
        super::civ_start_units(&mut setup, &data);
        assert_eq!(setup.units, before);
    }

    #[test]
    fn an_unknown_civ_is_refused_with_some_names_to_try() {
        let data = oar_data::GameData::from_ron(SANDBOX).unwrap();
        let mut setup = crate::sandbox::setup(&data);
        let before = setup.civs.clone();
        let error =
            choose_civ(&mut setup, &data, "martians", crate::sandbox::LOCAL_PLAYER).unwrap_err();
        assert!(
            error.contains("martians") && error.contains("britons"),
            "{error}"
        );
        assert_eq!(setup.civs, before, "nothing changed");
    }

    #[test]
    fn without_converted_data_the_sandbox_plays() {
        let content = load_from(Some(dir("empty")));
        assert!(
            matches!(content.origin, Origin::Sandbox(Some(_))),
            "with a reason"
        );
        assert!(content.sprites.is_none());
        assert!(content.data.unit_type_id("villager").is_some());
        let none = load_from(None);
        assert!(matches!(none.origin, Origin::Sandbox(Some(_))));
    }

    #[test]
    fn broken_data_falls_back_with_the_error() {
        let d = dir("broken");
        std::fs::write(d.join("data.ron"), "(terrains: oops").unwrap();
        let content = load_from(Some(d));
        let Origin::Sandbox(Some(reason)) = content.origin else {
            panic!("not a fallback")
        };
        assert!(reason.contains("data.ron"), "{reason}");
        assert!(reason.contains("run oar-convert convert again"), "{reason}");
    }

    #[test]
    fn data_of_the_current_format_loads_and_an_old_folder_without_one_still_does() {
        let d = dir("format-ok");
        std::fs::write(d.join("data.ron"), SANDBOX).unwrap();
        assert!(
            matches!(load_from(Some(d.clone())).origin, Origin::Converted(_)),
            "converted before format numbers existed"
        );
        std::fs::write(d.join("format.txt"), oar_data::format_text()).unwrap();
        assert!(matches!(load_from(Some(d)).origin, Origin::Converted(_)));
    }

    #[test]
    fn data_of_another_format_is_refused_with_both_numbers_and_what_to_do() {
        let d = dir("format-other");
        std::fs::write(d.join("data.ron"), SANDBOX).unwrap();
        std::fs::write(d.join("format.txt"), "999\n").unwrap();
        let Origin::Sandbox(Some(reason)) = load_from(Some(d)).origin else {
            panic!("data of format 999 must not load")
        };
        assert!(reason.contains("999"), "the data's number: {reason}");
        assert!(
            reason.contains(&oar_data::DATA_FORMAT.to_string()),
            "the game's number: {reason}"
        );
        assert!(
            reason.contains("oar-convert convert"),
            "what to run: {reason}"
        );
    }

    #[test]
    fn a_format_file_that_is_not_a_number_is_refused_too() {
        let d = dir("format-garbled");
        std::fs::write(d.join("data.ron"), SANDBOX).unwrap();
        std::fs::write(d.join("format.txt"), "banana").unwrap();
        let Origin::Sandbox(Some(reason)) = load_from(Some(d)).origin else {
            panic!("an unreadable format file must not load")
        };
        assert!(reason.contains("format"), "{reason}");
    }

    #[test]
    fn converted_data_loads_with_its_sprites_if_any() {
        let d = dir("good");
        std::fs::write(d.join("data.ron"), SANDBOX).unwrap();
        let content = load_from(Some(d.clone()));
        assert!(matches!(content.origin, Origin::Converted(_)));
        assert!(content.sprites.is_none(), "no sprites.ron yet");
        std::fs::write(d.join("sprites.ron"), "(graphics: {}, units: {})").unwrap();
        let content = load_from(Some(d.clone()));
        assert_eq!(content.sprites.unwrap().dir, d.join("sprites"));
        assert!(
            load_from(Some(d.clone())).sounds.is_none(),
            "no sounds.ron yet"
        );
        std::fs::write(d.join("sounds.ron"), "(units: {})").unwrap();
        assert_eq!(
            load_from(Some(d.clone())).sounds.unwrap().dir,
            d.join("sounds")
        );
    }
}
