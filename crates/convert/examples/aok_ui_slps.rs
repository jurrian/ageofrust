//! Lists the SLPs of The Age of Kings' `interfac.drs` with their frame
//! counts, and writes every frame of the given ids as PNGs:
//! `aok_ui_slps AOK_DIR OUT_DIR [SLP_ID...]`.
use oar_convert::aok::{drs, slp};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let aok = std::path::Path::new(&a[0]);
    let out = std::path::Path::new(&a[1]);
    std::fs::create_dir_all(out).unwrap();
    let interfac = drs::files(&drs::read(aok, "interfac.drs").unwrap()).unwrap();
    let pal = slp::palette(&interfac[&50500]).unwrap();
    let want: Vec<i32> = a[2..].iter().map(|s| s.parse().unwrap()).collect();
    for (id, bytes) in &interfac {
        if !bytes.starts_with(b"2.0N") {
            continue;
        }
        let Ok(frames) = slp::frames(bytes, &pal) else {
            continue;
        };
        let first = frames.iter().flatten().next();
        println!(
            "{id}: {} frames, first {:?}",
            frames.len(),
            first.map(|f| (f.width, f.height))
        );
        if want.contains(id) {
            for (i, f) in frames.iter().enumerate() {
                let Some(f) = f else { continue };
                let file = std::fs::File::create(out.join(format!("{id}_{i:03}.png"))).unwrap();
                let mut e = png::Encoder::new(file, f.width, f.height);
                e.set_color(png::ColorType::Rgba);
                e.write_header().unwrap().write_image_data(&f.rgba).unwrap();
            }
        }
    }
}
