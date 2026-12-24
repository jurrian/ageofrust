//! Whether a save made by one game version can be loaded by another.

use super::SAVE_FORMAT;

/// The verdict on loading a save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Compat {
    /// Loads without comment.
    Fine,
    /// Saved by a newer minor or patch version: loads, but may lose data.
    Warn { saved: String, running: String },
    /// A different major version, or an unreadable version: do not load.
    Incompatible { saved: String, running: String },
    /// The file format is newer than this game knows.
    TooNew { format: u32 },
}

/// Parses `major.minor.patch`, ignoring everything from `+` or `-` on.
fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.split(['+', '-']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Checks a save of `format`, made by `saved_version`, against the running game.
pub fn check(format: u32, saved_version: &str, running_version: &str) -> Compat {
    let incompatible = || Compat::Incompatible {
        saved: saved_version.to_string(),
        running: running_version.to_string(),
    };
    let (Some(saved), Some(running)) = (parse(saved_version), parse(running_version)) else {
        return incompatible();
    };
    // 1.0.0 did not break saves: the 0.x series and 1.x are one family.
    let family = |major: u64| major.max(1);
    if family(saved.0) != family(running.0) {
        return incompatible();
    }
    if format > SAVE_FORMAT {
        return Compat::TooNew { format };
    }
    if saved > running {
        return Compat::Warn {
            saved: saved_version.to_string(),
            running: running_version.to_string(),
        };
    }
    Compat::Fine
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_or_older_versions_of_the_same_major_are_fine() {
        assert_eq!(check(1, "0.1.0", "0.2.0"), Compat::Fine);
        assert_eq!(check(1, "0.2.0+160.abc", "0.2.0+999.def"), Compat::Fine);
    }

    #[test]
    fn a_newer_minor_or_patch_warns() {
        assert!(matches!(check(1, "0.3.0", "0.2.5"), Compat::Warn { .. }));
        assert!(matches!(check(1, "0.2.6", "0.2.5"), Compat::Warn { .. }));
    }

    #[test]
    fn saves_of_the_0_series_load_in_1() {
        assert_eq!(check(1, "0.56.0+9.abc", "1.0.0"), Compat::Fine);
        assert!(matches!(
            check(1, "0.56.0", "2.0.0"),
            Compat::Incompatible { .. }
        ));
    }

    #[test]
    fn a_different_major_is_incompatible_both_ways() {
        assert_eq!(
            check(1, "1.0.0", "2.0.0"),
            Compat::Incompatible {
                saved: "1.0.0".into(),
                running: "2.0.0".into()
            }
        );
        assert!(matches!(
            check(1, "2.0.0", "1.9.9"),
            Compat::Incompatible { .. }
        ));
    }

    #[test]
    fn a_format_the_game_does_not_know_is_too_new() {
        assert_eq!(
            check(SAVE_FORMAT + 1, "0.1.0", "0.1.0"),
            Compat::TooNew {
                format: SAVE_FORMAT + 1
            }
        );
    }

    #[test]
    fn an_unreadable_version_is_incompatible() {
        assert!(matches!(
            check(1, "banana", "0.1.0"),
            Compat::Incompatible { .. }
        ));
    }

    #[test]
    fn edge_cases_of_the_version_text() {
        let bad = |v| matches!(check(1, v, "0.1.0"), Compat::Incompatible { .. });
        assert!(bad("1.0"), "two parts");
        assert!(bad("1.0.0.0"), "four parts");
        assert!(bad("99999999999999999999.0.0"), "number overflow");
        assert!(matches!(check(1, "x", "y"), Compat::Incompatible { .. }));
        assert_eq!(check(1, "0.2.0-beta+5", "0.2.0"), Compat::Fine);
    }

    #[test]
    fn a_different_major_comes_before_a_too_new_format() {
        assert!(matches!(
            check(SAVE_FORMAT + 1, "2.0.0", "1.0.0"),
            Compat::Incompatible { .. }
        ));
        assert!(matches!(
            check(SAVE_FORMAT + 1, "0.9.0", "0.1.0"),
            Compat::TooNew { .. }
        ));
    }
}
