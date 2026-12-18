//! Reads a real .dat file section by section and reports where each ends.

use oar_convert::dat::{self, graphics};
use oar_convert::reader::Reader;

fn main() {
    let path = std::env::args().nth(1).expect("path to empires2_x2_p1.dat");
    let bytes = dat::inflate(&std::fs::read(path).unwrap()).unwrap();
    let mut r = Reader::new(&bytes);
    println!("version {}", r.fixed_string(8, "version").unwrap());
    let (terrains, restrictions) = graphics::read_terrain_restrictions(&mut r).unwrap();
    println!("{} restrictions over {terrains} terrains, at {}", restrictions.len(), r.offset());
    let colors = graphics::read_player_colors(&mut r).unwrap();
    println!("{} colours, at {}", colors.len(), r.offset());
    let sounds = graphics::read_sounds(&mut r).unwrap();
    println!("{} sounds, first {:?}, at {}", sounds.len(), sounds.iter().flat_map(|s| &s.items).next().map(|i| &i.name), r.offset());
    let graphics = graphics::read_graphics(&mut r).unwrap();
    let present: Vec<_> = graphics.iter().flatten().collect();
    println!("{} graphics ({} present), first {:?}, last {:?}, at {}", graphics.len(), present.len(), present[0].name, present.last().unwrap().name, r.offset());
    let named: Vec<_> = present.iter().filter(|g| !g.name.is_empty()).map(|g| (&g.name, &g.filename)).collect();
    println!("{} named, e.g. {:?}", named.len(), &named[..3.min(named.len())]);
    println!("next: {:?}", &bytes[r.offset()..r.offset() + 32]);
}
