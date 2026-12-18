//! `oar-convert`: reads an installed copy of the game.

use std::path::PathBuf;
use std::process::ExitCode;

use oar_convert::dat::{self, Dat};
use oar_convert::game;

/// The palette of minimap colours, relative to the game folder.
const PALETTE_PATH: &str = "resources/_common/palettes/original.pal";

/// The English strings, relative to the game folder.
const STRINGS_PATH: &str = "resources/en/strings/key-value/key-value-strings-utf8.txt";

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
    let dat_path = game_path.join(game::DAT_PATH);
    let packed =
        std::fs::read(&dat_path).map_err(|e| format!("cannot read {}: {e}", dat_path.display()))?;
    let bytes = dat::inflate(&packed)?;
    let dat = Dat::read(&bytes).map_err(|e| e.to_string())?;
    if command == "convert" {
        let os = std::env::consts::OS;
        let out = out
            .or_else(|| oar_convert::paths::data_dir(os, |k| std::env::var(k).ok()))
            .ok_or("no data folder found; give one with --out DIR")?;
        let strings_path = game_path.join(STRINGS_PATH);
        let text = std::fs::read_to_string(&strings_path)
            .map_err(|e| format!("cannot read {}: {e}", strings_path.display()))?;
        let palette_path = game_path.join(PALETTE_PATH);
        let palette = std::fs::read_to_string(&palette_path)
            .map_err(|e| format!("cannot read {}: {e}", palette_path.display()))?;
        let strings = oar_convert::strings::Strings::parse(&text);
        let (data, mut report) =
            oar_convert::map::convert(&dat, &strings, &oar_convert::map::parse_palette(&palette));
        std::fs::create_dir_all(&out)
            .map_err(|e| format!("cannot create {}: {e}", out.display()))?;
        if data_too {
            let ron = ron::ser::to_string_pretty(&data, ron::ser::PrettyConfig::default())
                .map_err(|e| e.to_string())?;
            std::fs::write(out.join("data.ron"), ron).map_err(|e| e.to_string())?;
            std::fs::write(out.join("format.txt"), oar_data::format_text())
                .map_err(|e| e.to_string())?;
            let maps = out.join("maps");
            let scripts = oar_convert::maps::copy_scripts(&game_path, &maps)?;
            let ids = ron::ser::to_string(&oar_convert::map::map_ids(&dat, &strings))
                .map_err(|e| e.to_string())?;
            std::fs::write(maps.join("ids.ron"), ids).map_err(|e| e.to_string())?;
            println!("copied {scripts} random map scripts");
            println!(
                "wrote {} terrains, {} unit types, {} technologies and {} civilisations to {}",
                data.terrains.len(),
                data.unit_types.len(),
                data.techs.len(),
                data.civs.len(),
                out.display()
            );
        }
        if sprites {
            // Each thread holds a whole decoded graphic; more would use too much memory.
            let threads = std::thread::available_parallelism()
                .map_or(4, |n| n.get())
                .min(6);
            let units = oar_convert::map::unit_names(&dat, &strings);
            let started = std::time::Instant::now();
            let (manifest, bytes) = oar_convert::sprites::export(
                &dat,
                &units,
                &game_path,
                &out.join("sprites"),
                threads,
                &mut report,
            )?;
            let ron = ron::ser::to_string(&manifest).map_err(|e| e.to_string())?;
            std::fs::write(out.join("sprites.ron"), ron).map_err(|e| e.to_string())?;
            oar_convert::sprites::export_terrains(
                &dat,
                &game_path,
                &out.join("terrain"),
                &mut report,
            )?;
            println!(
                "wrote {} sprite sheets ({} MB) in {:.0?}",
                manifest.graphics.len(),
                bytes / 1_000_000,
                started.elapsed()
            );
            let started = std::time::Instant::now();
            let (sounds, files) = oar_convert::sounds::export(
                &dat,
                &units,
                &oar_convert::map::terrain_names(&dat, &strings),
                &game_path,
                &out.join("sounds"),
                &mut report,
            )?;
            let ron = ron::ser::to_string(&sounds).map_err(|e| e.to_string())?;
            std::fs::write(out.join("sounds.ron"), ron).map_err(|e| e.to_string())?;
            println!(
                "wrote {files} sounds for {} unit types in {:.0?}",
                sounds.units.len(),
                started.elapsed()
            );
        }
        let copied = oar_convert::ui::export(&game_path, &out.join("ui"), &mut report)?;
        println!("copied {copied} interface textures");
        let styles =
            ron::ser::to_string(&oar_convert::map::civ_styles(&dat)).map_err(|e| e.to_string())?;
        std::fs::write(out.join("ui/civ_styles.ron"), styles).map_err(|e| e.to_string())?;
        let fonts = oar_convert::ui::export_fonts(&game_path, &out.join("ui"), &mut report)?;
        println!("copied {fonts} interface fonts");
        let crests = oar_convert::ui::export_crests(
            &game_path,
            &out.join("ui"),
            &oar_convert::map::civ_name_list(&dat),
            &mut report,
        )?;
        println!("copied the tech tree buttons of {crests} civilisations");
        let wanted = oar_convert::map::icon_sources(&dat, &strings);
        let icons =
            oar_convert::icons::export(&game_path, &out.join("ui/icons"), &wanted, &mut report)?;
        println!("wrote {icons} unit, building and technology icons");
        std::fs::write(out.join("report.txt"), report.to_string()).map_err(|e| e.to_string())?;
        print!("left out or changed:\n{report}");
        return Ok(());
    }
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
