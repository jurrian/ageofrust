//! Prints the standing graphic and its SLP of The Age of Kings' units:
//! `aok_unit_graphic AOK_DIR UNIT_ID...`.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (aok, _) = oar_convert::pipeline::read_aok(std::path::Path::new(&a[0])).unwrap();
    let dat = oar_convert::aok::adapt::to_dat(&aok);
    for id in a[1..].iter().map(|s| s.parse::<usize>().unwrap()) {
        for civ in [1usize, 2, 5, 7] {
            let Some(Some(u)) = dat.civs[civ].units.get(id) else {
                continue;
            };
            let g = u.object.head.idle_graphic0;
            let gr = usize::try_from(g)
                .ok()
                .and_then(|g| dat.graphics.get(g).cloned().flatten());
            println!(
                "unit {id} civ {civ} {}: graphic {g} {:?}",
                u.object.tail.name,
                gr.map(|g| (g.filename, g.head.slp_id))
            );
        }
    }
}
