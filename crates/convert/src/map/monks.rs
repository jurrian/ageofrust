//! The rules of conversion and healing as The Age of Kings has them.
//!
//! They come from its data (the monk's tasks and numbers) and from its
//! executable (which classes and units can be converted, and by what; see
//! `docs/aok-rules.md`). DE's data is left as it is until DE's own rules are
//! known: everything here does nothing for it.

use std::collections::BTreeMap;

use oar_core::Fixed;
use oar_data::{ConvertTarget, Converter, Healer, Op, SlotEffect, UnitType, slot};

use crate::dat::Dat;
use crate::dat::units::Unit;
use crate::map::units::fixed;

/// The task kinds of converting and healing.
const CONVERT_TASK: i16 = 104;
const HEAL_TASK: i16 = 105;

/// Effect types that change a player slot: set or add (6 multiplies).
const SET_SLOT: u8 = 1;

/// Units that can never be converted, by unit id: the Town Centre and its
/// parts, the Wonder, the Castle, the Monastery, the Farm and the Fish Trap.
const NEVER_UNITS: [usize; 11] = [109, 618, 619, 620, 621, 159, 276, 82, 104, 50, 199];
/// Classes that can never be converted: walls, gates and livestock.
const NEVER_CLASSES: [i16; 3] = [27, 39, 58];
/// Classes that need the technology for converting buildings: buildings and
/// towers, which have chants of their own; and siege weapons (with the two
/// scorpions, by unit id), which are converted like units.
const BUILDING_CLASSES: [i16; 3] = [3, 11, 52];
const SIEGE_CLASSES: [i16; 3] = [51, 54, 13];
const SIEGE_UNITS: [usize; 2] = [279, 542];
/// Monks (and monks carrying a relic): converted only with the technology
/// that allows converting monks.
const PRIEST_CLASSES: [i16; 2] = [18, 43];
/// Units and classes that are harder to convert: the scouts, and the ships.
// Stand-in, see U-MONK-4 in `docs/de-unknowns.md`: the executable also reads
// a byte of the master record that is not yet known.
const RESISTANT_UNITS: [usize; 2] = [448, 546];
const RESISTANT_CLASSES: [i16; 5] = [2, 20, 21, 22, 53];

/// The player slots that conversion and healing read.
pub const SLOTS: [u16; 18] = [
    85,
    46,
    78,
    32,
    slot::CONVERT_PRIEST,
    slot::CONVERT_BUILDING,
    slot::FAITH_RECHARGE,
    slot::CAN_CONVERT,
    slot::CONVERSION_RESISTANCE,
    slot::HEAL_RATE_MODIFIER,
    90,
    slot::CONVERT_MIN_ADJUST,
    slot::CONVERT_MAX_ADJUST,
    slot::CONVERT_RESIST_MIN_ADJUST,
    slot::CONVERT_RESIST_MAX_ADJUST,
    slot::CONVERT_BUILDING_MIN,
    slot::CONVERT_BUILDING_MAX,
    182,
];

/// Whether `dat` is The Age of Kings' data (the version of its file).
pub fn is_age_of_kings(dat: &Dat) -> bool {
    dat.version.starts_with("VER 5.")
}

/// What a unit is as a conversion target, and how hard it is to convert.
fn as_target(id: usize, class: i16) -> (ConvertTarget, Fixed) {
    let kind = if NEVER_UNITS.contains(&id) || NEVER_CLASSES.contains(&class) {
        ConvertTarget::Never
    } else if PRIEST_CLASSES.contains(&class) {
        ConvertTarget::Priest
    } else if BUILDING_CLASSES.contains(&class) {
        ConvertTarget::Building
    } else if SIEGE_CLASSES.contains(&class) || SIEGE_UNITS.contains(&id) {
        ConvertTarget::Siege
    } else {
        ConvertTarget::Unit
    };
    let resistance = if RESISTANT_UNITS.contains(&id) || RESISTANT_CLASSES.contains(&class) {
        Fixed::from_int(3)
    } else {
        Fixed::ZERO
    };
    (kind, resistance)
}

/// The monk's ability to convert: its task gives the shortest and longest
/// chant, and its attack numbers give the rest (accuracy is the chance, the
/// reload is the time between rolls, the range is how far it converts from).
fn converter_of(unit: &Unit) -> Option<Converter> {
    let task = unit
        .action
        .as_ref()?
        .commands
        .iter()
        .find(|c| c.kind == CONVERT_TASK)?;
    let combat = unit.combat.as_ref()?;
    Some(Converter {
        min_time: fixed(task.work_value1).max(Fixed::ZERO),
        max_time: fixed(task.work_value2).max(fixed(task.work_value1)),
        chance: u8::try_from(combat.tail.accuracy.clamp(0, 100)).unwrap_or(0),
        interval: fixed(combat.tail.attack_speed).max(Fixed::from_ratio(1, 10)),
        range: fixed(combat.tail.weapon_range_max).max(Fixed::ZERO),
    })
}

/// The monk's ability to heal: the task's value times the unit's work rate
/// is the hit points a second, and it heals from next to its target.
fn healer_of(unit: &Unit) -> Option<Healer> {
    let action = unit.action.as_ref()?;
    let task = action.commands.iter().find(|c| c.kind == HEAL_TASK)?;
    Some(Healer {
        rate: fixed(task.work_value1 * action.head.work_rate).max(Fixed::ZERO),
        range: Fixed::from_ratio(1, 10),
    })
}

/// Gives the converted units their conversion and healing rules.
pub fn apply(
    dat: &Dat,
    ids: &[usize],
    index: &BTreeMap<usize, usize>,
    types: &mut [UnitType],
    source: impl Fn(&Dat, usize) -> Option<&Unit>,
) {
    if !is_age_of_kings(dat) {
        return;
    }
    for &id in ids {
        let (Some(unit), Some(&at)) = (source(dat, id), index.get(&id)) else {
            continue;
        };
        let t = &mut types[at];
        (t.convert_target, t.conversion_resistance) = as_target(id, unit.object.head.unit_class);
        t.converter = converter_of(unit);
        t.healer = healer_of(unit);
        t.market = id == 84;
        t.relic = id == super::units::RELIC;
        t.target_category = target_category(id, unit.object.head.unit_class);
        t.gate = unit.building.is_some() && unit.object.head.unit_class == 39;
        // Units that always shoot several projectiles at once (the Chu Ko Nu
        // shoots 3). Buildings with more arrows for what they hold wait for
        // `U-COMBAT-18`.
        // A building that shoots more arrows for the units inside it: its
        // base count and its most (Castle 5 and 21, towers 1 and 5).
        if let (Some(a), Some(c)) = (&mut t.attack, unit.creatable.as_ref())
            && unit.building.is_some()
            && c.tail.projectile_max_count > 1
        {
            // The first of the count is the first projectile's: AoK
            // (`00534940`) lets it go unshot where a building has none, so
            // the Town Centre (1 and 11) shoots 0 empty and at most 10.
            let none = u8::from(
                unit.combat
                    .as_ref()
                    .is_some_and(|c| c.tail.projectile_id0 < 0),
            );
            a.volley = (c.tail.projectile_min_count.max(1.0) as u8).max(1) - none;
            a.max_volley = u8::try_from(c.tail.projectile_max_count).unwrap_or(1) - none;
        }
        if let (Some(a), Some(c)) = (&mut t.attack, unit.creatable.as_ref())
            && unit.building.is_none()
            // Archers and war ships; the siege weapons' counts (6, 8, 10) are
            // not several boulders (`U-COMBAT-18`).
            && matches!(unit.object.head.unit_class, 0 | 22)
            && c.tail.projectile_max_count > 1
            && c.tail.projectile_min_count >= 2.0
        {
            a.volley = u8::try_from(c.tail.projectile_max_count).unwrap_or(1);
        }
        // The villager repairs at the repairer variant's rate times its task's value.
        if id == super::VILLAGER
            && let Some(repairer) = source(dat, 156)
            && let Some(action) = repairer.action.as_ref()
        {
            let value = action
                .commands
                .iter()
                .find(|c| c.kind == 106)
                .map_or(1.0, |c| c.work_value1);
            t.repair_rate = fixed(action.head.work_rate * value);
        }
        // The Fish Trap holds the food of the civilisations' slot 88, not a farm's.
        if id == 199
            && let (Some(s), Some(&food)) = (
                t.supply.as_mut(),
                dat.civs.get(1).and_then(|c| c.resources.get(88)),
            )
            && food > 0.0
        {
            s.amount = food as u32;
        }
        // Livestock with the auto-convert task (107) joins whoever comes near.
        t.auto_convert = unit.object.head.unit_class == 58
            && dat
                .unit_tasks
                .get(id)
                .and_then(|t| t.as_ref())
                .is_some_and(|tasks| tasks.iter().any(|k| k.kind == 107));
        // Siege weapons with the unpack task (125) must unpack before they
        // shoot. The executable's unpack action (`0054c3d0`) counts the game's
        // time step times the unit's work rate up to its train time: the
        // trebuchet's 50 / 4.5, 11.1 seconds.
        let unpack_time = unit
            .creatable
            .as_ref()
            .zip(unit.action.as_ref())
            .and_then(|(c, a)| {
                let work = a.head.work_rate;
                let train = c.train_locations.first().map(|l| l.train_time)?;
                (work > 0.0 && train > 0).then(|| fixed(f32::from(train) / work))
            });
        if dat
            .unit_tasks
            .get(id)
            .and_then(|t| t.as_ref())
            .is_some_and(|tasks| tasks.iter().any(|k| k.kind == 125))
            && let (Some(a), Some(time)) = (&mut t.attack, unpack_time)
        {
            a.unpack = time;
        }
        let name = unit.object.tail.name.as_str();
        t.shore = name.starts_with("DOCK");
        t.naval = naval(dat, unit);
    }
    // Each unit's tasks, as the data lists them (AoK only: the right-click
    // follows them, see `Sim::task_for`). A unit with a task swap group also
    // has the tasks of the other units of its class and group, which it turns
    // into for the work (the villager's lumberjack, miner, builder...).
    let names: BTreeMap<usize, String> = index
        .iter()
        .map(|(&id, &at)| (id, types[at].name.clone()))
        .collect();
    let rules = |id: usize| -> Vec<oar_data::TaskRule> {
        dat.unit_tasks
            .get(id)
            .and_then(|t| t.as_ref())
            .into_iter()
            .flatten()
            .filter(|t| t.kind >= 0)
            .map(|t| oar_data::TaskRule {
                kind: u16::try_from(t.kind).unwrap_or(0),
                class: t.class_id,
                unit: usize::try_from(t.unit_id)
                    .ok()
                    .and_then(|u| names.get(&u).cloned()),
                default: t.is_default != 0,
                diplomacy: u8::try_from(t.owner_type.max(0)).unwrap_or(0),
                carry_check: t.carry_check != 0,
                combat: t.combat_level_flag != 0,
                group: false,
            })
            .collect()
    };
    let group_of = |id: usize| {
        source(dat, id).and_then(|u| {
            let g = u.action.as_ref()?.tail.task_group;
            (g > 0).then_some((u.object.head.unit_class, g))
        })
    };
    let all: Vec<usize> = (0..dat.civs.get(1).map_or(0, |c| c.units.len())).collect();
    for &id in ids {
        let Some(&at) = index.get(&id) else { continue };
        let mut tasks = rules(id);
        if let Some(group) = group_of(id) {
            for other in all
                .iter()
                .copied()
                .filter(|&o| o != id && group_of(o) == Some(group))
            {
                for mut rule in rules(other) {
                    rule.group = true;
                    if !tasks.contains(&rule) {
                        tasks.push(rule);
                    }
                }
            }
        }
        types[at].tasks = tasks;
        // How often it searches by itself: the wait of its searching tasks.
        let wait = dat
            .unit_tasks
            .get(id)
            .and_then(|t| t.as_ref())
            .into_iter()
            .flatten()
            .filter(|t| t.search_mode != 0 && t.search_time > 0.0)
            .map(|t| t.search_time)
            .fold(0.0f32, f32::max);
        types[at].search_wait = fixed(wait);
    }
    // Monks that lift relics and the relic carriers that deposit them.
    let name_of = |types: &[UnitType], id: usize| index.get(&id).map(|&at| types[at].name.clone());
    for &id in ids {
        let Some(&at) = index.get(&id) else { continue };
        let tasks: Vec<_> = dat
            .unit_tasks
            .get(id)
            .and_then(|t| t.as_ref())
            .into_iter()
            .flatten()
            .collect();
        if let Some(t) = tasks.iter().find(|t| t.kind == 132)
            && let (Some(target), Some(becomes)) = (
                usize::try_from(t.unit_id)
                    .ok()
                    .and_then(|r| name_of(types, r)),
                name_of(types, super::units::RELIC_MONK),
            )
        {
            types[at].lifts = Some(oar_data::RelicHandling { target, becomes });
        }
        if let Some(t) = tasks.iter().find(|t| t.kind == 136)
            && id == super::units::RELIC_MONK
            && let (Some(target), Some(becomes)) = (
                usize::try_from(t.unit_id)
                    .ok()
                    .and_then(|r| name_of(types, r)),
                name_of(types, 125),
            )
        {
            types[at].deposits = Some(oar_data::RelicHandling { target, becomes });
        }
    }
    // Trade carts and cogs: the work value of their trade task names what
    // they trade between.
    for &id in ids {
        let (Some(unit), Some(&at)) = (source(dat, id), index.get(&id)) else {
            continue;
        };
        let Some(between) = dat
            .unit_tasks
            .get(id)
            .and_then(|t| t.as_ref())
            .into_iter()
            .flatten()
            .find(|t| t.kind == 111)
            .and_then(|t| usize::try_from(t.unit_id).ok())
            .and_then(|b| index.get(&b))
            .map(|&b| types[b].name.clone())
        else {
            continue;
        };
        let rate = unit.action.as_ref().map_or(0.0, |a| a.head.work_rate);
        types[at].trader = Some(oar_data::Trader {
            between,
            rate: fixed(rate),
            divisor: Fixed::ONE,
        });
    }
}

/// A civilisation's start values of the slots conversion reads.
pub fn civ_slots(dat: &Dat, values: &[f32]) -> BTreeMap<u16, Fixed> {
    if !is_age_of_kings(dat) {
        return BTreeMap::new();
    }
    SLOTS
        .iter()
        .filter_map(|&s| Some((s, fixed(*values.get(usize::from(s))?))))
        .collect()
}

/// What effect bundle `bundle` does to the slots conversion reads.
pub fn slot_effects(dat: &Dat, bundle: i16) -> Vec<SlotEffect> {
    if !is_age_of_kings(dat) {
        return Vec::new();
    }
    usize::try_from(bundle)
        .ok()
        .and_then(|b| dat.effect_bundles.get(b))
        .into_iter()
        .flat_map(|b| &b.effects)
        .filter(|e| e.type_id == SET_SLOT)
        .filter_map(|e| {
            let s = u16::try_from(e.attr_a).ok().filter(|s| SLOTS.contains(s))?;
            Some(SlotEffect {
                slot: s,
                op: if e.attr_b == 1 { Op::Add } else { Op::Set },
                value: fixed(e.attr_d),
            })
        })
        .collect()
}

/// AoK's target category of a unit (`00411c30`), by its class and id.
fn target_category(id: usize, class: i16) -> i8 {
    match class {
        0 | 0x17 | 0x1a | 0x24 | 0x2c => {
            if id == 6 || id == 7 {
                4
            } else {
                3
            }
        }
        2 | 0x15 => 11,
        3 | 0x1b | 0x27 | 0x31 | 0x33 | 0x34 | 0x36 => 0,
        4 | 0x13 | 0x3a | 0x3b => 7,
        6 | 0xc | 0x18 | 0x23 | 0x2d | 0x2f | 0x32 | 0x38 | 0x39 => 1,
        0xd | 0x37 => {
            if matches!(id, 35 | 422 | 548) {
                5
            } else {
                6
            }
        }
        0x11 | 0x12 | 0x2b => 8,
        0x14 => 10,
        0x16 | 0x35 => 9,
        0x1c | 0x2e => 2,
        _ => -1,
    }
}

/// Whether a unit sails: its terrain restriction keeps it off the first terrain
/// (grass) and lets it onto some other.
fn naval(dat: &Dat, unit: &Unit) -> bool {
    usize::try_from(unit.object.head.terrain_restriction)
        .ok()
        .and_then(|r| dat.terrain_restrictions.get(r))
        .is_some_and(|r| {
            r.accessible.first().is_some_and(|&a| a <= 0.0) && r.accessible.iter().any(|&a| a > 0.0)
        })
}

/// The technologies that have no research building and change a slot that
/// conversion reads, such as the "Conversion enabler" that every player gets
/// with the Dark Age. The game researches them by itself once what they need
/// is there, so they come as automatic steps.
pub fn slot_steps(dat: &Dat, have: &[usize]) -> Vec<usize> {
    if !is_age_of_kings(dat) {
        return Vec::new();
    }
    dat.techs
        .iter()
        .enumerate()
        .filter(|(id, t)| {
            !have.contains(id)
                && t.location.research_location_id < 0
                && t.head.required_techs.iter().any(|&r| r >= 0)
                && !slot_effects(dat, t.head.tech_effect_id).is_empty()
        })
        .map(|(id, _)| id)
        .collect()
}

/// What bundle `bundle` adds to the price of technologies (effect type 101
/// that adds an amount; those with no amount only take a technology away,
/// which the tech tree already does).
pub fn tech_costs(
    dat: &Dat,
    bundle: i16,
    techs: &super::techs::Techs,
) -> Vec<oar_data::TechCostChange> {
    if !is_age_of_kings(dat) {
        return Vec::new();
    }
    let mut out: Vec<oar_data::TechCostChange> = Vec::new();
    for e in usize::try_from(bundle)
        .ok()
        .and_then(|b| dat.effect_bundles.get(b))
        .into_iter()
        .flat_map(|b| &b.effects)
        .filter(|e| e.type_id == 101 && e.attr_c == 1 && e.attr_d != 0.0)
    {
        let Some(name) = usize::try_from(e.attr_a)
            .ok()
            .and_then(|t| techs.names.get(&t))
        else {
            continue;
        };
        let Some(kind) = super::units::resource(e.attr_b) else {
            continue;
        };
        let at = match out.iter().position(|c| &c.tech == name) {
            Some(at) => at,
            None => {
                out.push(oar_data::TechCostChange {
                    tech: name.clone(),
                    change: [0; 4],
                });
                out.len() - 1
            }
        };
        let change = &mut out[at].change;
        change[kind.index()] += e.attr_d as i32;
    }
    out
}

/// Whether an effect of type 1 changes a slot that conversion reads, so
/// that the converter does not report it as left out.
pub fn is_known_slot_effect(dat: &Dat, type_id: u8, slot: i16) -> bool {
    is_age_of_kings(dat)
        && type_id == SET_SLOT
        && u16::try_from(slot).is_ok_and(|s| SLOTS.contains(&s))
}

#[cfg(test)]
mod tests {
    use oar_core::Fixed;
    use oar_data::ConvertTarget;

    use super::as_target;

    #[test]
    fn what_a_unit_is_as_a_target_follows_its_class_and_id() {
        assert_eq!(as_target(109, 3).0, ConvertTarget::Never, "the Town Centre");
        assert_eq!(as_target(1, 27).0, ConvertTarget::Never, "a wall");
        assert_eq!(as_target(1, 58).0, ConvertTarget::Never, "livestock");
        assert_eq!(as_target(125, 18).0, ConvertTarget::Priest, "a monk");
        assert_eq!(as_target(70, 3).0, ConvertTarget::Building, "a house");
        assert_eq!(as_target(35, 13).0, ConvertTarget::Siege, "a ram is siege");
        assert_eq!(as_target(4, 0).0, ConvertTarget::Unit, "an archer");
        assert_eq!(
            as_target(11, 36).0,
            ConvertTarget::Unit,
            "mounted archers are units: class 36, not the hexadecimal 0x36 of trebuchets"
        );
    }

    #[test]
    fn scouts_and_ships_resist_conversion() {
        assert_eq!(as_target(448, 47).1, Fixed::from_int(3), "a scout");
        assert_eq!(as_target(21, 22).1, Fixed::from_int(3), "a war ship");
        assert_eq!(as_target(4, 0).1, Fixed::ZERO, "an archer");
    }
}
