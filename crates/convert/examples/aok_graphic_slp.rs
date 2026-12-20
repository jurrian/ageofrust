//! Prints the SLP id and name of The Age of Kings' graphics: `aok_graphic_slp AOK_DIR GRAPHIC_ID...`.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (aok, _) = oar_convert::pipeline::read_aok(std::path::Path::new(&a[0])).unwrap();
    for g in a[1..].iter().map(|s| s.parse::<usize>().unwrap()) {
        if let Some(Some(gr)) = aok.graphics.get(g) {
            println!(
                "{g} {} slp {} angles {} frames {} mirror {}",
                gr.name, gr.slp, gr.angle_count, gr.frame_count, gr.mirroring_mode
            );
        }
    }
}
