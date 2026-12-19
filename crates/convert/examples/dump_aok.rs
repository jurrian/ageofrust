//! Summarises The Age of Kings' data file: `dump_aok AOK_DIR [UNIT_ID...]`.

use oar_convert::aok::AokDat;
use oar_convert::dat::inflate;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("AOK_DIR"));
    let packed = std::fs::read(dir.join("GAME/DATA/EMPIRES2.DAT")).unwrap();
    let dat = AokDat::read(&inflate(&packed).unwrap()).unwrap();
    println!(
        "{}: {} civs, {} techs, {} effect bundles, {} graphics, {} sounds, {} terrains, {} restrictions",
        dat.version,
        dat.civs.len(),
        dat.techs.len(),
        dat.effect_bundles.len(),
        dat.graphics.iter().flatten().count(),
        dat.sounds.len(),
        dat.terrain_count,
        dat.terrain_restrictions.len()
    );
    let names: Vec<_> = dat.civs.iter().map(|c| c.name.as_str()).collect();
    println!("civs: {names:?}");
    let civ = &dat.civs[1];
    println!(
        "civ 1 {}: {} unit slots, {} units present, {} resource slots",
        civ.name,
        civ.units.len(),
        civ.units.iter().flatten().count(),
        civ.resources.len()
    );
    for id in args.map(|a| a.parse::<usize>().expect("unit id")) {
        let Some(Some(u)) = civ.units.get(id) else {
            println!("unit {id}: none");
            continue;
        };
        println!(
            "unit {id} {}: kind {} hp {} los {} speed {} radius {:?}",
            u.name, u.kind, u.hit_points, u.line_of_sight, u.speed, u.collision_size
        );
        if let Some(c) = &u.combat {
            println!(
                "  attacks {:?} armours {:?} range {} reload {} accuracy {} frame_delay {}",
                c.attacks
                    .iter()
                    .map(|a| (a.class, a.amount))
                    .collect::<Vec<_>>(),
                c.armours
                    .iter()
                    .map(|a| (a.class, a.amount))
                    .collect::<Vec<_>>(),
                c.max_range,
                c.reload_time,
                c.accuracy_percent,
                c.frame_delay
            );
        }
        if let Some(c) = &u.creatable {
            println!(
                "  cost {:?} train {:?}",
                c.costs
                    .iter()
                    .filter(|c| c.flag != 0)
                    .map(|c| (c.kind, c.amount))
                    .collect::<Vec<_>>(),
                (c.train_location.train_time, c.train_location.unit_id)
            );
        }
    }
}
