//! What the game plays: converted AoE2 DE data with its sprites, or the
//! hand-written sandbox.

use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::Resource;
use oar_data::{DataError, GameData, SoundManifest, SpriteManifest};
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
    pub origin: Origin,
}

impl Content {
    /// How a game on this content starts: converted data on the random map
    /// script `map` (falling back to a generated start), the sandbox on its
    /// own map.
    pub fn setup(&self, map: &str, seed: u64) -> GameSetup {
        match &self.origin {
            Origin::Converted(dir) => match random_map(&dir.join("maps"), map, &self.data, seed) {
                Ok(setup) => setup,
                Err(e) => {
                    bevy::log::warn!("random map {map:?} not used: {e}");
                    crate::start::setup(&self.data).expect("checked when loading")
                }
            },
            Origin::Sandbox(_) => crate::sandbox::setup(&self.data),
        }
    }

    /// A message for the start screen when converted data was wanted but not used.
    pub fn notice(&self) -> Option<String> {
        match &self.origin {
            Origin::Sandbox(Some(reason)) => Some(format!(
                "Playing the sandbox: {reason}. Convert AoE2 DE with: cargo run --release -p oar-convert -- convert"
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
        &oar_maps::script::Context::standard(2),
        &mut oar_core::Rng::new(seed),
        &loader,
    )
    .map_err(|e| e.to_string())?;
    let generated =
        oar_maps::generate::generate(&script, &ids, data, 2, &mut oar_core::Rng::new(seed))?;
    let civs = if data.civs.len() >= 2 {
        vec![oar_data::CivId(0), oar_data::CivId(1)]
    } else {
        vec![oar_data::CivId(0); 2]
    };
    Ok(GameSetup {
        seed,
        players: 2,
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
        origin: Origin::Sandbox(reason),
    }
}

/// Where `oar-convert convert` writes by default.
pub fn default_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var(k).ok();
    let base = match std::env::consts::OS {
        "windows" => PathBuf::from(env("APPDATA")?),
        "macos" => PathBuf::from(env("HOME")?).join("Library/Application Support"),
        _ => match env("XDG_DATA_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(env("HOME")?).join(".local/share"),
        },
    };
    Some(base.join("ageofrust").join("de2"))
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

/// The content the options ask for.
pub fn load(choice: &net::Content) -> Content {
    match choice {
        net::Content::Sandbox => sandbox(None),
        net::Content::Dir(dir) => load_from(Some(dir.clone())),
        net::Content::Default => load_from(default_dir()),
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
    Content {
        data: Arc::new(data),
        sprites,
        sounds,
        origin: Origin::Converted(dir),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Origin, choose_civ, load_from};

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oar-content-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const SANDBOX: &str = include_str!("../../../assets/sandbox.ron");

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
