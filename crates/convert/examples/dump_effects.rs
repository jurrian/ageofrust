//! Prints a few effects of each effect type, with the name of the bundle that
//! holds them: `dump_effects GAME_DIR [TYPE...]`.

use std::collections::BTreeMap;

use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;

fn main() {
    let mut args = std::env::args().skip(1);
    let game = std::path::PathBuf::from(args.next().expect("GAME_DIR"));
    let only: Vec<u8> = args.filter_map(|a| a.parse().ok()).collect();
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let mut shown: BTreeMap<u8, usize> = BTreeMap::new();
    for (i, b) in dat.effect_bundles.iter().enumerate() {
        for e in &b.effects {
            if !only.is_empty() && !only.contains(&e.type_id) {
                continue;
            }
            let n = shown.entry(e.type_id).or_default();
            *n += 1;
            if *n
                <= std::env::var("LIMIT")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(12)
            {
                println!(
                    "type {:3} a {:5} b {:5} c {:5} d {:10} bundle {i} {}",
                    e.type_id, e.attr_a, e.attr_b, e.attr_c, e.attr_d, b.name
                );
            }
        }
    }
    for (t, n) in shown {
        println!("type {t}: {n} effects");
    }
}
