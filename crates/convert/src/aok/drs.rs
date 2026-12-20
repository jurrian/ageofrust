//! The Age of Kings' `.drs` archives (`gamedata`, `graphics`, `interfac`,
//! `sounds` and `terrain`): each holds files by resource id. An installed
//! game has them in `GAME/DATA`; the CD keeps them in `GAME/EMPIRES2.CAB`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The folder of the archives in an installed game.
pub const DATA_DIR: &str = "GAME/DATA";
/// The cabinet on the CD that holds them.
pub const CAB_PATH: &str = "GAME/EMPIRES2.CAB";

/// The bytes of the archive `name` (such as `graphics.drs`), from the
/// installed game or from its CD.
pub fn read(aok: &Path, name: &str) -> Result<Vec<u8>, String> {
    if let Some(path) = find_case(aok, &format!("{DATA_DIR}/{name}")) {
        return std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()));
    }
    let cab_path = find_case(aok, CAB_PATH).ok_or_else(|| {
        format!(
            "neither {DATA_DIR}/{name} nor {CAB_PATH} is in {}",
            aok.display()
        )
    })?;
    let file = std::fs::File::open(&cab_path)
        .map_err(|e| format!("cannot open {}: {e}", cab_path.display()))?;
    let mut cabinet =
        cab::Cabinet::new(file).map_err(|e| format!("{}: {e}", cab_path.display()))?;
    let entry = format!("data\\{name}");
    let found = cabinet
        .folder_entries()
        .flat_map(|f| f.file_entries())
        .map(|f| f.name().to_string())
        .find(|n| n.replace('/', "\\").eq_ignore_ascii_case(&entry))
        .ok_or_else(|| format!("{} holds no {entry}", cab_path.display()))?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut cabinet
            .read_file(&found)
            .map_err(|e| format!("{}: {e}", cab_path.display()))?,
        &mut bytes,
    )
    .map_err(|e| format!("{}: {e}", cab_path.display()))?;
    Ok(bytes)
}

/// `rel` under `root`, each part matched without regard to case, as the CD
/// and an install spell their folders differently.
fn find_case(root: &Path, rel: &str) -> Option<PathBuf> {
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
pub fn files(drs: &[u8]) -> Result<BTreeMap<i32, Vec<u8>>, String> {
    let bad = || "the drs archive is cut short".to_string();
    let size = |v: Option<i32>| usize::try_from(v.ok_or_else(bad)?).map_err(|_| bad());
    // 40 bytes of copyright, a 4-byte version and a 12-byte type.
    let tables = size(le_i32(drs, 56))?;
    let mut files = BTreeMap::new();
    for t in 0..tables {
        let at = 64 + 12 * t;
        let offset = size(le_i32(drs, at + 4))?;
        let count = size(le_i32(drs, at + 8))?;
        for i in 0..count {
            let e = offset + 12 * i;
            let id = le_i32(drs, e).ok_or_else(bad)?;
            let start = size(le_i32(drs, e + 4))?;
            let len = size(le_i32(drs, e + 8))?;
            files.insert(id, drs.get(start..start + len).ok_or_else(bad)?.to_vec());
        }
    }
    Ok(files)
}
