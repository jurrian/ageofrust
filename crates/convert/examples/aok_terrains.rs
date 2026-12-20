//! Prints The Age of Kings' terrains: `aok_terrains AOK_DIR`.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (aok, _) = oar_convert::pipeline::read_aok(std::path::Path::new(&a[0])).unwrap();
    let art = oar_convert::aok::art::Art::read(std::path::Path::new(&a[0])).unwrap();
    for (i, t) in aok.terrain_block.terrains.iter().enumerate() {
        let frames = art
            .terrain
            .get(&t.slp)
            .and_then(|b| oar_convert::aok::slp::frames(b, &art.palette).ok())
            .map(|f| f.len());
        println!(
            "{i} {} enabled {} file {:?} slp {} frames {:?} draw {} dims {:?}",
            t.name, t.enabled, t.file_name, t.slp, frames, t.terrain_to_draw, t.terrain_dimensions
        );
    }
}
