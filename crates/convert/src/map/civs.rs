//! Civilisations: what each cannot use, and its bonuses.

use std::collections::BTreeSet;

use oar_data::{Civ, Effect};

use crate::dat::Dat;
use crate::map::Report;
use crate::map::techs::{Techs, effect};
use crate::map::units::Units;
use crate::strings::snake_case;

/// Effect type that disables technology d.
const DISABLE_TECH: u8 = 102;
/// Effect type that enables (b = 1) or disables (b = 0) unit a.
const UNIT_ENABLED: u8 = 2;
/// The Dark Age technology, which every player has.
const DARK_AGE: i16 = 104;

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
                        bonuses.extend(effect(e, units, report));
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
            for tech in free_techs(dat, index) {
                bonuses.extend(mapped(
                    dat,
                    dat.techs[tech].head.tech_effect_id,
                    units,
                    report,
                ));
            }
            Civ {
                name,
                bonuses,
                disabled,
                disabled_techs: Vec::new(),
                disabled_units: Vec::new(),
            }
        })
        .collect()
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
        .filter_map(|e| effect(e, units, report))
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
                && head.required_techs.iter().all(|&r| r < 0 || r == DARK_AGE)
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
    use crate::map::units::convert_units;
    use crate::strings::Names;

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
