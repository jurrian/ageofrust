//! The Age of Kings' own random map scripts. They are in `gamedata.drs`:
//! `random_map.def` (54000), the resource includes (54101 to 54103) and the
//! sixteen maps (54201 to 54218), with the AI scripts beside them (60000
//! and up). An installed game has the file in `GAME/DATA`; the CD keeps it
//! in `GAME/EMPIRES2.CAB`.

use std::collections::BTreeMap;
use std::path::Path;

/// The drs inside an installed game.
pub const DRS_PATH: &str = "GAME/DATA/gamedata.drs";
/// The cabinet on the CD that holds the drs.
pub const CAB_PATH: &str = "GAME/EMPIRES2.CAB";
/// The drs inside the cabinet.
const CAB_ENTRY: &str = "data\\gamedata.drs";

/// The first and last resource ids of the map scripts and their includes.
const SCRIPT_IDS: std::ops::RangeInclusive<i32> = 54000..=54999;

/// The bytes of `gamedata.drs`, from the installed game or from its CD.
pub fn read_drs(aok: &Path) -> Result<Vec<u8>, String> {
    if let Some(path) = find_case(aok, DRS_PATH) {
        return std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()));
    }
    let cab_path = find_case(aok, CAB_PATH)
        .ok_or_else(|| format!("neither {DRS_PATH} nor {CAB_PATH} is in {}", aok.display()))?;
    let file = std::fs::File::open(&cab_path)
        .map_err(|e| format!("cannot open {}: {e}", cab_path.display()))?;
    let mut cabinet =
        cab::Cabinet::new(file).map_err(|e| format!("{}: {e}", cab_path.display()))?;
    let name = cabinet
        .folder_entries()
        .flat_map(|f| f.file_entries())
        .map(|f| f.name().to_string())
        .find(|n| n.replace('/', "\\").eq_ignore_ascii_case(CAB_ENTRY))
        .ok_or_else(|| format!("{} holds no {CAB_ENTRY}", cab_path.display()))?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut cabinet
            .read_file(&name)
            .map_err(|e| format!("{}: {e}", cab_path.display()))?,
        &mut bytes,
    )
    .map_err(|e| format!("{}: {e}", cab_path.display()))?;
    Ok(bytes)
}

/// `rel` under `root`, each part matched without regard to case, as the CD
/// and an install spell their folders differently.
fn find_case(root: &Path, rel: &str) -> Option<std::path::PathBuf> {
    let mut path = root.to_path_buf();
    for part in rel.split('/') {
        let exact = path.join(part);
        path = if exact.exists() {
            exact
        } else {
            std::fs::read_dir(&path)
                .ok()?
                .flatten()
                .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))?
                .path()
        };
    }
    path.is_file().then_some(path)
}

fn le_i32(b: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The files of a drs by resource id, from every table.
pub fn drs_files(drs: &[u8]) -> Result<BTreeMap<i32, Vec<u8>>, String> {
    let bad = || "gamedata.drs is cut short".to_string();
    // 40 bytes of copyright, a 4-byte version and a 12-byte type.
    let tables = le_i32(drs, 56).ok_or_else(bad)?;
    let mut files = BTreeMap::new();
    for t in 0..usize::try_from(tables).map_err(|_| bad())? {
        let at = 64 + 12 * t;
        let offset = usize::try_from(le_i32(drs, at + 4).ok_or_else(bad)?).map_err(|_| bad())?;
        let count = usize::try_from(le_i32(drs, at + 8).ok_or_else(bad)?).map_err(|_| bad())?;
        for i in 0..count {
            let e = offset + 12 * i;
            let id = le_i32(drs, e).ok_or_else(bad)?;
            let start = usize::try_from(le_i32(drs, e + 4).ok_or_else(bad)?).map_err(|_| bad())?;
            let size = usize::try_from(le_i32(drs, e + 8).ok_or_else(bad)?).map_err(|_| bad())?;
            let data = drs.get(start..start + size).ok_or_else(bad)?;
            files.insert(id, data.to_vec());
        }
    }
    Ok(files)
}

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
    let scripts = scripts(&drs_files(&read_drs(aok)?)?);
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
        let scripts = scripts(&drs_files(&read_drs(Path::new(&aok)).unwrap()).unwrap());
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
