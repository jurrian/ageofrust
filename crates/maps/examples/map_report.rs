//! What a random map script makes from converted data: counts of terrains
//! and objects, and what the generator left out.
//!
//! `cargo run -p oar-maps --example map_report -- DATA_DIR arabia [SEED] [PLAYERS]`

use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, name, ..] = args.as_slice() else {
        eprintln!("usage: map_report DATA_DIR MAP [SEED] [PLAYERS]");
        std::process::exit(2);
    };
    let seed = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let players = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(2);
    let dir = std::path::Path::new(dir);
    let data: oar_data::GameData =
        ron::from_str(&std::fs::read_to_string(dir.join("data.ron")).unwrap()).unwrap();
    let maps = dir.join("maps");
    let ids: oar_maps::MapIds =
        ron::from_str(&std::fs::read_to_string(maps.join("ids.ron")).unwrap()).unwrap();
    let file = std::fs::read_dir(&maps)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.extension().is_some_and(|e| e == "rms")
                && p.file_stem().unwrap().to_string_lossy().to_lowercase() == *name
        })
        .expect("no such map");
    let text = format!(
        "#include_drs random_map.def\n{}",
        std::fs::read_to_string(file).unwrap()
    );
    let loader = |include: &str| std::fs::read_to_string(maps.join(include)).ok();
    let script = oar_maps::script::Script::parse(
        &text,
        &oar_maps::script::Context::standard(players),
        &mut oar_core::Rng::new(seed),
        &loader,
    )
    .unwrap();
    let g =
        oar_maps::generate::generate(&script, &ids, &data, players, &mut oar_core::Rng::new(seed))
            .unwrap();
    let mut terrains = BTreeMap::new();
    for y in 0..g.map.height() {
        for x in 0..g.map.width() {
            let t = g.map.get(oar_core::Tile::new(i32::from(x), i32::from(y)));
            *terrains.entry(format!("{t:?}")).or_insert(0) += 1;
        }
    }
    println!(
        "size {}x{}, terrains {terrains:?}",
        g.map.width(),
        g.map.height()
    );
    let mut units = BTreeMap::new();
    for u in &g.units {
        *units
            .entry(data.unit_types[u.unit_type.0 as usize].name.clone())
            .or_insert(0) += 1;
    }
    println!("objects {units:#?}");
    println!("skipped {:#?}", g.skipped);
}
