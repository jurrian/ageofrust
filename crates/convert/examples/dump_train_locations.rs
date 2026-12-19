//! Lists units that DE trains in more than one building, with each
//! building's train time: `dump_train_locations GAME_DIR`.

use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;

fn main() {
    let game = std::path::PathBuf::from(std::env::args().nth(1).expect("GAME_DIR"));
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let civ = &dat.civs[1];
    let mut n = 0;
    for (id, unit) in civ.units.iter().enumerate() {
        let Some(u) = unit else { continue };
        let Some(c) = u.creatable.as_ref() else {
            continue;
        };
        let locations: Vec<(i16, i16)> = c
            .locations()
            .map(|l| (l.building_id, l.train_time))
            .collect();
        if locations.len() < 2 {
            continue;
        }
        n += 1;
        println!(
            "{id:5} {:<28} (building, seconds): {locations:?}",
            u.object.tail.name
        );
    }
    println!(
        "{n} units trained in more than one building (civ {})",
        civ.name
    );
}
