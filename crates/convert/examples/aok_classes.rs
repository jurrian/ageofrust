//! The unit classes of The Age of Kings (the data's way of saying what a
//! unit is) and how many units are in each: `aok_classes AOK_DIR`.

use std::collections::BTreeMap;

use oar_convert::aok::AokDat;
use oar_convert::dat::inflate;

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("AOK_DIR"));
    let aok = AokDat::read(
        &inflate(&std::fs::read(dir.join(oar_convert::aok::DAT_PATH)).unwrap()).unwrap(),
    )
    .unwrap();
    let mut classes: BTreeMap<i16, (usize, u8, Vec<String>)> = BTreeMap::new();
    for unit in aok.civs[1].units.iter().flatten() {
        let e = classes
            .entry(unit.class)
            .or_insert((0, unit.kind, Vec::new()));
        e.0 += 1;
        if e.2.len() < 4 {
            e.2.push(unit.name.clone());
        }
    }
    for (class, (n, kind, sample)) in classes {
        println!("class {class:3}: {n:4} units, first kind {kind:2}, for example {sample:?}");
    }
}
