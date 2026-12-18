//! Unit sounds: selection, orders, new units and deaths.
//!
//! Systems queue [`Cue`]s; [`play_cues`] picks one of the unit type's files
//! at random and plays it. The choice uses its own random numbers, never the
//! simulation's, so sound never affects the game.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::audio::{AudioPlayer, AudioSource, PlaybackSettings, Volume};
use bevy::prelude::*;
use oar_data::{SoundManifest, SoundSet};
use oar_sim::{GameSetup, PlayerId, Sim};

use crate::content::Content;

/// When a unit makes a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Occasion {
    Select,
    Command,
    Create,
    Death,
}

impl Occasion {
    fn index(self) -> usize {
        self as usize
    }

    /// The shortest time between two sounds of this occasion, in seconds,
    /// so clicking around or a battle does not pile them up.
    fn gap(self) -> f32 {
        match self {
            Occasion::Select | Occasion::Command => 0.4,
            Occasion::Create => 0.2,
            Occasion::Death => 0.15,
        }
    }

    fn volume(self) -> f32 {
        match self {
            Occasion::Death => 0.6,
            _ => 1.0,
        }
    }
}

/// A sound to play: a unit type's sound for an occasion, in its owner's voice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    pub unit_type: String,
    pub civ: String,
    pub occasion: Occasion,
}

/// Sounds waiting to be played this frame.
#[derive(Resource, Default)]
pub struct Cues(pub Vec<Cue>);

impl Cues {
    pub fn push(&mut self, unit_type: &str, civ: String, occasion: Occasion) {
        self.0.push(Cue {
            unit_type: unit_type.to_string(),
            civ,
            occasion,
        });
    }
}

/// The civilisation name of `owner`, or empty for Gaia.
pub fn civ_of(sim: &Sim, setup: &GameSetup, owner: Option<PlayerId>) -> String {
    owner
        .and_then(|p| setup.civs.get(usize::from(p.0)))
        .map(|&civ| sim.data().civ(civ).name.clone())
        .unwrap_or_default()
}

/// The file to play for `cue`, chosen by `roll`, if the unit type has any.
pub fn pick<'a>(manifest: &'a SoundManifest, cue: &Cue, roll: u64) -> Option<&'a str> {
    let sounds = manifest.units.get(&cue.unit_type)?;
    let set: &SoundSet = match cue.occasion {
        Occasion::Select => &sounds.select,
        Occasion::Command => &sounds.command,
        Occasion::Create => &sounds.create,
        Occasion::Death => &sounds.death,
    };
    let files = set.for_civ(&cue.civ);
    if files.is_empty() {
        return None;
    }
    Some(&files[(roll % files.len() as u64) as usize])
}

/// When each occasion last made a sound.
#[derive(Default)]
pub struct Throttle([Option<f32>; 4]);

impl Throttle {
    /// Whether a sound of `occasion` may play at `now` (seconds); if so,
    /// remembers it.
    pub fn allow(&mut self, occasion: Occasion, now: f32) -> bool {
        let last = &mut self.0[occasion.index()];
        if last.is_some_and(|t| now - t < occasion.gap()) {
            return false;
        }
        *last = Some(now);
        true
    }
}

/// The player's own state: loaded files, random numbers and the throttle.
#[derive(Default)]
pub struct Player {
    loaded: HashMap<String, Handle<AudioSource>>,
    rng: u64,
    throttle: Throttle,
}

impl Player {
    fn roll(&mut self) -> u64 {
        if self.rng == 0 {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64);
            self.rng = nanos | 1;
        }
        // xorshift64
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }
}

/// Plays the queued cues.
pub fn play_cues(
    mut commands: Commands,
    mut cues: ResMut<Cues>,
    content: Res<Content>,
    time: Res<Time>,
    mut player: Local<Player>,
    mut sources: ResMut<Assets<AudioSource>>,
) {
    let queued = std::mem::take(&mut cues.0);
    let Some(sounds) = content.sounds.as_ref() else {
        return;
    };
    let now = time.elapsed_secs();
    for cue in queued {
        let roll = player.roll();
        let Some(file) = pick(&sounds.manifest, &cue, roll) else {
            continue;
        };
        if !player.throttle.allow(cue.occasion, now) {
            continue;
        }
        let handle = match player.loaded.get(file) {
            Some(handle) => handle.clone(),
            None => match std::fs::read(sounds.dir.join(file)) {
                Ok(bytes) => {
                    let handle = sources.add(AudioSource {
                        bytes: Arc::from(bytes),
                    });
                    player.loaded.insert(file.to_string(), handle.clone());
                    handle
                }
                Err(e) => {
                    warn!("sound {file} not played: {e}");
                    continue;
                }
            },
        };
        commands.spawn((
            AudioPlayer(handle),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(cue.occasion.volume())),
        ));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use oar_data::{SoundManifest, SoundSet, UnitSounds};

    use super::{Cue, Occasion, Throttle, pick};

    fn manifest() -> SoundManifest {
        let set = |any: &[&str], civs: &[(&str, &[&str])]| SoundSet {
            any: any.iter().map(|s| s.to_string()).collect(),
            civs: civs
                .iter()
                .map(|(c, f)| (c.to_string(), f.iter().map(|s| s.to_string()).collect()))
                .collect(),
        };
        SoundManifest {
            units: BTreeMap::from([(
                "villager".to_string(),
                UnitSounds {
                    select: set(
                        &[],
                        &[
                            ("british", &["yes1.ogg", "yes2.ogg"]),
                            ("franks", &["oui.ogg"]),
                        ],
                    ),
                    death: set(&["argh.wav"], &[]),
                    ..UnitSounds::default()
                },
            )]),
        }
    }

    fn cue(unit_type: &str, civ: &str, occasion: Occasion) -> Cue {
        Cue {
            unit_type: unit_type.into(),
            civ: civ.into(),
            occasion,
        }
    }

    #[test]
    fn the_owner_s_voice_is_picked_by_the_roll() {
        let m = manifest();
        let select = cue("villager", "british", Occasion::Select);
        assert_eq!(pick(&m, &select, 0), Some("yes1.ogg"));
        assert_eq!(pick(&m, &select, 1), Some("yes2.ogg"));
        assert_eq!(pick(&m, &select, 2), Some("yes1.ogg"));
        assert_eq!(
            pick(&m, &cue("villager", "franks", Occasion::Select), 7),
            Some("oui.ogg")
        );
        assert_eq!(
            pick(&m, &cue("villager", "", Occasion::Death), 3),
            Some("argh.wav")
        );
        assert_eq!(
            pick(&m, &cue("villager", "franks", Occasion::Command), 0),
            None
        );
        assert_eq!(
            pick(&m, &cue("knight", "franks", Occasion::Select), 0),
            None
        );
    }

    #[test]
    fn sounds_of_one_occasion_keep_a_gap() {
        let mut t = Throttle::default();
        assert!(t.allow(Occasion::Select, 10.0));
        assert!(!t.allow(Occasion::Select, 10.1), "too soon");
        assert!(
            t.allow(Occasion::Death, 10.1),
            "other occasions are separate"
        );
        assert!(t.allow(Occasion::Select, 10.5));
        assert!(!t.allow(Occasion::Select, 10.6));
    }
}
