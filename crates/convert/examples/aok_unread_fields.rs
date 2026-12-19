//! The audit of unread fields: `aok_unread_fields AOK_DIR [SRC_DIR]`.
//!
//! Every record of AoK's `EMPIRES2.DAT` has a fixed set of fields. A field that
//! takes more than one value across the file's records says something the game
//! does differently from object to object, so it is a mechanic. This tool lists
//! every such field and whether it gets anywhere. The converter copies AoK's
//! records into DE-shaped ones (`aok/adapt.rs`), and the rest of the converter
//! (`SRC_DIR`, default `crates/convert/src`, outside `aok/` and `dat/`) reads
//! those. A field is *not copied* when `adapt.rs` never reads it, and *dropped*
//! when it is copied into a DE field that nothing reads.
//!
//! A field name shared by several records counts as read when any of them is
//! read, so the list can miss a field, never invent one. Output is Markdown.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use oar_convert::aok::AokDat;
use oar_convert::dat::inflate;

/// The folders that only define records, or copy AoK's into DE's.
const NOT_CONSUMERS: [&str; 2] = ["aok", "dat"];

type Seen = BTreeMap<(String, String), BTreeMap<String, usize>>;

/// Adds the fields of one record, printed with `{:#?}`, to `seen`.
fn walk(text: &str, seen: &mut Seen) {
    // Each entry: the record type, and for an open list or `Some(` the field it holds.
    enum Open {
        Record(String),
        List(String, String),
    }
    let mut stack: Vec<Open> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line == "}," || line == "}" || line == ")," || line == ")" || line == "]," || line == "]"
        {
            stack.pop();
            continue;
        }
        let owner = match stack.last() {
            Some(Open::Record(name)) => Some(name.clone()),
            _ => None,
        };
        if let Some(Open::List(record, field)) = stack.last() {
            // An element of a list or a `Some(`: a record, or a plain value.
            if let Some(name) = line.strip_suffix(" {") {
                stack.push(Open::Record(name.to_string()));
            } else {
                let value = line.trim_end_matches(',').to_string();
                *seen
                    .entry((record.clone(), field.clone()))
                    .or_default()
                    .entry(value)
                    .or_default() += 1;
            }
            continue;
        }
        if let Some(head) = line.strip_suffix(" {") {
            // `field: Name {` or a bare `Name {`.
            stack.push(Open::Record(
                head.rsplit(": ").next().unwrap_or(head).to_string(),
            ));
            continue;
        }
        let Some((field, value)) = line.split_once(": ") else {
            continue;
        };
        let Some(record) = owner else { continue };
        if value == "[" || value.ends_with("Some(") {
            stack.push(Open::List(record, field.to_string()));
            continue;
        }
        let value = value.trim_end_matches(',').to_string();
        *seen
            .entry((record, field.to_string()))
            .or_default()
            .entry(value)
            .or_default() += 1;
    }
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("source directory").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Whether `text` has `.field` as a whole word.
fn reads(text: &str, field: &str) -> bool {
    let needle = format!(".{field}");
    text.match_indices(&needle).any(|(at, _)| {
        !text[at + needle.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

/// The DE fields that `adapt` copies AoK's `field` into: the name before the
/// colon on the line that reads `.field`, or on the nearest line above that has one.
fn targets(adapt: &str, field: &str) -> Vec<String> {
    let lines: Vec<&str> = adapt.lines().collect();
    let mut out = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if !reads(line, field) {
            continue;
        }
        for back in 0..=6 {
            let Some(l) = at.checked_sub(back).map(|i| lines[i].trim()) else {
                break;
            };
            if let Some((name, _)) = l.split_once(": ")
                && !name.is_empty()
                && name.chars().all(|c| c.is_alphanumeric() || c == '_')
            {
                out.push(name.to_string());
                break;
            }
        }
    }
    out
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("AOK_DIR"));
    let src = PathBuf::from(args.next().unwrap_or_else(|| "crates/convert/src".into()));
    let aok = AokDat::read(
        &inflate(&std::fs::read(dir.join(oar_convert::aok::DAT_PATH)).unwrap()).unwrap(),
    )
    .unwrap();

    let mut seen = Seen::new();
    for civ in &aok.civs {
        for unit in civ.units.iter().flatten() {
            walk(&format!("{unit:#?}"), &mut seen);
        }
    }
    for task in aok.unit_tasks.iter().flatten().flatten() {
        walk(&format!("{task:#?}"), &mut seen);
    }
    for tech in &aok.techs {
        walk(&format!("{tech:#?}"), &mut seen);
    }
    for bundle in &aok.effect_bundles {
        walk(&format!("{bundle:#?}"), &mut seen);
    }
    for graphic in aok.graphics.iter().flatten() {
        walk(&format!("{graphic:#?}"), &mut seen);
    }
    for terrain in &aok.terrain_block.terrains {
        walk(&format!("{terrain:#?}"), &mut seen);
    }

    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let adapt = std::fs::read_to_string(src.join("aok/adapt.rs")).unwrap();
    let source: String = files
        .iter()
        .filter(|p| {
            !p.strip_prefix(&src)
                .unwrap()
                .components()
                .next()
                .is_some_and(|c| NOT_CONSUMERS.iter().any(|d| c.as_os_str() == *d))
        })
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect::<Vec<_>>()
        .join("\n");

    // Names that several record types share.
    let mut owners: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (record, field) in seen.keys() {
        owners.entry(field).or_default().insert(record);
    }

    let (mut read_n, mut unread_n) = (0, 0);
    let mut unread: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for ((record, field), values) in &seen {
        let nonzero: BTreeMap<&String, &usize> = values
            .iter()
            .filter(|(v, _)| !matches!(v.as_str(), "0" | "0.0" | "-1" | "false" | "\"\"" | "None"))
            .collect();
        if nonzero.is_empty() {
            continue; // never set: no mechanic
        }
        let why = if !reads(&adapt, field) {
            "not copied".to_string()
        } else {
            let to = targets(&adapt, field);
            if to.is_empty() || to.iter().any(|t| reads(&source, t)) {
                read_n += 1;
                continue;
            }
            format!("dropped (into `{}`)", to.join("`, `"))
        };
        unread_n += 1;
        let mut samples: Vec<_> = values.iter().collect();
        samples.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
        let shown: Vec<String> = samples
            .iter()
            .take(5)
            .map(|(v, n)| format!("{v} ×{n}"))
            .collect();
        let shared = if owners[field.as_str()].len() > 1 {
            " (name shared)"
        } else {
            ""
        };
        unread.entry(record).or_default().push(format!(
            "| `{field}`{shared} | {why} | {} | {} |",
            values.len(),
            shown.join(", ")
        ));
    }

    println!("# AoK fields that vary and that get nowhere\n");
    println!(
        "Made by `cargo run -p oar-convert --example aok_unread_fields -- <AoK folder>`. \
         {unread_n} fields get nowhere, {read_n} are read.\n"
    );
    for (record, rows) in unread {
        println!("## {record}\n");
        println!("| Field | What happens | Distinct values | Most common values |");
        println!("|---|---|---|---|");
        for row in rows {
            println!("{row}");
        }
        println!();
    }
}
