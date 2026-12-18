//! The game's version: `major.minor.patch` from the workspace manifest, and the
//! build number from `build.rs`. See "Versioning" in `CLAUDE.md`.

/// The version, such as `0.1.0`: one number for the whole workspace.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Which build: the commits behind it and the short hash, such as
/// `142.8525149`; `unknown` outside a git checkout.
pub const BUILD: &str = env!("OAR_BUILD");

/// The version with its build number as SemVer build metadata:
/// `0.1.0+142.8525149`.
pub fn full() -> String {
    format!("{VERSION}+{BUILD}")
}

/// The title of the game's window: `Age of Rust - 0.4.0`.
pub fn window_title() -> String {
    format!("Age of Rust - {VERSION}")
}

#[cfg(test)]
mod tests {
    use super::{BUILD, VERSION, full, window_title};

    #[test]
    fn the_window_is_titled_with_the_game_name_and_version() {
        assert_eq!(window_title(), format!("Age of Rust - {VERSION}"));
        assert!(window_title().starts_with("Age of Rust - "));
    }

    const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

    /// The version headings of the changelog, such as `Unreleased` and `0.1.0`,
    /// newest first.
    fn headings() -> Vec<&'static str> {
        CHANGELOG
            .lines()
            .filter_map(|line| line.strip_prefix("## ["))
            .filter_map(|rest| rest.split(']').next())
            .collect()
    }

    #[test]
    fn the_version_is_major_minor_patch() {
        let parts: Vec<&str> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "{VERSION}");
        assert!(
            parts
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())),
            "{VERSION}"
        );
    }

    #[test]
    fn the_build_number_is_semver_build_metadata() {
        assert!(!BUILD.is_empty());
        assert!(
            BUILD
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'),
            "{BUILD}"
        );
        assert_eq!(full(), format!("{VERSION}+{BUILD}"));
    }

    #[test]
    fn the_changelog_starts_with_unreleased() {
        assert_eq!(headings().first(), Some(&"Unreleased"));
    }

    #[test]
    fn the_changelog_matches_the_version() {
        let latest = headings()
            .into_iter()
            .find(|h| *h != "Unreleased")
            .expect("the changelog has a version heading");
        assert_eq!(
            latest, VERSION,
            "bump the version and the changelog together (CLAUDE.md, Versioning)"
        );
    }
}
