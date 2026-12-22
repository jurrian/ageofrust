//! Where converted data goes: one folder for each ruleset and data format, so
//! builds that expect different formats, and the two rulesets, never convert
//! over each other.

use std::path::{Path, PathBuf};

use oar_data::Ruleset;

/// The folder that holds all of the game's converted data on `os` ("linux",
/// "macos", "windows"), from the environment variables `env` gives.
pub fn data_root(os: &str, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let base = match os {
        "windows" => PathBuf::from(env("APPDATA")?),
        "macos" => PathBuf::from(env("HOME")?).join("Library/Application Support"),
        _ => match env("XDG_DATA_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(env("HOME")?).join(".local/share"),
        },
    };
    Some(base.join("ageofrust"))
}

/// The file in the data folder that remembers where The Age of Kings is
/// installed, so the game can convert it without being told again.
pub const AOK_PATH_FILE: &str = "aok-path.txt";

/// Remembers the install at `aok` in the data folder `root`.
pub fn remember_aok(root: &Path, aok: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    std::fs::write(root.join(AOK_PATH_FILE), aok.to_string_lossy().as_bytes())
}

/// Where The Age of Kings is (a folder or an `.iso` file): the path in `from_env` (the
/// `OAR_AOK_PATH` variable) if it holds the game, else the one remembered in
/// the data folder `root`.
pub fn find_aok(root: &Path, from_env: Option<PathBuf>) -> Option<PathBuf> {
    let has_game = |p: &PathBuf| crate::aok::source::has_game(p);
    from_env.filter(has_game).or_else(|| {
        std::fs::read_to_string(root.join(AOK_PATH_FILE))
            .ok()
            .map(|t| PathBuf::from(t.trim()))
            .filter(has_game)
    })
}

/// The folder name for converted data of `ruleset` and data format `format`.
pub fn folder_name(ruleset: Ruleset, format: u32) -> String {
    format!("{}{format}", ruleset.folder_prefix())
}

/// The folder converted data of `ruleset`, in the format this build needs, goes to.
pub fn data_dir(
    os: &str,
    env: impl Fn(&str) -> Option<String>,
    ruleset: Ruleset,
) -> Option<PathBuf> {
    Some(data_root(os, env)?.join(folder_name(ruleset, oar_data::DATA_FORMAT)))
}

/// The format of a converted folder under the old, unnumbered name `de2`: the
/// number in its `format.txt`, 0 when there is none.
fn legacy_format(dir: &Path) -> u32 {
    std::fs::read_to_string(dir.join("format.txt"))
        .ok()
        .and_then(|t| oar_data::parse_format(&t))
        .unwrap_or(0)
}

/// Renames an old unnumbered `de2` folder of format `current` to this build's
/// DE folder, if that does not exist yet: the data moves whole and nothing is
/// converted again. Returns whether it did. Only DE data was ever unnumbered.
pub fn adopt_legacy(root: &Path, current: u32) -> bool {
    let ours = root.join(folder_name(Ruleset::De, current));
    let legacy = root.join("de2");
    legacy.is_dir()
        && !ours.exists()
        && legacy_format(&legacy) == current
        && std::fs::rename(&legacy, &ours).is_ok()
}

/// Tidies the data folders of `ruleset` in `root` for a build of data format
/// `current`, and returns the folders it removed.
///
/// - For DE, an old `de2` folder that already has the current format is
///   renamed to this build's folder, without copying.
/// - Of everything else of the ruleset, this build's folder and the newest
///   other one are kept; older folders, and for DE an old unnumbered `de2`,
///   are removed, as each holds several GB. A build more than one format
///   behind converts again.
///
/// Only folders named `<prefix><number>` of the ruleset, and for DE `de2`, are
/// ever touched; the other ruleset's folders stay as they are.
pub fn tidy(root: &Path, current: u32, ruleset: Ruleset) -> Vec<PathBuf> {
    if ruleset == Ruleset::De {
        adopt_legacy(root, current);
    }
    let ours = root.join(folder_name(ruleset, current));
    // Every converted folder with the format it holds.
    let mut found: Vec<(u32, PathBuf)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            if name == "de2" && ruleset == Ruleset::De {
                found.push((legacy_format(&path), path));
            } else if let Some(n) = name
                .strip_prefix(ruleset.folder_prefix())
                .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|d| d.parse().ok())
            {
                found.push((n, path));
            }
        }
    }
    // The newest folder that is not this build's own stays too.
    let newest_other = found
        .iter()
        .filter(|(_, p)| *p != ours)
        .map(|(n, _)| *n)
        .max();
    let mut removed = Vec::new();
    for (n, path) in found {
        let keep = path == ours || Some(n) == newest_other && n > 0;
        if !keep && std::fs::remove_dir_all(&path).is_ok() {
            removed.push(path);
        }
    }
    removed.sort();
    removed
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use oar_data::Ruleset;

    use super::{data_dir, data_root, find_aok, folder_name, tidy};

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |key| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    #[test]
    fn data_goes_to_a_folder_for_this_data_format() {
        let name = folder_name(Ruleset::De, oar_data::DATA_FORMAT);
        assert_eq!(
            data_dir("linux", env(&[("HOME", "/home/a")]), Ruleset::De),
            Some(PathBuf::from(format!(
                "/home/a/.local/share/ageofrust/{name}"
            )))
        );
        assert_eq!(
            data_dir(
                "linux",
                env(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "/data")]),
                Ruleset::De
            ),
            Some(PathBuf::from(format!("/data/ageofrust/{name}")))
        );
        assert_eq!(
            data_root("macos", env(&[("HOME", "/Users/a")])),
            Some(PathBuf::from(
                "/Users/a/Library/Application Support/ageofrust"
            ))
        );
        assert_eq!(
            data_dir(
                "windows",
                env(&[("APPDATA", "C:\\Users\\a\\AppData")]),
                Ruleset::De
            ),
            Some(
                PathBuf::from("C:\\Users\\a\\AppData")
                    .join("ageofrust")
                    .join(name)
            )
        );
        assert_eq!(data_dir("linux", env(&[]), Ruleset::De), None);
    }

    #[test]
    fn the_age_of_kings_install_is_remembered_and_found_again() {
        let r = root("aok-path");
        let game = r.join("game");
        std::fs::create_dir_all(game.join("GAME/DATA")).unwrap();
        std::fs::write(game.join(crate::aok::DAT_PATH), b"x").unwrap();
        assert_eq!(find_aok(&r, None), None, "nothing remembered yet");
        super::remember_aok(&r, &game).unwrap();
        assert_eq!(find_aok(&r, None), Some(game.clone()));
        let other = r.join("elsewhere");
        assert_eq!(
            find_aok(&r, Some(other)),
            Some(game.clone()),
            "an env path without the game is not used"
        );
        std::fs::remove_dir_all(game.join("GAME")).unwrap();
        assert_eq!(find_aok(&r, None), None, "a remembered path that is gone");
    }

    #[test]
    fn two_formats_have_two_folders() {
        assert_ne!(folder_name(Ruleset::De, 2), folder_name(Ruleset::De, 3));
    }

    fn root(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oar-tidy-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn folder(root: &Path, name: &str, format: Option<u32>) {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("data.ron"), "x").unwrap();
        if let Some(n) = format {
            std::fs::write(d.join("format.txt"), format!("{n}\n")).unwrap();
        }
    }

    fn names(root: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn this_builds_folder_and_the_newest_other_stay_and_the_rest_go() {
        let r = root("keep");
        for n in [1, 2, 3, 5] {
            folder(&r, &folder_name(Ruleset::De, n), Some(n));
        }
        let removed = tidy(&r, 3, Ruleset::De);
        assert_eq!(
            names(&r),
            ["de2-f3", "de2-f5"],
            "this build's and the newest other"
        );
        assert_eq!(removed.len(), 2);
    }

    #[test]
    fn an_older_build_next_to_this_one_keeps_its_folder() {
        let r = root("older");
        for n in [2, 3] {
            folder(&r, &folder_name(Ruleset::De, n), Some(n));
        }
        assert!(
            tidy(&r, 3, Ruleset::De).is_empty(),
            "one older format is not stale yet"
        );
        assert_eq!(names(&r), ["de2-f2", "de2-f3"]);
    }

    #[test]
    fn an_old_unnumbered_folder_of_the_current_format_is_renamed() {
        let r = root("adopt");
        folder(&r, "de2", Some(3));
        let removed = tidy(&r, 3, Ruleset::De);
        assert!(removed.is_empty());
        assert_eq!(names(&r), ["de2-f3"]);
        assert!(
            r.join("de2-f3/data.ron").is_file(),
            "moved whole, not copied or lost"
        );
    }

    #[test]
    fn an_old_unnumbered_folder_of_an_older_format_is_removed() {
        let r = root("legacy");
        folder(&r, "de2", Some(1));
        folder(&r, "de2-f3", Some(3));
        folder(&r, "de2-f2", Some(2));
        tidy(&r, 3, Ruleset::De);
        assert_eq!(
            names(&r),
            ["de2-f2", "de2-f3"],
            "the legacy one was the oldest"
        );
        let r = root("legacy-none");
        folder(&r, "de2", None);
        tidy(&r, 3, Ruleset::De);
        assert!(names(&r).is_empty(), "data before format numbers is stale");
    }

    #[test]
    fn the_two_rulesets_keep_their_own_folders() {
        let r = root("rulesets");
        for n in [1, 2, 3] {
            folder(&r, &folder_name(Ruleset::De, n), Some(n));
            folder(&r, &folder_name(Ruleset::Aok, n), Some(n));
        }
        let removed = tidy(&r, 3, Ruleset::Aok);
        assert_eq!(removed.len(), 1, "only the AoK folder of format 1 went");
        assert_eq!(
            names(&r),
            ["aok-f2", "aok-f3", "de2-f1", "de2-f2", "de2-f3"],
            "DE's folders are not AoK's business"
        );
        tidy(&r, 3, Ruleset::De);
        assert_eq!(names(&r), ["aok-f2", "aok-f3", "de2-f2", "de2-f3"]);
    }

    #[test]
    fn age_of_kings_data_has_a_folder_named_for_it() {
        let name = folder_name(Ruleset::Aok, 13);
        assert_eq!(name, "aok-f13");
        assert_eq!(
            data_dir("linux", env(&[("HOME", "/home/a")]), Ruleset::Aok),
            Some(PathBuf::from(format!(
                "/home/a/.local/share/ageofrust/aok-f{}",
                oar_data::DATA_FORMAT
            )))
        );
    }

    #[test]
    fn nothing_else_in_the_folder_is_touched() {
        let r = root("other");
        folder(&r, "de2-f3", Some(3));
        std::fs::create_dir_all(r.join("saves")).unwrap();
        std::fs::write(r.join("settings.ron"), "x").unwrap();
        std::fs::create_dir_all(r.join("de2-fx")).unwrap();
        std::fs::create_dir_all(r.join("de2-f")).unwrap();
        std::fs::create_dir_all(r.join("de2-backup")).unwrap();
        folder(&r, "de2-f1", Some(1));
        folder(&r, "de2-f2", Some(2));
        tidy(&r, 3, Ruleset::De);
        assert_eq!(
            names(&r),
            [
                "de2-backup",
                "de2-f",
                "de2-f2",
                "de2-f3",
                "de2-fx",
                "saves",
                "settings.ron"
            ],
            "only the stale numbered folder went"
        );
    }

    #[test]
    fn a_missing_folder_is_no_trouble() {
        assert!(tidy(&root("none").join("nowhere"), 3, Ruleset::De).is_empty());
    }
}
