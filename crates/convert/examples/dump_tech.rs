//! Prints the head of technologies: `dump_tech GAME_DIR ID...`.

use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;

fn main() {
    let mut args = std::env::args().skip(1);
    let game = std::path::PathBuf::from(args.next().expect("GAME_DIR"));
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let rest: Vec<String> = args.collect();
    if rest.first().map(String::as_str) == Some("buildings") {
        // The tech each building researches when it is finished.
        for (id, u) in dat.civs[1].units.iter().enumerate() {
            let Some(u) = u else { continue };
            if let Some(b) = &u.building
                && b.research_id >= 0
            {
                let t = &dat.techs[b.research_id as usize];
                println!(
                    "{id} {:?} -> tech {} {:?}",
                    u.object.tail.name, b.research_id, t.name
                );
            }
        }
        return;
    }
    if rest.first().map(String::as_str) == Some("effect") {
        // The techs that use an effect bundle.
        let wanted: Vec<i16> = rest[1..].iter().filter_map(|a| a.parse().ok()).collect();
        for (id, t) in dat.techs.iter().enumerate() {
            if wanted.contains(&t.head.tech_effect_id) {
                println!(
                    "tech {id} {:?} civ {} requires {:?} count {} costs {:?} location {}",
                    t.name,
                    t.head.civilization_id,
                    t.head.required_techs,
                    t.head.required_tech_count,
                    t.head
                        .research_costs
                        .iter()
                        .map(|c| c.amount)
                        .collect::<Vec<_>>(),
                    t.location.research_location_id
                );
            }
        }
        return;
    }
    if rest.first().map(String::as_str) == Some("tree") {
        let wanted: Vec<i32> = rest[1..].iter().filter_map(|a| a.parse().ok()).collect();
        for b in &dat.tech_tree.buildings {
            if wanted.contains(&b.id) {
                println!(
                    "building {} status {} enabling {} required {:?}",
                    b.id, b.status, b.enabling_research, b
                );
            }
        }
        for u in &dat.tech_tree.units {
            if wanted.contains(&u.id) {
                println!(
                    "unit {} enabling {} required {}",
                    u.id, u.enabling_research, u.required_research
                );
            }
        }
        return;
    }
    for id in rest.iter().filter_map(|a| a.parse::<usize>().ok()) {
        let t = &dat.techs[id];
        println!("tech {id}: {t:#?}");
    }
}
