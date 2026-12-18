//! `oar-convert`: reads an installed copy of the game.

use std::path::PathBuf;
use std::process::ExitCode;

use oar_convert::reader::Reader;
use oar_convert::{dat, game};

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
    let mut reader = Reader::new(&bytes);
    let version = reader
        .fixed_string(8, "version")
        .map_err(|e| e.to_string())?;
    dat::check_version(&version)?;
    println!("game: {}", game_path.display());
    println!("version: {version} ({} bytes)", bytes.len());
    Ok(())
}
