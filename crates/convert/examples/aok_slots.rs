//! Prints player resource slots of The Age of Kings' first civilisation: `aok_slots AOK_DIR SLOT...`.
use oar_convert::aok::AokDat;
use oar_convert::dat::inflate;
fn main() {
    let mut a = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(a.next().unwrap());
    let dat = AokDat::read(
        &inflate(&std::fs::read(dir.join("GAME/DATA/EMPIRES2.DAT")).unwrap()).unwrap(),
    )
    .unwrap();
    for s in a.map(|s| s.parse::<usize>().unwrap()) {
        println!("slot {s}: {:?}", dat.civs[1].resources.get(s));
    }
}
