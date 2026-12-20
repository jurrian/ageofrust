//! The Age of Kings' own random map scripts. They are in `gamedata.drs`:
//! `random_map.def` (54000), the resource includes (54101 to 54103) and the
//! sixteen maps (54201 to 54218), with the AI scripts beside them (60000
//! and up); see [`super::drs`] for where the file is found.

use std::collections::BTreeMap;
use std::path::Path;

pub use super::drs::files as drs_files;

/// The first and last resource ids of the map scripts and their includes.
const SCRIPT_IDS: std::ops::RangeInclusive<i32> = 54000..=54999;

/// The map scripts and their includes, by the file name the scripts use for
/// them (`#include_drs Arabia.rms 54201`). A script no other names is named
/// after the title in its first comment (`/* ** BLACK FOREST ** */` becomes
/// `Black_Forest.rms`).
pub fn scripts(files: &BTreeMap<i32, Vec<u8>>) -> Vec<(String, String)> {
    let texts: BTreeMap<i32, String> = files
        .iter()
        .filter(|(id, _)| SCRIPT_IDS.contains(id))
        .map(|(&id, b)| {
            (
                id,
                b.iter()
                    .map(|&c| char::from(c))
                    .collect::<String>()
                    .replace('\r', ""),
            )
        })
        .collect();
    let mut names = BTreeMap::new();
    for text in texts.values() {
        for line in text.lines() {
            let mut words = line.split_whitespace();
            if words.next() == Some("#include_drs")
                && let (Some(name), Some(id)) = (words.next(), words.next())
                && let Ok(id) = id.parse::<i32>()
            {
                names.entry(id).or_insert_with(|| name.to_string());
            }
        }
    }
    texts
        .into_iter()
        .filter_map(|(id, text)| {
            let name = names.get(&id).cloned().or_else(|| title(&text))?;
            Some((name, text))
        })
        .collect()
}

/// `Black_Forest.rms` from a first comment `/* ***** BLACK FOREST ***** */`.
fn title(text: &str) -> Option<String> {
    let inner = text.trim_start().strip_prefix("/*")?;
    let inner = &inner[..inner.find("*/")?];
    let words: Vec<String> = inner
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let w = w.to_ascii_lowercase();
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        })
        .collect();
    (!words.is_empty()).then(|| words.join("_") + ".rms")
}

/// Writes The Age of Kings' scripts into `out`; returns how many.
pub fn write_scripts(aok: &Path, out: &Path) -> Result<usize, String> {
    let scripts = scripts(&drs_files(&super::drs::read(aok, "gamedata.drs")?)?);
    std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    for (name, text) in &scripts {
        std::fs::write(out.join(name), text).map_err(|e| format!("cannot write {name}: {e}"))?;
    }
    Ok(scripts.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drs with one table of the given files.
    fn drs(files: &[(i32, &str)]) -> Vec<u8> {
        let mut b = vec![0u8; 56];
        b.extend(1i32.to_le_bytes());
        b.extend(0i32.to_le_bytes());
        let table = 64 + 12;
        b.extend(*b"anib");
        b.extend((table as i32).to_le_bytes());
        b.extend((files.len() as i32).to_le_bytes());
        let mut data_at = table + 12 * files.len();
        for (id, text) in files {
            b.extend(id.to_le_bytes());
            b.extend((data_at as i32).to_le_bytes());
            b.extend((text.len() as i32).to_le_bytes());
            data_at += text.len();
        }
        for (_, text) in files {
            b.extend(text.as_bytes());
        }
        b
    }

    #[test]
    fn scripts_are_named_as_the_scripts_include_them_or_by_their_title() {
        let files = drs_files(&drs(&[
            (54000, "/* types */\r\n#const SHEEP 594\r\n"),
            (
                54201,
                "/* *** ARABIA *** */\n#include_drs random_map.def 54000\n",
            ),
            (
                54204,
                "/* ** BLACK FOREST ** */\n#include_drs random_map.def 54000\n",
            ),
            (54216, "/* ** RANDOM ** */\n#include_drs Arabia.rms 54201\n"),
            (60001, "(defrule)"),
        ]))
        .unwrap();
        let names: Vec<_> = scripts(&files).into_iter().map(|(n, _)| n).collect();
        assert_eq!(
            names,
            [
                "random_map.def",
                "Arabia.rms",
                "Black_Forest.rms",
                "Random.rms"
            ]
        );
        let texts = scripts(&files);
        assert!(!texts[0].1.contains('\r'), "line ends are made plain");
    }
}

#[cfg(test)]
mod real_file {
    use super::*;

    #[test]
    fn the_sixteen_maps_of_the_age_of_kings_are_read() {
        let Some(aok) = std::env::var_os("OAR_AOK_PATH") else {
            return;
        };
        let scripts = scripts(
            &drs_files(&super::super::drs::read(Path::new(&aok), "gamedata.drs").unwrap()).unwrap(),
        );
        let names: Vec<&str> = scripts.iter().map(|(n, _)| n.as_str()).collect();
        for name in [
            "random_map.def",
            "land_resources.inc",
            "Arabia.rms",
            "Black_Forest.rms",
        ] {
            assert!(names.contains(&name), "{name} missing from {names:?}");
        }
        assert_eq!(
            names.iter().filter(|n| n.ends_with(".rms")).count(),
            17,
            "{names:?}"
        );
    }
}
