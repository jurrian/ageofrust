//! Sounds converted from the game: which files each unit type plays.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The sounds of a conversion.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundManifest {
    /// By unit type name.
    pub units: BTreeMap<String, UnitSounds>,
    /// Music by state: `menu`, `game`, `victory`, `defeat`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub music: BTreeMap<String, Vec<String>>,
    /// Interface and game event sounds, by the game's event key (such as
    /// `button_select`, `age_up` or `under_attack`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<String, SoundSet>,
    /// Ambient loops, by terrain name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub terrains: BTreeMap<String, Vec<String>>,
    /// Sounds graphics make as they animate, by graphic name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub graphics: BTreeMap<String, Vec<GraphicSound>>,
}

/// A sound a graphic makes when its animation reaches `frame` (counted
/// within one angle).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphicSound {
    pub frame: u16,
    pub files: SoundSet,
}

/// What a unit type plays, by occasion.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitSounds {
    /// When its owner selects it.
    #[serde(default, skip_serializing_if = "SoundSet::is_empty")]
    pub select: SoundSet,
    /// When its owner gives it an order.
    #[serde(default, skip_serializing_if = "SoundSet::is_empty")]
    pub command: SoundSet,
    /// When it is trained or built.
    #[serde(default, skip_serializing_if = "SoundSet::is_empty")]
    pub create: SoundSet,
    /// When it dies.
    #[serde(default, skip_serializing_if = "SoundSet::is_empty")]
    pub death: SoundSet,
}

/// Files to pick one from at random, in the `sounds` folder: for every
/// civilisation, and per civilisation where its voice differs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundSet {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub any: Vec<String>,
    /// By civilisation name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub civs: BTreeMap<String, Vec<String>>,
    /// The Age of Kings' chance of each file, in percent; a file left out
    /// has 100. Empty (the Definitive Edition's sounds): one file always
    /// plays, each equally often.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub chances: BTreeMap<String, u16>,
}

impl SoundSet {
    /// Whether there is nothing to play.
    pub fn is_empty(&self) -> bool {
        self.any.is_empty() && self.civs.values().all(Vec::is_empty)
    }

    /// The files a player of `civ` hears: the civilisation's own, else the
    /// shared ones, else the British voice, else the first voice there is.
    pub fn for_civ(&self, civ: &str) -> &[String] {
        let own = |name: &str| self.civs.get(name).filter(|f| !f.is_empty());
        if let Some(files) = own(civ) {
            files
        } else if !self.any.is_empty() {
            &self.any
        } else if let Some(files) = own("british") {
            files
        } else {
            self.civs
                .values()
                .find(|f| !f.is_empty())
                .map_or(&[], Vec::as_slice)
        }
    }

    /// The file a player of `civ` hears for the random `roll`, if any. AoK
    /// (`EMPIRES2.EXE` 0x51ff10) rolls 0 to 99, takes the files from last to
    /// first off it by their chances and plays the one that uses it up; when
    /// the chances run out first, nothing plays.
    pub fn pick(&self, civ: &str, roll: u64) -> Option<&str> {
        let files = self.for_civ(civ);
        if self.chances.is_empty() {
            let n = files.len() as u64;
            return (n > 0).then(|| files[(roll % n) as usize].as_str());
        }
        let mut left = (roll % 100) as i32;
        files
            .iter()
            .rev()
            .find(|f| {
                left -= i32::from(self.chances.get(*f).copied().unwrap_or(100));
                left <= 0
            })
            .map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::SoundSet;

    fn files(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn manifests_without_the_newer_sections_still_load() {
        let m: super::SoundManifest = ron::from_str("(units: {})").unwrap();
        assert!(m.music.is_empty() && m.events.is_empty());
        assert!(m.terrains.is_empty() && m.graphics.is_empty());
    }

    #[test]
    fn a_file_plays_only_as_often_as_its_chance() {
        // The sheep's bleat: three files of 1 percent each.
        let names = ["a.wav", "b.wav", "c.wav"];
        let bleat = SoundSet {
            any: files(&names),
            chances: names.iter().map(|n| (n.to_string(), 1)).collect(),
            ..SoundSet::default()
        };
        let heard: Vec<_> = (0..100).filter_map(|roll| bleat.pick("", roll)).collect();
        assert_eq!(heard, ["c.wav", "c.wav", "b.wav", "a.wav"]);
    }

    #[test]
    fn a_civilisation_hears_its_own_voice_first() {
        let set = SoundSet {
            any: files(&["horn.ogg"]),
            civs: BTreeMap::from([
                ("british".to_string(), files(&["yes.ogg"])),
                ("franks".to_string(), files(&["oui.ogg"])),
            ]),
            ..SoundSet::default()
        };
        assert_eq!(set.for_civ("franks"), files(&["oui.ogg"]));
        assert_eq!(
            set.for_civ("puru"),
            files(&["horn.ogg"]),
            "then the shared sounds"
        );
        let voices_only = SoundSet {
            any: vec![],
            ..set.clone()
        };
        assert_eq!(
            voices_only.for_civ("puru"),
            files(&["yes.ogg"]),
            "then the British voice"
        );
        let no_british = SoundSet {
            any: vec![],
            civs: BTreeMap::from([("franks".to_string(), files(&["oui.ogg"]))]),
            ..SoundSet::default()
        };
        assert_eq!(no_british.for_civ("puru"), files(&["oui.ogg"]));
        assert!(SoundSet::default().for_civ("franks").is_empty());
        assert!(SoundSet::default().is_empty());
    }
}
