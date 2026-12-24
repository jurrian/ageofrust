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
const SPRITES_VERSION: u32 = 12;
const SOUNDS_VERSION: u32 = 4;
const UI_VERSION: u32 = 6;

/// One step of a conversion under way: the stage it is in and how far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// What is being done, in words for the player.
    pub stage: &'static str,
    /// Items done in this stage, and how many there are (0 when not counted).
    pub done: usize,
    pub total: usize,
    /// How far the whole conversion is, in thousandths.
    pub per_mille: u32,
}

/// Where the steps of a conversion are sent. They may come from several
/// threads, and often: the receiver should not do much with each.
#[derive(Clone, Copy)]
pub struct Reporter<'a>(pub &'a (dyn Fn(Step) + Sync));

impl std::fmt::Debug for Reporter<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reporter")
    }
}

/// The stages of a conversion with the share of the whole each is given, in
/// thousandths: the data file, sprites, sounds and the interface.
const STAGES: [(&str, u32); 4] = [
    ("Reading the data file", 50),
    ("Converting sprites", 650),
    ("Converting sounds", 200),
    ("Converting the interface", 100),
];

/// What a conversion reads: the rules of one game, and its art.
#[derive(Clone, Copy, Debug)]
pub struct Install<'a> {
    /// Whose rules are written.
    pub ruleset: Ruleset,
    /// The DE install: for the DE ruleset its rules and art. The Age of Kings'
    /// ruleset never reads it.
    pub de: Option<&'a Path>,
    /// The Age of Kings install, CD or ISO image, which its ruleset needs
    /// and draws and sounds from.
    pub aok: Option<&'a Path>,
    /// Where progress is reported, if anywhere.
    pub progress: Option<Reporter<'a>>,
}

impl<'a> Install<'a> {
    /// DE's rules and art, from the DE install alone.
    pub fn de(game: &'a Path) -> Self {
        Install {
            ruleset: Ruleset::De,
            de: Some(game),
            aok: None,
            progress: None,
        }
    }

    /// The Age of Kings' rules and art, from its install, CD or ISO image
    /// alone.
    pub fn aok(path: &'a Path) -> Self {
        Install {
            ruleset: Ruleset::Aok,
            de: None,
            aok: Some(path),
            progress: None,
        }
    }

    /// Reports `done` of `total` in stage `stage` (an index of [`STAGES`]).
    fn report(&self, stage: usize, done: usize, total: usize) {
        let Some(Reporter(send)) = self.progress else {
            return;
        };
        let before: u32 = STAGES[..stage].iter().map(|s| s.1).sum();
        let share = STAGES[stage].1;
        let within = if total == 0 {
            0
        } else {
            (u64::from(share) * done.min(total) as u64 / total as u64) as u32
        };
        send(Step {
            stage: STAGES[stage].0,
            done,
            total,
            per_mille: before + within,
        });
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
    let packed = crate::aok::source::AokSource::open(aok_path)?.read(crate::aok::DAT_PATH)?;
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
    /// The game's own text by number (The Age of Kings only; its hotkeys are in it).
    text: std::collections::BTreeMap<u32, String>,
}

/// DE's folder, which the DE ruleset's art and sounds are read from.
fn de_path<'a>(install: &Install<'a>) -> Result<&'a Path, String> {
    install.de.ok_or_else(|| {
        "the Definitive Edition's art needs DE's folder: give it with --game PATH".to_string()
    })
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
    install.report(0, 0, 1);
    // The rules, the strings and the palette: DE's from its install, The Age
    // of Kings' from its own files alone.
    let (rules, palette, game_fp) = match install.ruleset {
        Ruleset::De => {
            let game_path = install.de.ok_or(
                "the Definitive Edition ruleset needs DE's folder: give it with --game PATH",
            )?;
            let (de_dat, _) = read_dat(game_path)?;
            let strings_path = game_path.join(STRINGS_PATH);
            let de_text = std::fs::read_to_string(&strings_path)
                .map_err(|e| format!("cannot read {}: {e}", strings_path.display()))?;
            let palette_path = game_path.join(PALETTE_PATH);
            let palette = std::fs::read_to_string(&palette_path)
                .map_err(|e| format!("cannot read {}: {e}", palette_path.display()))?;
            let rules = de_rules(&de_dat, game_path, &de_text)?;
            let fp = game_fingerprint(game_path, &de_text);
            (rules, crate::map::parse_palette(&palette), fp)
        }
        Ruleset::Aok => {
            let aok_path = install.aok.ok_or(
                "The Age of Kings is not installed where it was looked for: give its folder or ISO with --aok PATH or OAR_AOK_PATH",
            )?;
            let rules = aok_rules(aok_path)?;
            let palette = crate::aok::art::palette_text(aok_path)?;
            (rules, crate::map::parse_palette(&palette), 0)
        }
    };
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
    // DE's art goes by the DE unit with the same id as the unit of the rules;
    // The Age of Kings' art is by the rules' own records.
    let assets = &rules.dat;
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
        let scripts = match (install.ruleset, install.aok, install.de) {
            (Ruleset::Aok, Some(aok), _) => crate::aok::maps::write_scripts(aok, &maps)?,
            (_, _, Some(game_path)) => crate::maps::copy_scripts(game_path, &maps)?,
            _ => 0,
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
        .with(&game_fp.to_le_bytes())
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
                let sprite_progress = |done: usize, total: usize| {
                    install.report(1, done, total);
                };
                let (manifest, bytes) = match &aok_art {
                    Some(a) => crate::sprites::export(
                        &rules.dat,
                        &unit_names,
                        crate::sprites::Art::Aok(&a.graphics, &a.palette),
                        &out.join("sprites"),
                        threads,
                        &sprite_progress,
                        report,
                    )?,
                    None => crate::sprites::export(
                        assets,
                        &unit_names,
                        crate::sprites::Art::De(de_path(install)?),
                        &out.join("sprites"),
                        threads,
                        &sprite_progress,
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
                            de_path(install)?,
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
                install.report(2, 0, 1);
                let (sounds, files) = match install.aok.filter(|_| install.ruleset == Ruleset::Aok)
                {
                    Some(aok) => crate::aok::sounds::export(
                        aok,
                        &rules.dat,
                        &crate::map::civ_name_list(&rules.dat),
                        &unit_names,
                        &out.join("sounds"),
                        report,
                    )?,
                    None => crate::sounds::export(
                        assets,
                        &rules.civ_art,
                        &unit_names,
                        &terrain_names,
                        de_path(install)?,
                        &out.join("sounds"),
                        report,
                    )?,
                };
                install.report(2, 1, 1);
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
    install.report(3, 0, 1);
    let outcome = stages.stage("interface", fp, &["ui"], &mut report, |report| {
        if let (Ruleset::Aok, Some(aok)) = (install.ruleset, install.aok) {
            // The Age of Kings' interface: its icons, buttons and cursors from
            // `interfac.drs`, the panels drawn.
            let civs: Vec<(String, i8)> = crate::map::civ_name_list(&rules.dat)
                .into_iter()
                .zip(rules.dat.civs.iter().skip(1).map(|c| c.icon_set))
                .collect();
            let icons =
                crate::aok::interface::export(aok, &out.join("ui"), &wanted, &civs, report)?;
            say!(say, "wrote {icons} unit, building and technology icons");
            let n = crate::aok::art::export_command_icons(aok, &out.join("ui/icons"), report)?;
            say!(say, "wrote {n} command button icons");
            let n = crate::aok::art::export_cursors(aok, &out.join("ui/cursors"), report)?;
            say!(say, "wrote {n} mouse cursors");
            return Ok(());
        }
        let game_path = de_path(install)?;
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
        Ok(())
    })?;
    tell("interface", outcome, say);
    install.report(3, 1, 1);
    // The default hotkeys: The Age of Kings' from its data file, DE's from
    // its `hotkeys.json`.
    let panels: std::collections::BTreeSet<String> =
        crate::map::unit_names(&rules.dat, &rules.strings)
            .into_values()
            .collect();
    let hotkeys = match (install.ruleset, install.de) {
        (Ruleset::Aok, _) => Some(crate::aok::hotkeys::table(
            &rules.dat,
            &rules.strings,
            &rules.text,
        )),
        (_, Some(game_path)) => match std::fs::read_to_string(game_path.join(crate::hotkeys::PATH))
        {
            Ok(json) => {
                let targets = crate::map::hotkey_targets_with(&rules.dat, assets, &rules.strings);
                Some(crate::hotkeys::parse(&json, &targets, &panels)?)
            }
            Err(_) => None,
        },
        _ => None,
    };
    match hotkeys {
        Some(hotkeys) => {
            let text = ron::ser::to_string(&hotkeys).map_err(|e| e.to_string())?;
            std::fs::write(out.join("hotkeys.ron"), text).map_err(|e| e.to_string())?;
            say!(
                say,
                "wrote the hotkeys of {} panels and {} commands",
                hotkeys.groups.len(),
                hotkeys.commands.len()
            );
        }
        None => report.note("hotkeys missing"),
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
        text: Default::default(),
    })
}

/// The Age of Kings' rules, in DE's record shapes, with its own text.
fn aok_rules(aok_path: &Path) -> Result<Rules, String> {
    let (aok, _) = read_aok(aok_path)?;
    let mut dat = crate::aok::adapt::to_dat(&aok);
    crate::aok::adapt::borrow_terrain_art(&mut dat);
    let source = crate::aok::source::AokSource::open(aok_path)?;
    let language = source.read(crate::aok::LANGUAGE_PATH)?;
    let strings = crate::aok::language::strings(&language)?;
    let text = crate::aok::language::read_strings(&language)?;
    let packed = source.read(crate::aok::DAT_PATH).unwrap_or_default();
    let fingerprint = Fingerprint::default()
        .with(&packed)
        .with(&language)
        .finish();
    let names = crate::map::civ_name_list(&dat);
    Ok(Rules {
        civ_art: names.iter().map(|n| (n.clone(), n.clone())).collect(),
        dat,
        strings,
        shared: crate::shared::SharedBuildings::default(),
        fingerprint,
        text,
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
