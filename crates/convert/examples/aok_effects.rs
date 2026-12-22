//! Prints The Age of Kings' effects by technology: `aok_effects AOK_DIR [TYPE...]`.

use oar_convert::aok::AokDat;
use oar_convert::dat::inflate;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("AOK_DIR"));
    let only: Vec<u8> = args.filter_map(|a| a.parse().ok()).collect();
    let packed = std::fs::read(dir.join("GAME/DATA/EMPIRES2.DAT")).unwrap();
    let dat = AokDat::read(&inflate(&packed).unwrap()).unwrap();
    let unit = |id: i16| -> String {
        usize::try_from(id)
            .ok()
            .and_then(|i| dat.civs[1].units.get(i).cloned().flatten())
            .map_or_else(|| format!("{id}"), |u| format!("{id}:{}", u.name))
    };
    if let Ok(classes) = std::env::var("CLASSES") {
        let want: Vec<i16> = classes.split(',').filter_map(|c| c.parse().ok()).collect();
        for (i, u) in dat.civs[1].units.iter().enumerate() {
            if let Some(u) = u
                && want.contains(&u.class)
            {
                println!("class {} unit {i} {}", u.class, u.name);
            }
        }
        return;
    }
    for (b, bundle) in dat.effect_bundles.iter().enumerate() {
        let techs: Vec<String> = dat
            .techs
            .iter()
            .enumerate()
            .filter(|(_, t)| usize::try_from(t.effect_id).ok() == Some(b))
            .map(|(i, t)| format!("{i}:{} loc{}", t.name, t.research_location))
            .collect();
        for e in &bundle.effects {
            if !only.is_empty() && !only.contains(&e.type_id) {
                continue;
            }
            println!(
                "bundle {b} {:?} techs {:?}: type {} a {} b {} c {} d {}",
                bundle.name,
                techs,
                e.type_id,
                unit(e.attr_a),
                e.attr_b,
                if e.type_id == 3 {
                    unit(e.attr_b)
                } else {
                    e.attr_c.to_string()
                },
                e.attr_d
            );
        }
    }
}
