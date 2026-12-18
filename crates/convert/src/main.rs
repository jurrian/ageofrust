//! `oar-convert`: reads an installed copy of the game.

use std::path::PathBuf;
use std::process::ExitCode;

use oar_convert::game;

const USAGE: &str = "usage: oar-convert info [--game PATH]\n       oar-convert convert [--game PATH] [--out DIR] [--no-sprites | --sprites-only]\n\n--no-sprites leaves out sprites and sounds.";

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
    let mut out = None;
    let (mut sprites, mut data_too) = (true, true);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--game" => game_path = Some(PathBuf::from(args.next().ok_or("--game needs a path")?)),
            "--no-sprites" => sprites = false,
            "--sprites-only" => data_too = false,
            "--out" => out = Some(PathBuf::from(args.next().ok_or("--out needs a folder")?)),
            _ => return Err(format!("unknown option {arg:?}\n{USAGE}")),
        }
    }
    if command != "info" && command != "convert" {
        return Err(format!("unknown command {command:?}\n{USAGE}"));
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let game_path = game_path
        .or_else(|| home.and_then(|h| game::find(&h)))
        .ok_or("the game was not found; give its folder with --game PATH")?;
    let (dat, bytes_len) = oar_convert::pipeline::read_dat(&game_path)?;
    if command == "convert" {
        let os = std::env::consts::OS;
        let out = out
            .or_else(|| oar_convert::paths::data_dir(os, |k| std::env::var(k).ok()))
            .ok_or("no data folder found; give one with --out DIR")?;
        let report =
            oar_convert::pipeline::convert(&game_path, &out, sprites, data_too, &mut |l| {
                println!("{l}");
            })?;
        print!("left out or changed:\n{report}");
        return Ok(());
    }
    let units: usize = dat
        .civs
        .iter()
        .map(|c| c.units.iter().flatten().count())
        .sum();
    println!("game: {}", game_path.display());
    println!("version: {} ({bytes_len} bytes)", dat.version);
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
