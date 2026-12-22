//! Writes an AoK drs archive as a file: `aok_drs_dump AOK_DIR NAME OUT_FILE`.
use oar_convert::aok::drs;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    std::fs::write(
        &a[2],
        drs::read(std::path::Path::new(&a[0]), &a[1]).unwrap(),
    )
    .unwrap();
}
