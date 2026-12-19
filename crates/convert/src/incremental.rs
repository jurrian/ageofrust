//! Incremental conversion: the slow parts of a conversion (sprites, sounds,
//! interface art) are kept when nothing they depend on has changed.
//!
//! Each such part is a *stage* with a fingerprint of its inputs: the game's
//! files, the names the converter gives (which the part uses), and a version
//! number of the code that exports it. The fingerprints of the stages that
//! were done are in `stamps.ron` in the converted folder. A stage whose
//! fingerprint is unchanged and whose files are all there is kept as it is; a
//! stage another converted folder (of another data format) has with the same
//! fingerprint is linked or copied from there; only the others run again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::map::Report;

/// The file with the stamps of the stages that were done.
pub const STAMPS: &str = "stamps.ron";

/// What a finished stage leaves in the stamps file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    /// The fingerprint of the stage's inputs.
    pub fingerprint: u64,
    /// What the stage left out or changed, to put in the report again when it
    /// is kept.
    pub report: BTreeMap<String, usize>,
}

/// The stamps of one converted folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamps {
    pub stages: BTreeMap<String, Stamp>,
}

impl Stamps {
    /// The stamps in `dir`; none when the file is missing or unreadable.
    pub fn read(dir: &Path) -> Stamps {
        std::fs::read_to_string(dir.join(STAMPS))
            .ok()
            .and_then(|t| ron::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Writes the stamps to `dir`.
    pub fn write(&self, dir: &Path) -> Result<(), String> {
        let text = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())?;
        std::fs::write(dir.join(STAMPS), text).map_err(|e| e.to_string())
    }
}

/// A 64-bit FNV-1a hash: the same on every machine, which `DefaultHasher`
/// does not promise.
#[derive(Clone, Copy, Debug)]
pub struct Fingerprint(u64);

impl Default for Fingerprint {
    fn default() -> Self {
        Fingerprint(0xcbf2_9ce4_8422_2325)
    }
}

impl Fingerprint {
    /// Adds bytes, with their length so that `ab` + `c` differs from `a` + `bc`.
    pub fn with(mut self, bytes: &[u8]) -> Fingerprint {
        for &b in (bytes.len() as u64).to_le_bytes().iter().chain(bytes) {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
        self
    }

    /// Adds the debug text of a value.
    pub fn with_debug(self, value: &impl std::fmt::Debug) -> Fingerprint {
        self.with(format!("{value:?}").as_bytes())
    }

    pub fn finish(self) -> u64 {
        self.0
    }
}

/// How a stage came to be there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The folder already had it for these inputs.
    Kept,
    /// Taken from this other converted folder.
    Reused(PathBuf),
    /// Made now.
    Ran,
}

/// The converted folders of other data formats next to `out`, newest
/// modification first: `de2` and `de2-f<number>`. Only for a folder that is
/// itself named like that, so a folder somewhere else never searches around.
pub fn donors(out: &Path) -> Vec<PathBuf> {
    let named = |name: &str| {
        name == "de2"
            || name
                .strip_prefix("de2-f")
                .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
    };
    let Some(root) = out.parent() else {
        return Vec::new();
    };
    if !out.file_name().is_some_and(|n| named(&n.to_string_lossy())) {
        return Vec::new();
    }
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| named(&e.file_name().to_string_lossy()) && e.path() != out)
        .filter(|e| e.path().join(STAMPS).is_file())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|(_, p)| p).collect()
}

/// Runs the stages of one conversion into `out`.
pub struct Stages {
    out: PathBuf,
    donors: Vec<PathBuf>,
    stamps: Stamps,
}

impl Stages {
    pub fn new(out: &Path, donors: Vec<PathBuf>) -> Stages {
        Stages {
            out: out.to_path_buf(),
            donors,
            stamps: Stamps::read(out),
        }
    }

    /// Makes sure the stage `name`, which leaves `outputs` (paths in the
    /// folder), is there for `fingerprint`: keeps it, reuses it from a donor,
    /// or runs `run`. What the stage left out or changed goes into `report`.
    pub fn stage(
        &mut self,
        name: &str,
        fingerprint: u64,
        outputs: &[&str],
        report: &mut Report,
        run: impl FnOnce(&mut Report) -> Result<(), String>,
    ) -> Result<Outcome, String> {
        let there = |dir: &Path| outputs.iter().all(|o| dir.join(o).exists());
        if let Some(stamp) = self.stamps.stages.get(name)
            && stamp.fingerprint == fingerprint
            && there(&self.out)
        {
            report.merge_counts(&stamp.report);
            return Ok(Outcome::Kept);
        }
        // Whatever is left of an older version of the stage goes.
        for o in outputs {
            remove(&self.out.join(o));
        }
        for donor in &self.donors {
            let stamp = Stamps::read(donor).stages.remove(name);
            let Some(stamp) = stamp.filter(|s| s.fingerprint == fingerprint) else {
                continue;
            };
            if !there(donor) {
                continue;
            }
            let copied = outputs
                .iter()
                .try_for_each(|o| link_or_copy(&donor.join(o), &self.out.join(o)));
            if copied.is_err() {
                for o in outputs {
                    remove(&self.out.join(o));
                }
                continue;
            }
            report.merge_counts(&stamp.report);
            self.stamps.stages.insert(name.to_string(), stamp);
            self.stamps.write(&self.out)?;
            return Ok(Outcome::Reused(donor.clone()));
        }
        let mut own = Report::default();
        run(&mut own)?;
        report.merge_counts(own.counts());
        self.stamps.stages.insert(
            name.to_string(),
            Stamp {
                fingerprint,
                report: own.counts().clone(),
            },
        );
        self.stamps.write(&self.out)?;
        Ok(Outcome::Ran)
    }
}

fn remove(path: &Path) {
    if path.is_dir() {
        let _ = std::fs::remove_dir_all(path);
    } else {
        let _ = std::fs::remove_file(path);
    }
}

/// Puts a copy of `from` (a file or a whole folder) at `to`: a hard link where
/// the system allows it, which takes no room and almost no time, else a copy.
pub fn link_or_copy(from: &Path, to: &Path) -> Result<(), String> {
    if from.is_dir() {
        std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            link_or_copy(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    if std::fs::hard_link(from, to).is_err() {
        std::fs::copy(from, to).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;

    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oar-inc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make(out: &Path, text: &str) -> impl FnOnce(&mut Report) -> Result<(), String> {
        let out = out.to_path_buf();
        let text = text.to_string();
        move |report| {
            std::fs::create_dir_all(out.join("sprites")).unwrap();
            std::fs::write(out.join("sprites/a.txt"), &text).unwrap();
            std::fs::write(out.join("sprites.ron"), "manifest").unwrap();
            report.note("something left out");
            Ok(())
        }
    }

    #[test]
    fn fingerprints_depend_on_every_part_and_its_borders() {
        let f = |a: &[u8], b: &[u8]| Fingerprint::default().with(a).with(b).finish();
        assert_eq!(f(b"ab", b"c"), f(b"ab", b"c"));
        assert_ne!(f(b"ab", b"c"), f(b"a", b"bc"));
        assert_ne!(f(b"ab", b"c"), f(b"ab", b"d"));
    }

    #[test]
    fn a_stage_runs_once_and_is_then_kept() {
        let out = dir("kept");
        let outputs = ["sprites", "sprites.ron"];
        let mut report = Report::default();
        let mut stages = Stages::new(&out, Vec::new());
        let r = stages.stage("sprites", 1, &outputs, &mut report, make(&out, "one"));
        assert_eq!(r, Ok(Outcome::Ran));
        // The same inputs again, in a new run: nothing is made.
        let mut stages = Stages::new(&out, Vec::new());
        let ran = Cell::new(false);
        let mut again = Report::default();
        let r = stages.stage("sprites", 1, &outputs, &mut again, |_| {
            ran.set(true);
            Ok(())
        });
        assert_eq!(r, Ok(Outcome::Kept));
        assert!(!ran.get());
        assert_eq!(
            again.count("something left out"),
            1,
            "the report is kept too"
        );
        assert_eq!(
            std::fs::read_to_string(out.join("sprites/a.txt")).unwrap(),
            "one"
        );
    }

    #[test]
    fn changed_inputs_or_missing_files_run_the_stage_again() {
        let out = dir("changed");
        let outputs = ["sprites", "sprites.ron"];
        let mut report = Report::default();
        let mut stages = Stages::new(&out, Vec::new());
        stages
            .stage("sprites", 1, &outputs, &mut report, make(&out, "one"))
            .unwrap();
        let r = stages.stage("sprites", 2, &outputs, &mut report, make(&out, "two"));
        assert_eq!(r, Ok(Outcome::Ran));
        assert_eq!(
            std::fs::read_to_string(out.join("sprites/a.txt")).unwrap(),
            "two"
        );
        std::fs::remove_file(out.join("sprites.ron")).unwrap();
        let r = stages.stage("sprites", 2, &outputs, &mut report, make(&out, "three"));
        assert_eq!(r, Ok(Outcome::Ran), "a missing file counts as not done");
    }

    #[test]
    fn a_stage_of_another_folder_with_the_same_inputs_is_reused() {
        let root = dir("donor");
        let (old, new) = (root.join("de2-f1"), root.join("de2-f2"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        let outputs = ["sprites", "sprites.ron"];
        let mut report = Report::default();
        Stages::new(&old, Vec::new())
            .stage("sprites", 7, &outputs, &mut report, make(&old, "old"))
            .unwrap();
        assert_eq!(donors(&new), vec![old.clone()]);
        let mut stages = Stages::new(&new, donors(&new));
        let mut got = Report::default();
        let r = stages.stage("sprites", 7, &outputs, &mut got, |_| {
            Err("must not run".into())
        });
        assert_eq!(r, Ok(Outcome::Reused(old.clone())));
        assert_eq!(
            std::fs::read_to_string(new.join("sprites/a.txt")).unwrap(),
            "old"
        );
        assert_eq!(got.count("something left out"), 1);
        // Other inputs: the donor does not help.
        let mut stages = Stages::new(&root.join("de2-f3"), donors(&root.join("de2-f3")));
        std::fs::create_dir_all(root.join("de2-f3")).unwrap();
        let r = stages.stage(
            "sprites",
            8,
            &outputs,
            &mut got,
            make(&root.join("de2-f3"), "x"),
        );
        assert_eq!(r, Ok(Outcome::Ran));
    }

    #[test]
    fn only_folders_named_like_converted_data_have_donors() {
        let root = dir("names");
        let custom = root.join("my-output");
        std::fs::create_dir_all(&custom).unwrap();
        std::fs::create_dir_all(root.join("de2-f1")).unwrap();
        std::fs::write(root.join("de2-f1").join(STAMPS), "()").unwrap();
        assert!(donors(&custom).is_empty());
        assert!(donors(&root.join("de2-f1")).is_empty(), "not itself");
    }
}
