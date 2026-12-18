//! Wwise sound banks: embedded media and the object hierarchy.

use std::collections::BTreeMap;

/// A hierarchy object: its type and body after the id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Object<'a> {
    pub kind: u8,
    pub body: &'a [u8],
}

/// Object types this converter follows.
pub mod kind {
    pub const SOUND: u8 = 2;
    pub const ACTION: u8 = 3;
    pub const EVENT: u8 = 4;
    pub const RANDOM: u8 = 5;
    pub const SWITCH: u8 = 6;
    pub const ACTOR_MIXER: u8 = 7;
    pub const LAYER: u8 = 9;
    pub const MUSIC_SEGMENT: u8 = 10;
    pub const MUSIC_TRACK: u8 = 11;
    pub const MUSIC_SWITCH: u8 = 12;
    pub const MUSIC_PLAYLIST: u8 = 13;
}

/// A sound bank's media and objects, by id.
#[derive(Default, Debug)]
pub struct Bank<'a> {
    pub media: BTreeMap<u32, &'a [u8]>,
    pub objects: BTreeMap<u32, Object<'a>>,
}

impl<'a> Bank<'a> {
    /// Reads the sections this converter needs: `DIDX`, `DATA` and `HIRC`.
    pub fn read(bytes: &'a [u8]) -> Result<Self, String> {
        let word = |b: &[u8], at: usize| {
            b.get(at..at + 4)
                .map(|w| u32::from_le_bytes(w.try_into().expect("4 bytes")))
                .ok_or_else(|| "bank truncated".to_string())
        };
        let mut sections = BTreeMap::new();
        let mut at = 0;
        while at < bytes.len() {
            let tag = bytes.get(at..at + 4).ok_or("bank truncated")?;
            let len = word(bytes, at + 4)? as usize;
            let body = bytes
                .get(at + 8..at + 8 + len)
                .ok_or("bank section truncated")?;
            sections.insert(tag, body);
            at += 8 + len;
        }
        let mut bank = Bank::default();
        if let Some(index) = sections.get(&b"DIDX"[..]) {
            let data = sections
                .get(&b"DATA"[..])
                .ok_or("media index without data")?;
            for entry in index.chunks(12) {
                let (id, offset, size) = (
                    word(entry, 0)?,
                    word(entry, 4)? as usize,
                    word(entry, 8)? as usize,
                );
                let media = data
                    .get(offset..offset + size)
                    .ok_or("media runs past the data")?;
                bank.media.insert(id, media);
            }
        }
        if let Some(hirc) = sections.get(&b"HIRC"[..]) {
            let count = word(hirc, 0)?;
            let mut at = 4;
            for _ in 0..count {
                let kind = *hirc.get(at).ok_or("objects truncated")?;
                let len = word(hirc, at + 1)? as usize;
                let id = word(hirc, at + 5)?;
                let body = hirc
                    .get(at + 9..(at + 5 + len))
                    .filter(|_| len >= 4)
                    .ok_or("object truncated")?;
                bank.objects.insert(id, Object { kind, body });
                at += 5 + len;
            }
        }
        Ok(bank)
    }
}

#[cfg(test)]
pub mod tests {
    use super::{Bank, Object, kind};

    /// A bank with the given embedded media and objects.
    pub fn bank(media: &[(u32, &[u8])], objects: &[(u8, u32, &[u8])]) -> Vec<u8> {
        let mut didx = Vec::new();
        let mut data = Vec::new();
        for (id, bytes) in media {
            didx.extend(id.to_le_bytes());
            didx.extend((data.len() as u32).to_le_bytes());
            didx.extend((bytes.len() as u32).to_le_bytes());
            data.extend(*bytes);
            while data.len() % 16 != 0 {
                data.push(0);
            }
        }
        let mut hirc = (objects.len() as u32).to_le_bytes().to_vec();
        for (kind, id, body) in objects {
            hirc.push(*kind);
            hirc.extend((body.len() as u32 + 4).to_le_bytes());
            hirc.extend(id.to_le_bytes());
            hirc.extend(*body);
        }
        let mut out = Vec::new();
        for (tag, body) in [
            (b"BKHD", vec![172, 0, 0, 0, 1, 0, 0, 0]),
            (b"DIDX", didx),
            (b"DATA", data),
            (b"HIRC", hirc),
        ] {
            out.extend(tag);
            out.extend((body.len() as u32).to_le_bytes());
            out.extend(body);
        }
        out
    }

    #[test]
    fn media_and_objects_are_found_by_id() {
        let bytes = bank(
            &[(7, b"first"), (9, b"second!")],
            &[(kind::EVENT, 100, &[1, 2]), (kind::SOUND, 200, &[3])],
        );
        let bank = Bank::read(&bytes).unwrap();
        assert_eq!(bank.media.get(&7), Some(&&b"first"[..]));
        assert_eq!(bank.media.get(&9), Some(&&b"second!"[..]));
        assert_eq!(
            bank.objects.get(&100),
            Some(&Object {
                kind: kind::EVENT,
                body: &[1, 2]
            })
        );
        assert_eq!(bank.objects[&200].kind, kind::SOUND);
    }

    #[test]
    fn truncated_banks_are_errors() {
        let bytes = bank(&[(7, b"first")], &[(kind::EVENT, 100, &[1, 2])]);
        assert!(Bank::read(&bytes[..bytes.len() - 1]).is_err());
        assert!(Bank::read(&bytes[..30]).is_err());
    }
}
