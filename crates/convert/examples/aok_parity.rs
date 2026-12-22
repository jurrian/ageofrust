//! Whether the converted Age of Kings data offers what AoK's own data does:
//! the villager's buildings, each building's units and technologies, and
//! each civilisation's tech tree: `aok_parity AOK_DIR`.

use std::collections::{BTreeMap, BTreeSet};

use oar_convert::aok::AokDat;
use oar_convert::dat::inflate;
use oar_convert::map;
use oar_convert::shared::SharedBuildings;

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("AOK_DIR"));
    let aok = AokDat::read(
        &inflate(&std::fs::read(dir.join(oar_convert::aok::DAT_PATH)).unwrap()).unwrap(),
    )
    .unwrap();
    let strings = oar_convert::aok::language::strings(
        &std::fs::read(dir.join(oar_convert::aok::LANGUAGE_PATH)).unwrap(),
    )
    .unwrap();
    let dat = oar_convert::aok::adapt::to_dat(&aok);
    let (data, _) = map::convert_with(&dat, &strings, &[], &SharedBuildings::default());
    let names = map::unit_names(&dat, &strings);

    // What AoK's data says: for each unit or building, where it is made.
    let mut made_at: BTreeMap<i16, Vec<String>> = BTreeMap::new();
    let label = |id: usize| names.get(&id).cloned().unwrap_or_else(|| format!("#{id}"));
    for (id, unit) in aok.civs[1].units.iter().enumerate() {
        let Some(unit) = unit else { continue };
        let Some(c) = &unit.creatable else { continue };
        if c.train_location.unit_id >= 0 && unit.enabled <= 1 {
            made_at
                .entry(c.train_location.unit_id)
                .or_default()
                .push(format!("{id}:{}", label(id)));
        }
    }
    println!("== what AoK's data says is made where (British; unit id : converted name)");
    for (place, list) in &made_at {
        let place_name = label(usize::try_from(*place).unwrap());
        println!(
            "  made by {place} {place_name}: {} -> {}",
            list.len(),
            list.join(", ")
        );
    }

    let v = data
        .unit_types
        .iter()
        .find(|t| t.name == "villager")
        .unwrap();
    println!(
        "\n== our villager builds {}: {:?}",
        v.builds.len(),
        v.builds
    );
    let truth: BTreeSet<String> = [83i16, 118, 293, 156]
        .iter()
        .flat_map(|p| made_at.get(p).into_iter().flatten())
        .filter_map(|s| s.split_once(':').map(|(_, n)| n.to_string()))
        .collect();
    let ours: BTreeSet<String> = v.builds.iter().cloned().collect();
    println!(
        "   AoK builder locations (83, 118, 293, 156) hold {} buildings",
        truth.len()
    );
    println!(
        "   in AoK's data but not ours: {:?}",
        truth.difference(&ours).collect::<Vec<_>>()
    );
    println!(
        "   ours but not in AoK's data: {:?}",
        ours.difference(&truth).collect::<Vec<_>>()
    );

    // The buildings AoK's own tech tree lists, and which of them a villager builds.
    let tree: BTreeSet<usize> = aok
        .tech_tree
        .buildings
        .iter()
        .filter_map(|b| usize::try_from(b.id).ok())
        .collect();
    println!("\n== AoK's tech tree lists {} buildings", tree.len());
    for id in &tree {
        let unit = aok.civs[1].units[*id].as_ref();
        let builder = unit
            .and_then(|u| u.creatable.as_ref())
            .map(|c| c.train_location.unit_id);
        let converted = names.get(id).cloned();
        let ours = converted.as_ref().is_some_and(|n| v.builds.contains(n));
        println!(
            "  {id:4} {:24} builder {:?} converted {:?} in our villager's list: {ours}",
            unit.map_or("-", |u| u.name.as_str()),
            builder,
            converted
        );
    }
    println!("\n== head units and what the Town Centres train");
    for id in [109usize, 621] {
        let unit = aok.civs[1].units[id].as_ref().unwrap();
        let b = unit.building.as_ref().unwrap();
        let ty = data
            .unit_types
            .iter()
            .find(|t| Some(&t.name) == names.get(&id))
            .unwrap();
        println!(
            "  {id} {}: head_unit {} transform {} trains {:?}",
            unit.name, b.head_unit, b.transform_unit, ty.trains
        );
    }
    println!("\n== where the Town Centre technologies are researched");
    for t in data.techs.iter().filter(|t| {
        [
            "loom",
            "feudal_age",
            "castle_age",
            "imperial_age",
            "town_watch",
            "wheelbarrow",
            "hand_cart",
        ]
        .contains(&t.name.as_str())
    }) {
        println!("  {:14} researched at {:?}", t.name, t.researched_at);
    }
    println!("\n== unique units each civilisation can train (castle units not disabled)");
    let castle = data.unit_types.iter().find(|t| t.name == "castle").unwrap();
    let uniques: Vec<&String> = castle
        .trains
        .iter()
        .filter(|n| !n.starts_with("elite_") && !["trebuchet"].contains(&n.as_str()))
        .collect();
    for civ in &data.civs {
        let has: Vec<&&String> = uniques
            .iter()
            .filter(|u| !civ.disabled.contains(**u))
            .collect();
        let elite: Vec<String> = castle
            .trains
            .iter()
            .filter(|n| n.starts_with("elite_") && !civ.disabled.contains(*n))
            .cloned()
            .collect();
        println!("  {:10} {:?} elite: {:?}", civ.name, has, elite);
    }
    println!(
        "\n== what each trainable unit requires before it is offered (empty = from the start)"
    );
    for t in &data.unit_types {
        let trained_somewhere = data.unit_types.iter().any(|b| b.trains.contains(&t.name));
        if trained_somewhere {
            println!("  {:24} requires {:?}", t.name, t.requires);
        }
    }
    // Every technology AoK lets a player research: it has a research building.
    let tech_names = map::tech_names(&dat, &strings);
    let researchable: Vec<usize> = aok
        .techs
        .iter()
        .enumerate()
        .filter(|(_, t)| t.research_location > 0 && !t.name.is_empty())
        .map(|(i, _)| i)
        .collect();
    let missing: Vec<usize> = researchable
        .iter()
        .copied()
        .filter(|i| !tech_names.contains_key(i))
        .collect();
    println!(
        "\n== technologies with a research building in AoK's data: {}; missing from our data: {}",
        researchable.len(),
        missing.len()
    );
    for i in &missing {
        let t = &aok.techs[*i];
        let at = names
            .get(&(t.research_location as usize))
            .cloned()
            .unwrap_or_else(|| format!("#{}", t.research_location));
        println!(
            "  tech {i:3} {:30} at {at:16} civ {:2} costs {:?}",
            t.name,
            t.civ,
            t.costs
                .iter()
                .filter(|c| c.flag != 0)
                .map(|c| (c.kind, c.amount))
                .collect::<Vec<_>>()
        );
    }
    // Every such technology gets a button: its research building is a unit
    // type, and each technology before it is either researched somewhere,
    // an automatic step, or a flag that a building gives when it is built
    // (so the button, and the thing it waits for, can come to be).
    let mut stuck = 0;
    for i in &researchable {
        let Some(name) = tech_names.get(i) else {
            continue;
        };
        let Some(t) = data.techs.iter().find(|t| &t.name == name) else {
            println!("  NO BUTTON: {name} is not in the converted data");
            stuck += 1;
            continue;
        };
        let at_ok = !t.researched_at.is_empty()
            && t.researched_at
                .iter()
                .all(|b| data.unit_types.iter().any(|u| &u.name == b));
        let reachable = |r: &String| {
            data.techs.iter().find(|x| &x.name == r).is_some_and(|x| {
                x.automatic
                    || !x.researched_at.is_empty()
                    || data
                        .unit_types
                        .iter()
                        .any(|u| u.completes.as_ref() == Some(r))
                    || x.requires.is_empty()
            })
        };
        if !at_ok || !t.requires.iter().all(reachable) {
            println!(
                "  NO BUTTON: {name}: building {at_ok}, requires {:?}",
                t.requires
            );
            stuck += 1;
        }
    }
    println!(
        "\n== research buttons: {} of {} researchable technologies cannot get one",
        stuck,
        researchable.len()
    );
    assert_eq!(stuck, 0, "a researchable technology without a button");
    println!("\n== per civ: what is disabled (units and techs)");
    for civ in &data.civs {
        let units = civ
            .disabled
            .iter()
            .filter(|n| data.unit_type_id(n).is_some())
            .count();
        println!(
            "  {:10} disabled {} ({} units)",
            civ.name,
            civ.disabled.len(),
            units
        );
    }
}
