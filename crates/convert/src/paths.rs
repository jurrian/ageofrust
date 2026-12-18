//! Where converted data goes: one folder for each data format, so builds that
//! expect different formats never convert over each other.

use std::path::{Path, PathBuf};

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

/// The folder name for converted data of data format `format`.
pub fn folder_name(format: u32) -> String {
    format!("de2-f{format}")
}

/// The folder converted DE2 data of the format this build needs goes to.
pub fn data_dir(os: &str, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    Some(data_root(os, env)?.join(folder_name(oar_data::DATA_FORMAT)))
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
/// folder, if that does not exist yet: the data moves whole and nothing is
/// converted again. Returns whether it did.
pub fn adopt_legacy(root: &Path, current: u32) -> bool {
    let ours = root.join(folder_name(current));
    let legacy = root.join("de2");
    legacy.is_dir()
        && !ours.exists()
        && legacy_format(&legacy) == current
        && std::fs::rename(&legacy, &ours).is_ok()
}

/// Tidies the data folder `root` for a build of data format `current`, and
/// returns the folders it removed.
///
/// - An old `de2` folder that already has the current format is renamed to
///   this build's folder, without copying.
/// - Of everything else, this build's folder and the newest other one are
///   kept; older folders, and an old unnumbered `de2`, are removed, as each
///   holds several GB. A build more than one format behind converts again.
///
/// Only folders named `de2` or `de2-f<number>` are ever touched.
pub fn tidy(root: &Path, current: u32) -> Vec<PathBuf> {
    adopt_legacy(root, current);
    let ours = root.join(folder_name(current));
    // Every converted folder with the format it holds.
    let mut found: Vec<(u32, PathBuf)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            if name == "de2" {
                found.push((legacy_format(&path), path));
            } else if let Some(n) = name
                .strip_prefix("de2-f")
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

    use super::{data_dir, data_root, folder_name, tidy};

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |key| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    #[test]
    fn data_goes_to_a_folder_for_this_data_format() {
        let name = folder_name(oar_data::DATA_FORMAT);
        assert_eq!(
            data_dir("linux", env(&[("HOME", "/home/a")])),
            Some(PathBuf::from(format!(
                "/home/a/.local/share/ageofrust/{name}"
            )))
        );
        assert_eq!(
            data_dir(
                "linux",
                env(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "/data")])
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
            data_dir("windows", env(&[("APPDATA", "C:\\Users\\a\\AppData")])),
            Some(
                PathBuf::from("C:\\Users\\a\\AppData")
                    .join("ageofrust")
                    .join(name)
            )
        );
        assert_eq!(data_dir("linux", env(&[])), None);
    }

    #[test]
    fn two_formats_have_two_folders() {
        assert_ne!(folder_name(2), folder_name(3));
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
            folder(&r, &folder_name(n), Some(n));
        }
        let removed = tidy(&r, 3);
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
            folder(&r, &folder_name(n), Some(n));
        }
        assert!(tidy(&r, 3).is_empty(), "one older format is not stale yet");
        assert_eq!(names(&r), ["de2-f2", "de2-f3"]);
    }

    #[test]
    fn an_old_unnumbered_folder_of_the_current_format_is_renamed() {
        let r = root("adopt");
        folder(&r, "de2", Some(3));
        let removed = tidy(&r, 3);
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
        tidy(&r, 3);
        assert_eq!(
            names(&r),
            ["de2-f2", "de2-f3"],
            "the legacy one was the oldest"
        );
        let r = root("legacy-none");
        folder(&r, "de2", None);
        tidy(&r, 3);
        assert!(names(&r).is_empty(), "data before format numbers is stale");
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
        tidy(&r, 3);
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
        assert!(tidy(&root("none").join("nowhere"), 3).is_empty());
    }
}
