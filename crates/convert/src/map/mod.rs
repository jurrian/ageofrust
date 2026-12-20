//! Maps the `.dat` records to the game's own data.

use std::collections::BTreeMap;
use std::fmt;

use oar_data::{GameData, Terrain};

use crate::dat::Dat;
use crate::shared::SharedBuildings;
use crate::strings::{Names, Strings};

/// What converting left out or changed, counted by kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report(BTreeMap<String, usize>);

impl Report {
    /// Counts one occurrence of `what`.
    pub fn note(&mut self, what: impl Into<String>) {
        *self.0.entry(what.into()).or_default() += 1;
    }

    /// All notes with their counts.
    pub fn counts(&self) -> &BTreeMap<String, usize> {
        &self.0
    }

    /// Adds counts noted elsewhere, such as by a stage that was kept.
    pub fn merge_counts(&mut self, counts: &BTreeMap<String, usize>) {
        for (what, n) in counts {
            *self.0.entry(what.clone()).or_default() += n;
        }
    }

    /// How often `what` was noted.
    pub fn count(&self, what: &str) -> usize {
        self.0.get(what).copied().unwrap_or(0)
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (what, n) in &self.0 {
            writeln!(f, "{n:>7}  {what}")?;
        }
        Ok(())
    }
}

/// The colours of a JASC palette file; empty if it is not one.
pub fn parse_palette(text: &str) -> Vec<[u8; 3]> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("JASC-PAL") {
        return Vec::new();
    }
    lines
        .skip(2)
        .filter_map(|line| {
            let mut parts = line.split_whitespace().map(|p| p.parse::<u8>());
            match (parts.next(), parts.next(), parts.next()) {
                (Some(Ok(r)), Some(Ok(g)), Some(Ok(b))) => Some([r, g, b]),
                _ => None,
            }
        })
        .collect()
}

/// The unit id of the villager, whose terrain restriction decides which
/// terrains are passable.
pub const VILLAGER: usize = 83;

/// The colour of a terrain whose palette index is missing.
const FALLBACK_COLOR: [u8; 3] = [128, 128, 128];

/// The game data in `dat`, named from `strings`, and what was left out.
pub fn convert(dat: &Dat, strings: &Strings, palette: &[[u8; 3]]) -> (GameData, Report) {
    convert_with(dat, strings, palette, &SharedBuildings::default())
}

/// Like [`convert`], with DE's pairs of units that share two buildings
/// (`sharedbuildings.json`).
pub fn convert_with(
    dat: &Dat,
    strings: &Strings,
    palette: &[[u8; 3]],
    shared: &SharedBuildings,
) -> (GameData, Report) {
    let mut report = Report::default();
    let terrains = terrains(dat, strings, palette);
    // Units and technologies share names: a civilisation disables both by name.
    let mut names = Names::new(strings);
    let mut units = units::convert_units_with(dat, shared, &mut names, &mut report);
    foundations(dat, strings, &mut units);
    let techs = techs::convert_techs(dat, &mut names, &mut units, &mut report);
    let civs = civs::convert_civs(dat, &units, &techs, &mut report);
    note_class_effects(&units.types, &techs.techs, &civs, &mut report);
    let armor_classes = armor::armor_classes(&units.types, &techs.techs, &civs);
    let data = GameData {
        armor_classes,
        terrains,
        unit_types: units.types,
        techs: techs.techs,
        civs,
        // This converter reads DE's file; the Age of Kings' data is marked by its caller.
        ruleset: oar_data::Ruleset::De,
        // DE's speed is not known yet (`docs/de-unknowns.md`, U-TIME-1).
        game_speed: oar_core::Fixed::ONE,
    };
    (data, report)
}

/// Counts the effects the units cannot take as they are: those on a class a
/// unit does not list (once per effect and unit), and bonus damage resistance.
fn note_class_effects(
    types: &[oar_data::UnitType],
    techs: &[oar_data::Tech],
    civs: &[oar_data::Civ],
    report: &mut Report,
) {
    use oar_data::Attribute;
    for _ in types
        .iter()
        .filter(|t| t.bonus_damage_resistance > oar_core::Fixed::ZERO)
    {
        report.note("bonus damage resistance rounded to whole damage until 4c");
    }
    let effects = techs
        .iter()
        .flat_map(|t| &t.effects)
        .chain(civs.iter().flat_map(|c| &c.bonuses));
    for e in effects {
        if e.attribute == Attribute::BonusDamageResistance && e.value > oar_core::Fixed::ZERO {
            report.note("bonus damage resistance rounded to whole damage until 4c");
        }
        let Some(class) = &e.class else { continue };
        for name in &e.units {
            let Some(unit) = types.iter().find(|t| &t.name == name) else {
                continue;
            };
            let lists = match e.attribute {
                Attribute::Attack => unit
                    .attack
                    .as_ref()
                    .is_some_and(|a| a.hits.iter().any(|h| &h.class == class)),
                _ => unit.armor.iter().any(|h| &h.class == class),
            };
            if !lists {
                report.note(
                    "attack and armour effects on classes a unit lacks: left unchanged (unconfirmed in DE)",
                );
            }
        }
    }
}

/// The converted names of the civilisations but Gaia.
pub fn civ_name_list(dat: &Dat) -> Vec<String> {
    civs::civ_names(dat)
}

/// The panel style of each civilisation but Gaia, by converted civ name.
pub fn civ_styles(dat: &Dat) -> BTreeMap<String, String> {
    civ_styles_with(dat, dat)
}

/// Like [`civ_styles`], with the styles taken from the civilisation of
/// `assets` at the same place in the list (the rules and the art can come
/// from two games, whose civilisations share their order).
pub fn civ_styles_with(rules: &Dat, assets: &Dat) -> BTreeMap<String, String> {
    civs::civ_names(rules)
        .into_iter()
        .zip(assets.civs.iter().skip(1))
        .map(|(name, civ)| (name, crate::ui::style_for(civ.icon_set).to_string()))
        .collect()
}

/// For each civilisation but Gaia, its converted name and the name `assets`
/// gives the civilisation at the same place in the list, which is what the
/// art and the sounds are found by.
pub fn civ_art_names(rules: &Dat, assets: &Dat) -> Vec<(String, String)> {
    civs::civ_names(rules)
        .into_iter()
        .zip(civs::civ_names(assets))
        .collect()
}

/// A string number from the `.dat`, or `None` where there is no string. DE
/// stores "none" as 0 or -1, and the fields are read as `u32`, so -1 is
/// 4294967295: no real string number comes near it.
fn string_number(raw: u32) -> Option<u32> {
    i32::try_from(raw)
        .ok()
        .filter(|&n| n > 0)
        .and_then(|n| u32::try_from(n).ok())
}

/// The converted names that DE's hotkey entries stand for, by string number:
/// a unit's creation string plus 10000, a technology's name string plus 11000.
pub fn hotkey_targets(dat: &Dat, strings: &Strings) -> BTreeMap<u32, Vec<String>> {
    hotkey_targets_with(dat, dat, strings)
}

/// Like [`hotkey_targets`], with the names of `rules` and the string numbers
/// of the unit or technology of `assets` at the same id: DE's hotkey entries
/// are found by DE's string numbers.
pub fn hotkey_targets_with(
    dat: &Dat,
    assets: &Dat,
    strings: &Strings,
) -> BTreeMap<u32, Vec<String>> {
    let mut report = Report::default();
    // The same naming order as `convert`: units, then technologies.
    let mut names = Names::new(strings);
    let mut units = units::convert_units(dat, &mut names, &mut report);
    let techs = techs::convert_techs(dat, &mut names, &mut units, &mut report);
    let mut out: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for (&id, name) in &units.names {
        if let Some(unit) = assets.civs.iter().find_map(|c| c.units.get(id)?.as_ref())
            && let Some(creation) = string_number(unit.object.head.language_dll_creation)
        {
            out.entry(creation + 10_000).or_default().push(name.clone());
        }
    }
    for (&id, name) in &techs.names {
        if let Some(tech) = assets.techs.get(id)
            && let Some(dll) = string_number(tech.head.language_dll_name)
        {
            out.entry(dll + 11_000).or_default().push(name.clone());
        }
    }
    out
}

/// The icons the interface needs: one for each converted unit type and
/// technology that has one, under the name [`convert`] gives it.
pub fn icon_sources(dat: &Dat, strings: &Strings) -> Vec<crate::icons::Wanted> {
    icon_sources_with(dat, dat, strings)
}

/// Like [`icon_sources`], with the names of `rules` and the icon of the unit
/// or technology of `assets` at the same id: the icon numbers of two games do
/// not agree, the ids of the things they name mostly do.
pub fn icon_sources_with(dat: &Dat, assets: &Dat, strings: &Strings) -> Vec<crate::icons::Wanted> {
    use crate::icons::{Kind, Wanted};
    let mut report = Report::default();
    // The same naming order as `convert`: units, then technologies.
    let mut names = Names::new(strings);
    let mut units = units::convert_units(dat, &mut names, &mut report);
    let techs = techs::convert_techs(dat, &mut names, &mut units, &mut report);
    let mut wanted = Vec::new();
    for (&id, name) in &units.names {
        let Some(unit) = assets.civs.iter().find_map(|c| c.units.get(id)?.as_ref()) else {
            continue;
        };
        let kind = if unit.unit_type == 80 {
            Kind::Building
        } else {
            Kind::Unit
        };
        wanted.push(Wanted {
            name: name.clone(),
            icon: unit.object.head.icon_id,
            kind,
        });
    }
    for (&id, name) in &techs.names {
        if let Some(tech) = assets.techs.get(id) {
            wanted.push(Wanted {
                name: name.clone(),
                icon: tech.head.icon_id,
                kind: Kind::Tech,
            });
        }
    }
    wanted.retain(|w| w.icon >= 0);
    wanted
}

/// The names [`convert`] gives the converted unit types, by source unit id.
pub fn unit_names(dat: &Dat, strings: &Strings) -> BTreeMap<usize, String> {
    units::convert_units(dat, &mut Names::new(strings), &mut Report::default()).names
}

/// The names [`convert`] gives the converted technologies, by source tech id.
pub fn tech_names(dat: &Dat, strings: &Strings) -> BTreeMap<usize, String> {
    let mut report = Report::default();
    let mut names = Names::new(strings);
    let mut units = units::convert_units(dat, &mut names, &mut report);
    techs::convert_techs(dat, &mut names, &mut units, &mut report).names
}

/// The names the enabled terrains get, by terrain id.
pub fn terrain_names(dat: &Dat, strings: &Strings) -> BTreeMap<usize, String> {
    let mut names = Names::new(strings);
    dat.terrain_block
        .terrains
        .iter()
        .enumerate()
        .filter(|(_, t)| t.enabled != 0)
        .map(|(id, t)| (id, names.name(u32::MAX, &t.internal_name, id)))
        .collect()
}

/// Which converted names the `.dat` ids random map scripts use became:
/// units, terrains, and the tree each terrain grows.
pub fn map_ids(dat: &Dat, strings: &Strings) -> oar_maps::MapIds {
    let units = unit_names(dat, strings);
    let terrains = terrain_names(dat, strings);
    let terrain_trees = terrains
        .keys()
        .filter_map(|&id| {
            let t = &dat.terrain_block.terrains[id];
            let tree = t
                .terrain_unit_id
                .iter()
                .zip(&t.terrain_unit_density)
                .find(|(_, d)| **d > 0)
                .map(|(u, _)| *u)?;
            let name = units.get(&usize::try_from(tree).ok()?)?;
            Some((id as u32, name.clone()))
        })
        .collect();
    oar_maps::MapIds {
        units: units.into_iter().map(|(id, n)| (id as u32, n)).collect(),
        terrains: terrains.into_iter().map(|(id, n)| (id as u32, n)).collect(),
        terrain_trees,
    }
}

/// The enabled terrains; passable where villagers may walk.
/// Each building's foundation terrain, by name, from its `.dat` record.
fn foundations(dat: &Dat, strings: &Strings, units: &mut units::Units) {
    let terrains = terrain_names(dat, strings);
    for (&id, name) in &units.names {
        let Some(terrain) = units::source(dat, id)
            .and_then(|u| u.building.as_ref())
            .and_then(|b| usize::try_from(b.foundation_terrain_id).ok())
            .and_then(|t| terrains.get(&t))
        else {
            continue;
        };
        if let Some(t) = units.types.iter_mut().find(|t| &t.name == name) {
            t.foundation = Some(terrain.clone());
        }
    }
}

fn terrains(dat: &Dat, strings: &Strings, palette: &[[u8; 3]]) -> Vec<Terrain> {
    let restriction = dat
        .civs
        .get(1)
        .and_then(|c| c.units.get(VILLAGER))
        .and_then(Option::as_ref)
        .and_then(|v| usize::try_from(v.object.head.terrain_restriction).ok())
        .and_then(|r| dat.terrain_restrictions.get(r));
    // Ships sail where the first ship's (transport's) restriction lets them.
    let ship = dat
        .civs
        .get(1)
        .into_iter()
        .flat_map(|c| c.units.iter().flatten())
        .find(|u| u.object.head.unit_class == 20)
        .and_then(|u| usize::try_from(u.object.head.terrain_restriction).ok())
        .and_then(|r| dat.terrain_restrictions.get(r));
    let names = terrain_names(dat, strings);
    dat.terrain_block
        .terrains
        .iter()
        .enumerate()
        .filter(|(_, t)| t.enabled != 0)
        .map(|(id, t)| {
            let passable = restriction
                .and_then(|r| r.accessible.get(id))
                .is_some_and(|&a| a > 0.0);
            Terrain {
                name: names[&id].clone(),
                cost: passable.then_some(1),
                sea: ship
                    .and_then(|r| r.accessible.get(id))
                    .is_some_and(|&a| a > 0.0)
                    .then_some(1),
                texture: (!t.filename.is_empty()).then(|| t.filename.clone()),
                color: palette
                    .get(usize::from(t.map_color_hi))
                    .copied()
                    .unwrap_or(FALLBACK_COLOR),
            }
        })
        .collect()
}

pub mod armor;
pub mod civs;
pub mod monks;
pub use civs::civ_names;
#[cfg(test)]
pub(crate) mod sample;
pub mod techs;
pub mod units;

#[cfg(test)]
mod tests {
    use super::{civ_styles, convert, hotkey_targets, icon_sources, map_ids, parse_palette};
    use crate::icons::{Kind, Wanted};
    use crate::map::sample;

    #[test]
    fn hotkey_strings_stand_for_units_and_techs_by_their_converted_names() {
        let mut dat = sample::dat();
        for civ in &mut dat.civs {
            if let Some(u) = civ.units[sample::VILLAGER].as_mut() {
                u.object.head.language_dll_creation = 6121;
            }
            if let Some(u) = civ.units[sample::TOWN_CENTER].as_mut() {
                u.object.head.language_dll_creation = 6164;
            }
        }
        for tech in &mut dat.techs {
            tech.head.language_dll_name = 0;
        }
        dat.techs[sample::LOOM as usize].head.language_dll_name = 7022;
        let targets = hotkey_targets(&dat, &sample::strings());
        assert_eq!(
            targets[&16121],
            vec!["villager".to_string()],
            "creation + 10000"
        );
        assert_eq!(targets[&16164], vec!["town_center".to_string()]);
        assert_eq!(
            targets[&18022],
            vec!["loom".to_string()],
            "name string + 11000"
        );
        assert!(!targets.contains_key(&10_000), "no string, no entry");
    }

    #[test]
    fn a_minus_one_string_number_means_no_string() {
        // DE stores "no string" as -1, which the u32 fields read as 4294967295.
        let mut dat = sample::dat();
        for civ in &mut dat.civs {
            for u in civ.units.iter_mut().flatten() {
                u.object.head.language_dll_creation = u32::MAX;
            }
        }
        for tech in &mut dat.techs {
            tech.head.language_dll_name = u32::MAX;
        }
        let targets = hotkey_targets(&dat, &sample::strings());
        assert!(targets.is_empty(), "{targets:?}");
    }

    #[test]
    fn every_civ_gets_a_panel_style_under_its_converted_name() {
        let mut dat = sample::dat();
        let names = super::civs::civ_names(&dat);
        assert!(!names.is_empty());
        dat.civs[1].icon_set = 3;
        let styles = civ_styles(&dat);
        assert_eq!(styles.len(), names.len());
        assert_eq!(styles[&names[0]], "ASIA");
    }

    #[test]
    fn icons_to_export_are_named_like_the_converted_types() {
        let mut dat = sample::dat();
        for civ in &mut dat.civs {
            for (id, icon) in [
                (sample::VILLAGER, 15),
                (sample::TOWN_CENTER, 28),
                (sample::BARRACKS, -1),
            ] {
                if let Some(u) = civ.units[id].as_mut() {
                    u.object.head.icon_id = icon;
                }
            }
        }
        for tech in &mut dat.techs {
            tech.head.icon_id = 6;
        }
        let wanted = icon_sources(&dat, &sample::strings());
        let has = |name: &str, icon, kind| {
            wanted.iter().any(|w| {
                *w == Wanted {
                    name: name.into(),
                    icon,
                    kind,
                }
            })
        };
        assert!(has("villager", 15, Kind::Unit), "{wanted:?}");
        assert!(has("town_center", 28, Kind::Building), "{wanted:?}");
        assert!(
            !wanted.iter().any(|w| w.name == "barracks"),
            "no icon, none wanted"
        );
        assert!(
            wanted.iter().any(|w| w.kind == Kind::Tech && w.icon == 6),
            "{wanted:?}"
        );
    }

    #[test]
    fn effects_on_classes_a_unit_lacks_are_noted() {
        let mut dat = sample::dat();
        // Loom's armour effects name melee and pierce; strip the villager's armour.
        for civ in &mut dat.civs {
            for u in civ.units.iter_mut().flatten() {
                if let Some(c) = &mut u.combat {
                    c.armors.clear();
                }
            }
        }
        let (_, report) = convert(&dat, &sample::strings(), &sample::palette());
        let note =
            "attack and armour effects on classes a unit lacks: left unchanged (unconfirmed in DE)";
        assert!(report.count(note) >= 2, "{report}");
    }

    #[test]
    fn terrains_are_passable_where_villagers_walk() {
        let (data, _) = convert(&sample::dat(), &sample::strings(), &sample::palette());
        let names: Vec<_> = data
            .terrains
            .iter()
            .map(|t| (t.name.as_str(), t.cost))
            .collect();
        assert_eq!(names, vec![("grass", Some(1)), ("water", None)]);
    }

    #[test]
    fn terrains_take_their_minimap_colour_from_the_palette() {
        let (data, _) = convert(&sample::dat(), &sample::strings(), &sample::palette());
        assert_eq!(data.terrains[0].color, [0, 169, 0]);
        assert_eq!(data.terrains[1].color, [48, 93, 182]);
    }

    #[test]
    fn map_ids_name_units_terrains_and_their_trees() {
        let mut dat = sample::dat();
        dat.terrain_block.terrains[0].terrain_unit_id[1] = sample::TREE as i16;
        dat.terrain_block.terrains[0].terrain_unit_density[1] = 5;
        let ids = map_ids(&dat, &sample::strings());
        assert_eq!(ids.units[&83], "villager");
        assert_eq!(ids.terrains[&0], "grass");
        assert_eq!(ids.terrain_trees[&0], "tree");
        assert!(!ids.terrain_trees.contains_key(&1), "water grows no trees");
    }

    #[test]
    fn palettes_are_jasc_files() {
        assert_eq!(
            parse_palette("JASC-PAL\n0100\n2\n1 2 3\n4 5 6\n"),
            vec![[1, 2, 3], [4, 5, 6]]
        );
        assert_eq!(parse_palette("not a palette"), Vec::<[u8; 3]>::new());
    }
}
