//! `oar-convert`: reads an installed copy of the game.

use std::path::PathBuf;
use std::process::ExitCode;

use oar_convert::game;
use oar_data::Ruleset;

const USAGE: &str = "usage: oar-convert info [--game PATH]\n       oar-convert convert [--game PATH] [--ruleset aok|de] [--aok PATH] [--out DIR] [--no-sprites | --sprites-only]\n\n--ruleset says whose rules are written; the default is aok (The Age of Kings), which needs --aok, the folder of its install, its CD folder or an .iso file of the disc (remembered for next time, or set OAR_AOK_PATH), and nothing else.\n--game is the Definitive Edition install, needed only for --ruleset de (and for info).\n--no-sprites leaves out sprites and sounds.";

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
    let mut aok_path = None;
    let mut ruleset = Ruleset::DEFAULT;
    let mut out = None;
    let (mut sprites, mut data_too) = (true, true);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--game" => game_path = Some(PathBuf::from(args.next().ok_or("--game needs a path")?)),
            "--aok" => aok_path = Some(PathBuf::from(args.next().ok_or("--aok needs a path")?)),
            "--ruleset" => {
                let name = args.next().ok_or("--ruleset needs aok or de")?;
                ruleset = Ruleset::parse(&name)
                    .ok_or_else(|| format!("unknown ruleset {name:?}, expected aok or de"))?;
            }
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
    let found_game = || {
        game_path
            .clone()
            .or_else(|| home.clone().and_then(|h| game::find(&h)))
    };
    if command == "convert" {
        let os = std::env::consts::OS;
        let env = |k: &str| std::env::var(k).ok();
        let root = oar_convert::paths::data_root(os, env);
        let aok = if ruleset == Ruleset::Aok {
            let found = aok_path
                .filter(|p| oar_convert::aok::source::has_game(p))
                .or_else(|| {
                    root.as_deref().and_then(|r| {
                        oar_convert::paths::find_aok(r, env("OAR_AOK_PATH").map(PathBuf::from))
                    })
                })
                .ok_or("The Age of Kings was not found; give the folder (or an .iso of the disc) with GAME/DATA/EMPIRES2.DAT in it with --aok PATH")?;
            if let Some(root) = &root {
                let _ = oar_convert::paths::remember_aok(root, &found);
            }
            Some(found)
        } else {
            None
        };
        let out = out
            .or_else(|| oar_convert::paths::data_dir(os, env, ruleset))
            .ok_or("no data folder found; give one with --out DIR")?;
        let de = if ruleset == Ruleset::De {
            Some(found_game().ok_or("the game was not found; give its folder with --game PATH")?)
        } else {
            None
        };
        let install = oar_convert::pipeline::Install {
            ruleset,
            de: de.as_deref(),
            aok: aok.as_deref(),
            progress: None,
        };
        let report =
            oar_convert::pipeline::convert_install(&install, &out, sprites, data_too, &mut |l| {
                println!("{l}");
            })?;
        print!("left out or changed:\n{report}");
        return Ok(());
    }
    let game_path =
        found_game().ok_or("the game was not found; give its folder with --game PATH")?;
    let (dat, bytes_len) = oar_convert::pipeline::read_dat(&game_path)?;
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
