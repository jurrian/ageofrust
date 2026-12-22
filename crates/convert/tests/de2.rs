//! Converts the installed game when `OAR_DE2_PATH` names its folder, and
//! plays the result.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;
use oar_convert::map::{convert_with, parse_palette};
use oar_convert::strings::Strings;
use oar_core::Tile;
use oar_data::{CivId, GameData};
use oar_sim::{Command, CommandPayload, GameSetup, Map, PlayerId, Sim, StartUnit};

fn game() -> Option<PathBuf> {
    let path = std::env::var_os("OAR_DE2_PATH").map(PathBuf::from);
    if path.is_none() {
        eprintln!("skipped: set OAR_DE2_PATH to the AoE2 DE folder");
    }
    path
}

fn converted(game: &Path) -> GameData {
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let strings = std::fs::read_to_string(
        game.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
    )
    .unwrap();
    let palette =
        std::fs::read_to_string(game.join("resources/_common/palettes/original.pal")).unwrap();
    let shared = std::fs::read_to_string(game.join(oar_convert::shared::PATH)).unwrap();
    let shared = oar_convert::shared::SharedBuildings::parse(&shared).unwrap();
    let (data, _) = convert_with(
        &dat,
        &Strings::parse(&strings),
        &parse_palette(&palette),
        &shared,
    );
    let ron = ron::ser::to_string(&data).unwrap();
    GameData::from_ron(&ron).unwrap_or_else(|e| panic!("converted data does not load: {e:?}"))
}

#[test]
fn the_installed_game_converts_to_data_that_loads() {
    let Some(game) = game() else { return };
    let data = converted(&game);
    let villager = data.unit_type_id("villager").expect("villager");
    assert_eq!(data.unit_type(villager).hp, 25);
    assert!(data.unit_type_id("archer").is_some());
    assert!(data.tech_id("loom").is_some());
    assert!(data.civ_id("british").is_some());
    let with_bonuses = data.civs.iter().filter(|c| !c.bonuses.is_empty()).count();
    assert!(
        with_bonuses > 30,
        "only {with_bonuses} civilisations have bonuses"
    );
}

#[test]
fn the_converted_data_plays() {
    let Some(game) = game() else { return };
    let data = Arc::new(converted(&game));
    let unit = |name| {
        data.unit_type_id(name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let grass = data.terrain_id("grass").expect("grass");
    let civ = |name| data.civ_id(name).unwrap_or_else(|| panic!("no {name}"));
    let mut units = Vec::new();
    for (player, x) in [(0u8, 8), (1, 40)] {
        let owner = Some(PlayerId(player));
        units.push(StartUnit {
            owner,
            unit_type: unit("town_center"),
            pos: Tile::new(x, 8).center(),
        });
        for dx in 0..3 {
            units.push(StartUnit {
                owner,
                unit_type: unit("villager"),
                pos: Tile::new(x - 2 + dx, 12).center(),
            });
        }
    }
    units.push(StartUnit {
        owner: None,
        unit_type: unit("tree"),
        pos: Tile::new(8, 16).center(),
    });
    let setup = GameSetup {
        seed: 7,
        players: 2,
        resources: [200, 200, 100, 200],
        civs: vec![civ("british"), civ("french")],
        map: Map::new(48, 48, grass),
        units,
    };
    let _: CivId = setup.civs[0];
    let mut sim = Sim::new(data.clone(), &setup).expect("the setup is valid");
    let center = sim
        .units()
        .iter()
        .find(|u| u.owner == Some(PlayerId(0)) && u.unit_type == unit("town_center"))
        .unwrap()
        .id;
    let tree = sim.units().iter().find(|u| u.owner.is_none()).unwrap().id;
    let villagers: Vec<_> = sim
        .units()
        .iter()
        .filter(|u| u.owner == Some(PlayerId(0)) && u.unit_type == unit("villager"))
        .map(|u| u.id)
        .collect();
    let orders = vec![
        Command {
            tick: 0,
            player: PlayerId(0),
            payload: CommandPayload::Train {
                building: center,
                unit_type: unit("villager"),
            },
        },
        Command {
            tick: 0,
            player: PlayerId(0),
            payload: CommandPayload::Gather {
                units: villagers,
                target: tree,
            },
        },
    ];
    sim.step(&orders).expect("orders are well formed");
    // 90 seconds: walk to the tree, fill up with 10 wood, walk back.
    for _ in 0..1800 {
        sim.step(&[]).unwrap();
    }
    let [food, wood, ..] = sim.stockpile(PlayerId(0));
    assert!(food < 200, "a villager was paid for");
    assert!(wood > 200, "wood was gathered");
    let villagers = sim
        .units()
        .iter()
        .filter(|u| u.owner == Some(PlayerId(0)) && u.unit_type == unit("villager"))
        .count();
    assert_eq!(villagers, 4, "a villager was trained");
}

#[test]
fn the_villagers_idle_sprite_decodes() {
    let Some(game) = game() else { return };
    let path = game.join("resources/_common/drs/graphics/u_vil_male_villager_idleA_x1.sld");
    let sld = oar_convert::sld::Sld::read(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(sld.frames.len(), 961);
    let drawn = sld.frames[..960]
        .iter()
        .filter(|f| {
            f.main
                .as_ref()
                .is_some_and(|m| m.pixels.iter().any(|p| p[3] > 0))
        })
        .count();
    assert_eq!(drawn, 960, "every animation frame has pixels");
    assert!(
        sld.frames.iter().any(|f| f.player.is_some()),
        "villagers wear player colour"
    );
}

#[test]
fn the_villagers_sprites_export_to_sheets_matching_the_manifest() {
    let Some(game) = game() else { return };
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let out = std::env::temp_dir().join(format!("oar-sprites-{}", std::process::id()));
    let units = std::collections::BTreeMap::from([(83, "villager".to_string())]);
    let mut report = oar_convert::map::Report::default();
    let (manifest, bytes) = oar_convert::sprites::export(
        &dat,
        &units,
        oar_convert::sprites::Art::De(&game),
        &out,
        4,
        &|_, _| {},
        &mut report,
    )
    .unwrap();
    assert!(bytes > 0);
    let villager = &manifest.units["villager"];
    let idle = villager.idle.as_ref().expect("an idle graphic");
    assert!(villager.walk.is_some() && villager.death.is_some());
    let graphic = &manifest.graphics[idle];
    assert_eq!(
        (graphic.angles, graphic.frames.len()),
        (16, 16 * usize::from(graphic.frames_per_angle))
    );
    assert!(graphic.mask, "villagers wear player colour");
    let decoder = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(out.join(format!("{idle}.png"))).unwrap(),
    ));
    let info = decoder.read_info().unwrap();
    assert_eq!(
        (info.info().width, info.info().height),
        (graphic.sheet_width, graphic.sheet_height)
    );
    assert!(
        graphic
            .frames
            .iter()
            .all(|f| f.x + f.w <= graphic.sheet_width && f.y + f.h <= graphic.sheet_height)
    );
    assert!(out.join(format!("{idle}_mask.png")).exists());
    std::fs::remove_dir_all(&out).unwrap();
}

#[test]
fn terrain_textures_export() {
    let Some(game) = game() else { return };
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let out = std::env::temp_dir().join(format!("oar-terrain-{}", std::process::id()));
    let mut report = oar_convert::map::Report::default();
    let count = oar_convert::sprites::export_terrains(&dat, &game, &out, &mut report).unwrap();
    assert!(count > 50, "{count} terrains");
    let grass = out.join("g_grs.png");
    let info = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(&grass).unwrap(),
    ))
    .read_info()
    .unwrap();
    assert_eq!((info.info().width, info.info().height), (512, 512));
    std::fs::remove_dir_all(&out).unwrap();
}

#[test]
fn a_voice_line_converts_to_ogg_opus() {
    let Some(game) = game() else { return };
    let bytes = std::fs::read(game.join("wwise/en/Base.pck")).unwrap();
    let package = oar_convert::wwise::akpk::Package::read(&bytes).unwrap();
    let id = package.stream_ids().next().expect("streams");
    let ogg = oar_convert::wwise::opus::wem_to_ogg(package.stream(id).unwrap()).unwrap();
    assert_eq!(&ogg[..4], b"OggS");
    if let Some(out) = std::env::var_os("OAR_OGG_OUT") {
        std::fs::write(out, &ogg).unwrap();
    }
}

#[test]
fn arabia_generates_for_two_players() {
    let Some(game) = game() else { return };
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let strings = Strings::parse(
        &std::fs::read_to_string(
            game.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
        )
        .unwrap(),
    );
    let data = converted(&game);
    let ids = oar_convert::map::map_ids(&dat, &strings);
    let dir = game.join(oar_convert::maps::SCRIPTS_DIR);
    let text = format!(
        "#include_drs random_map.def\n{}",
        std::fs::read_to_string(dir.join("Arabia.rms")).unwrap()
    );
    let loader = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let generate = |seed| {
        let script = oar_maps::script::Script::parse(
            &text,
            &oar_maps::script::Context::standard(2),
            &mut oar_core::Rng::new(seed),
            &loader,
        )
        .unwrap();
        oar_maps::generate::generate(&script, &ids, &data, 2, &mut oar_core::Rng::new(seed))
            .unwrap()
    };
    let g = generate(4);
    let count = |name: &str, owner: Option<u8>| {
        let id = data
            .unit_type_id(name)
            .unwrap_or_else(|| panic!("no {name}"));
        g.units
            .iter()
            .filter(|u| u.unit_type == id && u.owner.map(|p| p.0) == owner)
            .count()
    };
    eprintln!(
        "map {}x{}, {} units",
        g.map.width(),
        g.map.height(),
        g.units.len()
    );
    let mut kinds = std::collections::BTreeMap::new();
    for u in &g.units {
        *kinds
            .entry((
                data.unit_type(u.unit_type).name.clone(),
                u.owner.map(|p| p.0),
            ))
            .or_insert(0) += 1;
    }
    eprintln!("{kinds:?}");
    eprintln!("skipped: {:?}", g.skipped);
    let mut terrains = std::collections::BTreeMap::new();
    for ne in 0..120 {
        for se in 0..120 {
            *terrains
                .entry(
                    data.terrain(g.map.get(oar_core::Tile::new(ne, se)).unwrap())
                        .name
                        .clone(),
                )
                .or_insert(0) += 1;
        }
    }
    eprintln!("terrains: {terrains:?}");
    for p in 0..2 {
        assert_eq!(count("town_center", Some(p)), 1, "player {p}'s town centre");
        assert!(count("villager", Some(p)) >= 3, "player {p}'s villagers");
    }
    assert!(count("gold_mine", None) >= 8 && count("stone_mine", None) >= 5);
    assert!(g.units.len() > 500, "forests");
    assert_eq!(generate(4), g, "same seed, same map");
    // The generated start plays.
    let setup = oar_sim::GameSetup {
        seed: 4,
        players: 2,
        resources: [200; 4],
        civs: vec![oar_data::CivId(0), oar_data::CivId(1)],
        map: g.map.clone(),
        units: g.units.clone(),
    };
    let mut sim =
        oar_sim::Sim::new(std::sync::Arc::new(data.clone()), &setup).expect("a valid start");
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
}

#[test]
fn the_ai_grows_on_arabia() {
    let Some(game) = game() else { return };
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let strings = Strings::parse(
        &std::fs::read_to_string(
            game.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
        )
        .unwrap(),
    );
    let data = converted(&game);
    let ids = oar_convert::map::map_ids(&dat, &strings);
    let dir = game.join(oar_convert::maps::SCRIPTS_DIR);
    let text = format!(
        "#include_drs random_map.def\n{}",
        std::fs::read_to_string(dir.join("Arabia.rms")).unwrap()
    );
    let loader = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let script = oar_maps::script::Script::parse(
        &text,
        &oar_maps::script::Context::standard(2),
        &mut oar_core::Rng::new(4),
        &loader,
    )
    .unwrap();
    let g =
        oar_maps::generate::generate(&script, &ids, &data, 2, &mut oar_core::Rng::new(4)).unwrap();
    let setup = GameSetup {
        seed: 4,
        players: 2,
        resources: [200; 4],
        civs: vec![oar_data::CivId(0), oar_data::CivId(1)],
        map: g.map,
        units: g.units,
    };
    let mut sim = Sim::new(Arc::new(data.clone()), &setup).unwrap();
    let ai = PlayerId(1);
    for tick in 0..3000u64 {
        let commands: Vec<Command> = if tick % oar_ai::THINK_EVERY == 0 {
            oar_ai::think(&sim, ai)
                .into_iter()
                .map(|payload| Command {
                    tick,
                    player: ai,
                    payload,
                })
                .collect()
        } else {
            Vec::new()
        };
        sim.step(&commands).unwrap();
    }
    let own = |name: &str| {
        let id = data.unit_type_id(name).unwrap();
        sim.units()
            .iter()
            .filter(|u| u.owner == Some(ai) && u.unit_type == id)
            .count()
    };
    eprintln!(
        "after 150 s: {} villagers, {} houses, stock {:?}",
        own("villager"),
        own("house"),
        sim.stockpile(ai)
    );
    // Food comes only from foraging until the simulation has herding, hunting and farms.
    assert!(own("villager") >= 6, "the AI trains villagers");
    assert!(own("house") >= 1, "the AI builds houses");
}

#[test]
fn the_ai_reaches_the_feudal_age_on_arabia() {
    let Some(game) = game() else { return };
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let strings = Strings::parse(
        &std::fs::read_to_string(
            game.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
        )
        .unwrap(),
    );
    let data = converted(&game);
    let ids = oar_convert::map::map_ids(&dat, &strings);
    let dir = game.join(oar_convert::maps::SCRIPTS_DIR);
    let text = format!(
        "#include_drs random_map.def\n{}",
        std::fs::read_to_string(dir.join("Arabia.rms")).unwrap()
    );
    let loader = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let script = oar_maps::script::Script::parse(
        &text,
        &oar_maps::script::Context::standard(2),
        &mut oar_core::Rng::new(4),
        &loader,
    )
    .unwrap();
    let g =
        oar_maps::generate::generate(&script, &ids, &data, 2, &mut oar_core::Rng::new(4)).unwrap();
    let setup = GameSetup {
        seed: 4,
        players: 2,
        resources: [200; 4],
        civs: vec![oar_data::CivId(0), oar_data::CivId(1)],
        map: g.map,
        units: g.units,
    };
    let mut sim = Sim::new(Arc::new(data.clone()), &setup).unwrap();
    let ai = PlayerId(1);
    for tick in 0..24_000u64 {
        let commands: Vec<Command> = if tick % oar_ai::THINK_EVERY == 0 {
            oar_ai::think(&sim, ai)
                .into_iter()
                .map(|payload| Command {
                    tick,
                    player: ai,
                    payload,
                })
                .collect()
        } else {
            Vec::new()
        };
        sim.step(&commands).unwrap();
    }
    let kinds: Vec<_> = sim
        .units()
        .iter()
        .filter(|u| u.owner == Some(ai))
        .map(|u| data.unit_type(u.unit_type).name.clone())
        .collect();
    eprintln!("after 20 minutes: {kinds:?}");
    let feudal = data.tech_id("feudal_age").unwrap();
    eprintln!(
        "requirements met: {}, stock {:?}",
        sim.requirements_met(ai, feudal),
        sim.stockpile(ai)
    );
    for r in &data.tech(feudal).requires_ids {
        eprintln!(
            "  needs {} ({}): {}",
            data.tech(*r).name,
            data.tech(*r).requires.join(","),
            sim.has_researched(ai, *r)
        );
    }
    assert!(
        sim.has_researched(ai, feudal),
        "the AI builds what the Feudal Age asks for and reaches it"
    );
}

/// Every package in the game's `wwise` folder, with its bytes.
fn wwise_packages(game: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for dir in [game.join("wwise"), game.join("wwise/en")] {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "pck"))
            .collect();
        files.sort();
        for path in files {
            let bytes = std::fs::read(&path).unwrap();
            out.push((path, bytes));
        }
    }
    out
}

#[test]
fn every_embedded_vorbis_sound_converts_and_decodes() {
    use oar_convert::wwise::{akpk::Package, bank::Bank, vorbis};
    let Some(game) = game() else { return };
    let books = vorbis::Codebooks::aotuv();
    let (mut converted, mut failed) = (0, Vec::new());
    for (path, bytes) in wwise_packages(&game) {
        let package = Package::read(&bytes).unwrap();
        for bank_id in package.bank_ids() {
            let bank = Bank::read(package.bank(bank_id).unwrap()).unwrap();
            for (id, wem) in &bank.media {
                if wem.get(20..22) != Some(&[0xff, 0xff]) {
                    continue;
                }
                match vorbis::wem_to_ogg(wem, &books) {
                    Ok(ogg) => {
                        // Decode every 50th sound completely.
                        if converted % 50 == 0 {
                            let mut reader = lewton::inside_ogg::OggStreamReader::new(
                                std::io::Cursor::new(&ogg),
                            )
                            .unwrap_or_else(|e| panic!("{id}: {e:?}"));
                            let mut samples = 0;
                            while let Some(packet) = reader
                                .read_dec_packet_itl()
                                .unwrap_or_else(|e| panic!("{id}: {e:?}"))
                            {
                                samples += packet.len();
                            }
                            assert!(samples > 0, "{id} decodes to silence");
                            if converted == 0
                                && let Some(out) = std::env::var_os("OAR_OGG_OUT")
                            {
                                std::fs::write(out, &ogg).unwrap();
                            }
                        }
                        converted += 1;
                    }
                    Err(e) => failed.push(format!("{} {id}: {e}", path.display())),
                }
            }
        }
    }
    // Prefetched sounds embed only their start; the whole sound is a stream.
    let packages = wwise_packages(&game);
    let packages: Vec<Package<'_>> = packages
        .iter()
        .map(|(_, b)| Package::read(b).unwrap())
        .collect();
    let prefetched = failed.len();
    failed.retain(|f| {
        let id: u64 = f
            .split(' ')
            .nth(1)
            .unwrap()
            .trim_end_matches(':')
            .parse()
            .unwrap();
        let Some(stream) = packages.iter().find_map(|p| p.stream(id)) else {
            return true;
        };
        vorbis::wem_to_ogg(stream, &books).is_err()
    });
    println!("{converted} converted, {prefetched} prefetched");
    assert!(converted > 5000, "{converted} converted");
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn unit_sounds_export_per_civilisation() {
    let Some(game) = game() else { return };
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let strings = Strings::parse(
        &std::fs::read_to_string(
            game.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
        )
        .unwrap(),
    );
    let units = oar_convert::map::unit_names(&dat, &strings);
    let out = std::env::temp_dir().join(format!("oar-sounds-{}", std::process::id()));
    let mut report = oar_convert::map::Report::default();
    let started = std::time::Instant::now();
    let terrains = oar_convert::map::terrain_names(&dat, &strings);
    let civs: Vec<(String, String)> = oar_convert::map::civ_name_list(&dat)
        .into_iter()
        .map(|c| (c.clone(), c))
        .collect();
    let (manifest, files) =
        oar_convert::sounds::export(&dat, &civs, &units, &terrains, &game, &out, &mut report)
            .unwrap();
    println!(
        "{files} files for {} units in {:.0?}",
        manifest.units.len(),
        started.elapsed()
    );
    println!("report: {report}");
    for (what, f) in [("select", 0), ("command", 1), ("create", 2), ("death", 3)] {
        let n = manifest
            .units
            .values()
            .filter(|u| ![&u.select, &u.command, &u.create, &u.death][f].is_empty())
            .count();
        println!("{what}: {n}");
    }
    let villager = units[&83].clone();
    let sounds = &manifest.units[&villager];
    let british = sounds.select.for_civ("british");
    let franks = sounds.select.for_civ("franks");
    assert!(!british.is_empty() && !franks.is_empty());
    assert!(
        british.iter().all(|f| !franks.contains(f)),
        "each speaks its own language"
    );
    assert!(!sounds.command.for_civ("british").is_empty());
    for file in british.iter().chain(franks) {
        assert!(out.join(file).is_file(), "{file}");
    }
    assert!(files > 1000, "{files} files");
    for state in ["menu", "game", "victory", "defeat"] {
        let tracks = manifest.music.get(state).map_or(0, Vec::len);
        println!("music {state}: {tracks} tracks");
        assert!(tracks > 0, "{state} music");
    }
    println!(
        "{} events, {} terrains, {} graphics",
        manifest.events.len(),
        manifest.terrains.len(),
        manifest.graphics.len()
    );
    for key in [
        "button_select",
        "age_up",
        "under_attack",
        "error",
        "civ_jingle",
    ] {
        assert!(
            manifest.events.get(key).is_some_and(|s| !s.is_empty()),
            "{key}"
        );
    }
    let jingle = &manifest.events["civ_jingle"];
    println!(
        "civ jingle: {} shared, {} civilisations",
        jingle.any.len(),
        jingle.civs.len()
    );
    assert!(!manifest.terrains.is_empty(), "terrain ambience");
    let frames: Vec<u16> = manifest
        .graphics
        .values()
        .flatten()
        .map(|g| g.frame)
        .collect();
    println!(
        "graphic sound frames: {:?}",
        &frames[..frames.len().min(40)]
    );
    assert!(manifest.graphics.len() > 100, "graphic sounds");
    let mut opus = 0;
    for file in manifest.music.values().flatten() {
        assert!(out.join(file).is_file(), "{file}");
        opus += usize::from(file.ends_with(".opus"));
    }
    assert!(opus > 0, "music is Opus");
    std::fs::remove_dir_all(&out).unwrap();
}

/// Attacker, target and damage per hit, from DE's `.dat` with the spec formula.
const MATCHUPS: [(&str, &str, u32); 6] = [
    ("militia", "militia", 4),
    ("archer", "spearman", 7),
    ("spearman", "knight", 16),
    ("militia", "house", 6),
    ("archer", "battering_ram", 1),
    ("scout_cavalry", "monk", 9),
];

#[test]
fn de_matchups_follow_the_formula() {
    let Some(game) = game() else { return };
    let data = converted(&game);
    let unit = |name: &str| {
        let id = data.unit_type_id(name).unwrap_or_else(|| {
            let near: Vec<_> = data
                .unit_types
                .iter()
                .map(|u| u.name.as_str())
                .filter(|n| n.contains(name.split('_').next().unwrap()))
                .collect();
            panic!("no unit {name:?}; near: {near:?}")
        });
        data.unit_type(id)
    };
    let mut wrong = Vec::new();
    for (attacker, target, expected) in MATCHUPS {
        let (a, t) = (unit(attacker), unit(target));
        let attack = a.attack.as_ref().expect("attacker attacks");
        let got = oar_sim::damage(&data, attack, t);
        eprintln!("{attacker} -> {target}: {got} (expected {expected})");
        if got != expected {
            wrong.push(format!(
                "{attacker} -> {target}: {got}, expected {expected}\n  attack {:?}\n  armor {:?} default {}",
                attack.hits, t.armor, t.default_armor
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore = "unconfirmed in DE: measure in the scenario editor (spec table)"]
fn de_measured_matchups() {}

#[test]
fn black_forest_is_mostly_forest_with_open_starts() {
    let Some(game) = game() else { return };
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let strings = Strings::parse(
        &std::fs::read_to_string(
            game.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
        )
        .unwrap(),
    );
    let data = converted(&game);
    let ids = oar_convert::map::map_ids(&dat, &strings);
    let dir = game.join(oar_convert::maps::SCRIPTS_DIR);
    let text = format!(
        "#include_drs random_map.def\n{}",
        std::fs::read_to_string(dir.join("Black_Forest.rms")).unwrap()
    );
    let loader = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    for seed in 1..=6u64 {
        let generate = || {
            let script = oar_maps::script::Script::parse(
                &text,
                &oar_maps::script::Context::standard(2),
                &mut oar_core::Rng::new(seed),
                &loader,
            )
            .unwrap();
            oar_maps::generate::generate(&script, &ids, &data, 2, &mut oar_core::Rng::new(seed))
                .unwrap()
        };
        let g = generate();
        assert_eq!(generate(), g, "seed {seed}: same seed, same map");
        let trees = g
            .units
            .iter()
            .filter(|u| u.owner.is_none() && data.unit_type(u.unit_type).name.contains("tree"))
            .count();
        let tiles = usize::from(g.map.width()) * usize::from(g.map.height());
        // DE: the whole map is forest but for the players' lands, which are
        // 44% of the map shared between the players.
        assert!(
            trees * 100 / tiles >= 45,
            "seed {seed}: {trees} trees on {tiles} tiles"
        );
        for p in 0..2u8 {
            let town_centers = g
                .units
                .iter()
                .filter(|u| {
                    u.owner.map(|o| o.0) == Some(p)
                        && data.unit_type(u.unit_type).name == "town_center"
                })
                .count();
            assert_eq!(town_centers, 1, "seed {seed}: player {p}");
        }
        let setup = oar_sim::GameSetup {
            seed,
            players: 2,
            resources: [200; 4],
            civs: vec![oar_data::CivId(0), oar_data::CivId(1)],
            map: g.map.clone(),
            units: g.units.clone(),
        };
        let mut sim =
            oar_sim::Sim::new(std::sync::Arc::new(data.clone()), &setup).expect("a valid start");
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
    }
}

#[test]
fn attack_swings_come_from_the_attack_graphics() {
    let Some(game) = game() else { return };
    let data = converted(&game);
    let mut with_swing = 0;
    for t in &data.unit_types {
        if let Some(a) = &t.attack {
            assert!(a.swing <= a.reload, "{}: swing within the reload", t.name);
            if a.swing > oar_core::Fixed::ZERO {
                with_swing += 1;
            }
        }
    }
    eprintln!("{with_swing} attackers have a swing");
    for name in ["militia", "archer", "knight"] {
        if let Some(t) = data.unit_type_id(name).map(|id| data.unit_type(id)) {
            let a = t.attack.as_ref().unwrap();
            eprintln!("{name}: reload {:?} swing {:?}", a.reload, a.swing);
        }
    }
    let militia = data.unit_type(data.unit_type_id("militia").unwrap());
    assert!(militia.attack.as_ref().unwrap().swing > oar_core::Fixed::ZERO);
}

#[test]
fn felled_trees_leave_a_stump_that_decays() {
    let Some(game) = game() else { return };
    let data = converted(&game);
    let trees: Vec<_> = data
        .unit_types
        .iter()
        .filter(|t| t.leaves.is_some() && t.animal.is_none())
        .collect();
    assert!(trees.len() >= 10, "{} trees leave something", trees.len());
    let mut left = std::collections::BTreeMap::new();
    for t in &trees {
        let stump = data.unit_type(t.leaves_id.expect("resolved"));
        assert!(t.supply.is_some(), "{} is a wood source", t.name);
        assert!(stump.supply.is_none(), "{} holds no wood", stump.name);
        assert!(stump.footprint.is_none(), "{} does not block", stump.name);
        *left
            .entry((stump.name.clone(), stump.lifetime))
            .or_insert(0) += 1;
    }
    eprintln!("what trees leave: {left:?}");
    let stump = data.unit_type(data.unit_type_id("stump").expect("the stump is converted"));
    assert_eq!(stump.lifetime, Some(oar_core::Fixed::from_int(180)));
}

#[test]
fn animals_leave_carcasses_with_the_food_and_villagers_hunt() {
    let Some(game) = game() else { return };
    let data = converted(&game);
    let mut seen = std::collections::BTreeMap::new();
    for t in data.unit_types.iter().filter(|t| t.animal.is_some()) {
        assert!(
            t.supply.is_none(),
            "{}: a live animal holds no food",
            t.name
        );
        let carcass = data.unit_type(t.leaves_id.unwrap_or_else(|| panic!("{} leaves", t.name)));
        let food = carcass
            .supply
            .unwrap_or_else(|| panic!("{} holds food", carcass.name));
        assert_eq!(food.kind, oar_data::ResourceKind::Food);
        assert!(carcass.lifetime.is_some(), "{} decays", carcass.name);
        assert!(carcass.footprint.is_none(), "a carcass does not block");
        seen.insert(
            t.name.clone(),
            (
                t.animal,
                t.hp,
                carcass.name.clone(),
                food.amount,
                carcass.lifetime,
            ),
        );
    }
    eprintln!("animals: {seen:#?}");
    let own_food = |name: &str| {
        data.unit_type(data.unit_type_id(name).unwrap())
            .carcass_food
    };
    assert_eq!(own_food("deer"), Some(140));
    assert!(
        own_food("hare_a") < own_food("deer"),
        "a hare is less than a deer"
    );
    let deer = seen
        .values()
        .find(|v| v.1 == 5 && v.3 == 140)
        .expect("a deer of 5 hp with 140 food");
    assert_eq!(deer.0, Some(oar_data::Animal::Flees));
    assert_eq!(
        deer.4,
        Some(oar_core::Fixed::from_int(300)),
        "a deer carcass lasts 300 s"
    );
    let boar = data
        .unit_types
        .iter()
        .find(|t| t.animal == Some(oar_data::Animal::FightsBack) && t.hp == 75)
        .expect("a boar of 75 hp");
    assert_eq!(boar.carcass_food, Some(340));
    assert_eq!(
        data.unit_type(boar.leaves_id.unwrap()).lifetime,
        Some(oar_core::Fixed::from_int(300))
    );
    // Livestock stands still when hit, and its carcass holds its own food.
    let sheep = data.unit_type(data.unit_type_id("sheep").expect("a sheep"));
    assert_eq!(sheep.animal, Some(oar_data::Animal::Stands));
    assert!(sheep.supply.is_none(), "a live sheep holds no food");
    assert_eq!(sheep.carcass_food, Some(100));
    // The hunter: DE's hunting villager shoots from range 3.
    let villager = data.unit_type(data.unit_type_id("villager").unwrap());
    let g = villager.gatherer.as_ref().unwrap();
    let hunt = g.hunt.as_ref().expect("the villager hunts");
    assert!(hunt.ranged);
    assert_eq!(hunt.range, oar_core::Fixed::from_int(3));
    assert_eq!(hunt.reload, oar_core::Fixed::from_int(2));
    let rate = g.hunt_rate.expect("a meat rate").raw();
    assert!(
        (rate - oar_core::Fixed::from_ratio(41, 100).raw()).abs() <= 2,
        "0.41 a second"
    );
    // Two shots kill a deer: what the data's damage and armour give.
    let deer_type = data
        .unit_types
        .iter()
        .find(|t| t.animal == Some(oar_data::Animal::Flees) && t.hp == 5)
        .unwrap();
    let hit = oar_sim::combat::damage(&data, hunt, deer_type);
    eprintln!(
        "a hunter's arrow deals {hit} to a deer of {} hp",
        deer_type.hp
    );
    assert!((1..5).contains(&hit), "more than one shot, as a deer needs");
}

#[test]
fn a_villager_hunts_a_deer_on_arabia_and_brings_the_meat_home() {
    let Some(game) = game() else { return };
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let strings = Strings::parse(
        &std::fs::read_to_string(
            game.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
        )
        .unwrap(),
    );
    let data = converted(&game);
    let ids = oar_convert::map::map_ids(&dat, &strings);
    let dir = game.join(oar_convert::maps::SCRIPTS_DIR);
    let text = format!(
        "#include_drs random_map.def\n{}",
        std::fs::read_to_string(dir.join("Arabia.rms")).unwrap()
    );
    let loader = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    let script = oar_maps::script::Script::parse(
        &text,
        &oar_maps::script::Context::standard(2),
        &mut oar_core::Rng::new(1),
        &loader,
    )
    .unwrap();
    let g =
        oar_maps::generate::generate(&script, &ids, &data, 2, &mut oar_core::Rng::new(1)).unwrap();
    // DE's Arabia hunt differs by seed (elk, boar, javelina); put a deer
    // near the first start so that there is prey that flees.
    let deer_type = data.unit_type_id("deer").expect("a deer");
    let start = g.starts[0];
    let mut units = g.units.clone();
    units.push(oar_sim::StartUnit {
        owner: None,
        unit_type: deer_type,
        pos: oar_core::Tile::new(start.ne + 7, start.se + 5).center(),
    });
    let setup = oar_sim::GameSetup {
        seed: 1,
        players: 2,
        resources: [200; 4],
        civs: vec![oar_data::CivId(0), oar_data::CivId(1)],
        map: g.map.clone(),
        units,
    };
    let mut sim = oar_sim::Sim::new(std::sync::Arc::new(data.clone()), &setup).unwrap();
    let p0 = oar_sim::PlayerId(0);
    let villager = sim
        .units()
        .iter()
        .find(|u| u.owner == Some(p0) && sim.type_of(u).gatherer.is_some())
        .map(|u| u.id)
        .expect("a villager");
    let deer = sim.units().last().expect("the deer").id;
    assert_eq!(sim.unit(deer).unwrap().unit_type, deer_type);
    let food_before = sim.stockpile(p0)[0];
    let order = oar_sim::Command {
        tick: sim.tick(),
        player: p0,
        payload: oar_sim::CommandPayload::Gather {
            units: vec![villager],
            target: deer,
        },
    };
    sim.step(&[order]).unwrap();
    let mut killed_at = None;
    for _ in 0..6000 {
        sim.step(&[]).unwrap();
        if killed_at.is_none() && sim.unit(deer).is_none() {
            killed_at = Some(sim.tick());
        }
    }
    let killed_at = killed_at.expect("the deer was killed");
    let food = sim.stockpile(p0)[0];
    eprintln!("deer dead at tick {killed_at}; food {food_before} -> {food}");
    assert!(food > food_before, "the meat reached the town centre");
}

#[test]
fn archers_shoot_projectiles_with_accuracy() {
    let Some(game) = game() else { return };
    let data = converted(&game);
    let near = |a: oar_core::Fixed, b: f64| (f64::from(a.to_f32()) - b).abs() < 0.02;
    let archer = data.unit_type(data.unit_type_id("archer").expect("an archer"));
    let a = archer.attack.as_ref().unwrap();
    assert_eq!(a.accuracy, oar_core::Fixed::from_int(80));
    assert!(near(a.dispersion, 0.33), "dispersion {:?}", a.dispersion);
    assert_eq!(
        a.projectile.expect("an arrow").speed,
        oar_core::Fixed::from_int(7)
    );
    assert!(
        a.launch > oar_core::Fixed::ZERO && a.launch <= a.reload,
        "launch {:?}",
        a.launch
    );
    eprintln!("archer: launch {:?} swing {:?}", a.launch, a.swing);
    // The hunting villager's arrow.
    let villager = data.unit_type(data.unit_type_id("villager").unwrap());
    let hunt = villager.gatherer.as_ref().unwrap().hunt.as_ref().unwrap();
    assert_eq!(hunt.accuracy, oar_core::Fixed::from_int(100));
    assert!(hunt.projectile.is_some() && hunt.launch > oar_core::Fixed::ZERO);
    // Melee strikes at the start, with nothing flying.
    let militia = data.unit_type(data.unit_type_id("militia").expect("a militia"));
    let m = militia.attack.as_ref().unwrap();
    assert!(m.projectile.is_none() && m.launch == oar_core::Fixed::ZERO);
}

/// Every unit a civilisation can train or build can be unlocked: with every
/// building built and every tech researched, the chain of shadow techs gives
/// each unit's requirements, for every civilisation.
#[test]
fn every_unit_of_every_civilisation_can_be_unlocked() {
    let Some(game) = game() else { return };
    let data = converted(&game);
    let mut stuck = Vec::new();
    for (c, civ) in data.civs.iter().enumerate() {
        let mut done = vec![false; data.techs.len()];
        for t in &civ.starting_tech_ids {
            done[usize::from(t.0)] = true;
        }
        for (i, t) in data.techs.iter().enumerate() {
            let id = oar_data::TechId(i as u16);
            if !t.researched_at.is_empty() && !civ.disabled_techs.contains(&id) {
                done[i] = true;
            }
        }
        for (i, u) in data.unit_types.iter().enumerate() {
            let id = oar_data::UnitTypeId(i as u16);
            if let Some(t) = u.completes_id
                && !civ.disabled_units.contains(&id)
            {
                done[usize::from(t.0)] = true;
            }
        }
        loop {
            let mut changed = false;
            for (i, t) in data.techs.iter().enumerate() {
                let met = t
                    .requires_ids
                    .iter()
                    .filter(|r| done[usize::from(r.0)])
                    .count()
                    >= t.requires_count.map_or(t.requires_ids.len(), usize::from);
                if t.automatic && !done[i] && met {
                    done[i] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let wanted: std::collections::BTreeSet<_> = data
            .unit_types
            .iter()
            .flat_map(|u| u.train_ids.iter().chain(&u.build_ids))
            .copied()
            .collect();
        for id in wanted {
            let u = data.unit_type(id);
            if civ.disabled_units.contains(&id) {
                continue;
            }
            // Techs that a building researches, and that the civilisation
            // lacks, rightly leave their unit locked: only the steps between
            // the buildings and the ages are in question.
            let step = |t: &&oar_data::TechId| {
                let tech = data.tech(**t);
                tech.researched_at.is_empty() && !civ.disabled_techs.contains(*t)
            };
            if let Some(t) = u
                .requires_ids
                .iter()
                .filter(step)
                .find(|t| !done[usize::from(t.0)])
            {
                stuck.push(format!(
                    "{}: {} needs {}",
                    data.civs[c].name,
                    u.name,
                    data.tech(*t).name
                ));
            }
        }
    }
    assert!(
        stuck.is_empty(),
        "{} stuck: {:#?}",
        stuck.len(),
        &stuck[..stuck.len().min(40)]
    );
}

/// The slow parts are made once: a second conversion keeps them, and a folder
/// of another data format takes them from the first.
#[test]
fn a_second_conversion_keeps_what_did_not_change() {
    let Some(game) = game() else { return };
    let root = std::env::temp_dir().join(format!("oar-incremental-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let run = |name: &str| {
        let mut lines = Vec::new();
        oar_convert::pipeline::convert(&game, &root.join(name), false, true, &mut |l| {
            lines.push(l)
        })
        .unwrap();
        lines.join("\n")
    };
    let first = run("de2-f9001");
    assert!(first.contains("interface textures"), "{first}");
    let again = run("de2-f9001");
    assert!(again.contains("kept the interface"), "{again}");
    assert!(!again.contains("interface textures"), "{again}");
    let next = run("de2-f9002");
    assert!(next.contains("took the interface"), "{next}");
    assert!(root.join("de2-f9002/ui/civ_styles.ron").is_file());
    let _ = std::fs::remove_dir_all(&root);
}

/// A lobby can ask for up to eight players: the map script makes a start for
/// each, and the game plays.
#[test]
fn arabia_generates_for_four_and_eight_players() {
    let Some(game) = game() else { return };
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let strings = Strings::parse(
        &std::fs::read_to_string(
            game.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
        )
        .unwrap(),
    );
    let data = converted(&game);
    let ids = oar_convert::map::map_ids(&dat, &strings);
    let dir = game.join(oar_convert::maps::SCRIPTS_DIR);
    let text = format!(
        "#include_drs random_map.def\n{}",
        std::fs::read_to_string(dir.join("Arabia.rms")).unwrap()
    );
    let loader = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    for players in [4u8, 8] {
        let script = oar_maps::script::Script::parse(
            &text,
            &oar_maps::script::Context::standard(players),
            &mut oar_core::Rng::new(3),
            &loader,
        )
        .unwrap();
        let g =
            oar_maps::generate::generate(&script, &ids, &data, players, &mut oar_core::Rng::new(3))
                .unwrap();
        let centre = data.unit_type_id("town_center").unwrap();
        for p in 0..players {
            let own = g
                .units
                .iter()
                .filter(|u| u.owner == Some(PlayerId(p)) && u.unit_type == centre)
                .count();
            assert_eq!(own, 1, "{players} players: player {p}'s town centre");
        }
        let setup = GameSetup {
            seed: 3,
            players,
            resources: [200; 4],
            civs: (0..players)
                .map(|i| oar_data::CivId(u16::from(i % 2)))
                .collect(),
            map: g.map,
            units: g.units,
        };
        let mut sim = Sim::new(Arc::new(data.clone()), &setup).unwrap();
        for _ in 0..50 {
            sim.step(&[]).unwrap();
        }
    }
}
