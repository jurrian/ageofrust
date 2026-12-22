//! Where The Age of Kings' files are read from: an installed folder, the
//! CD's folder, or an `.iso` image of the CD, which is read in place (ISO 9660,
//! with Joliet's names when the disc has them) without being mounted.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// A readable, seekable file: a plain file, or a part of an image.
pub trait ReadSeek: Read + Seek {}
impl<T: Read + Seek> ReadSeek for T {}

/// A folder or an ISO image holding the game's files, named by `/`-separated
/// paths such as `GAME/DATA/EMPIRES2.DAT`, matched without regard to case.
#[derive(Clone, Debug)]
pub enum AokSource {
    Folder(PathBuf),
    Iso(Iso),
}

impl AokSource {
    /// The source at `path`: a folder, or a file taken to be an ISO image.
    pub fn open(path: &Path) -> Result<Self, String> {
        if path.is_dir() {
            Ok(AokSource::Folder(path.to_path_buf()))
        } else if path.is_file() {
            Iso::open(path).map(AokSource::Iso)
        } else {
            Err(format!("{} is not a folder or an ISO file", path.display()))
        }
    }

    /// Whether the file `rel` is there.
    pub fn exists(&self, rel: &str) -> bool {
        match self {
            AokSource::Folder(root) => find_case(root, rel).is_some(),
            AokSource::Iso(iso) => iso.find(rel).is_ok_and(|e| e.is_some()),
        }
    }

    /// The file `rel`, to be read as a stream.
    pub fn open_file(&self, rel: &str) -> Result<Box<dyn ReadSeek>, String> {
        match self {
            AokSource::Folder(root) => {
                let path = find_case(root, rel)
                    .ok_or_else(|| format!("{rel} is not in {}", root.display()))?;
                let file = File::open(&path)
                    .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
                Ok(Box::new(file))
            }
            AokSource::Iso(iso) => iso.open_file(rel),
        }
    }

    /// All the bytes of the file `rel`.
    pub fn read(&self, rel: &str) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        self.open_file(rel)?
            .read_to_end(&mut bytes)
            .map_err(|e| format!("cannot read {rel}: {e}"))?;
        Ok(bytes)
    }
}

/// Whether `path` is a folder or an image with The Age of Kings' data file in it.
pub fn has_game(path: &Path) -> bool {
    AokSource::open(path).is_ok_and(|s| s.exists(super::DAT_PATH))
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

const SECTOR: u64 = 2048;

/// A file or folder in an image: its first block, its size and whether it is a folder.
#[derive(Clone, Copy, Debug)]
struct Extent {
    lba: u64,
    size: u64,
    dir: bool,
}

/// An ISO 9660 image on disk. Only the tree's root is kept; folders are read
/// as they are walked.
#[derive(Clone, Debug)]
pub struct Iso {
    path: PathBuf,
    joliet: bool,
    block: u64,
    root: Extent,
}

impl Iso {
    /// Reads the image's volume descriptors; Joliet's, which keep long names, win.
    pub fn open(path: &Path) -> Result<Self, String> {
        let bad = || format!("{} is not an ISO 9660 image", path.display());
        let mut file =
            File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        let mut found: Option<(bool, u64, Extent)> = None;
        for n in 16..64 {
            let mut d = [0u8; SECTOR as usize];
            file.seek(SeekFrom::Start(n * SECTOR))
                .and_then(|_| file.read_exact(&mut d))
                .map_err(|_| bad())?;
            if &d[1..6] != b"CD001" {
                return Err(bad());
            }
            let joliet = d[0] == 2 && [b"%/@", b"%/C", b"%/E"].iter().any(|e| &d[88..91] == *e);
            match d[0] {
                255 => break,
                1 | 2 if (d[0] == 1 || joliet) && (joliet || found.is_none()) => {
                    let block = u64::from(u16::from_le_bytes([d[128], d[129]]));
                    found = Some((
                        joliet,
                        block.max(1),
                        record(&d[156..190]).ok_or_else(bad)?.1,
                    ));
                }
                _ => {}
            }
        }
        let (joliet, block, root) = found.ok_or_else(bad)?;
        Ok(Iso {
            path: path.to_path_buf(),
            joliet,
            block,
            root,
        })
    }

    fn children(&self, file: &mut File, dir: Extent) -> Result<Vec<(String, Extent)>, String> {
        let mut data = vec![0; dir.size as usize];
        file.seek(SeekFrom::Start(dir.lba * self.block))
            .and_then(|_| file.read_exact(&mut data))
            .map_err(|e| format!("{}: {e}", self.path.display()))?;
        let mut out = Vec::new();
        let mut at = 0;
        while at < data.len() {
            let len = data[at] as usize;
            if len == 0 {
                // Records do not cross a sector: skip to the next one.
                at = (at / SECTOR as usize + 1) * SECTOR as usize;
                continue;
            }
            let rec = data.get(at..at + len).ok_or("a cut-short ISO folder")?;
            if let Some((name, extent)) = record_named(rec, self.joliet) {
                out.push((name, extent));
            }
            at += len;
        }
        Ok(out)
    }

    fn find(&self, rel: &str) -> Result<Option<Extent>, String> {
        let mut file = File::open(&self.path)
            .map_err(|e| format!("cannot open {}: {e}", self.path.display()))?;
        let mut at = self.root;
        for part in rel.split('/') {
            if !at.dir {
                return Ok(None);
            }
            match self
                .children(&mut file, at)?
                .into_iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(part))
            {
                Some((_, e)) => at = e,
                None => return Ok(None),
            }
        }
        Ok((!at.dir).then_some(at))
    }

    fn open_file(&self, rel: &str) -> Result<Box<dyn ReadSeek>, String> {
        let e = self
            .find(rel)?
            .ok_or_else(|| format!("{rel} is not in {}", self.path.display()))?;
        let file = File::open(&self.path)
            .map_err(|e| format!("cannot open {}: {e}", self.path.display()))?;
        Ok(Box::new(Section {
            file,
            start: e.lba * self.block,
            len: e.size,
            pos: 0,
        }))
    }
}

/// A directory record: its raw name bytes and where it points.
fn record(rec: &[u8]) -> Option<(&[u8], Extent)> {
    let name_len = *rec.get(32)? as usize;
    let name = rec.get(33..33 + name_len)?;
    let u32_at = |i: usize| {
        rec.get(i..i + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
    };
    Some((
        name,
        Extent {
            lba: u64::from(u32_at(2)?),
            size: u64::from(u32_at(10)?),
            dir: rec.get(25)? & 2 != 0,
        },
    ))
}

/// A record with its name as text: Joliet's UCS-2, or plain names; a `;1`
/// version and a lone trailing dot are dropped. `.` and `..` have no name.
fn record_named(rec: &[u8], joliet: bool) -> Option<(String, Extent)> {
    let (raw, extent) = record(rec)?;
    if raw == [0] || raw == [1] {
        return None;
    }
    let mut name = if joliet {
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };
    if let Some(i) = name.rfind(';') {
        name.truncate(i);
    }
    if name.ends_with('.') {
        name.pop();
    }
    Some((name, extent))
}

/// A byte range of a file as a file of its own.
struct Section {
    file: File,
    start: u64,
    len: u64,
    pos: u64,
}

impl Read for Section {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.len.saturating_sub(self.pos);
        let n = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        if n == 0 {
            return Ok(0);
        }
        self.file.seek(SeekFrom::Start(self.start + self.pos))?;
        let got = self.file.read(&mut buf[..n])?;
        self.pos += got as u64;
        Ok(got)
    }
}

impl Seek for Section {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let target = match to {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::End(d) => i128::from(self.len) + i128::from(d),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
        };
        self.pos = u64::try_from(target)
            .map_err(|_| std::io::Error::other("seek before the start of the file"))?;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One directory record, with `name` as Joliet's UCS-2 when `joliet`.
    fn rec(name: &str, lba: u32, size: u32, dir: bool, joliet: bool) -> Vec<u8> {
        let raw: Vec<u8> = if joliet {
            name.encode_utf16().flat_map(u16::to_be_bytes).collect()
        } else {
            name.as_bytes().to_vec()
        };
        let mut r = vec![0u8; 33 + raw.len()];
        r[0] = r.len() as u8;
        r[2..6].copy_from_slice(&lba.to_le_bytes());
        r[10..14].copy_from_slice(&size.to_le_bytes());
        r[25] = if dir { 2 } else { 0 };
        r[32] = raw.len() as u8;
        r[33..].copy_from_slice(&raw);
        r
    }

    /// An image with `GAME/DATA/EMPIRES2.DAT` (plain names, `;1` versions, upper case).
    #[test]
    fn a_file_deep_in_an_image_is_read_by_any_case() {
        let sector = |recs: Vec<Vec<u8>>| {
            let mut s = vec![0u8; 2048];
            let mut at = 0;
            for r in recs {
                s[at..at + r.len()].copy_from_slice(&r);
                at += r.len();
            }
            s
        };
        let mut pvd = vec![0u8; 2048];
        pvd[0] = 1;
        pvd[1..6].copy_from_slice(b"CD001");
        pvd[128..130].copy_from_slice(&2048u16.to_le_bytes());
        pvd[156..190].copy_from_slice(&rec("\0", 20, 2048, true, false)[..34]);
        let mut term = vec![0u8; 2048];
        term[0] = 255;
        term[1..6].copy_from_slice(b"CD001");
        let mut image = vec![0u8; 16 * 2048];
        image.extend(pvd);
        image.extend(term);
        image.extend(vec![0u8; 2 * 2048]); // sectors 18, 19
        image.extend(sector(vec![rec("GAME", 21, 2048, true, false)])); // 20: root
        image.extend(sector(vec![rec("DATA", 22, 2048, true, false)])); // 21: GAME
        image.extend(sector(vec![rec("EMPIRES2.DAT;1", 23, 5, false, false)])); // 22: DATA
        image.extend(sector(vec![])); // 23: the file
        let at = image.len() - 2048;
        image[at..at + 5].copy_from_slice(b"hello");
        let path = std::env::temp_dir().join(format!("oar-iso-test-{}.iso", std::process::id()));
        std::fs::write(&path, &image).unwrap();
        let source = AokSource::open(&path).unwrap();
        assert!(has_game(&path));
        assert_eq!(source.read("game/data/empires2.dat").unwrap(), b"hello");
        assert!(!source.exists("GAME/DATA/OTHER.DRS"));
        let _ = std::fs::remove_file(&path);
    }
}
