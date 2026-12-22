//! The Age of Kings' `.drs` archives (`gamedata`, `graphics`, `interfac`,
//! `sounds` and `terrain`): each holds files by resource id. An installed
//! game has them in `GAME/DATA`; the CD keeps them in `GAME/EMPIRES2.CAB`.

use std::collections::BTreeMap;
use std::path::Path;

use super::source::AokSource;

/// The folder of the archives in an installed game.
pub const DATA_DIR: &str = "GAME/DATA";
/// The cabinet on the CD that holds them.
pub const CAB_PATH: &str = "GAME/EMPIRES2.CAB";

/// The bytes of the archive `name` (such as `graphics.drs`), from the
/// installed game, its CD folder or an ISO image of the CD.
pub fn read(aok: &Path, name: &str) -> Result<Vec<u8>, String> {
    let source = AokSource::open(aok)?;
    let in_data = format!("{DATA_DIR}/{name}");
    if source.exists(&in_data) {
        return source.read(&in_data);
    }
    if !source.exists(CAB_PATH) {
        return Err(format!(
            "neither {in_data} nor {CAB_PATH} is in {}",
            aok.display()
        ));
    }
    // The cabinet is about 92 MB: it is read in place, not loaded.
    let mut cabinet =
        cab::Cabinet::new(source.open_file(CAB_PATH)?).map_err(|e| format!("{CAB_PATH}: {e}"))?;
    let entry = format!("data\\{name}");
    let found = cabinet
        .folder_entries()
        .flat_map(|f| f.file_entries())
        .map(|f| f.name().to_string())
        .find(|n| n.replace('/', "\\").eq_ignore_ascii_case(&entry))
        .ok_or_else(|| format!("{CAB_PATH} holds no {entry}"))?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut cabinet
            .read_file(&found)
            .map_err(|e| format!("{CAB_PATH}: {e}"))?,
        &mut bytes,
    )
    .map_err(|e| format!("{CAB_PATH}: {e}"))?;
    Ok(bytes)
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
