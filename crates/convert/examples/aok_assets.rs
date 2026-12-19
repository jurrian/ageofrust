//! Whether the ids a unit of The Age of Kings uses for its graphics, icon and
//! sounds mean the same thing in DE: `aok_assets AOK_DIR DE_DIR [-v]`.

use oar_convert::aok::AokDat;
use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;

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

    // Graphics with the same id: the same animation shape?
    let (mut both, mut shape_same) = (0, 0);
    let mut shape_bad = Vec::new();
    for (id, g) in aok.graphics.iter().enumerate() {
        let (Some(g), Some(Some(d))) = (g, de.graphics.get(id)) else {
            continue;
        };
        both += 1;
        if i32::from(g.frame_count) == i32::from(d.head.frame_count)
            && i32::from(g.angle_count) == i32::from(d.head.angle_count)
        {
            shape_same += 1;
        } else {
            shape_bad.push(format!(
                "{id} AoK {} ({} frames, {} angles) / DE {} ({} frames, {} angles)",
                g.name,
                g.frame_count,
                g.angle_count,
                d.name,
                d.head.frame_count,
                d.head.angle_count
            ));
        }
    }
    println!("graphics with the same id in both: {both}; same frame and angle count: {shape_same}");
    for b in shape_bad.iter().take(if verbose { 300 } else { 6 }) {
        println!("  {b}");
    }

    // Does the sprite file number (SLP id) say which DE graphic is meant?
    let mut by_slp: std::collections::BTreeMap<i32, Vec<usize>> = Default::default();
    for (i, g) in de.graphics.iter().enumerate() {
        if let Some(g) = g
            && g.head.slp_id > 0
        {
            by_slp.entry(g.head.slp_id).or_default().push(i);
        }
    }
    let used: std::collections::BTreeSet<usize> = aok.civs[1]
        .units
        .iter()
        .flatten()
        .flat_map(|u| {
            let mut v = vec![
                u.standing_graphic[0],
                u.standing_graphic[1],
                u.dying_graphic,
                u.undead_graphic,
            ];
            if let Some(m) = &u.moving {
                v.push(m.walking_graphic);
                v.push(m.running_graphic);
            }
            if let Some(c) = &u.combat {
                v.push(c.attack_graphic);
            }
            if let Some(b) = &u.building {
                v.push(b.construction_graphic);
            }
            v
        })
        .filter(|&g| g >= 0)
        .map(|g| g as usize)
        .collect();
    let (mut with_slp, mut same_slp_same_id, mut slp_elsewhere, mut slp_none, mut no_slp) =
        (0, 0, 0, 0, 0);
    let mut slp_bad = Vec::new();
    for &g in &used {
        let Some(Some(ag)) = aok.graphics.get(g) else {
            continue;
        };
        if ag.slp <= 0 {
            no_slp += 1;
            continue;
        }
        with_slp += 1;
        match de.graphics.get(g).and_then(|d| d.as_ref()) {
            Some(d) if d.head.slp_id == ag.slp => same_slp_same_id += 1,
            _ => match by_slp.get(&ag.slp) {
                Some(list) => {
                    slp_elsewhere += 1;
                    if slp_bad.len() < 40 {
                        slp_bad.push(format!(
                            "AoK graphic {g} {} slp {} -> DE graphics {list:?}",
                            ag.name, ag.slp
                        ));
                    }
                }
                None => {
                    slp_none += 1;
                    if slp_bad.len() < 40 {
                        slp_bad.push(format!(
                            "AoK graphic {g} {} slp {}: no DE graphic has this slp",
                            ag.name, ag.slp
                        ));
                    }
                }
            },
        }
    }
    println!(
        "\nAoK graphics the British units use: {} ({with_slp} with a sprite file, {no_slp} without)\n  same id and same sprite file number in DE: {same_slp_same_id}\n  another DE graphic has the sprite file number: {slp_elsewhere}\n  no DE graphic has it: {slp_none}",
        used.len()
    );
    for b in slp_bad.iter().take(if verbose { 40 } else { 8 }) {
        println!("  {b}");
    }

    // Units: the ids they use.
    let (a, d) = (&aok.civs[1], &de.civs[1]);
    let mut totals = std::collections::BTreeMap::<&str, (u32, u32)>::new();
    let mut bad: Vec<String> = Vec::new();
    for (id, au) in a.units.iter().enumerate() {
        let (Some(au), Some(Some(du))) = (au, d.units.get(id)) else {
            continue;
        };
        if au.name != du.object.tail.name {
            continue;
        }
        let mut check = |what: &'static str, a: i32, d: i32| {
            if a < 0 {
                return;
            }
            let e = totals.entry(what).or_default();
            e.0 += 1;
            if a == d {
                e.1 += 1;
            } else {
                bad.push(format!("{id} {} {what}: AoK {a}, DE {d}", au.name));
            }
        };
        check(
            "standing graphic",
            i32::from(au.standing_graphic[0]),
            i32::from(du.object.head.idle_graphic0),
        );
        check(
            "dying graphic",
            i32::from(au.dying_graphic),
            i32::from(du.object.head.dying_graphic),
        );
        check(
            "icon",
            i32::from(au.icon_id),
            i32::from(du.object.head.icon_id),
        );
        check(
            "train sound",
            i32::from(au.train_sound),
            i32::from(du.object.head.train_sound_id),
        );
        check(
            "damage sound",
            i32::from(au.damage_sound),
            i32::from(du.object.head.damage_sound_id),
        );
        check(
            "selection sound",
            i32::from(au.selection_sound),
            i32::from(du.object.tail.selection_sound_id),
        );
        check(
            "dying sound",
            i32::from(au.dying_sound),
            i32::from(du.object.tail.dying_sound_id),
        );
        if let (Some(am), Some(dm)) = (&au.moving, &du.moving) {
            check(
                "walking graphic",
                i32::from(am.walking_graphic),
                i32::from(dm.move_graphics),
            );
        }
        if let (Some(ac), Some(dc)) = (&au.combat, &du.combat) {
            check(
                "attack graphic",
                i32::from(ac.attack_graphic),
                i32::from(dc.tail.attack_sprite_id),
            );
        }
    }
    for (what, (n, same)) in &totals {
        println!("{what}: {same} of {n} the same id in DE");
    }
    for b in bad.iter().take(if verbose { 300 } else { 12 }) {
        println!("  {b}");
    }

    // Terrains.
    println!("\nterrain index, AoK name / slp, DE name / slp:");
    for (i, (at, dt)) in aok
        .terrain_block
        .terrains
        .iter()
        .zip(&de.terrain_block.terrains)
        .enumerate()
    {
        let flag = if at.slp == dt.slp_id {
            ""
        } else {
            "  <-- slp differs"
        };
        println!(
            "  {i:2} {:14} {:6} / {:24} {:6}{flag}",
            at.name, at.slp, dt.internal_name, dt.slp_id
        );
    }
}
