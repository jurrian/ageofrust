//! The text of *The Age of Kings*, from the string table in
//! `GAME/LANGUAGE.DLL` (a Windows resource, type 6, in blocks of 16 strings).

use std::collections::BTreeMap;

use crate::strings::Strings;

const RT_STRING: u32 = 6;

/// A little-endian number at `at`.
fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The sections of a PE file: (virtual address, virtual size, file offset, file size).
fn sections(pe: &[u8]) -> Option<Vec<(u32, u32, u32, u32)>> {
    let header = u32_at(pe, 0x3C)? as usize;
    let count = usize::from(u16_at(pe, header + 6)?);
    let optional = usize::from(u16_at(pe, header + 20)?);
    let first = header + 24 + optional;
    (0..count)
        .map(|i| {
            let s = first + i * 40;
            Some((
                u32_at(pe, s + 12)?,
                u32_at(pe, s + 8)?,
                u32_at(pe, s + 20)?,
                u32_at(pe, s + 16)?,
            ))
        })
        .collect()
}

/// The file offset of a virtual address.
fn offset(sections: &[(u32, u32, u32, u32)], rva: u32) -> Option<usize> {
    sections
        .iter()
        .find(|&&(va, vsize, _, rsize)| rva >= va && rva < va + vsize.max(rsize))
        .map(|&(va, _, raw, _)| (raw + (rva - va)) as usize)
}

/// The entries of the resource directory at `dir` (relative to the resource
/// section): (name or id, offset of what it leads to, whether that is a subdirectory).
fn entries(pe: &[u8], base: usize, dir: u32) -> Option<Vec<(u32, u32, bool)>> {
    let at = base + dir as usize;
    let named = usize::from(u16_at(pe, at + 12)?);
    let ids = usize::from(u16_at(pe, at + 14)?);
    (0..named + ids)
        .map(|i| {
            let e = at + 16 + i * 8;
            let name = u32_at(pe, e)?;
            let target = u32_at(pe, e + 4)?;
            Some((
                name & 0x7fff_ffff,
                target & 0x7fff_ffff,
                target & 0x8000_0000 != 0,
            ))
        })
        .collect()
}

/// Every string in the file's string table, by string id.
pub fn read_strings(pe: &[u8]) -> Result<BTreeMap<u32, String>, String> {
    let bad = || "the language file has no readable string table".to_string();
    let sections = sections(pe).ok_or_else(bad)?;
    let directory = u32_at(
        pe,
        u32_at(pe, 0x3C).ok_or_else(bad)? as usize + 24 + 96 + 2 * 8,
    )
    .ok_or_else(bad)?;
    let base = offset(&sections, directory).ok_or_else(bad)?;
    let mut out = BTreeMap::new();
    let (_, types, _) = entries(pe, base, 0)
        .ok_or_else(bad)?
        .into_iter()
        .find(|&(id, _, dir)| id == RT_STRING && dir)
        .ok_or_else(bad)?;
    for (block, blocks, is_dir) in entries(pe, base, types).ok_or_else(bad)? {
        if !is_dir {
            continue;
        }
        for (_, leaf, _) in entries(pe, base, blocks).ok_or_else(bad)? {
            let data = base + leaf as usize;
            let rva = u32_at(pe, data).ok_or_else(bad)?;
            let size = u32_at(pe, data + 4).ok_or_else(bad)? as usize;
            let start = offset(&sections, rva).ok_or_else(bad)?;
            let bytes = pe.get(start..start + size).ok_or_else(bad)?;
            let mut at = 0;
            for index in 0..16u32 {
                let Some(len) = u16_at(bytes, at) else { break };
                at += 2;
                let end = at + usize::from(len) * 2;
                let units: Vec<u16> = bytes
                    .get(at..end)
                    .ok_or_else(bad)?
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                at = end;
                if len > 0 {
                    out.insert((block - 1) * 16 + index, String::from_utf16_lossy(&units));
                }
            }
        }
    }
    Ok(out)
}

/// The strings in the form the converter reads them.
pub fn strings(pe: &[u8]) -> Result<Strings, String> {
    let text = read_strings(pe)?
        .into_iter()
        .map(|(id, s)| {
            format!(
                "{id} \"{}\"\n",
                s.replace('\\', "\\\\").replace('"', "\\\"")
            )
        })
        .collect::<String>();
    Ok(Strings::parse(&text))
}

#[cfg(test)]
mod tests {
    use super::read_strings;

    #[test]
    fn a_file_without_a_string_table_is_an_error() {
        assert!(read_strings(&[0; 16]).is_err());
        assert!(read_strings(b"MZ").is_err());
    }

    /// Reads the original game's language file when `OAR_AOK_PATH` names its folder.
    #[test]
    fn the_installed_language_file_has_the_unit_names() {
        let Some(game) = std::env::var_os("OAR_AOK_PATH") else {
            eprintln!("skipped: set OAR_AOK_PATH to the Age of Kings folder");
            return;
        };
        let pe = std::fs::read(std::path::Path::new(&game).join("GAME/LANGUAGE.DLL")).unwrap();
        let strings = read_strings(&pe).unwrap();
        assert!(strings.len() > 1000, "{} strings", strings.len());
        assert!(strings.values().any(|s| s == "Villager"), "no Villager");
        assert!(strings.values().any(|s| s == "Feudal Age"), "no Feudal Age");
    }
}
