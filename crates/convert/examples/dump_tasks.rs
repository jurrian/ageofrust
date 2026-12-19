//! Prints every task of the given units with its work values, range and
//! search fields: `dump_tasks GAME_DIR UNIT_ID...`.

use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;

fn main() {
    let mut args = std::env::args().skip(1);
    let game = std::path::PathBuf::from(args.next().expect("GAME_DIR"));
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    for id in args.map(|a| a.parse::<usize>().expect("unit id")) {
        let name = dat.civs[1]
            .units
            .get(id)
            .and_then(|u| u.as_ref())
            .map_or("?", |u| u.object.tail.name.as_str());
        println!("== {id} {name}");
        for t in dat
            .unit_tasks
            .get(id)
            .and_then(|t| t.as_ref())
            .into_iter()
            .flatten()
        {
            println!(
                "  kind {:3} class {:4} unit {:5} res in/out {:3}/{:3} mult {:3} wv1 {:8.4} wv2 {:8.4} range {:5.2} search {} {:5.2} target {} combat {} gather {} owner {} carry {} enabled {}",
                t.kind,
                t.class_id,
                t.unit_id,
                t.resource_in,
                t.resource_out,
                t.resource_multiplier,
                t.work_value1,
                t.work_value2,
                t.work_range,
                t.search_mode,
                t.search_time,
                t.enable_targeting,
                t.combat_level_flag,
                t.gather_type,
                t.owner_type,
                t.carry_check,
                t.enabled
            );
        }
    }
}
