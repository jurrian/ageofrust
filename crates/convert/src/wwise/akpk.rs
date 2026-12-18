//! AKPK packages: sound banks and streamed media by id.

use std::collections::BTreeMap;

/// A package: where each bank and stream is in the file's bytes.
pub struct Package<'a> {
    bytes: &'a [u8],
    banks: BTreeMap<u64, (usize, usize)>,
    streams: BTreeMap<u64, (usize, usize)>,
}

fn word(bytes: &[u8], at: usize) -> Result<u32, String> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")))
        .ok_or_else(|| format!("package ends at {at}"))
}

/// Reads a lookup table of `size` bytes at `at`: entries of id, block
/// size, size, start block and language; ids are 64-bit if the size says so.
fn table(bytes: &[u8], at: usize, size: usize) -> Result<BTreeMap<u64, (usize, usize)>, String> {
    let count = word(bytes, at)? as usize;
    let wide = size == 4 + count * 24;
    if !wide && size != 4 + count * 20 {
        return Err(format!("a table of {count} entries cannot be {size} bytes"));
    }
    let mut entries = BTreeMap::new();
    let mut p = at + 4;
    for _ in 0..count {
        let id = if wide {
            u64::from(word(bytes, p)?) | u64::from(word(bytes, p + 4)?) << 32
        } else {
            u64::from(word(bytes, p)?)
        };
        let q = p + if wide { 8 } else { 4 };
        let (block, length, start) = (
            word(bytes, q)? as usize,
            word(bytes, q + 4)? as usize,
            word(bytes, q + 8)? as usize,
        );
        let offset = start
            .checked_mul(block.max(1))
            .ok_or("entry offset overflows")?;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > bytes.len())
        {
            return Err(format!("entry {id} lies past the end of the package"));
        }
        entries.insert(id, (offset, length));
        p = q + 16;
    }
    Ok(entries)
}

impl<'a> Package<'a> {
    /// Reads a package's tables.
    pub fn read(bytes: &'a [u8]) -> Result<Package<'a>, String> {
        if bytes.get(..4) != Some(b"AKPK") {
            return Err("not an AKPK package".into());
        }
        let lang = word(bytes, 12)? as usize;
        let banks_size = word(bytes, 16)? as usize;
        let streams_size = word(bytes, 20)? as usize;
        let banks_at = 28 + lang;
        let banks = table(bytes, banks_at, banks_size)?;
        let streams = table(bytes, banks_at + banks_size, streams_size)?;
        Ok(Package {
            bytes,
            banks,
            streams,
        })
    }

    fn get(&self, entry: Option<&(usize, usize)>) -> Option<&'a [u8]> {
        entry.map(|&(at, len)| &self.bytes[at..at + len])
    }

    /// The bank with this id.
    pub fn bank(&self, id: u64) -> Option<&'a [u8]> {
        self.get(self.banks.get(&id))
    }

    /// The streamed media with this id.
    pub fn stream(&self, id: u64) -> Option<&'a [u8]> {
        self.get(self.streams.get(&id))
    }

    /// The banks' ids.
    pub fn bank_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.banks.keys().copied()
    }

    /// The streams' ids.
    pub fn stream_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.streams.keys().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::Package;

    /// A version 1 package with one bank and two streams.
    pub fn package() -> Vec<u8> {
        let lang: Vec<u8> = [1u32.to_le_bytes(), 12u32.to_le_bytes(), 0u32.to_le_bytes()]
            .concat()
            .into_iter()
            .chain(*b"s\0f\0x\0\0\0")
            .collect();
        let entry = |id: u32, size: u32, start: u32| {
            [id, 1, size, start, 0]
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<u8>>()
        };
        let header_rest = 4 * 5 + lang.len() + (4 + 20) + (4 + 40) + 4;
        let data_start = 8 + header_rest as u32;
        let banks: Vec<u8> = 1u32
            .to_le_bytes()
            .into_iter()
            .chain(entry(77, 4, data_start))
            .collect();
        let streams: Vec<u8> = 2u32
            .to_le_bytes()
            .into_iter()
            .chain(entry(5, 3, data_start + 4))
            .chain(entry(9, 2, data_start + 7))
            .collect();
        let mut b = b"AKPK".to_vec();
        b.extend(u32::try_from(header_rest).unwrap().to_le_bytes());
        for v in [
            1u32,
            lang.len() as u32,
            banks.len() as u32,
            streams.len() as u32,
            4,
        ] {
            b.extend(v.to_le_bytes());
        }
        b.extend(lang);
        b.extend(banks);
        b.extend(streams);
        b.extend(0u32.to_le_bytes());
        b.extend(b"BANKabcde");
        b
    }

    #[test]
    fn packages_list_banks_and_streams() {
        let bytes = package();
        let p = Package::read(&bytes).unwrap();
        assert_eq!(p.bank(77), Some(&b"BANK"[..]));
        assert_eq!(p.stream(5), Some(&b"abc"[..]));
        assert_eq!(p.stream(9), Some(&b"de"[..]));
        assert_eq!(p.stream(1), None);
        assert_eq!(p.stream_ids().collect::<Vec<_>>(), vec![5, 9]);
    }

    #[test]
    fn bad_packages_are_errors() {
        let bytes = package();
        assert!(Package::read(&bytes[..20]).is_err());
        assert!(Package::read(b"RIFF....").is_err());
        let mut out_of_range = bytes.clone();
        out_of_range.truncate(bytes.len() - 3);
        assert!(
            Package::read(&out_of_range).is_err(),
            "an entry past the end"
        );
    }
}
