//! What the game plays: converted AoE2 DE data with its sprites, or the
//! hand-written sandbox.

use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::Resource;
use oar_data::{GameData, SpriteManifest};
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

/// The data and sprites to play.
#[derive(Resource, Clone)]
pub struct Content {
    pub data: Arc<GameData>,
    pub sprites: Option<Arc<Sprites>>,
    pub origin: Origin,
}

impl Content {
    /// How a game on this content starts.
    pub fn setup(&self) -> GameSetup {
        match self.origin {
            Origin::Converted(_) => crate::start::setup(&self.data).expect("checked when loading"),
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

/// The sandbox, with why converted data was not used.
pub fn sandbox(reason: Option<String>) -> Content {
    let data = GameData::from_ron(SANDBOX).expect("the sandbox data is valid");
    Content {
        data: Arc::new(data),
        sprites: None,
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
    let data = match GameData::from_ron(&text) {
        Ok(data) => data,
        Err(e) => return sandbox(Some(format!("{} does not load: {e:?}", path.display()))),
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
    Content {
        data: Arc::new(data),
        sprites,
        origin: Origin::Converted(dir),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Origin, load_from};

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oar-content-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const SANDBOX: &str = include_str!("../../../assets/sandbox.ron");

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
    }
}
