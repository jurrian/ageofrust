//! Converts The Age of Kings' data with the converter built for DE, to see
//! what it makes of it: `aok_convert AOK_DIR DE_DIR [-v]`.

use oar_convert::aok::{AokDat, adapt};
use oar_convert::dat::inflate;
use oar_convert::map;
use oar_convert::shared::SharedBuildings;
use oar_convert::strings::Strings;

fn main() {
    let mut args = std::env::args().skip(1);
    let aok_dir = std::path::PathBuf::from(args.next().expect("AOK_DIR"));
    let de_dir = std::path::PathBuf::from(args.next().expect("DE_DIR"));
    let verbose = args.next().as_deref() == Some("-v");
    let aok = AokDat::read(
        &inflate(&std::fs::read(aok_dir.join("GAME/DATA/EMPIRES2.DAT")).unwrap()).unwrap(),
    )
    .unwrap();
    let dat = adapt::to_dat(&aok);
    let strings = if std::env::var_os("OAR_DE_STRINGS").is_some() {
        Strings::parse(
            &std::fs::read_to_string(
                de_dir.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
            )
            .unwrap(),
        )
    } else {
        oar_convert::aok::language::strings(
            &std::fs::read(aok_dir.join("GAME/LANGUAGE.DLL")).unwrap(),
        )
        .unwrap()
    };
    let palette = map::parse_palette(
        &std::fs::read_to_string(de_dir.join("resources/_common/palettes/original.pal")).unwrap(),
    );
    let (data, report) = map::convert_with(&dat, &strings, &palette, &SharedBuildings::default());
    println!(
        "{} terrains, {} unit types, {} technologies, {} civilisations",
        data.terrains.len(),
        data.unit_types.len(),
        data.techs.len(),
        data.civs.len()
    );
    println!(
        "civs: {:?}",
        data.civs
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>()
    );
    // What the game does with converted data: write it, read it back, validate.
    let ron = ron::ser::to_string_pretty(&data, ron::ser::PrettyConfig::default()).unwrap();
    match oar_data::GameData::from_ron(&ron) {
        Ok(back) => println!(
            "the game's loader accepts it: {} unit types",
            back.unit_types.len()
        ),
        Err(e) => println!("the game's loader REFUSES it: {e}"),
    }
    println!("checksum {:?}", data.checksum());
    for (what, n) in report.counts() {
        println!("{n:6}  {what}");
    }
    // Which converted AoK units have a DE unit with the same id and name, to take art from?
    let de = oar_convert::dat::Dat::read(
        &inflate(&std::fs::read(de_dir.join(oar_convert::game::DAT_PATH)).unwrap()).unwrap(),
    )
    .unwrap();
    let names = map::unit_names(&dat, &strings);
    let (mut matched, mut missing) = (0, Vec::new());
    for (&id, name) in &names {
        let a = dat.civs[1].units.get(id).and_then(|u| u.as_ref());
        let d = de.civs[1].units.get(id).and_then(|u| u.as_ref());
        match (a, d) {
            (Some(a), Some(d)) if a.object.tail.name == d.object.tail.name => matched += 1,
            (Some(a), d) => missing.push(format!(
                "{id} {name} (AoK {}, DE {})",
                a.object.tail.name,
                d.map_or("none", |d| d.object.tail.name.as_str())
            )),
            _ => {}
        }
    }
    println!(
        "converted AoK units: {}; with a DE unit of the same id and internal name: {matched}; without: {}",
        names.len(),
        missing.len()
    );
    for m in &missing {
        println!("  {m}");
    }
    // All civilisations: a converted unit counts as matched if any civ has the DE unit under the same id and name.
    fn any(d: &oar_convert::dat::Dat, id: usize) -> Option<&oar_convert::dat::units::Unit> {
        d.civs.iter().find_map(|c| c.units.get(id)?.as_ref())
    }
    let unmatched: Vec<String> = names
        .iter()
        .filter(|&(&id, _)| match (any(&dat, id), any(&de, id)) {
            (Some(a), Some(d)) => a.object.tail.name != d.object.tail.name,
            _ => true,
        })
        .map(|(id, n)| {
            format!(
                "{id} {n} (AoK {:?}, DE {:?})",
                any(&dat, *id).map(|u| u.object.tail.name.clone()),
                any(&de, *id).map(|u| u.object.tail.name.clone())
            )
        })
        .collect();
    println!(
        "converted units without a DE unit of the same id and name, in any civ: {} of {}",
        unmatched.len(),
        names.len()
    );
    for u in &unmatched {
        println!("  {u}");
    }
    // Technologies: the same id in DE with the same cost and research time?
    let tech_names = map::tech_names(&dat, &strings);
    let (mut same, mut diff_cost, mut none) = (0, Vec::new(), 0);
    for (&id, name) in &tech_names {
        let (Some(a), Some(d)) = (dat.techs.get(id), de.techs.get(id)) else {
            none += 1;
            continue;
        };
        let cost = |t: &oar_convert::dat::techs::Tech| -> Vec<(i16, i16)> {
            t.head
                .research_costs
                .iter()
                .filter(|c| c.enabled != 0)
                .map(|c| (c.kind, c.amount))
                .collect()
        };
        if cost(a) == cost(d) && a.location.research_time == d.location.research_time {
            same += 1;
        } else {
            diff_cost.push(format!(
                "{id} {name}: AoK {:?} {}s / DE {:?} {}s ({})",
                cost(a),
                a.location.research_time,
                cost(d),
                d.location.research_time,
                d.name
            ));
        }
    }
    println!(
        "converted techs: {}; same id has the same cost and time in DE: {same}; differ: {}; no DE tech at the id: {none}",
        tech_names.len(),
        diff_cost.len()
    );
    for t in diff_cost.iter().take(12) {
        println!("  {t}");
    }
    let wanted = [
        "villager",
        "militia",
        "archer",
        "town_center",
        "house",
        "barracks",
        "farm",
        "mill",
        "scout_cavalry",
        "lumber_camp",
        "mining_camp",
        "monastery",
        "castle",
        "dock",
        "market",
        "blacksmith",
        "archery_range",
        "stable",
        "siege_workshop",
        "monk",
        "knight",
        "man_at_arms",
        "spearman",
        "gold_mine",
        "stone_mine",
        "berry_bush",
        "tree",
        "deer",
        "boar",
        "sheep",
    ];
    let have: std::collections::BTreeSet<&str> =
        data.unit_types.iter().map(|t| t.name.as_str()).collect();
    let absent: Vec<&str> = wanted
        .iter()
        .copied()
        .filter(|w| !have.contains(w))
        .collect();
    for t in &data.techs {
        if [
            "yes",
            "laugh",
            "blame_your_isp",
            "roggan",
            "dadgum",
            "the_wonder",
            "feudal_age",
            "loom",
        ]
        .contains(&t.name.as_str())
        {
            println!(
                "  tech {}: researched_at {:?}, requires {:?}, automatic {}, cost {:?}",
                t.name, t.researched_at, t.requires, t.automatic, t.cost
            );
        }
    }
    let tech_names: Vec<&str> = data.techs.iter().map(|t| t.name.as_str()).collect();
    println!(
        "AoK technology names ({}): {tech_names:?}",
        tech_names.len()
    );
    for i in [100usize, 101, 102, 103, 104, 105] {
        let t = &aok.techs[i];
        println!(
            "  AoK tech {i}: {:?} string {} effect {} costs {:?}",
            t.name,
            t.language_dll_name,
            t.effect_id,
            t.costs
                .iter()
                .filter(|c| c.flag != 0)
                .map(|c| (c.kind, c.amount))
                .collect::<Vec<_>>()
        );
    }
    let all: Vec<&str> = data.unit_types.iter().map(|t| t.name.as_str()).collect();
    println!("AoK unit type names: {all:?}");
    println!("names the game and sandbox use that the AoK conversion lacks: {absent:?}");
    if verbose {
        for t in data.unit_types.iter().take(40) {
            println!("{} hp {} cost {:?}", t.name, t.hp, t.cost);
        }
    }
}
