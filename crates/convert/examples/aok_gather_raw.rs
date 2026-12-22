//! Prints the raw storage, decay, work rate and gather tasks of AoK units: `aok_gather_raw AOK_DIR [UNIT_ID...]`.
use oar_convert::aok::AokDat;
use oar_convert::dat::inflate;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("AOK_DIR"));
    let packed = std::fs::read(dir.join("GAME/DATA/EMPIRES2.DAT")).unwrap();
    let dat = AokDat::read(&inflate(&packed).unwrap()).unwrap();
    let ids: Vec<usize> = args.map(|a| a.parse().unwrap()).collect();
    let ids: Vec<usize> = if ids.is_empty() {
        (0..dat.civs[0].units.len()).collect()
    } else {
        ids
    };
    for id in ids {
        let Some(Some(u)) = dat.civs[0].units.get(id) else {
            continue;
        };
        let res: Vec<_> = u
            .resource_storages
            .iter()
            .map(|s| (s.kind, s.amount, s.flag))
            .collect();
        let rel = matches!(u.class, 5 | 7 | 8 | 9 | 10 | 15 | 32 | 33 | 58 | 49)
            || u.kind == 40 && u.working.as_ref().is_some_and(|w| w.work_rate > 0.0)
            || res.iter().any(|s| s.0 >= 0 && s.1 > 0.0);
        if !rel && args_len_zero() {
            continue;
        }
        println!(
            "unit {id} {} class {} cap {} decay {} res {:?} rate {:?}",
            u.name,
            u.class,
            u.resource_capacity,
            u.resource_decay,
            res,
            u.working.as_ref().map(|w| w.work_rate)
        );
        for t in dat
            .unit_tasks
            .get(id)
            .cloned()
            .flatten()
            .unwrap_or_default()
        {
            if matches!(t.action_type, 5 | 101..=110 | 156 | 7 | 13) || t.work_value1 != 0.0 {
                println!(
                    "   act {} class {} unit {} in {} out {} mult {} gtype {} wv1 {} wv2 {} range {}",
                    t.action_type,
                    t.class_id,
                    t.unit_id,
                    t.resource_in,
                    t.resource_out,
                    t.resource_multiplier,
                    t.gather_type,
                    t.work_value1,
                    t.work_value2,
                    t.work_range
                );
            }
        }
    }
}
fn args_len_zero() -> bool {
    std::env::args().count() <= 2
}
