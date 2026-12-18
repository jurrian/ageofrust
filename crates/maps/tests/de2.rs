//! Parses DE's own scripts when `OAR_DE2_PATH` names the game folder.

use std::path::PathBuf;

use oar_core::Rng;
use oar_maps::script::{Context, Script};

fn scripts() -> Option<PathBuf> {
    let game = std::env::var_os("OAR_DE2_PATH").map(PathBuf::from);
    if game.is_none() {
        eprintln!("skipped: set OAR_DE2_PATH to the AoE2 DE folder");
    }
    game.map(|g| g.join("resources/_common/drs/gamedata_x2"))
}

pub fn arabia(seed: u64) -> Option<Script> {
    let dir = scripts()?;
    let text = std::fs::read_to_string(dir.join("Arabia.rms")).unwrap();
    let context = Context::standard(2);
    let loader = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let text = format!("#include_drs random_map.def\n{text}");
    Some(
        Script::parse(&text, &context, &mut Rng::new(seed), &loader)
            .unwrap_or_else(|e| panic!("{e}")),
    )
}

#[test]
fn arabia_parses() {
    let Some(script) = arabia(1) else { return };
    let names: Vec<&str> = script.sections.iter().map(|s| s.name.as_str()).collect();
    assert!(
        names.contains(&"LAND_GENERATION") && names.contains(&"OBJECTS_GENERATION"),
        "{names:?}"
    );
    for section in &script.sections {
        eprintln!("{}: {} commands", section.name, section.commands.len());
    }
    assert_eq!(arabia(7), arabia(7), "same seed, same script");
}
