//! `oar-convert`: reads an installed copy of the game.

use std::path::PathBuf;
use std::process::ExitCode;

use oar_convert::dat::{self, Dat};
use oar_convert::game;

const USAGE: &str = "usage: oar-convert info [--game PATH]";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    let mut args = args.into_iter();
    let command = args.next().ok_or(USAGE)?;
    let mut game_path = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--game" => game_path = Some(PathBuf::from(args.next().ok_or("--game needs a path")?)),
            _ => return Err(format!("unknown option {arg:?}\n{USAGE}")),
        }
    }
    if command != "info" {
        return Err(format!("unknown command {command:?}\n{USAGE}"));
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let game_path = game_path
        .or_else(|| home.and_then(|h| game::find(&h)))
        .ok_or("the game was not found; give its folder with --game PATH")?;
    let dat_path = game_path.join(game::DAT_PATH);
    let packed =
        std::fs::read(&dat_path).map_err(|e| format!("cannot read {}: {e}", dat_path.display()))?;
    let bytes = dat::inflate(&packed)?;
    let dat = Dat::read(&bytes).map_err(|e| e.to_string())?;
    let units: usize = dat
        .civs
        .iter()
        .map(|c| c.units.iter().flatten().count())
        .sum();
    println!("game: {}", game_path.display());
    println!("version: {} ({} bytes)", dat.version, bytes.len());
    println!("civilisations: {}", dat.civs.len());
    println!(
        "unit types: {} ({units} across all civilisations)",
        dat.unit_tasks.iter().flatten().count()
    );
    println!("technologies: {}", dat.techs.len());
    println!("effect bundles: {}", dat.effect_bundles.len());
    println!("graphics: {}", dat.graphics.iter().flatten().count());
    println!("sounds: {}", dat.sounds.len());
    println!(
        "terrains: {}",
        dat.terrain_block
            .terrains
            .iter()
            .filter(|t| t.enabled != 0)
            .count()
    );
    Ok(())
}
