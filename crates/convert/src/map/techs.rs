//! Technologies, their requirements and effects.

use std::collections::BTreeMap;

use oar_core::Fixed;
use oar_data::{Attribute, Cost, Effect, Op, ResourceKind, Tech};

use crate::dat::Dat;
use crate::dat::world::Effect as DatEffect;
use crate::map::Report;
use crate::map::VILLAGER;
use crate::map::armor;
use crate::map::units::{GATHERERS, Units, fixed, resource};
use crate::strings::Names;

/// The age technologies: Feudal, Castle, Imperial and Dark Age.
pub const AGES: [usize; 4] = [101, 102, 103, 104];

/// Effect types mapped: add to and multiply an attribute.
const ADD: u8 = 4;
const MULTIPLY: u8 = 5;
/// Effect type that upgrades unit a to unit b.
const UPGRADE: u8 = 3;

/// The converted technologies, and the name given to each source tech id.
pub struct Techs {
    pub techs: Vec<Tech>,
    pub names: BTreeMap<usize, String>,
}

/// Converts the technologies of the tech tree and the ages, and sets which
/// technology each converted unit requires.
pub fn convert_techs(
    dat: &Dat,
    names: &mut Names<'_>,
    units: &mut Units,
    report: &mut Report,
) -> Techs {
    let mut ids: Vec<usize> = dat
        .tech_tree
        .researches
        .iter()
        .filter_map(|r| usize::try_from(r.id).ok())
        .chain(
            dat.tech_tree
                .units
                .iter()
                .filter_map(|u| usize::try_from(u.required_research).ok()),
        )
        .chain(AGES)
        .filter(|&id| dat.techs.get(id).is_some())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids.retain(|&id| {
        let has_place = !places(dat, id, units).is_empty();
        if !has_place {
            report.note("technologies without a converted research building");
        }
        has_place
    });
    let name_of: BTreeMap<usize, String> = ids
        .iter()
        .map(|&id| {
            (
                id,
                names.name(
                    dat.techs[id].head.language_dll_name,
                    &dat.techs[id].name,
                    id,
                ),
            )
        })
        .collect();
    let techs = ids
        .iter()
        .map(|&id| tech(dat, id, &name_of, units, report))
        .collect();
    unit_requirements(dat, &name_of, units);
    Techs {
        techs,
        names: name_of,
    }
}

/// Where technology `id` is researched, by converted building name.
fn places(dat: &Dat, id: usize, units: &Units) -> Vec<String> {
    let tech = &dat.techs[id];
    std::iter::once(&tech.location)
        .chain(&tech.extra_locations)
        .filter_map(|l| usize::try_from(l.research_location_id).ok())
        .filter_map(|l| units.names.get(&l).cloned())
        .collect()
}

fn tech(
    dat: &Dat,
    id: usize,
    name_of: &BTreeMap<usize, String>,
    units: &Units,
    report: &mut Report,
) -> Tech {
    let source = &dat.techs[id];
    let mut cost = Cost::default();
    for c in &source.head.research_costs {
        let amount = u32::try_from(c.amount).unwrap_or(0);
        match (amount, resource(c.kind)) {
            (0, _) | (_, None) => {}
            (_, Some(ResourceKind::Food)) => cost.food = amount,
            (_, Some(ResourceKind::Wood)) => cost.wood = amount,
            (_, Some(ResourceKind::Gold)) => cost.gold = amount,
            (_, Some(ResourceKind::Stone)) => cost.stone = amount,
        }
    }
    let time = i32::from(source.location.research_time);
    let research_time = if time > 0 {
        Fixed::from_int(time)
    } else {
        report.note("values out of range, clamped");
        Fixed::ONE
    };
    Tech {
        name: name_of[&id].clone(),
        cost,
        research_time,
        researched_at: places(dat, id, units),
        requires: requirements(dat, id, name_of, report),
        effects: effects(dat, source.head.tech_effect_id, units, report),
        researched_at_ids: Vec::new(),
        requires_ids: Vec::new(),
    }
}

/// All listed requirements when all are needed; only the ages when the
/// file asks for any N of them.
fn requirements(
    dat: &Dat,
    id: usize,
    name_of: &BTreeMap<usize, String>,
    report: &mut Report,
) -> Vec<String> {
    let head = &dat.techs[id].head;
    let listed: Vec<usize> = head
        .required_techs
        .iter()
        .filter_map(|&r| usize::try_from(r).ok())
        .collect();
    let needed = usize::try_from(head.required_tech_count).unwrap_or(0);
    let kept: Vec<usize> = if needed >= listed.len() {
        listed
    } else {
        report.note("\"any of\" requirements reduced to the age");
        listed.into_iter().filter(|r| AGES.contains(r)).collect()
    };
    kept.iter()
        .filter_map(|r| name_of.get(r).cloned())
        .collect()
}

/// The mappable effects of effect bundle `bundle`.
pub fn effects(dat: &Dat, bundle: i16, units: &Units, report: &mut Report) -> Vec<Effect> {
    let Some(bundle) = usize::try_from(bundle)
        .ok()
        .and_then(|b| dat.effect_bundles.get(b))
    else {
        return Vec::new();
    };
    bundle
        .effects
        .iter()
        .filter_map(|e| effect(e, units, report))
        .collect()
}

/// Splits an armour or attack value into its class and signed amount.
fn class_and_amount(value: f32) -> (i32, i32) {
    let v = value.round() as i32;
    let amount = i32::from((v & 0xff) as u8 as i8);
    ((v - amount) >> 8, amount)
}

pub(crate) fn effect(e: &DatEffect, units: &Units, report: &mut Report) -> Option<Effect> {
    if e.type_id == UPGRADE {
        return None;
    }
    let op = match e.type_id {
        ADD => Op::Add,
        MULTIPLY => Op::Multiply,
        other => {
            report.note(format!("effect type {other} left out"));
            return None;
        }
    };
    // Work rates of the villager's per-task variants are its gather rates.
    if e.attr_c == 13 {
        let kind = usize::try_from(e.attr_a)
            .ok()
            .and_then(|a| GATHERERS.iter().find(|(v, _)| *v == a))
            .map(|(_, k)| *k);
        let villager = units.names.get(&VILLAGER);
        return match (kind, villager) {
            (Some(kind), Some(villager)) => Some(Effect {
                units: vec![villager.clone()],
                attribute: Attribute::GatherRate(kind),
                op,
                value: fixed(e.attr_d),
                class: None,
                class_id: Default::default(),
                unit_ids: Vec::new(),
            }),
            _ => {
                report.note("work rate effects on other units left out");
                None
            }
        };
    }
    let mut effect_class = None;
    let (attribute, value) = match e.attr_c {
        0 => (Attribute::Hp, fixed(e.attr_d)),
        1 => (Attribute::LineOfSight, fixed(e.attr_d)),
        5 => (Attribute::Speed, fixed(e.attr_d)),
        12 => (Attribute::Range, fixed(e.attr_d)),
        14 => (Attribute::Capacity, fixed(e.attr_d)),
        8 | 9 if op == Op::Add => {
            let (class, amount) = class_and_amount(e.attr_d);
            // Only melee and pierce for now; Task 4 decodes every class.
            let attribute = match (e.attr_c, class) {
                (8, 3 | 4) => Attribute::Armor,
                (9, 3 | 4) => Attribute::Attack,
                _ => {
                    report.note("armour and attack effects on other classes left out");
                    return None;
                }
            };
            effect_class = Some(armor::class_name(u16::try_from(class).unwrap_or(0)));
            (attribute, Fixed::from_int(amount))
        }
        other => {
            report.note(format!("effects on attribute {other} left out"));
            return None;
        }
    };
    let targets: Vec<String> = match usize::try_from(e.attr_a) {
        Ok(unit) => units.names.get(&unit).cloned().into_iter().collect(),
        Err(_) => units
            .classes
            .iter()
            .filter(|(_, c)| **c == e.attr_b)
            .map(|(id, _)| units.names[id].clone())
            .collect(),
    };
    if targets.is_empty() {
        report.note("effects on units that are not converted left out");
        return None;
    }
    Some(Effect {
        units: targets,
        attribute,
        op,
        value,
        class: effect_class,
        class_id: Default::default(),
        unit_ids: Vec::new(),
    })
}

/// Technology `id` if converted; otherwise what it requires, so that a unit
/// enabled by a hidden technology still waits for its age.
fn converted(dat: &Dat, id: usize, names: &BTreeMap<usize, String>, depth: u8) -> Vec<String> {
    if let Some(name) = names.get(&id) {
        return vec![name.clone()];
    }
    let Some(tech) = dat.techs.get(id) else {
        return Vec::new();
    };
    if depth >= 4 {
        return Vec::new();
    }
    tech.head
        .required_techs
        .iter()
        .filter_map(|&r| usize::try_from(r).ok())
        .flat_map(|r| converted(dat, r, names, depth + 1))
        .collect()
}

/// Units require the technology that enables them in the tech tree, or that
/// upgrades to them.
fn unit_requirements(dat: &Dat, tech_names: &BTreeMap<usize, String>, units: &mut Units) {
    let mut requires: Vec<(usize, usize)> = dat
        .tech_tree
        .units
        .iter()
        .flat_map(|u| [(u.id, u.enabling_research), (u.id, u.required_research)])
        .chain(
            dat.tech_tree
                .buildings
                .iter()
                .map(|b| (b.id, b.enabling_research)),
        )
        .filter_map(|(unit, tech)| Some((usize::try_from(unit).ok()?, usize::try_from(tech).ok()?)))
        .collect();
    for &tech in tech_names.keys() {
        let bundle = usize::try_from(dat.techs[tech].head.tech_effect_id)
            .ok()
            .and_then(|b| dat.effect_bundles.get(b));
        for e in bundle
            .into_iter()
            .flat_map(|b| &b.effects)
            .filter(|e| e.type_id == UPGRADE)
        {
            if let Ok(new) = usize::try_from(e.attr_b) {
                requires.push((new, tech));
            }
        }
    }
    for (unit, tech) in requires {
        let Some(unit_name) = units.names.get(&unit) else {
            continue;
        };
        let needed = converted(dat, tech, tech_names, 0);
        if let Some(t) = units.types.iter_mut().find(|t| &t.name == unit_name) {
            for name in needed {
                if !t.requires.contains(&name) {
                    t.requires.push(name);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use oar_core::Fixed;
    use oar_data::{Attribute, Op, ResourceKind};

    use super::convert_techs;
    use crate::map::Report;
    use crate::map::sample;
    use crate::map::units::convert_units;
    use crate::strings::Names;

    fn convert() -> (Vec<oar_data::Tech>, Vec<oar_data::UnitType>, Report) {
        let dat = sample::dat();
        let strings = sample::strings();
        let mut report = Report::default();
        let mut names = Names::new(&strings);
        let mut units = convert_units(&dat, &mut names, &mut report);
        let techs = convert_techs(&dat, &mut names, &mut units, &mut report);
        (techs.techs, units.types, report)
    }

    fn get<'a>(techs: &'a [oar_data::Tech], name: &str) -> &'a oar_data::Tech {
        techs
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    }

    #[test]
    fn technologies_keep_cost_time_and_place() {
        let (techs, _, _) = convert();
        let mut names: Vec<_> = techs.iter().map(|t| t.name.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                "castle_age",
                "coinage",
                "feudal_age",
                "forging",
                "loom",
                "man_at_arms_222"
            ]
        );
        let loom = get(&techs, "loom");
        assert_eq!(
            (loom.cost.gold, loom.research_time),
            (50, Fixed::from_int(25))
        );
        assert_eq!(loom.researched_at, vec!["town_center"]);
    }

    #[test]
    fn effects_on_units_and_classes_map_to_attributes() {
        let (techs, _, _) = convert();
        let loom = get(&techs, "loom");
        let summary: Vec<_> = loom
            .effects
            .iter()
            .map(|e| (e.units.clone(), e.attribute, e.op, e.value))
            .collect();
        assert_eq!(
            summary,
            vec![
                (
                    vec!["villager".to_string()],
                    Attribute::Hp,
                    Op::Add,
                    Fixed::from_int(15)
                ),
                (
                    vec!["villager".to_string()],
                    Attribute::Armor,
                    Op::Add,
                    Fixed::from_int(1)
                ),
                (
                    vec!["villager".to_string()],
                    Attribute::Armor,
                    Op::Add,
                    Fixed::from_int(2)
                ),
            ]
        );
        let forging = get(&techs, "forging");
        assert_eq!(
            forging.effects[0].units,
            vec!["militia", "man_at_arms"],
            "the soldier class only"
        );
        assert_eq!(forging.effects[0].attribute, Attribute::Attack);
    }

    #[test]
    fn work_rates_of_villager_variants_become_gather_rates() {
        let (techs, _, report) = convert();
        let coinage = get(&techs, "coinage");
        assert_eq!(coinage.effects.len(), 1);
        assert_eq!(
            coinage.effects[0].attribute,
            Attribute::GatherRate(ResourceKind::Wood)
        );
        assert_eq!(
            (coinage.effects[0].units.clone(), coinage.effects[0].op),
            (vec!["villager".to_string()], Op::Multiply)
        );
        assert_eq!(report.count("effect type 1 left out"), 1);
    }

    #[test]
    fn any_of_requirements_keep_only_the_age() {
        let (techs, _, report) = convert();
        assert_eq!(get(&techs, "castle_age").requires, vec!["feudal_age"]);
        assert_eq!(get(&techs, "forging").requires, vec!["feudal_age"]);
        assert_eq!(
            report.count("\"any of\" requirements reduced to the age"),
            1
        );
    }

    #[test]
    fn upgrades_come_from_the_units_tech_tree_entry() {
        let (techs, types, _) = convert();
        assert_eq!(
            get(&techs, "man_at_arms_222").researched_at,
            vec!["barracks"]
        );
        let maa = types.iter().find(|t| t.name == "man_at_arms").unwrap();
        assert_eq!(
            maa.requires,
            vec!["man_at_arms_222"],
            "names are shared with units"
        );
    }

    #[test]
    fn hidden_enabling_technologies_pass_on_their_requirements() {
        let (techs, types, _) = convert();
        assert!(
            techs
                .iter()
                .all(|t| !t.name.is_empty() && t.name != "unit_151")
        );
        let archer = types.iter().find(|t| t.name == "archer").unwrap();
        assert_eq!(archer.requires, vec!["feudal_age"]);
    }

    #[test]
    fn units_require_the_technology_that_enables_them() {
        let (_, types, _) = convert();
        let militia = types.iter().find(|t| t.name == "militia").unwrap();
        assert_eq!(militia.requires, vec!["feudal_age"]);
        assert!(
            types
                .iter()
                .find(|t| t.name == "villager")
                .unwrap()
                .requires
                .is_empty()
        );
    }
}
