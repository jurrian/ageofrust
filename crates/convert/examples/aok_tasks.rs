//! Which task kinds The Age of Kings' units use, and how many units use each:
//! `aok_tasks AOK_DIR`.

use std::collections::BTreeMap;

use oar_convert::aok::AokDat;
use oar_convert::dat::inflate;

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("AOK_DIR"));
    let aok = AokDat::read(
        &inflate(&std::fs::read(dir.join(oar_convert::aok::DAT_PATH)).unwrap()).unwrap(),
    )
    .unwrap();
    let mut kinds: BTreeMap<i16, (usize, Vec<String>)> = BTreeMap::new();
    for (id, tasks) in aok.unit_tasks.iter().enumerate() {
        let Some(tasks) = tasks else { continue };
        let name = aok
            .civs
            .get(1)
            .and_then(|c| c.units.get(id)?.as_ref())
            .map_or("?".to_string(), |u| u.name.clone());
        let mut seen = std::collections::BTreeSet::new();
        for t in tasks {
            if seen.insert(t.action_type) {
                let e = kinds.entry(t.action_type).or_default();
                e.0 += 1;
                if e.1.len() < 5 {
                    e.1.push(name.clone());
                }
            }
        }
    }
    for (kind, (n, sample)) in kinds {
        println!("task {kind:3}: {n:4} units, for example {sample:?}");
    }
}
