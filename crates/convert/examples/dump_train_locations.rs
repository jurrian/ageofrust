//! Lists units with more than one train location, decoding DE's layout
//! (count x {train time i16, building i16, button u8, hotkey i32}) from the
//! fields the converter reads as a head plus "variants".

use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;

fn main() {
    let game = std::path::PathBuf::from(std::env::args().nth(1).expect("GAME_DIR"));
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let civ = &dat.civs[1];
    let mut n = 0;
    for (id, unit) in civ.units.iter().enumerate() {
        let Some(u) = unit else { continue };
        let Some(c) = u.creatable.as_ref() else { continue };
        if c.variants.is_empty() {
            continue;
        }
        n += 1;
        let mut locs = vec![(c.head.creation_time, c.head.train_location_id, c.head.creation_button_id)];
        for v in &c.variants {
            locs.push((v.unknown_2, v.unknown_3, v.unknown_4));
        }
        if n <= 25 {
            println!("{id:5} {:<28} {:?}", u.object.tail.name, locs);
        }
    }
    println!("{n} units with more than one train location (civ {})", civ.name);
}
