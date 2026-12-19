//! How well The Age of Kings' ids line up with DE's, for graphics, strings,
//! sounds, terrains, technologies and civilisations:
//! `aok_compat AOK_DIR DE_DIR [-v]`.

use std::collections::BTreeSet;

use oar_convert::aok::AokDat;
use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;
use oar_convert::strings::Strings;

/// The part of a graphic or sprite name before its first `_`, upper case.
fn stem(name: &str) -> String {
    name.split(['_', '.']).next().unwrap_or("").to_uppercase()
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
    let strings = Strings::parse(
        &std::fs::read_to_string(
            de_dir.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
        )
        .unwrap(),
    );

    // Graphics: the same id should be the same animation.
    let (mut total, mut present, mut same_stem, mut same_name) = (0, 0, 0, 0);
    let mut bad = Vec::new();
    for (id, g) in aok.graphics.iter().enumerate() {
        let Some(g) = g else { continue };
        total += 1;
        let Some(Some(d)) = de.graphics.get(id) else {
            bad.push(format!("{id} {}: DE has no graphic {id}", g.name));
            continue;
        };
        present += 1;
        if g.name.eq_ignore_ascii_case(&d.name) {
            same_name += 1;
        }
        if stem(&g.name) == stem(&d.name) {
            same_stem += 1;
        } else {
            bad.push(format!("{id}: AoK {} / DE {}", g.name, d.name));
        }
    }
    println!(
        "graphics: {total} in AoK; {present} ids exist in DE; {same_stem} with the same name stem, {same_name} with the same full name"
    );
    for b in bad.iter().take(if verbose { 400 } else { 8 }) {
        println!("  {b}");
    }

    // The graphics the units use: does AoK's id name the same animation in DE?
    let (a, d) = (&aok.civs[1], &de.civs[1]);
    let (mut refs, mut ref_same) = (0, 0);
    let mut ref_bad = Vec::new();
    for (id, au) in a.units.iter().enumerate() {
        let (Some(au), Some(Some(du))) = (au, d.units.get(id)) else {
            continue;
        };
        if au.name != du.object.tail.name {
            continue;
        }
        for (what, ag, dg) in [
            (
                "standing",
                au.standing_graphic[0],
                du.object.head.idle_graphic0,
            ),
            ("dying", au.dying_graphic, du.object.head.dying_graphic),
        ] {
            if ag < 0 {
                continue;
            }
            refs += 1;
            let an = aok
                .graphics
                .get(ag as usize)
                .and_then(|g| g.as_ref())
                .map(|g| stem(&g.name));
            let dn = de
                .graphics
                .get(dg as usize)
                .and_then(|g| g.as_ref())
                .map(|g| stem(&g.name));
            if an.is_some() && an == dn {
                ref_same += 1;
            } else {
                ref_bad.push(format!(
                    "{id} {} {what}: AoK graphic {ag} {an:?} / DE graphic {dg} {dn:?}",
                    au.name
                ));
            }
        }
    }
    println!(
        "unit graphics: {refs} references of the shared units; {ref_same} name the same animation in DE"
    );
    for b in ref_bad.iter().take(if verbose { 400 } else { 8 }) {
        println!("  {b}");
    }

    // Strings: do the units' name ids give the same text?
    let (mut named, mut text_same, mut text_missing) = (0, 0, 0);
    let mut text_bad = Vec::new();
    for (id, au) in a.units.iter().enumerate() {
        let (Some(au), Some(Some(du))) = (au, d.units.get(id)) else {
            continue;
        };
        if au.name != du.object.tail.name || au.language_dll_name <= 0 {
            continue;
        }
        named += 1;
        let de_id = du.object.head.language_dll_name;
        if u32::try_from(au.language_dll_name).ok() == Some(de_id) {
            text_same += 1;
        } else {
            text_bad.push(format!(
                "{id} {}: AoK string {} / DE string {de_id}",
                au.name, au.language_dll_name
            ));
        }
        if strings.get(au.language_dll_name as u32).is_none() {
            text_missing += 1;
        }
    }
    println!(
        "unit name strings: {named} shared units with a name; {text_same} use the same string id in DE; {text_missing} have no text in DE's table under AoK's id"
    );
    for b in text_bad.iter().take(if verbose { 400 } else { 8 }) {
        println!("  {b}");
    }

    // Sounds.
    let aok_sounds: BTreeSet<i16> = aok.sounds.iter().map(|s| s.id).collect();
    let de_sounds: BTreeSet<i16> = de.sounds.iter().map(|s| s.sound_id).collect();
    println!(
        "sounds: {} in AoK, {} in DE, {} ids in both",
        aok_sounds.len(),
        de_sounds.len(),
        aok_sounds.intersection(&de_sounds).count()
    );
    if let (Some(a0), Some(d0)) = (aok.sounds.first(), de.sounds.first()) {
        println!(
            "  first AoK sound {} {:?}; first DE sound {} {:?}",
            a0.id,
            a0.items
                .iter()
                .map(|i| String::from_utf8_lossy(&i.file_name)
                    .trim_end_matches('\0')
                    .to_string())
                .collect::<Vec<_>>(),
            d0.sound_id,
            d0.items.iter().map(|i| i.name.clone()).collect::<Vec<_>>()
        );
    }

    // Terrains.
    let (at, dt) = (&aok.terrain_block.terrains, &de.terrain_block.terrains);
    let same = at
        .iter()
        .zip(dt)
        .filter(|(a, d)| a.name.eq_ignore_ascii_case(&d.internal_name))
        .count();
    println!(
        "terrains: {} in AoK, {} in DE, {same} of the first {} have the same name at the same index",
        at.len(),
        dt.len(),
        at.len().min(dt.len())
    );
    for (i, (a, d)) in at
        .iter()
        .zip(dt)
        .enumerate()
        .take(if verbose { 64 } else { 6 })
    {
        println!(
            "  {i}: AoK {:?} slp {} / DE {:?} slp {}",
            a.name, a.slp, d.internal_name, d.slp_id
        );
    }

    // Technologies.
    let (mut tn, mut tsame, mut tstr) = (0, 0, 0);
    let mut tbad = Vec::new();
    for (id, t) in aok.techs.iter().enumerate() {
        let Some(dt) = de.techs.get(id) else { continue };
        tn += 1;
        if t.name.eq_ignore_ascii_case(&dt.name) {
            tsame += 1;
        } else {
            tbad.push(format!("{id}: AoK {:?} / DE {:?}", t.name, dt.name));
        }
        if t.language_dll_name > 0
            && u32::try_from(t.language_dll_name).ok() == Some(dt.head.language_dll_name)
        {
            tstr += 1;
        }
    }
    println!(
        "technologies: {} in AoK, {} in DE; {tsame} of {tn} same id have the same name, {tstr} the same name string",
        aok.techs.len(),
        de.techs.len()
    );
    for b in tbad.iter().take(if verbose { 400 } else { 8 }) {
        println!("  {b}");
    }

    // Effect bundles.
    let esame = aok
        .effect_bundles
        .iter()
        .zip(&de.effect_bundles)
        .filter(|(a, d)| a.name.eq_ignore_ascii_case(&d.name))
        .count();
    println!(
        "effect bundles: {} in AoK, {} in DE, {esame} with the same name at the same index",
        aok.effect_bundles.len(),
        de.effect_bundles.len()
    );

    // Civilisations.
    let names = |c: &[String]| c.join(", ");
    let ac: Vec<String> = aok.civs.iter().map(|c| c.name.clone()).collect();
    let dc: Vec<String> = de
        .civs
        .iter()
        .take(aok.civs.len() + 2)
        .map(|c| c.name.clone())
        .collect();
    println!("civs AoK: {}\ncivs DE (first): {}", names(&ac), names(&dc));
    println!(
        "player resource slots: AoK {}, DE {}",
        aok.civs[1].resources.len(),
        de.civs[1].resources.len()
    );
}
