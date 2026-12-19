//! Which game's rules a set of converted data holds.

use serde::{Deserialize, Serialize};

/// The rules a game is played by (`docs/roadmap.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Ruleset {
    /// *The Age of Kings*, the original game.
    Aok,
    /// *Age of Empires II: Definitive Edition*.
    De,
}

impl Ruleset {
    /// The ruleset a game is played by when none is asked for.
    pub const DEFAULT: Ruleset = Ruleset::Aok;

    /// The ruleset of data and saves made before rulesets existed: all DE.
    pub const BEFORE_RULESETS: Ruleset = Ruleset::De;

    /// Its short name, as written in options and saves.
    pub fn id(self) -> &'static str {
        match self {
            Ruleset::Aok => "aok",
            Ruleset::De => "de",
        }
    }

    /// The ruleset a name stands for.
    pub fn parse(name: &str) -> Option<Ruleset> {
        match name.trim().to_ascii_lowercase().as_str() {
            "aok" => Some(Ruleset::Aok),
            "de" | "de2" => Some(Ruleset::De),
            _ => None,
        }
    }

    /// What it is called to a player.
    pub fn title(self) -> &'static str {
        match self {
            Ruleset::Aok => "The Age of Kings",
            Ruleset::De => "Definitive Edition",
        }
    }

    /// The start of the names of its converted data folders; the data
    /// format number follows. DE keeps the name its folders always had.
    pub fn folder_prefix(self) -> &'static str {
        match self {
            Ruleset::Aok => "aok-f",
            Ruleset::De => "de2-f",
        }
    }
}

impl Default for Ruleset {
    fn default() -> Self {
        Ruleset::DEFAULT
    }
}

/// What a file without a ruleset is read as: the ruleset before there were any.
pub fn before_rulesets() -> Ruleset {
    Ruleset::BEFORE_RULESETS
}

#[cfg(test)]
mod tests {
    use super::Ruleset;

    #[test]
    fn the_age_of_kings_is_the_default() {
        assert_eq!(Ruleset::default(), Ruleset::Aok);
    }

    #[test]
    fn names_are_read_back_and_unknown_ones_are_not_guessed() {
        for r in [Ruleset::Aok, Ruleset::De] {
            assert_eq!(Ruleset::parse(r.id()), Some(r));
        }
        assert_eq!(Ruleset::parse(" AoK "), Some(Ruleset::Aok));
        assert_eq!(Ruleset::parse("de2"), Some(Ruleset::De));
        assert_eq!(Ruleset::parse("tc"), None);
        assert_eq!(Ruleset::parse(""), None);
    }

    #[test]
    fn the_rulesets_have_folders_that_do_not_overlap() {
        assert_ne!(Ruleset::Aok.folder_prefix(), Ruleset::De.folder_prefix());
        assert!(
            !Ruleset::Aok
                .folder_prefix()
                .starts_with(Ruleset::De.folder_prefix())
        );
    }
}
