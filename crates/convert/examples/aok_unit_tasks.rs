//! Prints the raw tasks of The Age of Kings' units: `aok_unit_tasks AOK_DIR UNIT_ID...`.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (aok, _) = oar_convert::pipeline::read_aok(std::path::Path::new(&a[0])).unwrap();
    for id in a[1..].iter().map(|s| s.parse::<usize>().unwrap()) {
        let name = aok.civs[1]
            .units
            .get(id)
            .cloned()
            .flatten()
            .map(|u| u.name)
            .unwrap_or_default();
        let dat = oar_convert::aok::adapt::to_dat(&aok);
        let group = dat.civs[1].units.get(id).cloned().flatten().map(|u| {
            (
                u.object.head.unit_class,
                u.action.map(|a| a.tail.task_group),
            )
        });
        println!("unit {id} {name} class/group {group:?}");
        for t in aok
            .unit_tasks
            .get(id)
            .cloned()
            .flatten()
            .unwrap_or_default()
        {
            println!(
                "  action {:3} class {:3} unit {:4} res {:3}->{:3} carry {} diplomacy {} combat {}",
                t.action_type,
                t.class_id,
                t.unit_id,
                t.resource_in,
                t.resource_out,
                t.carry_check,
                t.target_diplomacy,
                t.combat_level_flag
            );
        }
    }
}
