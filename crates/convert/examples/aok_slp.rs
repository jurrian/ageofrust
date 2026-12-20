//! Decodes every sprite of The Age of Kings' `graphics.drs` (and
//! `terrain.drs`) and writes the first frame of the given ids as PNGs:
//! `aok_slp AOK_DIR OUT_DIR [SLP_ID...]`.
use oar_convert::aok::{drs, slp};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let aok = std::path::Path::new(&a[0]);
    let out = std::path::Path::new(&a[1]);
    std::fs::create_dir_all(out).unwrap();
    let interfac = drs::files(&drs::read(aok, "interfac.drs").unwrap()).unwrap();
    let pal = slp::palette(&interfac[&50500]).unwrap();
    let want: Vec<i32> = a[2..].iter().map(|s| s.parse().unwrap()).collect();
    for archive in ["graphics.drs", "terrain.drs"] {
        let files = drs::files(&drs::read(aok, archive).unwrap()).unwrap();
        let (mut ok, mut bad) = (0, Vec::new());
        for (id, bytes) in &files {
            if !bytes.starts_with(b"2.0N") {
                continue;
            }
            match slp::frames(bytes, &pal) {
                Ok(frames) => {
                    ok += 1;
                    if want.contains(id) {
                        let f = frames.iter().flatten().next().unwrap();
                        let file = std::fs::File::create(out.join(format!("{id}.png"))).unwrap();
                        let mut e = png::Encoder::new(file, f.width, f.height);
                        e.set_color(png::ColorType::Rgba);
                        e.write_header().unwrap().write_image_data(&f.rgba).unwrap();
                        println!(
                            "{id}: {} frames, first {}x{}",
                            frames.len(),
                            f.width,
                            f.height
                        );
                    }
                }
                Err(e) => bad.push((*id, e)),
            }
        }
        println!(
            "{archive}: {ok} decoded, {} failed {:?}",
            bad.len(),
            &bad[..bad.len().min(5)]
        );
    }
}
