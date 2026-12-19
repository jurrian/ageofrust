//! Prints the train locations of the given unit ids: `dump_units_locations GAME_DIR ID...`.

use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;

fn main() {
    let mut args = std::env::args().skip(1);
    let game = std::path::PathBuf::from(args.next().expect("GAME_DIR"));
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    for id in args.map(|a| a.parse::<usize>().unwrap()) {
        // The first civ that has the unit.
        let Some(u) = dat
            .civs
            .iter()
            .find_map(|c| c.units.get(id).cloned().flatten())
        else {
            println!("{id}: none");
            continue;
        };
        let locs: Vec<(i16, i16, i8)> = u
            .creatable
            .as_ref()
            .map(|c| {
                c.train_locations
                    .iter()
                    .map(|l| (l.building_id, l.train_time, l.button_id))
                    .collect()
            })
            .unwrap_or_default();
        println!("{id:5} {:<20} {locs:?}", u.object.tail.name);
    }
}
