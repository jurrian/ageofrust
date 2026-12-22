//! Technologies, their requirements and effects.

use std::collections::{BTreeMap, BTreeSet};

use oar_core::Fixed;
use oar_data::{Attribute, Cost, Effect, Op, ResourceKind, Tech, Upgrade};

use crate::dat::Dat;
use crate::dat::world::Effect as DatEffect;
use crate::map::Report;
use crate::map::VILLAGER;
use crate::map::armor;
use crate::map::units::{GATHERERS, Units, family_of, fixed, resource};
use crate::strings::Names;

/// The age technologies: Feudal, Castle, Imperial and Dark Age.
pub const AGES: [usize; 4] = [101, 102, 103, 104];

/// Effect types mapped: set, add to and multiply an attribute.
const SET: u8 = 0;
const ADD: u8 = 4;
const MULTIPLY: u8 = 5;
/// Effect type that upgrades unit a to unit b.
const UPGRADE: u8 = 3;
/// What the report counts for an effect on units that are not converted.
const NOT_CONVERTED: &str = "effects on units that are not converted left out";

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
        // A technology researched somewhere that enables a unit or a building
        // (Hand Cannon, Bombard Cannon) is a technology the player researches,
        // not a step to look through: its own requirements may mean "any of".
        .chain(
            dat.tech_tree
                .units
                .iter()
                .filter_map(|u| usize::try_from(u.enabling_research).ok())
                .chain(
                    dat.tech_tree
                        .buildings
                        .iter()
                        .filter_map(|b| usize::try_from(b.enabling_research).ok()),
                )
                .filter(|&t| {
                    dat.techs
                        .get(t)
                        .is_some_and(|tech| tech.location.research_location_id >= 0)
                }),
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
    // The steps in the requirements that no building researches: DE's
    // "shadow" techs, such as "any two of these buildings are built".
    // Those the tech tree names as what enables a unit or building are steps too.
    let enabling: Vec<usize> = dat
        .tech_tree
        .units
        .iter()
        .flat_map(|u| [u.enabling_research, u.required_research])
        .chain(dat.tech_tree.buildings.iter().map(|b| b.enabling_research))
        .filter_map(|t| usize::try_from(t).ok())
        .collect();
    let mut steps = pseudo_techs(dat, &ids, &enabling);
    // A step that needs a technology with a research building (the hidden
    // "Bombard (make avail)" needs the Bombard Cannon technology) leads to a
    // technology the player researches: that one is converted as well.
    loop {
        let more: Vec<usize> = steps
            .iter()
            .flat_map(|&step| dat.techs[step].head.required_techs.iter())
            .filter_map(|&r| usize::try_from(r).ok())
            .filter(|&r| {
                r < dat.techs.len()
                    && !ids.contains(&r)
                    && !steps.contains(&r)
                    && !places(dat, r, units).is_empty()
            })
            .collect();
        if more.is_empty() {
            break;
        }
        ids.extend(more);
        ids.sort_unstable();
        ids.dedup();
        steps = pseudo_techs(dat, &ids, &enabling);
    }
    prune_unreachable(dat, &ids, &mut steps, units);
    let have: Vec<usize> = ids.iter().chain(&steps).copied().collect();
    steps.extend(crate::map::monks::slot_steps(dat, &have));
    ids.extend(steps.iter().copied());
    ids.sort_unstable();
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
    let mut upgrades = unit_upgrades(dat, &ids, units, report);
    let techs = ids
        .iter()
        .map(|&id| {
            let upgrades = upgrades.remove(&id).unwrap_or_default();
            tech(
                dat,
                id,
                &name_of,
                units,
                steps.contains(&id),
                upgrades,
                report,
            )
        })
        .collect();
    unit_requirements(dat, &name_of, units);
    completions(dat, &name_of, units);
    Techs {
        techs,
        names: name_of,
    }
}

/// The techs that nothing researches (no research location) but that the
/// requirements of `converted` techs lead to, and the ones they lead to.
fn pseudo_techs(dat: &Dat, converted: &[usize], enabling: &[usize]) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    let mut queue: Vec<usize> = converted.to_vec();
    for &t in enabling {
        if t < dat.techs.len()
            && !converted.contains(&t)
            && dat.techs[t].location.research_location_id < 0
            && found.insert(t)
        {
            queue.push(t);
        }
    }
    while let Some(id) = queue.pop() {
        for r in &dat.techs[id].head.required_techs {
            let Some(r) = usize::try_from(*r)
                .ok()
                .filter(|&r| r < dat.techs.len() && !converted.contains(&r))
            else {
                continue;
            };
            if dat.techs[r].location.research_location_id < 0 && found.insert(r) {
                queue.push(r);
            }
        }
    }
    found
}

/// Drops the steps nothing can give: a marker no converted building and no
/// civilisation gives, and a step whose requirements are all gone. The
/// requirements that remain are then needed in full.
fn prune_unreachable(dat: &Dat, converted: &[usize], steps: &mut BTreeSet<usize>, units: &Units) {
    let granted: BTreeSet<usize> = units
        .names
        .keys()
        .filter_map(|&u| {
            let id = crate::map::units::source(dat, u)?
                .building
                .as_ref()?
                .research_id;
            usize::try_from(id).ok()
        })
        .collect();
    loop {
        let before = steps.len();
        let kept = steps.clone();
        steps.retain(|&id| {
            let head = &dat.techs[id].head;
            let listed: Vec<usize> = head
                .required_techs
                .iter()
                .filter_map(|&r| usize::try_from(r).ok())
                .collect();
            if listed.is_empty() {
                // A marker: given by a building, a civilisation, or everyone.
                granted.contains(&id)
                    || id == crate::map::civs::DARK_AGE
                    || usize::try_from(head.civilization_id).is_ok_and(|c| c >= 1)
            } else {
                listed
                    .iter()
                    .any(|r| converted.contains(r) || kept.contains(r))
            }
        });
        if steps.len() == before {
            return;
        }
    }
}

/// Sets the tech each converted building gives when it is finished, if DE
/// ties a converted tech to it (`research_id` of the building).
fn completions(dat: &Dat, tech_names: &BTreeMap<usize, String>, units: &mut Units) {
    let given: Vec<(String, String)> = units
        .names
        .iter()
        .filter_map(|(&unit, name)| {
            let tech = usize::try_from(
                crate::map::units::source(dat, unit)?
                    .building
                    .as_ref()?
                    .research_id,
            )
            .ok()?;
            Some((name.clone(), tech_names.get(&tech)?.clone()))
        })
        .collect();
    for (unit, tech) in given {
        if let Some(t) = units.types.iter_mut().find(|t| t.name == unit) {
            t.completes.get_or_insert(tech);
        }
    }
}

/// Where technology `id` is researched, by converted building name.
fn places(dat: &Dat, id: usize, units: &Units) -> Vec<String> {
    let tech = &dat.techs[id];
    let mut places: Vec<String> = Vec::new();
    for place in std::iter::once(&tech.location)
        .chain(&tech.extra_locations)
        .filter_map(|l| usize::try_from(l.research_location_id).ok())
        // A building's family researches what the building does.
        .flat_map(|l| family_of(&units.families, l))
        .filter_map(|l| units.names.get(&l).cloned())
    {
        if !places.contains(&place) {
            places.push(place);
        }
    }
    places
}

fn tech(
    dat: &Dat,
    id: usize,
    name_of: &BTreeMap<usize, String>,
    units: &Units,
    pseudo: bool,
    upgrades: Upgrades,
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
    let (requires, requires_count) = requirements(dat, id, name_of, report);
    let before = report.counts().clone();
    let mut effects = effects(dat, source.head.tech_effect_id, units, report);
    effects.extend(upgrades.effects);
    // Whether this technology's effects lost something just now. An effect
    // on units that are not converted changes nothing in play: every unit
    // that can be in a game is converted, and the copies that stand for one
    // (projectiles, villager tasks, a building's looks) are mapped above.
    let left_out = report.counts().iter().any(|(what, n)| {
        what.contains("left out")
            && what != NOT_CONVERTED
            && before.get(what).is_none_or(|b| b != n)
    });
    let unimplemented = left_out || upgrades.left_out;
    Tech {
        name: name_of[&id].clone(),
        cost,
        research_time,
        researched_at: places(dat, id, units),
        automatic: pseudo && !requires.is_empty(),
        requires,
        requires_count,
        research_button: u8::try_from(source.location.button_id).unwrap_or(0),
        effects,
        slot_effects: crate::map::monks::slot_effects(dat, source.head.tech_effect_id),
        upgrades: upgrades.upgrades,
        unimplemented,
        researched_at_ids: Vec::new(),
        requires_ids: Vec::new(),
    }
}

/// The converted requirements, and how many of them are needed when the
/// file asks for fewer than it lists.
fn requirements(
    dat: &Dat,
    id: usize,
    name_of: &BTreeMap<usize, String>,
    report: &mut Report,
) -> (Vec<String>, Option<u8>) {
    let head = &dat.techs[id].head;
    let listed: Vec<usize> = head
        .required_techs
        .iter()
        .filter_map(|&r| usize::try_from(r).ok())
        .collect();
    let needed = usize::try_from(head.required_tech_count).unwrap_or(0);
    let kept: Vec<String> = listed
        .iter()
        .filter_map(|r| name_of.get(r).cloned())
        .collect();
    if needed >= listed.len() {
        return (kept, None);
    }
    if kept.len() <= needed {
        report.note(
            "\"any of\" requirements with unconverted techs: all that were converted are needed",
        );
        return (kept, None);
    }
    (kept, u8::try_from(needed).ok())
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
        .filter(|e| !crate::map::monks::is_known_slot_effect(dat, e.type_id, e.attr_a))
        .filter_map(|e| effect_in(dat, e, units, report))
        .collect()
}

/// The converted unit id that `id` stands for: itself, the head of its
/// family (a building's rotations), or the building whose look for a later
/// age it is (`variants`).
fn head_id(units: &Units, variants: &BTreeMap<usize, usize>, id: i16) -> Option<usize> {
    let id = usize::try_from(id).ok()?;
    if units.names.contains_key(&id) {
        return Some(id);
    }
    units
        .families
        .get(&id)
        .or_else(|| variants.get(&id))
        .copied()
        .filter(|h| units.names.contains_key(h))
}

/// What one technology's unit upgrades (effect type 3: unit a becomes unit
/// b) come to: upgrades between converted units, the changes a building's
/// look for the next age brings (its barracks of the Feudal Age has more hit
/// points), and whether some of them were left out.
#[derive(Default)]
struct Upgrades {
    upgrades: Vec<Upgrade>,
    effects: Vec<Effect>,
    left_out: bool,
}

/// The unit upgrades of every technology in `ids`, taken in id order (the
/// ages first come before the towers' and walls' upgrades).
///
/// In The Age of Kings an age replaces each building with its look for that
/// age, a unit that is not converted: such a look takes the place of the
/// building, and what differs from the look before it (hit points, line of
/// sight, armour) becomes effects on the building. An upgrade between two
/// looks of one building, or between two units neither converted nor
/// standing for one (Chemistry's flaming projectiles), is only drawn.
fn unit_upgrades(
    dat: &Dat,
    ids: &[usize],
    units: &Units,
    report: &mut Report,
) -> BTreeMap<usize, Upgrades> {
    let mut variants: BTreeMap<usize, usize> = BTreeMap::new();
    // The look each building has now, by head id.
    let mut look: BTreeMap<usize, usize> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for &id in ids {
        let Some(bundle) = usize::try_from(dat.techs[id].head.tech_effect_id)
            .ok()
            .and_then(|b| dat.effect_bundles.get(b))
        else {
            continue;
        };
        let mut found = Upgrades::default();
        let edges: Vec<(i16, i16)> = bundle
            .effects
            .iter()
            .filter(|e| e.type_id == UPGRADE)
            .map(|e| (e.attr_a, e.attr_b))
            .collect();
        // The new looks: per building, the step from the look it has now.
        let mut steps: BTreeMap<usize, usize> = BTreeMap::new();
        for &(a, b) in &edges {
            let (from, to) = (head_id(units, &variants, a), head_id(units, &variants, b));
            match (from, to) {
                (Some(f), Some(t)) if f != t => {
                    let upgrade = Upgrade {
                        from: units.names[&f].clone(),
                        to: units.names[&t].clone(),
                        from_id: None,
                        to_id: None,
                    };
                    if !found.upgrades.contains(&upgrade) {
                        found.upgrades.push(upgrade);
                    }
                }
                (Some(_), Some(_)) | (None, None) => {}
                (Some(f), None) => {
                    let (Ok(a), Ok(b)) = (usize::try_from(a), usize::try_from(b)) else {
                        continue;
                    };
                    let now = look.get(&f).copied().unwrap_or(f);
                    if a == now || (a == f && !steps.contains_key(&f)) {
                        steps.insert(f, b);
                    }
                }
                (None, Some(_)) => {
                    report.note("unit upgrades from a unit that is not converted left out");
                    found.left_out = true;
                }
            }
        }
        for (head, to) in steps {
            let now = look.get(&head).copied().unwrap_or(head);
            found
                .effects
                .extend(look_changes(dat, now, to, &units.names[&head]));
            variants.insert(to, head);
            look.insert(head, to);
        }
        if !found.upgrades.is_empty() || !found.effects.is_empty() || found.left_out {
            out.insert(id, found);
        }
    }
    out
}

/// The effects that turn unit `now` of the file into unit `to` for the
/// converted unit `name`: hit points in proportion, line of sight, armour
/// and attack by their difference.
fn look_changes(dat: &Dat, now: usize, to: usize, name: &str) -> Vec<Effect> {
    let (Some(a), Some(b)) = (
        crate::map::units::source(dat, now),
        crate::map::units::source(dat, to),
    ) else {
        return Vec::new();
    };
    let effect = |attribute, op, value, class| Effect {
        units: vec![name.to_owned()],
        attribute,
        op,
        value,
        class,
        class_id: Default::default(),
        unit_ids: Vec::new(),
    };
    let mut out = Vec::new();
    let (hp_a, hp_b) = (a.object.head.hit_points, b.object.head.hit_points);
    if hp_a > 0 && hp_b > 0 && hp_a != hp_b {
        out.push(effect(
            Attribute::Hp,
            Op::Multiply,
            Fixed::from_ratio(i64::from(hp_b), i64::from(hp_a)),
            None,
        ));
    }
    let los = fixed(b.object.head.line_of_sight) - fixed(a.object.head.line_of_sight);
    if los != Fixed::ZERO {
        out.push(effect(Attribute::LineOfSight, Op::Add, los, None));
    }
    if let (Some(ca), Some(cb)) = (&a.combat, &b.combat) {
        let lists = [
            (Attribute::Armor, &ca.armors, &cb.armors),
            (Attribute::Attack, &ca.attacks, &cb.attacks),
        ];
        for (attribute, before, after) in lists {
            for h in after {
                let Some(old) = before.iter().find(|o| o.class == h.class) else {
                    continue;
                };
                let (Ok(class), true) = (u16::try_from(h.class), h.amount != old.amount) else {
                    continue;
                };
                out.push(effect(
                    attribute,
                    Op::Add,
                    Fixed::from_int(i32::from(h.amount) - i32::from(old.amount)),
                    Some(armor::class_name(class)),
                ));
            }
        }
    }
    out
}

/// Splits an armour or attack value into its class and signed amount: the
/// class is the magnitude divided by 256, the amount its remainder with the
/// sign of the value.
fn class_and_amount(value: f32) -> (u32, i32) {
    let v = value.round() as i32;
    let magnitude = v.unsigned_abs();
    let amount = (magnitude % 256) as i32;
    (magnitude / 256, if v < 0 { -amount } else { amount })
}

/// A work rate effect on a unit that is no villager: a building's production
/// speed, a ship's gathering.
fn other_work_rate(e: &DatEffect, op: Op, units: &Units, report: &mut Report) -> Option<Effect> {
    let targets: Vec<&String> = match usize::try_from(e.attr_a) {
        // A building's other variants stand for the head of their family.
        Ok(unit) => units
            .names
            .get(&unit)
            .or_else(|| units.families.get(&unit).and_then(|h| units.names.get(h)))
            .into_iter()
            .collect(),
        Err(_) => units
            .classes
            .iter()
            .filter(|(_, c)| **c == e.attr_b)
            .map(|(id, _)| &units.names[id])
            .collect(),
    };
    let gathers = |n: &&String| {
        units
            .types
            .iter()
            .find(|t| &t.name == *n)
            .is_some_and(|t| t.gatherer.is_some())
    };
    let (gatherers, others): (Vec<&String>, Vec<&String>) = targets.into_iter().partition(gathers);
    // One effect per attribute; ships that gather come first.
    let (names, attribute) = if others.is_empty() {
        (gatherers, Attribute::AllGatherRates)
    } else {
        (others, Attribute::WorkRate)
    };
    if names.is_empty() {
        report.note("work rate effects on other units left out");
        return None;
    }
    Some(Effect {
        units: names.into_iter().cloned().collect(),
        attribute,
        op,
        value: fixed(e.attr_d),
        class: None,
        class_id: Default::default(),
        unit_ids: Vec::new(),
    })
}

/// `effect`, with the work rate of a villager's builder and repairer variants
/// (found by their internal names) turned into the villager's own.
pub(crate) fn effect_in(
    dat: &Dat,
    e: &DatEffect,
    units: &Units,
    report: &mut Report,
) -> Option<Effect> {
    let builder = e.attr_c == 13
        && matches!(e.type_id, SET | ADD | MULTIPLY)
        && usize::try_from(e.attr_a)
            .ok()
            .and_then(|id| crate::map::units::source(dat, id))
            .is_some_and(|u| {
                ["VMBLD", "VFBLD", "VMREP", "VFREP"].contains(&u.object.tail.name.as_str())
            });
    // The farmer's, the hunter's and the shepherd's rates are the
    // villager's, for farms, carcasses and livestock.
    let attribute = match (e.attr_c, e.attr_a) {
        (13, 259) => Some(Attribute::FarmRate),
        (14, 259) => Some(Attribute::FarmCapacity),
        (13, 122) => Some(Attribute::HuntRate),
        (13, 592) => Some(Attribute::HerdRate),
        _ => None,
    };
    if let (Some(attribute), Some(villager), true) = (
        attribute,
        units.names.get(&VILLAGER),
        matches!(e.type_id, SET | ADD | MULTIPLY),
    ) {
        return Some(Effect {
            units: vec![villager.clone()],
            attribute,
            op: match e.type_id {
                SET => Op::Set,
                ADD => Op::Add,
                _ => Op::Multiply,
            },
            value: fixed(e.attr_d),
            class: None,
            class_id: Default::default(),
            unit_ids: Vec::new(),
        });
    }
    if builder && let Some(villager) = units.names.get(&VILLAGER) {
        return Some(Effect {
            units: vec![villager.clone()],
            attribute: Attribute::WorkRate,
            op: match e.type_id {
                SET => Op::Set,
                ADD => Op::Add,
                _ => Op::Multiply,
            },
            value: fixed(e.attr_d),
            class: None,
            class_id: Default::default(),
            unit_ids: Vec::new(),
        });
    }
    // The female villager's and the building variants' copies of an effect
    // repeat what the male villager and the main building already get.
    if e.attr_c == 13
        && matches!(e.type_id, SET | ADD | MULTIPLY)
        && let Ok(id) = usize::try_from(e.attr_a)
        && !units.names.contains_key(&id)
        && let Some(u) = crate::map::units::source(dat, id)
    {
        let name = u.object.tail.name.as_str();
        let female = name.starts_with("VF") && name != "VFSHE";
        let variant = u.object.head.unit_class == 3;
        if female || variant {
            return None;
        }
    }
    if let Some(mapped) = projectile_effect(dat, e, units) {
        return mapped;
    }
    effect(e, units, report)
}

/// An effect on a projectile unit, carried over to the units that shoot it:
/// smart aiming (Ballistics) to all of them, attack (the Keep's and Guard
/// Tower's arrows) to those that shoot it as a volley's extra projectile.
/// The first projectile hits with its shooter's own attack (`shots.rs`), so
/// an attack effect on it changes nothing, like one on any other attribute
/// of a projectile. `None` when `e` is not on a projectile anyone shoots.
fn projectile_effect(dat: &Dat, e: &DatEffect, units: &Units) -> Option<Option<Effect>> {
    let p = usize::try_from(e.attr_a)
        .ok()
        .filter(|p| !units.names.contains_key(p))?;
    if !matches!(e.type_id, SET | ADD | MULTIPLY) {
        return None;
    }
    let shoots = |id: &usize, extra: bool| {
        crate::map::units::source(dat, *id).is_some_and(|u| {
            if extra {
                u.creatable
                    .as_ref()
                    .is_some_and(|c| usize::try_from(c.tail.projectile_id1).ok() == Some(p))
            } else {
                u.combat
                    .as_ref()
                    .is_some_and(|c| usize::try_from(c.tail.projectile_id0).ok() == Some(p))
            }
        })
    };
    let first: Vec<String> = units
        .names
        .iter()
        .filter(|(id, _)| shoots(id, false))
        .map(|(_, n)| n.clone())
        .collect();
    let extra: Vec<String> = units
        .names
        .iter()
        .filter(|(id, _)| shoots(id, true))
        .map(|(_, n)| n.clone())
        .collect();
    if first.is_empty() && extra.is_empty() {
        return None;
    }
    let op = match e.type_id {
        SET => Op::Set,
        ADD => Op::Add,
        _ => Op::Multiply,
    };
    let mapped = match e.attr_c {
        19 => {
            let mut names = first;
            names.extend(extra);
            names.sort();
            names.dedup();
            Some(Effect {
                units: names,
                attribute: Attribute::SmartProjectile,
                op,
                value: fixed(e.attr_d),
                class: None,
                class_id: Default::default(),
                unit_ids: Vec::new(),
            })
        }
        9 if !extra.is_empty() => {
            let (class, amount) = class_and_amount(e.attr_d);
            let class = u16::try_from(class).ok()?;
            Some(Effect {
                units: extra,
                attribute: Attribute::SecondaryAttack,
                op,
                value: if op == Op::Multiply {
                    Fixed::from_ratio(i64::from(amount.abs()), 100)
                } else {
                    Fixed::from_int(amount)
                },
                class: Some(armor::class_name(class)),
                class_id: Default::default(),
                unit_ids: Vec::new(),
            })
        }
        _ => None,
    };
    Some(mapped)
}

pub(crate) fn effect(e: &DatEffect, units: &Units, report: &mut Report) -> Option<Effect> {
    if e.type_id == UPGRADE {
        return None;
    }
    // The player's current age (resource 6), which the ages set: the game
    // follows it by the age technologies themselves.
    if e.type_id == 1 && e.attr_a == 6 {
        return None;
    }
    if e.type_id == 1 && e.attr_a == 36 {
        // The farm food slot: what a new farm holds.
        let farms: Vec<String> = units.names.get(&50).cloned().into_iter().collect();
        return (!farms.is_empty()).then(|| Effect {
            units: farms,
            attribute: Attribute::SupplyAmount,
            op: if e.attr_b == 1 { Op::Add } else { Op::Set },
            value: fixed(e.attr_d),
            class: None,
            class_id: Default::default(),
            unit_ids: Vec::new(),
        });
    }
    let op = match e.type_id {
        SET => Op::Set,
        ADD => Op::Add,
        MULTIPLY => Op::Multiply,
        // Technology prices are the civilisation's (`monks::tech_costs`); the
        // ones with no amount take a technology away, which the tech tree does.
        101 | 103 => return None,
        // Enabling and disabling units follows the tech tree (`unit_requirements`,
        // the civilisations' disabled lists), checked by `aok_parity`.
        2 => return None,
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
            _ => other_work_rate(e, op, units, report),
        };
    }
    let mut effect_class = None;
    let (attribute, value) = match e.attr_c {
        0 => {
            let value = fixed(e.attr_d);
            if op == Op::Set && value < Fixed::ONE {
                report.note(
                    "set effect would give hit points below 1 (clamped to 0, unconfirmed in DE)",
                );
            }
            (Attribute::Hp, value)
        }
        1 => (Attribute::LineOfSight, fixed(e.attr_d)),
        5 => (Attribute::Speed, fixed(e.attr_d)),
        12 => (Attribute::Range, fixed(e.attr_d)),
        19 => (Attribute::SmartProjectile, fixed(e.attr_d)),
        20 => (Attribute::MinRange, fixed(e.attr_d)),
        14 => (Attribute::Capacity, fixed(e.attr_d)),
        24 => (Attribute::BonusDamageResistance, fixed(e.attr_d)),
        10 => (Attribute::ReloadTime, fixed(e.attr_d)),
        101 => (Attribute::TrainTime, fixed(e.attr_d)),
        // 100 is "the cost", which only a percentage can mean for every
        // resource at once; 103 to 106 are the food, wood, gold and stone
        // costs on their own.
        100 if op == Op::Multiply => (Attribute::Cost(None), fixed(e.attr_d)),
        100 => {
            report.note("cost effects that add or set every resource left out");
            return None;
        }
        103..=106 => (
            Attribute::Cost(Some(match e.attr_c {
                103 => ResourceKind::Food,
                104 => ResourceKind::Wood,
                105 => ResourceKind::Gold,
                _ => ResourceKind::Stone,
            })),
            fixed(e.attr_d),
        ),
        8 | 9 => {
            let (class, amount) = class_and_amount(e.attr_d);
            let Ok(class) = u16::try_from(class) else {
                report.note("attack and armour effects on classes out of range left out");
                return None;
            };
            let attribute = if e.attr_c == 8 {
                Attribute::Armor
            } else {
                Attribute::Attack
            };
            effect_class = Some(armor::class_name(class));
            // A multiplier is a percentage in the low byte, never negative.
            let value = if op == Op::Multiply {
                Fixed::from_ratio(i64::from(amount.abs()), 100)
            } else {
                Fixed::from_int(amount)
            };
            (attribute, value)
        }
        23 => (Attribute::SearchRadius, fixed(e.attr_d)),
        2 => (Attribute::GarrisonCapacity, fixed(e.attr_d)),
        // The first resource a unit stores: the population space it gives.
        21 => (Attribute::PopSpace, fixed(e.attr_d)),
        107 => (Attribute::MaxVolley, fixed(e.attr_d)),
        // Icon angle: only drawn. No attribute (-1): changes nothing.
        17 | -1 => return None,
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
        report.note(NOT_CONVERTED);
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

    use super::{class_and_amount, convert_techs, effect};
    use crate::dat::world::Effect as DatEffect;
    use crate::map::Report;
    use crate::map::sample;
    use crate::map::units::{convert_units, fixed};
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
        assert_eq!(forging.effects[0].class.as_deref(), Some("melee"));
        assert_eq!(loom.effects[1].class.as_deref(), Some("melee"));
        assert_eq!(loom.effects[2].class.as_deref(), Some("pierce"));
    }

    #[test]
    fn class_values_decode_sign_and_magnitude() {
        assert_eq!(class_and_amount(1025.0), (4, 1));
        assert_eq!(class_and_amount(-1025.0), (4, -1));
        assert_eq!(class_and_amount(-2819.0), (11, -3));
        assert_eq!(class_and_amount(15365.0), (60, 5));
        assert_eq!(class_and_amount(768.0), (3, 0));
        assert_eq!(class_and_amount(-6914.0), (27, -2));
    }

    fn mapped(type_id: u8, attr: i16, value: f32) -> (Option<oar_data::Effect>, Report) {
        let dat = sample::dat();
        let strings = sample::strings();
        let mut report = Report::default();
        let units = convert_units(&dat, &mut Names::new(&strings), &mut report);
        let e = DatEffect {
            type_id,
            attr_a: 83,
            attr_b: -1,
            attr_c: attr,
            attr_d: value,
        };
        (effect(&e, &units, &mut report), report)
    }

    #[test]
    fn reload_train_time_and_cost_effects_are_mapped() {
        let check = |type_id, attr, value, want: (Attribute, Op, Fixed)| {
            let (e, _) = mapped(type_id, attr, value);
            let e = e.unwrap_or_else(|| panic!("{attr} is left out"));
            assert_eq!((e.attribute, e.op, e.value), want, "attribute {attr}");
        };
        let tenth = Fixed::from_ratio(9, 10);
        check(
            5,
            10,
            0.9,
            (Attribute::ReloadTime, Op::Multiply, fixed(0.9)),
        );
        check(
            5,
            101,
            0.9,
            (Attribute::TrainTime, Op::Multiply, fixed(0.9)),
        );
        check(
            5,
            100,
            0.75,
            (Attribute::Cost(None), Op::Multiply, fixed(0.75)),
        );
        check(
            5,
            104,
            0.8,
            (
                Attribute::Cost(Some(ResourceKind::Wood)),
                Op::Multiply,
                fixed(0.8),
            ),
        );
        check(
            4,
            105,
            -10.0,
            (
                Attribute::Cost(Some(ResourceKind::Gold)),
                Op::Add,
                Fixed::from_int(-10),
            ),
        );
        assert_eq!(fixed(0.9), tenth, "the rounding the data uses");
        // Adding to or setting "the cost" does not say which resource.
        let (e, report) = mapped(4, 100, 5.0);
        assert!(e.is_none());
        assert_eq!(
            report.count("cost effects that add or set every resource left out"),
            1
        );
    }

    #[test]
    fn a_technology_that_only_enables_a_unit_is_still_a_technology() {
        // DE and The Age of Kings enable the Hand Cannoneer by a technology
        // researched at the Archery Range, which no research node lists.
        let mut dat = sample::dat();
        let enabler = dat.techs.len();
        let mut tech = dat.techs[sample::LOOM as usize].clone();
        tech.name = "Enabler".into();
        tech.head.language_dll_name = 0;
        tech.head.required_techs = [sample::FEUDAL, -1, -1, -1, -1, -1];
        tech.head.required_tech_count = 1;
        tech.location.research_location_id = sample::TOWN_CENTER as i16;
        dat.techs.push(tech);
        for node in &mut dat.tech_tree.units {
            if node.id == sample::ARCHER as i32 {
                node.enabling_research = i32::try_from(enabler).unwrap();
            }
        }
        let strings = sample::strings();
        let mut report = Report::default();
        let mut names = Names::new(&strings);
        let mut units = convert_units(&dat, &mut names, &mut report);
        let converted = convert_techs(&dat, &mut names, &mut units, &mut report);
        let name = converted
            .names
            .get(&enabler)
            .expect("the enabling technology is converted")
            .clone();
        let archer = units.types.iter().find(|t| t.name == "archer").unwrap();
        assert!(
            archer.requires.contains(&name),
            "the archer waits for it: {:?}",
            archer.requires
        );
        let tech = converted.techs.iter().find(|t| t.name == name).unwrap();
        assert_eq!(tech.researched_at, vec!["town_center".to_string()]);
    }

    #[test]
    fn attack_and_armor_effects_map_on_every_class() {
        let check = |type_id, attr, value, want: (Attribute, Op, Fixed, Option<&str>)| {
            let (e, _) = mapped(type_id, attr, value);
            let e = e.unwrap();
            assert_eq!(
                (e.attribute, e.op, e.value, e.class.as_deref()),
                want,
                "{type_id} {attr} {value}"
            );
        };
        check(
            4,
            9,
            (27 * 256 + 2) as f32,
            (
                Attribute::Attack,
                Op::Add,
                Fixed::from_int(2),
                Some("spearman"),
            ),
        );
        check(
            4,
            8,
            -(3 * 256 + 1) as f32,
            (
                Attribute::Armor,
                Op::Add,
                Fixed::from_int(-1),
                Some("pierce"),
            ),
        );
        check(
            5,
            9,
            (4 * 256 + 125) as f32,
            (
                Attribute::Attack,
                Op::Multiply,
                Fixed::from_ratio(125, 100),
                Some("melee"),
            ),
        );
        check(
            5,
            9,
            (4 * 256 + 150) as f32,
            (
                Attribute::Attack,
                Op::Multiply,
                Fixed::from_ratio(150, 100),
                Some("melee"),
            ),
        );
        check(
            5,
            8,
            (3 * 256 + 200) as f32,
            (
                Attribute::Armor,
                Op::Multiply,
                Fixed::from_int(2),
                Some("pierce"),
            ),
        );
        check(
            0,
            9,
            (3 * 256 + 7) as f32,
            (
                Attribute::Attack,
                Op::Set,
                Fixed::from_int(7),
                Some("pierce"),
            ),
        );
        check(
            0,
            24,
            0.25,
            (
                Attribute::BonusDamageResistance,
                Op::Set,
                Fixed::from_ratio(1, 4),
                None,
            ),
        );
        check(
            0,
            0,
            50.0,
            (Attribute::Hp, Op::Set, Fixed::from_int(50), None),
        );
    }

    #[test]
    fn a_set_effect_below_one_hit_point_is_noted() {
        let (e, report) = mapped(0, 0, -1.0);
        assert!(e.is_some());
        assert_eq!(
            report.count(
                "set effect would give hit points below 1 (clamped to 0, unconfirmed in DE)"
            ),
            1
        );
        let (_, report) = mapped(0, 0, 50.0);
        assert_eq!(
            report.count(
                "set effect would give hit points below 1 (clamped to 0, unconfirmed in DE)"
            ),
            0
        );
    }

    #[test]
    #[ignore = "unconfirmed in DE: measure that attribute 24 is bonus damage resistance (e.g. a Chronicles unit that takes half bonus damage)"]
    fn attribute_24_is_bonus_damage_resistance() {}

    #[test]
    fn set_effects_are_no_longer_left_out() {
        let (e, report) = mapped(0, 5, 1.5);
        assert!(e.is_some());
        assert_eq!(report.count("effect type 0 left out"), 0);
    }

    #[test]
    fn out_of_range_classes_are_dropped_with_a_note() {
        let (e, report) = mapped(4, 9, (70000 * 256 + 1) as f32);
        assert!(e.is_none());
        assert_eq!(
            report.count("attack and armour effects on classes out of range left out"),
            1
        );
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
    fn requirements_that_cannot_be_met_by_unconverted_techs_need_the_rest() {
        let (techs, _, report) = convert();
        assert_eq!(get(&techs, "castle_age").requires, vec!["feudal_age"]);
        assert_eq!(get(&techs, "castle_age").requires_count, None);
        assert_eq!(
            report.count(
                "\"any of\" requirements with unconverted techs: all that were converted are needed"
            ),
            1
        );
    }

    #[test]
    fn shadow_techs_chain_the_buildings_into_the_age() {
        let mut dat = sample::dat();
        let flag = |dat: &mut crate::dat::Dat, id: usize, requires: &[i16], needed: i16| {
            let t = &mut dat.techs[id];
            t.location.research_location_id = -1;
            t.head.required_techs = [-1; 6];
            for (slot, &r) in requires.iter().enumerate() {
                t.head.required_techs[slot] = r;
            }
            t.head.required_tech_count = needed;
        };
        // 200: any one of the flags 201 and 202; the castle needs it.
        flag(&mut dat, 200, &[201, 202], 1);
        flag(&mut dat, 201, &[], 0);
        flag(&mut dat, 202, &[], 0);
        let castle = &mut dat.techs[sample::CASTLE as usize].head;
        castle.required_techs = [sample::FEUDAL, 200, -1, -1, -1, -1];
        castle.required_tech_count = 2;
        // A finished barracks gives the flag 201.
        dat.civs[1].units[sample::BARRACKS]
            .as_mut()
            .unwrap()
            .building
            .get_or_insert_with(Default::default)
            .research_id = 201;
        let strings = sample::strings();
        let mut report = Report::default();
        let mut names = Names::new(&strings);
        let mut units = convert_units(&dat, &mut names, &mut report);
        let converted = convert_techs(&dat, &mut names, &mut units, &mut report);
        let name = |id: usize| converted.names[&id].clone();
        let get = |id: usize| get(&converted.techs, &name(id)).clone();
        assert_eq!(
            get(sample::CASTLE as usize).requires,
            vec!["feudal_age".to_string(), name(200)]
        );
        let step = get(200);
        assert!(step.automatic);
        // 202 is a marker nothing gives, so it is left out and 201 is needed.
        assert_eq!(step.requires, vec![name(201)]);
        assert_eq!(step.requires_count, None);
        assert!(!converted.names.contains_key(&202));
        assert!(step.researched_at.is_empty());
        assert!(!get(201).automatic, "a flag, given by a building");
        let barracks = units.types.iter().find(|t| t.name == "barracks").unwrap();
        assert_eq!(barracks.completes, Some(name(201)));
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
        // Effect type 3: the militia becomes the man-at-arms; the barracks'
        // look for the Feudal Age brings its hit points.
        let upgrade = &get(&techs, "man_at_arms_222").upgrades[0];
        assert_eq!(
            (upgrade.from.as_str(), upgrade.to.as_str()),
            ("militia", "man_at_arms")
        );
        let feudal = get(&techs, "feudal_age");
        assert!(feudal.upgrades.is_empty());
        let hp: Vec<_> = feudal
            .effects
            .iter()
            .map(|e| (e.units.clone(), e.attribute, e.op, e.value))
            .collect();
        assert_eq!(
            hp,
            [(
                vec!["barracks".to_owned()],
                Attribute::Hp,
                Op::Multiply,
                Fixed::from_ratio(5, 4)
            )]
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
