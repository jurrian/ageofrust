//! The whole conversion of an installed game into the game's own data folder,
//! used by `oar-convert` and by the game when its data is out of date.

use std::path::Path;

use crate::dat::{self, Dat};
use crate::game;
use crate::incremental::{self, Fingerprint, Outcome, Stages};
use crate::map::Report;
use oar_data::Ruleset;

/// The palette of minimap colours, relative to the game folder.
const PALETTE_PATH: &str = "resources/_common/palettes/original.pal";

/// The English strings, relative to the game folder.
const STRINGS_PATH: &str = "resources/en/strings/key-value/key-value-strings-utf8.txt";

/// Sends a line of progress to `say`.
macro_rules! say {
    ($say:expr, $($arg:tt)*) => {
        $say(format!($($arg)*))
    };
}

/// Versions of the code that exports each slow part: raise one when a change
/// to its exporter changes what it writes, so that kept or reused copies of
/// it are made again.
const SPRITES_VERSION: u32 = 7;
const SOUNDS_VERSION: u32 = 1;
const UI_VERSION: u32 = 3;

/// What a conversion reads: the rules of one game, and the art of DE.
#[derive(Clone, Copy, Debug)]
pub struct Install<'a> {
    /// Whose rules are written.
    pub ruleset: Ruleset,
    /// The DE install: the art, the sounds and the interface, and for the DE
    /// ruleset the rules too.
    pub de: &'a Path,
    /// The Age of Kings install, which its ruleset needs.
    pub aok: Option<&'a Path>,
}

impl<'a> Install<'a> {
    /// DE's rules and art, from the DE install alone.
    pub fn de(game: &'a Path) -> Self {
        Install {
            ruleset: Ruleset::De,
            de: game,
            aok: None,
        }
    }
}

/// A number for the game install, which changes when the game is updated: its
/// data file, the strings, and the size of the executable.
fn game_fingerprint(game_path: &Path, strings: &str) -> u64 {
    let dat = std::fs::read(game_path.join(game::DAT_PATH)).unwrap_or_default();
    let exe = std::fs::metadata(game_path.join("AoE2DE_s.exe")).map_or(0, |m| m.len());
    Fingerprint::default()
        .with(&dat)
        .with(strings.as_bytes())
        .with(&exe.to_le_bytes())
        .finish()
}

/// Reads the game's data file.
pub fn read_dat(game_path: &Path) -> Result<(Dat, usize), String> {
    let dat_path = game_path.join(game::DAT_PATH);
    let packed =
        std::fs::read(&dat_path).map_err(|e| format!("cannot read {}: {e}", dat_path.display()))?;
    let bytes = dat::inflate(&packed)?;
    let dat = Dat::read(&bytes).map_err(|e| e.to_string())?;
    Ok((dat, bytes.len()))
}

/// Reads The Age of Kings' data file, and the number of bytes it inflates to.
pub fn read_aok(aok_path: &Path) -> Result<(crate::aok::AokDat, usize), String> {
    let dat_path = aok_path.join(crate::aok::DAT_PATH);
    let packed =
        std::fs::read(&dat_path).map_err(|e| format!("cannot read {}: {e}", dat_path.display()))?;
    let bytes = dat::inflate(&packed)?;
    let dat = crate::aok::AokDat::read(&bytes).map_err(|e| e.to_string())?;
    Ok((dat, bytes.len()))
}

/// The rules of a conversion, in the shape of DE's records, with the text
/// they are named by.
struct Rules {
    /// The rules.
    dat: Dat,
    /// The names and the text.
    strings: crate::strings::Strings,
    /// DE's pairs of units trained in two buildings (only DE has them).
    shared: crate::shared::SharedBuildings,
    /// A number that changes when the rules' source does.
    fingerprint: u64,
    /// The names the art knows each civilisation by.
    civ_art: Vec<(String, String)>,
}

/// Converts the game in `game_path` into `out`: its data, and unless
/// `sprites` is false its sprites and sounds, unless `data_too` is false
/// only those. Progress lines go to `say`; the result is the report of what
/// was left out or changed. DE's rules; see [`convert_install`].
pub fn convert(
    game_path: &Path,
    out: &Path,
    sprites: bool,
    data_too: bool,
    say: &mut dyn FnMut(String),
) -> Result<Report, String> {
    convert_install(&Install::de(game_path), out, sprites, data_too, say)
}

/// Converts `install` into `out`; see [`convert`].
pub fn convert_install(
    install: &Install<'_>,
    out: &Path,
    sprites: bool,
    data_too: bool,
    say: &mut dyn FnMut(String),
) -> Result<Report, String> {
    let game_path = install.de;
    let (de_dat, _) = read_dat(game_path)?;
    let strings_path = game_path.join(STRINGS_PATH);
    let de_text = std::fs::read_to_string(&strings_path)
        .map_err(|e| format!("cannot read {}: {e}", strings_path.display()))?;
    let palette_path = game_path.join(PALETTE_PATH);
    let palette = std::fs::read_to_string(&palette_path)
        .map_err(|e| format!("cannot read {}: {e}", palette_path.display()))?;
    let palette = crate::map::parse_palette(&palette);
    let rules = match install.ruleset {
        Ruleset::De => de_rules(&de_dat, game_path, &de_text),
        Ruleset::Aok => {
            let aok_path = install.aok.ok_or(
                "The Age of Kings is not installed where it was looked for: give its folder with --aok PATH or OAR_AOK_PATH",
            )?;
            aok_rules(&de_dat, aok_path)
        }
    }?;
    let (mut data, mut report) =
        crate::map::convert_with(&rules.dat, &rules.strings, &palette, &rules.shared);
    data.ruleset = install.ruleset;
    if install.ruleset == Ruleset::Aok {
        let (numerator, denominator) = crate::aok::NORMAL_SPEED;
        data.game_speed = oar_core::Fixed::from_ratio(numerator, denominator);
    }
    if install.ruleset == Ruleset::De && rules.shared.0.is_empty() {
        report.note("sharedbuildings.json missing: paired units train in both buildings");
    }
    // The art: DE's. Each unit of the rules gets what the DE unit with the
    // same id has.
    let assets = &de_dat;
    std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    if data_too {
        // The format file is written last: one that is there means the
        // conversion ran to the end.
        let _ = std::fs::remove_file(out.join("format.txt"));
        let ron = ron::ser::to_string_pretty(&data, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())?;
        std::fs::write(out.join("data.ron"), ron).map_err(|e| e.to_string())?;
        let maps = out.join("maps");
        // Each ruleset plays its own maps: The Age of Kings' come from its
        // `gamedata.drs`, and DE's scripts would ask for DE's units.
        let _ = std::fs::remove_dir_all(&maps);
        let scripts = match (install.ruleset, install.aok) {
            (Ruleset::Aok, Some(aok)) => crate::aok::maps::write_scripts(aok, &maps)?,
            _ => crate::maps::copy_scripts(game_path, &maps)?,
        };
        let ids = ron::ser::to_string(&crate::map::map_ids(&rules.dat, &rules.strings))
            .map_err(|e| e.to_string())?;
        std::fs::write(maps.join("ids.ron"), ids).map_err(|e| e.to_string())?;
        say!(say, "copied {scripts} random map scripts");
        say!(
            say,
            "wrote {} terrains, {} unit types, {} technologies and {} civilisations of {} to {}",
            data.terrains.len(),
            data.unit_types.len(),
            data.techs.len(),
            data.civs.len(),
            install.ruleset.title(),
            out.display()
        );
    }
    // The slow parts are kept when nothing they depend on has changed, or
    // taken from the converted folder of another data format.
    let game_fp = Fingerprint::default()
        .with(&game_fingerprint(game_path, &de_text).to_le_bytes())
        .with(&rules.fingerprint.to_le_bytes())
        .with(install.ruleset.id().as_bytes())
        .finish();
    let mut stages = Stages::new(out, incremental::donors(out));
    let unit_names = crate::map::unit_names(&rules.dat, &rules.strings);
    let terrain_names = crate::map::terrain_names(&rules.dat, &rules.strings);
    let tell = |name: &str, outcome: Outcome, say: &mut dyn FnMut(String)| match outcome {
        Outcome::Ran => {}
        Outcome::Kept => say!(say, "kept the {name}: nothing changed"),
        Outcome::Reused(from) => say!(say, "took the {name} from {}", from.display()),
    };
    if sprites {
        let fp = Fingerprint::default()
            .with(&game_fp.to_le_bytes())
            .with(&SPRITES_VERSION.to_le_bytes())
            .with_debug(&unit_names)
            .finish();
        let outcome = stages.stage(
            "sprites",
            fp,
            &["sprites", "sprites.ron", "terrain"],
            &mut report,
            |report| {
                // Each thread holds a whole decoded graphic; more would use too much memory.
                let threads = std::thread::available_parallelism()
                    .map_or(4, |n| n.get())
                    .min(6);
                let started = std::time::Instant::now();
                // The Age of Kings' rules draw with its own art (the user,
                // 2026-12-20): its SLPs and palette; DE's rules with DE's.
                let aok_art = match (install.ruleset, install.aok) {
                    (Ruleset::Aok, Some(aok)) => Some(crate::aok::art::Art::read(aok)?),
                    _ => None,
                };
                let (manifest, bytes) = match &aok_art {
                    Some(a) => crate::sprites::export(
                        &rules.dat,
                        &unit_names,
                        crate::sprites::Art::Aok(&a.graphics, &a.palette),
                        &out.join("sprites"),
                        threads,
                        report,
                    )?,
                    None => crate::sprites::export(
                        assets,
                        &unit_names,
                        crate::sprites::Art::De(game_path),
                        &out.join("sprites"),
                        threads,
                        report,
                    )?,
                };
                let ron = ron::ser::to_string(&manifest).map_err(|e| e.to_string())?;
                std::fs::write(out.join("sprites.ron"), ron).map_err(|e| e.to_string())?;
                // The terrains the rules have, with the textures of the art's.
                match &aok_art {
                    Some(a) => {
                        crate::aok::art::export_terrains(
                            &rules.dat,
                            a,
                            &out.join("terrain"),
                            report,
                        )?;
                    }
                    None => {
                        crate::sprites::export_terrains(
                            &rules.dat,
                            game_path,
                            &out.join("terrain"),
                            report,
                        )?;
                    }
                }
                say!(
                    say,
                    "wrote {} sprite sheets ({} MB) in {:.0?}",
                    manifest.graphics.len(),
                    bytes / 1_000_000,
                    started.elapsed()
                );
                Ok(())
            },
        )?;
        tell("sprites", outcome, say);
        let fp = Fingerprint::default()
            .with(&game_fp.to_le_bytes())
            .with(&SOUNDS_VERSION.to_le_bytes())
            .with_debug(&unit_names)
            .with_debug(&terrain_names)
            .with_debug(&rules.civ_art)
            .finish();
        let outcome = stages.stage(
            "sounds",
            fp,
            &["sounds", "sounds.ron"],
            &mut report,
            |report| {
                let started = std::time::Instant::now();
                let (sounds, files) = crate::sounds::export(
                    assets,
                    &rules.civ_art,
                    &unit_names,
                    &terrain_names,
                    game_path,
                    &out.join("sounds"),
                    report,
                )?;
                let ron = ron::ser::to_string(&sounds).map_err(|e| e.to_string())?;
                std::fs::write(out.join("sounds.ron"), ron).map_err(|e| e.to_string())?;
                say!(
                    say,
                    "wrote {files} sounds for {} unit types in {:.0?}",
                    sounds.units.len(),
                    started.elapsed()
                );
                Ok(())
            },
        )?;
        tell("sounds", outcome, say);
    }
    // The interface: its textures, fonts, crests, civilisation styles and icons.
    let wanted = crate::map::icon_sources_with(&rules.dat, assets, &rules.strings);
    let styles = crate::map::civ_styles_with(&rules.dat, assets);
    let fp = Fingerprint::default()
        .with(&game_fp.to_le_bytes())
        .with(&UI_VERSION.to_le_bytes())
        .with(&[u8::from(
            install.aok.is_some() && install.ruleset == Ruleset::Aok,
        )])
        .with_debug(&styles)
        .with_debug(&rules.civ_art)
        .with_debug(&wanted)
        .finish();
    let outcome = stages.stage("interface", fp, &["ui"], &mut report, |report| {
        let copied = crate::ui::export(game_path, &out.join("ui"), report)?;
        say!(say, "copied {copied} interface textures");
        let styles = ron::ser::to_string(&styles).map_err(|e| e.to_string())?;
        std::fs::write(out.join("ui/civ_styles.ron"), styles).map_err(|e| e.to_string())?;
        let fonts = crate::ui::export_fonts(game_path, &out.join("ui"), report)?;
        say!(say, "copied {fonts} interface fonts");
        let crests = crate::ui::export_crests(game_path, &out.join("ui"), &rules.civ_art, report)?;
        say!(
            say,
            "copied the tech tree buttons of {crests} civilisations"
        );
        let icons = crate::icons::export(game_path, &out.join("ui/icons"), &wanted, report)?;
        say!(say, "wrote {icons} unit, building and technology icons");
        // The Age of Kings' rules put its own command buttons on top.
        if let (Ruleset::Aok, Some(aok)) = (install.ruleset, install.aok) {
            let n = crate::aok::art::export_command_icons(aok, &out.join("ui/icons"), report)?;
            say!(say, "wrote {n} command button icons");
            let n = crate::aok::art::export_cursors(aok, &out.join("ui/cursors"), report)?;
            say!(say, "wrote {n} mouse cursors");
        }
        Ok(())
    })?;
    tell("interface", outcome, say);
    // DE's own hotkeys, where the game has them.
    match std::fs::read_to_string(game_path.join(crate::hotkeys::PATH)) {
        Ok(json) => {
            let panels: std::collections::BTreeSet<String> =
                crate::map::unit_names(&rules.dat, &rules.strings)
                    .into_values()
                    .collect();
            let targets = crate::map::hotkey_targets_with(&rules.dat, assets, &rules.strings);
            let hotkeys = crate::hotkeys::parse(&json, &targets, &panels)?;
            let text = ron::ser::to_string(&hotkeys).map_err(|e| e.to_string())?;
            std::fs::write(out.join("hotkeys.ron"), text).map_err(|e| e.to_string())?;
            say!(
                say,
                "wrote the hotkeys of {} panels and {} commands",
                hotkeys.groups.len(),
                hotkeys.commands.len()
            );
        }
        Err(_) => report.note("hotkeys missing"),
    }
    std::fs::write(out.join("report.txt"), report.to_string()).map_err(|e| e.to_string())?;
    if data_too {
        std::fs::write(out.join("format.txt"), oar_data::format_text())
            .map_err(|e| e.to_string())?;
    }
    Ok(report)
}

/// DE's rules: its file, its text and its pairs of units.
fn de_rules(de: &Dat, game_path: &Path, text: &str) -> Result<Rules, String> {
    let shared_path = game_path.join(crate::shared::PATH);
    let shared = match std::fs::read_to_string(&shared_path) {
        Ok(json) => crate::shared::SharedBuildings::parse(&json)?,
        Err(_) => crate::shared::SharedBuildings::default(),
    };
    let names = crate::map::civ_name_list(de);
    Ok(Rules {
        dat: de.clone(),
        strings: crate::strings::Strings::parse(text),
        shared,
        fingerprint: 0,
        civ_art: names.iter().map(|n| (n.clone(), n.clone())).collect(),
    })
}

/// The Age of Kings' rules, in DE's record shapes, with its own text and the
/// terrains showing DE's art.
fn aok_rules(de: &Dat, aok_path: &Path) -> Result<Rules, String> {
    let (aok, _) = read_aok(aok_path)?;
    let mut dat = crate::aok::adapt::to_dat(&aok);
    crate::aok::adapt::borrow_terrain_art(&mut dat);
    let language_path = aok_path.join(crate::aok::LANGUAGE_PATH);
    let language = std::fs::read(&language_path)
        .map_err(|e| format!("cannot read {}: {e}", language_path.display()))?;
    let strings = crate::aok::language::strings(&language)?;
    let packed = std::fs::read(aok_path.join(crate::aok::DAT_PATH)).unwrap_or_default();
    let fingerprint = Fingerprint::default()
        .with(&packed)
        .with(&language)
        .finish();
    Ok(Rules {
        civ_art: crate::map::civ_art_names(&dat, de),
        dat,
        strings,
        shared: crate::shared::SharedBuildings::default(),
        fingerprint,
    })
}

/// Whether a converted data folder is usable as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Freshness {
    /// Made by a converter of the current format, with everything in it.
    Current,
    /// There is no converted data in the folder.
    Missing,
    /// Converted by an older (or unknown) converter, for this reason.
    Stale(String),
}

/// Looks at the converted data in `dir`.
pub fn freshness(dir: &Path) -> Freshness {
    if !dir.join("data.ron").is_file() {
        return Freshness::Missing;
    }
    let needs = oar_data::DATA_FORMAT;
    match std::fs::read_to_string(dir.join("format.txt")) {
        Err(_) => {
            return Freshness::Stale(format!(
                "it was converted before data formats were numbered; this game needs format {needs}"
            ));
        }
        Ok(text) => match oar_data::parse_format(&text) {
            Some(n) if n == needs => {}
            Some(n) => {
                return Freshness::Stale(format!(
                    "it has format {n}; this game needs format {needs}"
                ));
            }
            None => {
                return Freshness::Stale(format!(
                    "its format file is unreadable; this game needs format {needs}"
                ));
            }
        },
    }
    if !dir.join("ui").is_dir() {
        return Freshness::Stale("it has no interface art".into());
    }
    Freshness::Current
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Freshness, freshness};

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oar-fresh-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn current(d: &std::path::Path) {
        std::fs::write(d.join("data.ron"), "x").unwrap();
        std::fs::write(d.join("format.txt"), oar_data::format_text()).unwrap();
        std::fs::create_dir_all(d.join("ui")).unwrap();
    }

    #[test]
    fn an_empty_or_absent_folder_has_no_converted_data() {
        assert_eq!(freshness(&dir("empty")), Freshness::Missing);
        assert_eq!(freshness(&dir("none").join("nowhere")), Freshness::Missing);
    }

    #[test]
    fn a_folder_of_the_current_format_with_its_art_is_current() {
        let d = dir("current");
        current(&d);
        assert_eq!(freshness(&d), Freshness::Current);
    }

    #[test]
    fn data_from_before_format_numbers_is_stale() {
        let d = dir("unnumbered");
        current(&d);
        std::fs::remove_file(d.join("format.txt")).unwrap();
        let Freshness::Stale(reason) = freshness(&d) else {
            panic!("data without a format file is stale")
        };
        assert!(reason.contains("format"), "{reason}");
    }

    #[test]
    fn another_format_number_is_stale_and_says_both() {
        let d = dir("other");
        current(&d);
        std::fs::write(d.join("format.txt"), "1\n").unwrap();
        let Freshness::Stale(reason) = freshness(&d) else {
            panic!("an older format is stale")
        };
        assert!(reason.contains('1') && reason.contains(&oar_data::DATA_FORMAT.to_string()));
        std::fs::write(d.join("format.txt"), "banana").unwrap();
        assert!(matches!(freshness(&d), Freshness::Stale(_)), "unreadable");
    }

    #[test]
    fn data_without_the_interface_art_is_stale() {
        let d = dir("no-ui");
        current(&d);
        std::fs::remove_dir_all(d.join("ui")).unwrap();
        let Freshness::Stale(reason) = freshness(&d) else {
            panic!("no ui folder is stale")
        };
        assert!(reason.contains("interface"), "{reason}");
    }
}
