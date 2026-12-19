//! Civilisations: what each cannot use, and its bonuses.

use std::collections::{BTreeMap, BTreeSet};

use oar_core::Fixed;

use oar_data::{Civ, Effect};

use crate::dat::Dat;
use crate::map::Report;
use crate::map::techs::{Techs, effect_in};
use crate::map::units::{Units, fixed};
use crate::strings::snake_case;

/// Effect type that disables technology d.
const DISABLE_TECH: u8 = 102;
/// Effect type that enables (b = 1) or disables (b = 0) unit a.
const UNIT_ENABLED: u8 = 2;
/// The Dark Age technology, which every player has.
pub const DARK_AGE: usize = 104;

/// DE's player resource slots kept, with DE's own name for each (string
/// `15000 + slot`, in snake case). Only slots whose meaning is known; the
/// others (raiding productivity, building housing rate, tax gather rate,
/// salvage decay rate...) wait until it is.
const RESOURCE_SLOTS: &[(usize, &str)] = &[
    (36, "farm_food_amount"),
    (46, "tribute_inefficiency"),
    (78, "trade_vig_rate"),
    (84, "starting_villagers"),
    (88, "fish_trap_food_amount"),
    (182, "convert_building_chance"),
    (191, "relic_gold_production_rate"),
    (270, "unit_repair_cost"),
    (271, "building_repair_cost"),
    (279, "military_can_convert"),
    (280, "military_convert_range"),
    (281, "military_convert_chance"),
    (282, "military_convert_recharge"),
    (288, "pasture_food_amount"),
    (289, "pasture_animal_count"),
    (290, "pasture_herder_count"),
    (503, "wood_trade_ratio"),
];

/// The slot that holds the unit id of the scout a player starts with.
const STARTING_SCOUT: usize = 263;

/// The names every civilisation but Gaia gets, in file order.
pub fn civ_names(dat: &Dat) -> Vec<String> {
    let mut taken = BTreeSet::new();
    dat.civs
        .iter()
        .enumerate()
        .skip(1)
        .map(|(index, civ)| {
            let mut name = snake_case(&civ.name);
            if !taken.insert(name.clone()) {
                name = format!("{name}_{index}");
                taken.insert(name.clone());
            }
            name
        })
        .collect()
}

/// Converts every civilisation but Gaia.
pub fn convert_civs(dat: &Dat, units: &Units, techs: &Techs, report: &mut Report) -> Vec<Civ> {
    dat.civs
        .iter()
        .enumerate()
        .skip(1)
        .zip(civ_names(dat))
        .map(|((index, civ), name)| {
            let mut disabled = Vec::new();
            let mut bonuses = Vec::new();
            let bundle = |id: i16| {
                usize::try_from(id)
                    .ok()
                    .and_then(|b| dat.effect_bundles.get(b))
            };
            for e in bundle(civ.tech_tree_id)
                .into_iter()
                .flat_map(|b| &b.effects)
            {
                let target = match e.type_id {
                    DISABLE_TECH => techs.names.get(&(e.attr_d.round() as usize)),
                    UNIT_ENABLED if e.attr_b == 0 => usize::try_from(e.attr_a)
                        .ok()
                        .and_then(|a| units.names.get(&a)),
                    _ => {
                        if !crate::map::monks::is_known_slot_effect(dat, e.type_id, e.attr_a) {
                            bonuses.extend(effect_in(dat, e, units, report));
                        }
                        continue;
                    }
                };
                if let Some(target) = target
                    && !disabled.contains(target)
                {
                    disabled.push(target.clone());
                }
            }
            for target in unique_to_others(dat, index, units, techs) {
                if !disabled.contains(&target) {
                    disabled.push(target);
                }
            }
            bonuses.extend(mapped(dat, civ.team_bonus_id, units, report));
            let mut slot_effects = crate::map::monks::slot_effects(dat, civ.tech_tree_id);
            slot_effects.extend(crate::map::monks::slot_effects(dat, civ.team_bonus_id));
            for tech in free_techs(dat, index) {
                bonuses.extend(mapped(
                    dat,
                    dat.techs[tech].head.tech_effect_id,
                    units,
                    report,
                ));
                slot_effects.extend(crate::map::monks::slot_effects(
                    dat,
                    dat.techs[tech].head.tech_effect_id,
                ));
            }
            let mut tech_costs = Vec::new();
            let free: Vec<i16> = free_techs(dat, index)
                .iter()
                .map(|&t| dat.techs[t].head.tech_effect_id)
                .collect();
            for bundle in [civ.tech_tree_id, civ.team_bonus_id]
                .into_iter()
                .chain(free)
            {
                tech_costs.extend(crate::map::monks::tech_costs(dat, bundle, techs));
            }
            let (resources, starting_scout) = resources(&civ.resources, units, report);
            Civ {
                name,
                bonuses,
                disabled,
                disabled_techs: Vec::new(),
                disabled_units: Vec::new(),
                resources,
                starting_techs: starting_techs(dat, index, techs),
                starting_tech_ids: Vec::new(),
                starting_scout,
                slots: crate::map::monks::civ_slots(dat, &civ.resources),
                slot_effects,
                tech_costs,
            }
        })
        .collect()
}

/// A civilisation's known resource slots, and its starting scout's name.
fn resources(
    slots: &[f32],
    units: &Units,
    report: &mut Report,
) -> (BTreeMap<String, Fixed>, Option<String>) {
    let kept = RESOURCE_SLOTS
        .iter()
        .filter_map(|&(slot, name)| {
            let value = *slots.get(slot)?;
            Some((name.to_string(), fixed(value)))
        })
        .collect();
    let scout = slots
        .get(STARTING_SCOUT)
        .and_then(|&id| usize::try_from(id as i64).ok())
        .and_then(|id| {
            let name = units.names.get(&id).cloned();
            if name.is_none() {
                report.note("starting scout not converted: left out");
            }
            name
        });
    (kept, scout)
}

fn mapped(dat: &Dat, bundle: i16, units: &Units, report: &mut Report) -> Vec<Effect> {
    let Some(bundle) = usize::try_from(bundle)
        .ok()
        .and_then(|b| dat.effect_bundles.get(b))
    else {
        return Vec::new();
    };
    bundle
        .effects
        .iter()
        .filter(|e| !crate::map::monks::is_known_slot_effect(dat, e.type_id, e.attr_a))
        .filter_map(|e| effect_in(dat, e, units, report))
        .collect()
}

/// The converted technologies of other civilisations, and the units their
/// hidden technologies enable.
fn unique_to_others(dat: &Dat, civ: usize, units: &Units, techs: &Techs) -> Vec<String> {
    let owner = |tech: usize| {
        dat.techs
            .get(tech)
            .and_then(|t| usize::try_from(t.head.civilization_id).ok())
            .filter(|&c| c >= 1)
    };
    let other = |tech: usize| owner(tech).is_some_and(|c| c != civ);
    let tech_names = techs
        .names
        .iter()
        .filter(|(id, _)| other(**id))
        .map(|(_, name)| name.clone());
    let unit_names = dat.tech_tree.units.iter().filter_map(|u| {
        let enabling = usize::try_from(u.enabling_research).ok()?;
        let name = units.names.get(&usize::try_from(u.id).ok()?)?;
        other(enabling).then(|| name.clone())
    });
    tech_names.chain(unit_names).collect()
}

/// The converted techs a civilisation has from the start that nothing
/// researches and that need nothing: DE's markers such as "Khmer
/// requirement". Their effects, if any, are among the bonuses already.
fn starting_techs(dat: &Dat, civ: usize, techs: &Techs) -> Vec<String> {
    techs
        .names
        .iter()
        .filter(|&(&id, _)| {
            let head = &dat.techs[id].head;
            // Every player starts in the Dark Age.
            id == DARK_AGE
                || (usize::try_from(head.civilization_id).ok() == Some(civ)
                    && dat.techs[id].location.research_location_id < 0
                    && head.required_techs.iter().all(|&r| r < 0)
                    && head.research_costs.iter().all(|c| c.amount <= 0))
        })
        .map(|(_, name)| name.clone())
        .collect()
}

/// A civilisation's technologies that cost nothing, need no building and
/// nothing beyond the Dark Age: bonuses it has from the start.
fn free_techs(dat: &Dat, civ: usize) -> Vec<usize> {
    dat.techs
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            let head = &t.head;
            usize::try_from(head.civilization_id).ok() == Some(civ)
                && head.research_costs.iter().all(|c| c.amount <= 0)
                && head
                    .required_techs
                    .iter()
                    .all(|&r| r < 0 || r == DARK_AGE as i16)
                && head.tech_effect_id >= 0
        })
        .map(|(id, _)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use oar_core::Fixed;
    use oar_data::{Attribute, Op};

    use super::convert_civs;
    use crate::map::Report;
    use crate::map::sample;
    use crate::map::techs::convert_techs;
    use crate::map::units::{convert_units, fixed};
    use crate::strings::Names;

    #[test]
    fn known_resource_slots_and_the_starting_scout_are_kept() {
        let mut dat = sample::dat();
        let mut slots = vec![0.0; 600];
        slots[78] = 0.3; // trade vig rate
        slots[191] = 30.0; // relic gold
        slots[213] = 50.0; // raiding productivity: meaning unknown, left out
        slots[263] = sample::MILITIA as f32; // starting scout
        dat.civs[1].resources = slots;
        let strings = sample::strings();
        let mut report = Report::default();
        let mut names = Names::new(&strings);
        let mut units = convert_units(&dat, &mut names, &mut report);
        let techs = convert_techs(&dat, &mut names, &mut units, &mut report);
        let british = convert_civs(&dat, &units, &techs, &mut report).remove(0);
        assert_eq!(british.resource("trade_vig_rate"), Some(fixed(0.3)));
        assert_eq!(
            british.resource("relic_gold_production_rate"),
            Some(Fixed::from_int(30))
        );
        assert_eq!(british.resource("farm_food_amount"), Some(Fixed::ZERO));
        assert!(!british.resources.contains_key("raiding_productivity"));
        assert_eq!(british.resources.len(), 17, "every known slot, none other");
        assert_eq!(british.starting_scout.as_deref(), Some("militia"));
    }

    #[test]
    fn civilisations_disable_and_gain_bonuses() {
        let dat = sample::dat();
        let strings = sample::strings();
        let mut report = Report::default();
        let mut names = Names::new(&strings);
        let mut units = convert_units(&dat, &mut names, &mut report);
        let techs = convert_techs(&dat, &mut names, &mut units, &mut report);
        let civs = convert_civs(&dat, &units, &techs, &mut report);
        assert_eq!(civs.len(), 1, "Gaia is not a civilisation");
        let british = &civs[0];
        assert_eq!(british.name, "british");
        assert_eq!(british.disabled, vec!["forging", "archer"]);
        let bonuses: Vec<_> = british
            .bonuses
            .iter()
            .map(|e| (e.units.clone(), e.attribute, e.op, e.value))
            .collect();
        assert_eq!(
            bonuses,
            vec![
                (
                    vec!["archer".to_string()],
                    Attribute::Range,
                    Op::Add,
                    Fixed::ONE
                ),
                (
                    vec!["villager".to_string()],
                    Attribute::Hp,
                    Op::Multiply,
                    Fixed::from_ratio(6, 5)
                ),
            ]
        );
    }

    #[test]
    fn unique_technologies_and_units_are_disabled_for_others() {
        let mut dat = sample::dat();
        dat.techs[sample::LOOM as usize].head.civilization_id = 1;
        dat.techs[sample::ARCHER_AVAILABLE as usize]
            .head
            .civilization_id = 1;
        let mut franks = dat.civs[1].clone();
        franks.name = "Franks".into();
        franks.tech_tree_id = -1;
        franks.team_bonus_id = -1;
        dat.civs.push(franks);
        let strings = sample::strings();
        let mut report = Report::default();
        let mut names = Names::new(&strings);
        let mut units = convert_units(&dat, &mut names, &mut report);
        let techs = convert_techs(&dat, &mut names, &mut units, &mut report);
        let civs = convert_civs(&dat, &units, &techs, &mut report);
        assert_eq!(civs[1].name, "franks");
        assert_eq!(civs[1].disabled, vec!["loom", "archer"]);
        assert!(!civs[0].disabled.contains(&"loom".to_string()));
    }
}
