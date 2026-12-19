//! Compares the units both games have, by id and internal name, on the
//! numbers that decide gameplay: `compare_aok_de AOK_DIR DE_DIR [-v]`.

use std::collections::BTreeMap;

use oar_convert::aok::AokDat;
use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;

type Hits = BTreeMap<i16, i16>;

/// What differs between two attack or armour lists: classes both have with
/// another value, and classes only DE added or dropped. Classes DE added with
/// an amount of 0 are not counted.
fn compare_hits(aok: &Hits, de: &Hits) -> (Vec<String>, Vec<String>) {
    let mut changed = Vec::new();
    let mut other = Vec::new();
    for (class, a) in aok {
        match de.get(class) {
            Some(d) if d != a => changed.push(format!("class {class}: {a} -> {d}")),
            None => other.push(format!("class {class} ({a}) dropped")),
            _ => {}
        }
    }
    for (class, d) in de {
        if !aok.contains_key(class) && *d != 0 {
            other.push(format!("class {class} ({d}) added"));
        }
    }
    (changed, other)
}

fn hits<'a>(it: impl Iterator<Item = (i16, i16)> + 'a) -> Hits {
    // The largest entry of a repeated class, as the converter keeps it.
    let mut m = Hits::new();
    for (class, amount) in it {
        let e = m.entry(class).or_insert(amount);
        *e = (*e).max(amount);
    }
    m
}

fn main() {
    let mut args = std::env::args().skip(1);
    let aok_dir = std::path::PathBuf::from(args.next().expect("AOK_DIR"));
    let de_dir = std::path::PathBuf::from(args.next().expect("DE_DIR"));
    let verbose = args.next().as_deref() == Some("-v");
    let aok = AokDat::read(
        &inflate(&std::fs::read(aok_dir.join("GAME/DATA/EMPIRES2.DAT")).unwrap()).unwrap(),
    )
    .unwrap();
    let de = Dat::read(&inflate(&std::fs::read(de_dir.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let (a, d) = (&aok.civs[1], &de.civs[1]);
    println!("compared civ {} (AoK) with civ {} (DE)", a.name, d.name);

    let mut shared = 0;
    let mut same_name = 0;
    let mut diffs: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (id, au) in a.units.iter().enumerate() {
        let (Some(au), Some(Some(du))) = (au, d.units.get(id)) else {
            continue;
        };
        shared += 1;
        if au.name != du.object.tail.name {
            continue;
        }
        same_name += 1;
        let label = format!("{id} {}", au.name);
        let mut note = |field: &'static str, aok: String, de: String| {
            diffs
                .entry(field)
                .or_default()
                .push(format!("{label}: AoK {aok}, DE {de}"));
        };
        if au.hit_points != du.object.head.hit_points {
            note(
                "hit points",
                au.hit_points.to_string(),
                du.object.head.hit_points.to_string(),
            );
        }
        if au.line_of_sight != du.object.head.line_of_sight {
            note(
                "line of sight",
                au.line_of_sight.to_string(),
                du.object.head.line_of_sight.to_string(),
            );
        }
        if let (Some(s), true) = (du.speed, au.kind >= 20)
            && (s - au.speed).abs() > 1e-4
        {
            note("speed", au.speed.to_string(), s.to_string());
        }
        if let (Some(ac), Some(dc)) = (&au.combat, &du.combat) {
            let (aa, da) = (
                hits(ac.attacks.iter().map(|h| (h.class, h.amount))),
                hits(dc.attacks.iter().map(|h| (h.class, h.amount))),
            );
            let (changed, other) = compare_hits(&aa, &da);
            if !changed.is_empty() {
                note(
                    "attack value",
                    aa.iter()
                        .map(|(c, a)| format!("{c}:{a}"))
                        .collect::<Vec<_>>()
                        .join(" "),
                    changed.join(", "),
                );
            }
            if !other.is_empty() {
                note(
                    "attack classes added or dropped",
                    String::new(),
                    other.join(", "),
                );
            }
            let (aa, da) = (
                hits(ac.armours.iter().map(|h| (h.class, h.amount))),
                hits(dc.armors.iter().map(|h| (h.class, h.amount))),
            );
            let (changed, other) = compare_hits(&aa, &da);
            if !changed.is_empty() {
                note(
                    "armour value",
                    aa.iter()
                        .map(|(c, a)| format!("{c}:{a}"))
                        .collect::<Vec<_>>()
                        .join(" "),
                    changed.join(", "),
                );
            }
            if !other.is_empty() {
                note(
                    "armour classes added or dropped",
                    String::new(),
                    other.join(", "),
                );
            }
            if (ac.max_range - dc.tail.weapon_range_max).abs() > 1e-4 {
                note(
                    "range",
                    ac.max_range.to_string(),
                    dc.tail.weapon_range_max.to_string(),
                );
            }
            if (ac.reload_time - dc.tail.attack_speed).abs() > 1e-4 {
                note(
                    "reload",
                    ac.reload_time.to_string(),
                    dc.tail.attack_speed.to_string(),
                );
            }
            if ac.accuracy_percent != dc.tail.accuracy {
                note(
                    "accuracy",
                    ac.accuracy_percent.to_string(),
                    dc.tail.accuracy.to_string(),
                );
            }
            if ac.frame_delay != dc.tail.frame_delay {
                note(
                    "attack frame delay",
                    ac.frame_delay.to_string(),
                    dc.tail.frame_delay.to_string(),
                );
            }
        }
        if let (Some(ac), Some(dc)) = (&au.creatable, &du.creatable) {
            let cost = |it: &mut dyn Iterator<Item = (i16, i16)>| -> Hits { hits(it) };
            let ac_cost = cost(
                &mut ac
                    .costs
                    .iter()
                    .filter(|c| c.flag != 0)
                    .map(|c| (c.kind, c.amount)),
            );
            let dc_cost = cost(
                &mut dc
                    .head
                    .resource_cost
                    .iter()
                    .filter(|c| c.enabled != 0)
                    .map(|c| (c.kind, c.amount)),
            );
            if ac_cost != dc_cost {
                note("cost", format!("{ac_cost:?}"), format!("{dc_cost:?}"));
            }
            if let Some(dl) = dc.train_locations.first()
                && ac.train_location.train_time != dl.train_time
            {
                note(
                    "train time",
                    ac.train_location.train_time.to_string(),
                    dl.train_time.to_string(),
                );
            }
        }
    }
    println!("{shared} unit ids in both, {same_name} with the same internal name");
    for (field, list) in &diffs {
        println!("\n{field}: {} units differ", list.len());
        for line in list.iter().take(if verbose { usize::MAX } else { 6 }) {
            println!("  {line}");
        }
    }
}
