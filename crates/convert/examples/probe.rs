//! Reads a real .dat file section by section and reports where each ends.

use oar_convert::dat::{self, graphics, units, world};
use oar_convert::reader::Reader;

fn main() {
    let path = std::env::args().nth(1).expect("path to empires2_x2_p1.dat");
    let bytes = dat::inflate(&std::fs::read(path).unwrap()).unwrap();
    let mut r = Reader::new(&bytes);
    println!("version {}", r.fixed_string(8, "version").unwrap());
    let (terrains, restrictions) = graphics::read_terrain_restrictions(&mut r).unwrap();
    println!(
        "{} restrictions over {terrains} terrains, at {}",
        restrictions.len(),
        r.offset()
    );
    let colors = graphics::read_player_colors(&mut r).unwrap();
    println!("{} colours, at {}", colors.len(), r.offset());
    let sounds = graphics::read_sounds(&mut r).unwrap();
    println!(
        "{} sounds, first {:?}, at {}",
        sounds.len(),
        sounds.iter().flat_map(|s| &s.items).next().map(|i| &i.name),
        r.offset()
    );
    let graphics = graphics::read_graphics(&mut r).unwrap();
    let present: Vec<_> = graphics.iter().flatten().collect();
    println!(
        "{} graphics ({} present), first {:?}, last {:?}, at {}",
        graphics.len(),
        present.len(),
        present[0].name,
        present.last().unwrap().name,
        r.offset()
    );
    let named: Vec<_> = present
        .iter()
        .filter(|g| !g.name.is_empty())
        .map(|g| (&g.name, &g.filename))
        .collect();
    println!(
        "{} named, e.g. {:?}",
        named.len(),
        &named[..3.min(named.len())]
    );
    let block = world::read_terrain_block(&mut r).unwrap();
    let names: Vec<_> = block
        .terrains
        .iter()
        .filter(|t| t.enabled != 0)
        .map(|t| t.internal_name.as_str())
        .take(5)
        .collect();
    println!(
        "terrains e.g. {names:?}, tile {}x{}, at {}",
        block.tile_width,
        block.tile_height,
        r.offset()
    );
    let maps = world::read_random_maps(&mut r).unwrap();
    println!(
        "{} random maps, ids {:?}, at {}",
        maps.len(),
        maps.iter()
            .map(|m| m.info.map_id)
            .take(8)
            .collect::<Vec<_>>(),
        r.offset()
    );
    let effects = world::read_effect_bundles(&mut r).unwrap();
    println!(
        "{} effect bundles, e.g. {:?}, at {}",
        effects.len(),
        effects
            .iter()
            .map(|e| e.name.as_str())
            .filter(|n| !n.is_empty())
            .take(5)
            .collect::<Vec<_>>(),
        r.offset()
    );
    let headers = units::read_unit_headers(&mut r).unwrap();
    println!("{} unit headers ({} present), at {}", headers.len(), headers.iter().flatten().count(), r.offset());
    let civs = units::read_civs(&mut r).unwrap();
    println!("{} civs: {:?}", civs.len(), civs.iter().map(|c| c.name.as_str()).collect::<Vec<_>>());
    let v = civs[1].units[83].as_ref().unwrap();
    println!("civ 1 unit 83: {} type {} hp {} speed {:?}, at {}", v.object.tail.name, v.unit_type, v.object.head.hit_points, v.speed, r.offset());
    println!("next: {:?}", &bytes[r.offset()..r.offset() + 32]);
}
