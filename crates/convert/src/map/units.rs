//! Which units are converted, and their fields.

use std::collections::BTreeMap;

use oar_core::Fixed;
use oar_data::{
    Animal, ArmorClassId, Attack, Carcass, Cost, Debris, GatherRate, Gatherer, Hit, Muzzle,
    Projectile, ResourceKind, Supply, Trail, TrainTime, UnitType,
};

use crate::dat::Dat;
use crate::dat::units::{CombatPart, HitType, Unit};
use crate::map::armor::class_name;
use crate::map::{Report, VILLAGER};
use crate::shared::SharedBuildings;
use crate::strings::Names;

/// The villager variants whose work rates and drop sites are the villager's
/// for each resource.
pub const GATHERERS: [(usize, ResourceKind); 4] = [
    (120, ResourceKind::Food),
    (123, ResourceKind::Wood),
    (579, ResourceKind::Gold),
    (124, ResourceKind::Stone),
];

/// The villager variant that farms.
const FARMER: usize = 259;

/// The relic, and the monk that carries one.
pub const RELIC: usize = 285;
pub const RELIC_MONK: usize = 286;

/// The villager variant buildings name as their train location.
pub const BUILDER: usize = 118;

/// Gaia unit classes that hold resources: berry bushes, stone mines, prey,
/// predators (the boar),
/// trees, gold mines and herdables.
const RESOURCE_CLASSES: [i16; 9] = [5, 7, 8, 9, 10, 15, 32, 33, 58];

/// AoK's fish food: the resource a fishing ship takes from fish.
const FISH_FOOD: i16 = 17;

/// The resource a unit's storage of `kind` holds, fish food counting as food.
fn stored(kind: i16) -> Option<ResourceKind> {
    if kind == FISH_FOOD {
        Some(ResourceKind::Food)
    } else {
        resource(kind)
    }
}

/// The farm class, whose food DE sets at game start through a resource the
/// schema has no place for.
const FARM_CLASS: i16 = 49;

/// The class of trees, which leave a stump when they are felled.
const TREE_CLASS: i16 = 15;

/// Huntable animals: prey that flees (deer, gazelle...) and boars that fight back.
const PREY_CLASS: i16 = 9;
const BOAR_CLASS: i16 = 10;

/// Livestock: sheep, pigs, geese, llamas and cows. They stand still when hit.
const LIVESTOCK_CLASS: i16 = 58;

/// The villager variants that herd livestock and that fish from the shore.
const SHEPHERD: usize = 592;
const FISHERMAN: usize = 56;

/// The work rate of variant `id`, if it has one above 0.
fn work_rate(dat: &Dat, id: usize) -> Option<Fixed> {
    source(dat, id)
        .and_then(|u| u.action.as_ref())
        .map(|a| fixed(a.head.work_rate))
        .filter(|&r| r > Fixed::ZERO)
}

/// The villager that hunts: DE swaps a hunting villager into this unit, which
/// shoots from range and gathers meat at its own rate.
const HUNTER: usize = 122;

/// The resource that counts down how long a stump or a carcass lasts: its
/// amount is the time, and `resource_decay` how much of it goes each second.
const DECAY_TIME: i16 = 12;

/// A farm's food in DE.
const FARM_FOOD: u32 = 175;

/// Resource storage kinds for population taken and provided.
const POP_COST: i16 = 11;
const POP_SPACE: i16 = 4;

const CLAMPED: &str = "values out of range, clamped";

/// The converted unit types, and the name given to each source unit id.
pub struct Units {
    pub types: Vec<UnitType>,
    pub names: BTreeMap<usize, String>,
    /// The unit class of each converted unit id.
    pub classes: BTreeMap<usize, i16>,
    /// For each converted building of a family (a building and its age and
    /// rotation variants), the id that stands for the family: its head unit.
    pub families: BTreeMap<usize, usize>,
}

/// The converted ids that belong with `id`: its whole family, `id` itself
/// included. Buildings with the same head unit are one logical building in
/// the data: the Town Centre you build (621) and the one a game starts with
/// (109) name 621 as their head, and train and research the same things.
pub fn family_of(families: &BTreeMap<usize, usize>, id: usize) -> Vec<usize> {
    let root = families.get(&id).copied().unwrap_or(id);
    let mut all: Vec<usize> = families
        .iter()
        .filter(|&(_, &head)| head == root)
        .map(|(&member, _)| member)
        .collect();
    all.push(root);
    all.sort_unstable();
    all.dedup();
    all
}

/// The head unit of each converted building that has one, which is itself converted.
fn families(dat: &Dat, ids: &[usize]) -> BTreeMap<usize, usize> {
    ids.iter()
        .filter_map(|&id| {
            let head = usize::try_from(source(dat, id)?.building.as_ref()?.head_unit_id).ok()?;
            (head != id && ids.contains(&head)).then_some((id, head))
        })
        .collect()
}

/// Gives every building of a family the units the whole family trains.
fn share_training(
    families: &BTreeMap<usize, usize>,
    index: &BTreeMap<usize, usize>,
    types: &mut [UnitType],
) {
    for &id in families.keys() {
        let members: Vec<usize> = family_of(families, id)
            .into_iter()
            .filter(|m| index.contains_key(m))
            .collect();
        let mut all: Vec<String> = Vec::new();
        for m in &members {
            for unit in &types[index[m]].trains {
                if !all.contains(unit) {
                    all.push(unit.clone());
                }
            }
        }
        for m in &members {
            let trains = &mut types[index[m]].trains;
            for unit in &all {
                if !trains.contains(unit) {
                    trains.push(unit.clone());
                }
            }
        }
    }
}

/// A `.dat` float as a fixed-point number, to 1/65536; NaN becomes zero.
pub fn fixed(v: f32) -> Fixed {
    if v.is_nan() {
        return Fixed::ZERO;
    }
    // The cast saturates at the i64 range.
    Fixed::from_raw((f64::from(v) * 65536.0).round() as i64)
}

/// AoE2's resource numbers: 0 food, 1 wood, 2 stone, 3 gold.
pub(crate) fn resource(kind: i16) -> Option<ResourceKind> {
    match kind {
        0 => Some(ResourceKind::Food),
        1 => Some(ResourceKind::Wood),
        2 => Some(ResourceKind::Stone),
        3 => Some(ResourceKind::Gold),
        _ => None,
    }
}

/// The copy of unit `id` to convert: civilisation 1's, else the first
/// civilisation's that has it.
pub(crate) fn source(dat: &Dat, id: usize) -> Option<&Unit> {
    fn has(c: &crate::dat::units::Civ, id: usize) -> Option<&Unit> {
        c.units.get(id).and_then(Option::as_ref)
    }
    dat.civs
        .get(1)
        .and_then(|c| has(c, id))
        .or_else(|| dat.civs.iter().find_map(|c| has(c, id)))
}

/// The ids to convert: tech tree units and buildings, the villager, and gaia resources.
fn selected(dat: &Dat) -> Vec<usize> {
    let tree = &dat.tech_tree;
    let mut ids: Vec<usize> = tree
        .units
        .iter()
        .map(|u| u.id)
        .chain(tree.buildings.iter().map(|b| b.id))
        .filter_map(|id| usize::try_from(id).ok())
        .chain([VILLAGER, RELIC, RELIC_MONK])
        .filter(|&id| source(dat, id).is_some())
        .collect();
    if let Some(gaia) = dat.civs.first() {
        ids.extend(gaia.units.iter().enumerate().filter_map(|(id, u)| {
            let u = u.as_ref()?;
            let holds = u
                .object
                .head
                .resource_storage
                .iter()
                .any(|s| stored(s.kind).is_some() && s.amount > 0.0);
            (RESOURCE_CLASSES.contains(&u.object.head.unit_class) && holds).then_some(id)
        }));
    }
    // What felled trees leave, so that it can be drawn and counted down.
    let stumps: Vec<usize> = ids
        .iter()
        .filter_map(|&id| leftover_of(dat, id))
        .filter(|&id| source(dat, id).is_some())
        .collect();
    ids.extend(stumps);
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The unit a tree, an animal or a farm leaves when it is used up: its dead
/// unit (a stump, a carcass, a dead farm).
fn leftover_of(dat: &Dat, id: usize) -> Option<usize> {
    let head = &source(dat, id)?.object.head;
    [
        TREE_CLASS,
        PREY_CLASS,
        BOAR_CLASS,
        LIVESTOCK_CLASS,
        FARM_CLASS,
    ]
    .contains(&head.unit_class)
    .then(|| usize::try_from(head.dead_unit_id).ok())
    .flatten()
}

/// Converts the selected units.
pub fn convert_units(dat: &Dat, names: &mut Names<'_>, report: &mut Report) -> Units {
    convert_units_with(dat, &SharedBuildings::default(), names, report)
}

/// Like [`convert_units`], with DE's pairs of units that share two buildings.
pub fn convert_units_with(
    dat: &Dat,
    shared: &SharedBuildings,
    names: &mut Names<'_>,
    report: &mut Report,
) -> Units {
    let ids = selected(dat);
    let mut name_of = BTreeMap::new();
    for &id in &ids {
        let unit = source(dat, id).expect("selected units exist");
        name_of.insert(
            id,
            names.name(
                unit.object.head.language_dll_name,
                &unit.object.tail.name,
                id,
            ),
        );
    }
    let mut types: Vec<UnitType> = ids
        .iter()
        .map(|&id| {
            unit_type(
                source(dat, id).expect("selected units exist"),
                name_of[&id].clone(),
                dat,
                report,
            )
        })
        .collect();
    let index: BTreeMap<usize, usize> = ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();

    // Trees leave a stump and animals a carcass, which holds the food the
    // animal held. The carcass type has the most of those that share it, and
    // each animal says its own.
    // The food rots while the carcass lies, at the animal's own rate (AoK's
    // `resource_decay`, `00529640`), until none is left; the carcass stays
    // that long rather than its own lifetime.
    let mut carcass_food: BTreeMap<usize, u32> = BTreeMap::new();
    let mut carcass: BTreeMap<usize, Carcass> = BTreeMap::new();
    let mut leftovers = Vec::new();
    let mut stumps = Vec::new();
    for (t, &id) in types.iter_mut().zip(&ids) {
        if let Some(&left) = leftover_of(dat, id).and_then(|s| index.get(&s)) {
            t.leaves = Some(name_of[&ids[left]].clone());
            leftovers.push(left);
            // A felled tree's stump stays forever (the user's decision,
            // U-FELLED-TREE-1); AoK's stump decays.
            if source(dat, id).is_some_and(|u| u.object.head.unit_class == TREE_CLASS) {
                stumps.push(left);
            }
            if let Some(animal) = t.animal {
                let head = source(dat, id).map(|u| &u.object.head);
                let food = head
                    .and_then(|h| h.resource_storage.iter().find(|s| s.kind == 0))
                    .map_or(0, |s| amount(s.amount));
                t.carcass_food = Some(food).filter(|&f| f > 0);
                let best = carcass_food.entry(left).or_insert(0);
                *best = (*best).max(food);
                let rot = head.map_or(Fixed::ZERO, |h| fixed(h.resource_decay).max(Fixed::ZERO));
                if rot > Fixed::ZERO {
                    carcass.entry(left).or_insert(Carcass {
                        rot,
                        herded: animal == Animal::Stands,
                    });
                }
            }
        }
    }
    for (left, food) in carcass_food {
        if food > 0 {
            types[left].supply = Some(Supply {
                kind: ResourceKind::Food,
                amount: food,
            });
        }
    }
    for left in stumps {
        types[left].lifetime = None;
    }
    for (left, c) in carcass {
        types[left].carcass = Some(c);
        types[left].lifetime = None;
    }
    // What is left is not fought: a dead farm lists no armour, and its
    // default armour does not apply.
    for left in leftovers {
        if types[left].armor.is_empty() {
            types[left].default_armor = 0;
        }
    }

    // Gathering and drop sites come from the villager's per-task variants.
    if let Some(&v) = index.get(&VILLAGER) {
        let villager = source(dat, VILLAGER).expect("selected units exist");
        let mut rates = Vec::new();
        for (variant, kind) in GATHERERS {
            let Some(action) = source(dat, variant).and_then(|u| u.action.as_ref()) else {
                continue;
            };
            if action.head.work_rate > 0.0 {
                rates.push(GatherRate {
                    kind,
                    rate: fixed(action.head.work_rate),
                });
            }
            for &site in &action.drop_sites {
                if let Some(&b) = usize::try_from(site).ok().and_then(|s| index.get(&s))
                    && !types[b].dropsite.contains(&kind)
                {
                    types[b].dropsite.push(kind);
                }
            }
        }
        let capacity = u32::try_from(villager.object.head.resource_capacity).unwrap_or(0);
        if !rates.is_empty() && capacity > 0 {
            let hunter = source(dat, HUNTER);
            types[v].gatherer = Some(Gatherer {
                capacity,
                rates,
                hunt: hunter
                    .and_then(|u| u.combat.as_ref())
                    .and_then(|c| convert_attack(c, dat, report)),
                hunt_rate: hunter
                    .and_then(|u| u.action.as_ref())
                    .map(|a| fixed(a.head.work_rate))
                    .filter(|&r| r > Fixed::ZERO),
                // Each variant carries as much as its own data says (the
                // gather action reads the variant's capacity, `00404850`).
                hunt_capacity: hunter
                    .and_then(|u| u32::try_from(u.object.head.resource_capacity).ok())
                    .filter(|&c| c > 0 && c != capacity),
                herd_rate: work_rate(dat, SHEPHERD),
                fish_rate: work_rate(dat, FISHERMAN),
                farm_rate: source(dat, FARMER)
                    .and_then(|u| u.action.as_ref())
                    .map(|a| fixed(a.head.work_rate))
                    .filter(|&r| r > Fixed::ZERO),
                farm_capacity: source(dat, FARMER)
                    .and_then(|u| u32::try_from(u.object.head.resource_capacity).ok())
                    .filter(|&c| c > 0 && c != capacity),
                class_rates: Vec::new(),
            });
        }
    }
    // Fishing ships take food from fish and bring it to docks.
    for &id in &ids {
        let (Some(unit), Some(&at)) = (source(dat, id), index.get(&id)) else {
            continue;
        };
        let Some(action) = unit.action.as_ref() else {
            continue;
        };
        let fishing: Vec<_> = dat
            .unit_tasks
            .get(id)
            .and_then(|t| t.as_ref())
            .into_iter()
            .flatten()
            .filter(|t| t.kind == 5 && t.resource_in == i16::from(FISH_FOOD as i8))
            .collect();
        let Some(task) = fishing.first() else {
            continue;
        };
        // Each target has the task's own value times the ship's work rate:
        // 1.75 for deep fish, 1 for shore fish, 0.75 for the fish trap.
        let mut class_rates: Vec<(i16, Fixed)> = Vec::new();
        for t in &fishing {
            let class = if t.class_id >= 0 {
                Some(t.class_id)
            } else {
                usize::try_from(t.unit_id)
                    .ok()
                    .and_then(|u| source(dat, u))
                    .map(|u| u.object.head.unit_class)
            };
            if let Some(class) = class
                && !class_rates.iter().any(|(c, _)| *c == class)
            {
                class_rates.push((class, fixed(action.head.work_rate * t.work_value1)));
            }
        }
        let capacity = u32::try_from(unit.object.head.resource_capacity).unwrap_or(0);
        let rate = fixed(action.head.work_rate * task.work_value1);
        if capacity > 0 && rate > Fixed::ZERO {
            types[at].gatherer = Some(Gatherer {
                capacity,
                rates: vec![GatherRate {
                    kind: ResourceKind::Food,
                    rate,
                }],
                hunt: None,
                hunt_rate: None,
                farm_rate: None,
                hunt_capacity: None,
                herd_rate: None,
                fish_rate: None,
                farm_capacity: None,
                class_rates,
            });
            for &site in &action.drop_sites {
                if let Some(&b) = usize::try_from(site).ok().and_then(|s| index.get(&s))
                    && !types[b].dropsite.contains(&ResourceKind::Food)
                {
                    types[b].dropsite.push(ResourceKind::Food);
                }
            }
        }
    }
    // The villager's task names one Town Centre (109) as drop site; the one
    // you build (621) is the same building by head unit, so it takes the same.
    let family_heads = families(dat, &ids);
    for &id in family_heads.keys() {
        let members: Vec<usize> = family_of(&family_heads, id)
            .into_iter()
            .filter(|m| index.contains_key(m))
            .collect();
        let mut all: Vec<ResourceKind> = Vec::new();
        for m in &members {
            for &k in &types[index[m]].dropsite {
                if !all.contains(&k) {
                    all.push(k);
                }
            }
        }
        for m in &members {
            for &k in &all {
                if !types[index[m]].dropsite.contains(&k) {
                    types[index[m]].dropsite.push(k);
                }
            }
        }
    }
    for t in &mut types {
        t.dropsite.sort();
    }

    // Training and building, from train locations: DE lists every building
    // that trains a unit, each with its own time.
    for &id in &ids {
        let Some(c) = source(dat, id).and_then(|u| u.creatable.as_ref()) else {
            continue;
        };
        let name = name_of[&id].clone();
        let Some(&me) = index.get(&id) else {
            continue;
        };
        // A building that DE's pairs give to the other unit of a pair is not
        // this unit's; the first location kept gives its train time.
        let kept: Vec<(usize, i16)> = c
            .locations()
            .filter_map(|l| Some((usize::try_from(l.building_id).ok()?, l.train_time)))
            .filter(|&(b, _)| !shared.belongs_to_other(id, b))
            .collect();
        let Some(&(_, first_time)) = kept.first() else {
            continue;
        };
        if let Some(l) = c.first_location() {
            types[me].train_button = u8::try_from(l.button_id).unwrap_or(0);
        }
        if Some(first_time) != c.first_location().map(|l| l.train_time) {
            types[me].create_time = Some(at_least(
                Fixed::from_int(i32::from(first_time)),
                Fixed::ONE,
                report,
            ));
        }
        for (location, train_time) in kept {
            if location == BUILDER || location == VILLAGER {
                if let Some(&v) = index.get(&VILLAGER)
                    && !types[v].builds.contains(&name)
                {
                    types[v].builds.push(name.clone());
                }
            } else if let Some(&b) = index.get(&location) {
                if types[b].trains.contains(&name) {
                    continue;
                }
                types[b].trains.push(name.clone());
                if train_time != first_time {
                    let time = at_least(Fixed::from_int(i32::from(train_time)), Fixed::ONE, report);
                    let building = types[b].name.clone();
                    types[me].train_times.push(TrainTime { building, time });
                }
            }
        }
    }
    let families = families(dat, &ids);
    share_training(&families, &index, &mut types);
    garrisons(dat, &ids, &name_of, &index, &mut types);
    // A packed siege weapon (the task to unpack, 125) shoots with the attack
    // of the unit it unpacks into (the trebuchet's): it waits its unpack time
    // after it stops, set below.
    for &id in &ids {
        let (Some(unit), Some(&at)) = (source(dat, id), index.get(&id)) else {
            continue;
        };
        let unpacks = dat
            .unit_tasks
            .get(id)
            .and_then(|t| t.as_ref())
            .is_some_and(|tasks| tasks.iter().any(|k| k.kind == 125));
        let into = unit
            .building
            .as_ref()
            .and_then(|b| usize::try_from(b.transform_unit_id).ok())
            .and_then(|t| source(dat, t));
        if unpacks
            && types[at].attack.is_none()
            && let Some(combat) = into.and_then(|u| u.combat.as_ref())
        {
            types[at].attack = convert_attack(combat, dat, report);
        }
    }
    // The extra projectiles of a volley hit with their own projectile unit's
    // attack (the Chu Ko Nu's bolts 3, the keep's arrows a tower lets go).
    for &id in &ids {
        let (Some(unit), Some(&at)) = (source(dat, id), index.get(&id)) else {
            continue;
        };
        let second = unit
            .creatable
            .as_ref()
            .and_then(|c| usize::try_from(c.tail.projectile_id1).ok())
            .and_then(|p| source(dat, p))
            .and_then(|p| p.combat.as_ref());
        if let Some(p) = types[at]
            .attack
            .as_mut()
            .and_then(|a| a.projectile.as_mut())
        {
            p.muzzle = with_spread(p.muzzle, unit);
        }
        // A siege weapon's further projectiles with no attack are stones that
        // only fly: class 0 and 22 are archers and war ships, whose volleys
        // hurt.
        if unit.building.is_none()
            && !matches!(unit.object.head.unit_class, 0 | 22)
            && second.is_some_and(|c| c.attacks.is_empty())
            && let Some(c) = &unit.creatable
            && c.tail.projectile_min_count >= 2.0
            && let Ok(id) = usize::try_from(c.tail.projectile_id1)
            && let Some(stone) = projectile_unit(id, dat, report)
            && let Some(sprite) = stone.sprite
            && let Some(p) = types[at]
                .attack
                .as_mut()
                .and_then(|a| a.projectile.as_mut())
        {
            // The first of the count is the stone that hurts.
            p.debris = Some(Debris {
                count: (c.tail.projectile_min_count as u8).saturating_sub(1),
                sprite,
                trail: stone.trail,
            });
        }
        if let (Some(c), Some(attack)) = (second, types[at].attack.as_mut()) {
            attack.secondary = Some(hits(&c.attacks, report));
        }
        // The Town Center has no first projectile; its arrows are the second
        // one's (unit 54), so it shoots them like a tower does.
        let arrow = unit
            .creatable
            .as_ref()
            .and_then(|c| usize::try_from(c.tail.projectile_id1).ok());
        if let (Some(arrow), Some(attack)) = (arrow, types[at].attack.as_mut())
            && attack.projectile.is_none()
            && unit.building.is_some()
            && unit
                .combat
                .as_ref()
                .is_some_and(|c| c.tail.projectile_id0 < 0)
            && attack.range > Fixed::ONE
            && let Some(p) = projectile_unit(arrow, dat, report)
        {
            attack.projectile = Some(Projectile {
                muzzle: Muzzle {
                    spread_first: true,
                    ..with_spread(
                        unit.combat.as_ref().map(muzzle_offset).unwrap_or_default(),
                        unit,
                    )
                },
                ..p
            });
            attack.ranged = true;
        }
    }
    // A building placed as one unit and standing as another: the Town Center
    // villagers build (621) is the stack unit 109.
    for &id in &ids {
        let (Some(unit), Some(&at)) = (source(dat, id), index.get(&id)) else {
            continue;
        };
        types[at].becomes = unit
            .building
            .as_ref()
            .and_then(|b| usize::try_from(b.stack_unit_id).ok())
            .and_then(|to| name_of.get(&to).cloned());
    }
    crate::map::monks::apply(dat, &ids, &index, &mut types, source);
    let classes = ids
        .iter()
        .map(|&id| {
            (
                id,
                source(dat, id)
                    .expect("selected units exist")
                    .object
                    .head
                    .unit_class,
            )
        })
        .collect();
    Units {
        types,
        names: name_of,
        classes,
        families,
    }
}

/// Whether a building of `garrison_type` lets in units of `class`, as AoK
/// checks it (`00537330`): bit 1 is for villagers, 2 for infantry and foot
/// archers, 4 for cavalry and 8 for monks; siege weapons never go in.
fn may_garrison(garrison_type: i8, class: i16) -> bool {
    let bit = match class {
        0 | 6 | 44 | 45 | 46 | 50 | 56 => 2,
        4 | 19 => 1,
        12 | 36 | 47 | 57 => 4,
        18 | 42 | 43 => 8,
        _ => return false,
    };
    garrison_type & bit != 0
}

/// What a building holds, from the `.dat` as DE's data lays it out: a
/// building with room and a garrison type holds the trainable units that have
/// a garrison task naming its class (or itself) and whose kind its garrison
/// Buildings with room and a garrison type hold the trainable units that have
/// a garrison task for them (see [`may_garrison`]). Buildings with a garrison
/// type of 0 hold nothing.
fn garrisons(
    dat: &Dat,
    ids: &[usize],
    name_of: &BTreeMap<usize, String>,
    index: &BTreeMap<usize, usize>,
    types: &mut [UnitType],
) {
    /// Garrison task of the unit's task list.
    const GARRISON_TASK: i16 = 3;
    /// DE's class of towers, which a task for buildings also covers.
    const TOWER_CLASS: i16 = 52;
    const BUILDING_CLASS: i16 = 3;
    for &building in ids {
        let Some(b) = source(dat, building) else {
            continue;
        };
        // A building holds what its garrison type says; a ship (no building
        // part) holds as many as its capacity.
        let part = b.building.as_ref();
        let capacity = b.object.head.garrison_capacity;
        if capacity <= 0 || part.is_some_and(|p| p.garrison_type <= 0) {
            continue;
        }
        if part.is_none() && b.object.head.unit_class != 20 {
            continue;
        }
        let class = b.object.head.unit_class;
        let mut accepts = Vec::new();
        for &unit in ids {
            if source(dat, unit).is_none_or(|u| u.creatable.is_none()) {
                continue;
            }
            let enters = dat
                .unit_tasks
                .get(unit)
                .and_then(Option::as_ref)
                .is_some_and(|tasks| {
                    tasks.iter().any(|t| {
                        t.kind == GARRISON_TASK
                            && (t.class_id == class
                                || (t.class_id == BUILDING_CLASS && class == TOWER_CLASS)
                                || usize::try_from(t.unit_id).is_ok_and(|u| u == building))
                    })
                });
            // A ship takes whatever has the task; a building what its
            // garrison type says too.
            let fits = part.is_none_or(|p| {
                source(dat, unit)
                    .is_some_and(|u| may_garrison(p.garrison_type, u.object.head.unit_class))
            });
            if enters && fits {
                accepts.push(name_of[&unit].clone());
            }
        }
        accepts.sort();
        if let Some(&i) = index.get(&building) {
            types[i].garrison = Some(oar_data::Garrison {
                capacity: u8::try_from(capacity).unwrap_or(u8::MAX),
                accepts,
                heal: part.map_or(Fixed::ZERO, |p| {
                    fixed(p.garrison_heal_rate).max(Fixed::ZERO)
                }),
                accepts_ids: Vec::new(),
            });
        }
    }
}

/// The value of `v`, at least `min`; a clamp is counted.
fn at_least(v: Fixed, min: Fixed, report: &mut Report) -> Fixed {
    if v < min {
        report.note(CLAMPED);
        min
    } else {
        v
    }
}

/// The nearest whole number.
fn round(v: Fixed) -> i64 {
    (v.raw() + (1 << (Fixed::FRAC_BITS - 1))) >> Fixed::FRAC_BITS
}

fn amount(v: f32) -> u32 {
    if v.is_nan() || v <= 0.0 {
        0
    } else {
        v.round().min(u32::MAX as f32) as u32
    }
}

/// The hits of `.dat` records, in file order, named by DE's class table. A
/// class listed more than once keeps its largest amount, at its first place.
fn hits(records: &[HitType], report: &mut Report) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    let mut merged = false;
    for r in records {
        let Ok(class) = u16::try_from(r.class) else {
            report.note("attack and armour values of a negative class left out");
            continue;
        };
        let class = class_name(class);
        let amount = i32::from(r.amount);
        if let Some(h) = out.iter_mut().find(|h| h.class == class) {
            h.amount = h.amount.max(amount);
            merged = true;
        } else {
            out.push(Hit {
                class,
                amount,
                class_id: ArmorClassId::default(),
            });
        }
    }
    if merged {
        report.note("repeated attack class: kept the largest (unconfirmed in DE)");
    }
    out
}

fn unit_type(unit: &Unit, name: String, dat: &Dat, report: &mut Report) -> UnitType {
    let head = &unit.object.head;
    let hp = if head.hit_points < 1 {
        report.note(CLAMPED);
        1
    } else {
        head.hit_points.unsigned_abs().into()
    };
    let radius = fixed(head.radius_x);
    let radius = if radius > Fixed::ZERO {
        radius
    } else {
        report.note(CLAMPED);
        Fixed::from_ratio(1, 2)
    };
    let mut cost = Cost::default();
    let mut create_time = None;
    if let Some(c) = &unit.creatable {
        // The paid flag is not used: DE charges the town centre's stone with it unset.
        for r in &c.head.resource_cost {
            let amount = u32::try_from(r.amount).unwrap_or(0);
            if amount == 0 {
                continue;
            }
            match resource(r.kind) {
                Some(ResourceKind::Food) => cost.food = amount,
                Some(ResourceKind::Wood) => cost.wood = amount,
                Some(ResourceKind::Gold) => cost.gold = amount,
                Some(ResourceKind::Stone) => cost.stone = amount,
                None => {}
            }
        }
        // The first location in use gives the train time; others with their
        // own time become `train_times` (see `training`).
        let time = c
            .first_location()
            .or(c.train_locations.first())
            .map_or(0, |l| l.train_time);
        create_time = Some(at_least(
            Fixed::from_int(i32::from(time)),
            Fixed::ONE,
            report,
        ));
    }
    let storage = |kind: i16| {
        head.resource_storage
            .iter()
            .find(|s| s.kind == kind)
            .map(|s| amount(s.amount))
    };
    let supply = head
        .resource_storage
        .iter()
        .find_map(|s| {
            Some(Supply {
                kind: stored(s.kind)?,
                amount: amount(s.amount),
            })
        })
        .filter(|s| {
            s.amount > 0
                && (RESOURCE_CLASSES.contains(&head.unit_class) || head.unit_class == FARM_CLASS)
        })
        .map(|s| {
            if head.unit_class == FARM_CLASS {
                Supply {
                    amount: FARM_FOOD,
                    ..s
                }
            } else {
                s
            }
        });
    // A live animal holds no food: its carcass does.
    // It flees unless it can hurt: DE's data gives the boar an attack, the deer none.
    let armed = unit
        .combat
        .as_ref()
        .is_some_and(|c| c.attacks.iter().any(|h| h.amount > 0));
    let animal = match head.unit_class {
        PREY_CLASS | BOAR_CLASS if armed => Some(Animal::FightsBack),
        PREY_CLASS | BOAR_CLASS => Some(Animal::Flees),
        LIVESTOCK_CLASS => Some(Animal::Stands),
        _ => None,
    };
    let supply = supply.filter(|_| animal.is_none());
    let footprint = if unit.unit_type == 80 {
        Some(u8::try_from(round(radius * Fixed::from_int(2)).clamp(1, 255)).unwrap_or(1))
    } else if supply.is_some() && unit.speed.is_none() {
        Some(1)
    } else {
        None
    };
    let (attack, armor, default_armor, bonus_damage_resistance) = match &unit.combat {
        Some(combat) => {
            let attack = convert_attack(combat, dat, report);
            (
                attack,
                hits(&combat.armors, report),
                i32::from(combat.default_armor),
                fixed(combat.tail.bonus_damage_resistance),
            )
        }
        None => (None, Vec::new(), 0, Fixed::ZERO),
    };
    UnitType {
        name,
        hp,
        speed: unit.speed.map(fixed).filter(|&s| s > Fixed::ZERO),
        radius,
        footprint,
        foundation: None,
        supply,
        gatherer: None,
        dropsite: Vec::new(),
        cost,
        create_time,
        train_times: Vec::new(),
        train_button: 0,
        pop_cost: storage(POP_COST).map_or(0, |n| u8::try_from(n).unwrap_or(u8::MAX)),
        pop_space: storage(POP_SPACE).map_or(0, |n| u8::try_from(n).unwrap_or(u8::MAX)),
        trains: Vec::new(),
        builds: Vec::new(),
        attack,
        armor,
        default_armor,
        bonus_damage_resistance,
        line_of_sight: fixed(head.line_of_sight).max(Fixed::ZERO),
        requires: Vec::new(),
        requires_ids: Vec::new(),
        completes: None,
        completes_id: None,
        becomes: None,
        becomes_id: None,
        train_ids: Vec::new(),
        build_ids: Vec::new(),
        garrison: None,
        leaves: None,
        leaves_id: None,
        animal,
        carcass_food: None,
        carcass: None,
        // Units walk across a building of obstruction type 0 (a farm); the
        // Town Centre has that type too, but its annexes block.
        passable: footprint.is_some()
            && unit.unit_type == 80
            && head.obstruction_type == 0
            && unit
                .building
                .as_ref()
                .is_none_or(|b| b.building_annex.iter().all(|a| a.unit_id < 0)),
        built_on: head.can_be_built_on != 0,
        lifetime: head
            .resource_storage
            .iter()
            .find(|s| s.kind == DECAY_TIME && s.amount > 0.0)
            .filter(|_| head.resource_decay > 0.0)
            .map(|s| fixed(s.amount / head.resource_decay).max(Fixed::ONE)),
        converter: None,
        healer: None,
        convert_target: oar_data::ConvertTarget::Unit,
        conversion_resistance: Fixed::ZERO,
        work_rate: Fixed::ONE,
        market: false,
        relic: false,
        class: head.unit_class,
        combat_level: u8::try_from(head.combat_level.max(0)).unwrap_or(0),
        target_category: -1,
        gather_group: (head.enable_auto_gather != 0)
            .then(|| u8::try_from(head.resource_gather_drop.max(0)).unwrap_or(0)),
        search_wait: Fixed::ZERO,
        search_radius: unit.action.as_ref().map_or(Fixed::ZERO, |a| {
            fixed(a.head.search_radius).max(Fixed::ZERO)
        }),
        tasks: Vec::new(),
        gate: false,
        repair_rate: Fixed::ONE,
        blast_defense: u8::try_from(head.blast_defense_level.max(0)).unwrap_or(3),
        auto_convert: false,
        lifts: None,
        deposits: None,
        naval: false,
        shore: false,
        trader: None,
    }
}

/// A fighting part's attack: `None` if it deals no damage. `swing` is the
/// attack animation: its frames times the time of a frame; `launch`, when
/// the projectile leaves, is `frame_delay` frames of it.
fn convert_attack(combat: &CombatPart, dat: &Dat, report: &mut Report) -> Option<Attack> {
    let attack_hits = hits(&combat.attacks, report);
    attack_hits.iter().any(|h| h.amount > 0).then(|| {
        let reload = at_least(
            fixed(combat.tail.attack_speed),
            Fixed::from_ratio(1, 10),
            report,
        );
        let graphic = usize::try_from(combat.tail.attack_sprite_id)
            .ok()
            .and_then(|id| dat.graphics.get(id)?.as_ref());
        let frame_time = graphic.map_or(Fixed::ZERO, |g| fixed(g.head.frame_rate).max(Fixed::ZERO));
        let frames = graphic.map_or(0, |g| i32::from(g.head.frame_count));
        let length = Fixed::from_int(frames) * frame_time;
        let projectile = projectile_of(combat, dat, report);
        // Without a missile, AoK swings in a loop (the graphic's pause
        // included) and strikes at its middle frame, whatever `frame_delay`
        // says (`00401930`).
        let melee = combat.tail.projectile_id0 < 0 && combat.tail.weapon_range_max <= 1.0;
        let (swing, launch) = if melee {
            let pause =
                graphic.map_or(Fixed::ZERO, |g| fixed(g.head.replay_delay).max(Fixed::ZERO));
            (length + pause, Fixed::from_int(frames / 2) * frame_time)
        } else {
            let swing = length.min(reload);
            let delay = Fixed::from_int(i32::from(combat.tail.frame_delay.max(0)));
            (swing, (delay * frame_time).min(swing))
        };
        Attack {
            hits: attack_hits,
            ranged: combat.tail.projectile_id0 >= 0,
            range: fixed(combat.tail.weapon_range_max).max(Fixed::ZERO),
            reload,
            swing,
            accuracy: Fixed::from_int(i32::from(combat.tail.accuracy.clamp(0, 100))),
            dispersion: fixed(combat.tail.accuracy_dispersion).max(Fixed::ZERO),
            min_range: fixed(combat.tail.weapon_range_min).max(Fixed::ZERO),
            smart: false,
            unpack: Fixed::ZERO,
            blast: fixed(combat.tail.blast_range).max(Fixed::ZERO),
            blast_level: combat.tail.blast_level_offence,
            volley: 1,
            max_volley: 0,
            secondary: None,
            launch: if melee || projectile.is_some() {
                launch
            } else {
                Fixed::ZERO
            },
            projectile,
        }
    })
}

/// The projectile an attack shoots: its unit's speed and arc, leaving from
/// the fighting part's weapon offset.
fn projectile_of(combat: &CombatPart, dat: &Dat, report: &mut Report) -> Option<Projectile> {
    let mut projectile = projectile_unit(
        usize::try_from(combat.tail.projectile_id0).ok()?,
        dat,
        report,
    )?;
    projectile.muzzle = muzzle_offset(combat);
    Some(projectile)
}

fn muzzle_offset(combat: &CombatPart) -> Muzzle {
    let [side, forward, height] = combat.tail.weapon_offset.map(fixed);
    Muzzle {
        side,
        forward,
        height,
        ..Muzzle::default()
    }
}

/// `muzzle` with the area `unit`'s volley spreads over.
fn with_spread(mut muzzle: Muzzle, unit: &Unit) -> Muzzle {
    if let Some(c) = &unit.creatable {
        muzzle.spread_width = fixed(c.tail.projectile_spawning_area_width).max(Fixed::ZERO);
        muzzle.spread_length = fixed(c.tail.projectile_spawning_area_length).max(Fixed::ZERO);
        muzzle.spread_divisor = fixed(c.tail.projectile_spawning_area_randomness).max(Fixed::ZERO);
    }
    muzzle
}

/// The projectile of unit `id`: its speed and arc.
fn projectile_unit(id: usize, dat: &Dat, report: &mut Report) -> Option<Projectile> {
    let unit = source(dat, id);
    let speed = unit
        .and_then(|u| u.speed)
        .map(fixed)
        .filter(|&s| s > Fixed::ZERO);
    let (Some(unit), Some(speed)) = (unit, speed) else {
        report.note("projectiles without a unit or a speed, shot at once");
        return None;
    };
    Some(Projectile {
        speed,
        arc: unit
            .missile
            .as_ref()
            .map_or(Fixed::ZERO, |m| fixed(m.projectile_arc)),
        hits_any: unit
            .missile
            .as_ref()
            .is_some_and(|m| m.drop_animation_mode == 1),
        pierces: unit
            .missile
            .as_ref()
            .is_some_and(|m| m.penetration_mode == 1),
        sprite: u16::try_from(id).ok(),
        trail: unit.moving.as_ref().and_then(|m| {
            let spacing = fixed(m.trail_spacing);
            let sprite = u16::try_from(m.trail_unit_id).ok()?;
            (spacing > Fixed::ZERO).then_some(Trail { sprite, spacing })
        }),
        debris: None,
        muzzle: Muzzle::default(),
    })
}

#[cfg(test)]
mod tests {
    use oar_core::Fixed;
    use oar_data::{ResourceKind, UnitType};

    use super::convert_units;
    use crate::map::Report;
    use crate::map::sample::{self, MILITIA};
    use crate::strings::Names;

    fn units() -> (Vec<UnitType>, Report) {
        let strings = sample::strings();
        let mut report = Report::default();
        let units = convert_units(&sample::dat(), &mut Names::new(&strings), &mut report);
        (units.types, report)
    }

    fn get<'a>(types: &'a [UnitType], name: &str) -> &'a UnitType {
        types.iter().find(|t| t.name == name).unwrap_or_else(|| {
            panic!(
                "no {name} in {:?}",
                types.iter().map(|t| &t.name).collect::<Vec<_>>()
            )
        })
    }

    /// The sample, with militia also trained at the town centre in 30 s.
    fn militia_in_two_buildings() -> crate::dat::Dat {
        let mut dat = sample::dat();
        for civ in &mut dat.civs {
            if let Some(Some(m)) = civ.units.get_mut(MILITIA) {
                let c = m.creatable.as_mut().unwrap();
                c.train_locations.push(crate::dat::units::TrainLocation {
                    train_time: 30,
                    building_id: sample::TOWN_CENTER as i16,
                    ..Default::default()
                });
                c.head.train_location_count = 2;
            }
        }
        dat
    }

    #[test]
    fn every_train_location_trains_the_unit_with_its_own_time() {
        let strings = sample::strings();
        let types = convert_units(
            &militia_in_two_buildings(),
            &mut Names::new(&strings),
            &mut Report::default(),
        )
        .types;
        let militia = get(&types, "militia");
        assert!(
            get(&types, "barracks")
                .trains
                .contains(&"militia".to_string())
        );
        assert!(
            get(&types, "town_center")
                .trains
                .contains(&"militia".to_string())
        );
        assert_eq!(militia.create_time, Some(Fixed::from_int(21)));
        assert_eq!(
            militia.create_time_at("barracks"),
            Some(Fixed::from_int(21))
        );
        assert_eq!(
            militia.create_time_at("town_center"),
            Some(Fixed::from_int(30))
        );
    }

    /// The sample's town centre, and a second building that names it as its
    /// head unit, as the Town Centre a villager builds (621) names the one a
    /// game starts with.
    fn town_centre_family() -> crate::dat::Dat {
        let mut dat = sample::dat();
        let mut head_of_family = sample::unit(80, 621, 5509, "RTWC1X");
        head_of_family.building = Some(Default::default());
        for civ in &mut dat.civs {
            if let Some(Some(tc)) = civ.units.get_mut(sample::TOWN_CENTER) {
                tc.building.get_or_insert_default().head_unit_id = 621;
            }
            if civ.units.len() <= 621 {
                civ.units.resize(622, None);
            }
            civ.units[621] = Some(head_of_family.clone());
        }
        dat.tech_tree
            .buildings
            .push(crate::dat::techs::BuildingNode {
                id: 621,
                ..Default::default()
            });
        dat
    }

    #[test]
    fn buildings_with_one_head_unit_train_the_same_units() {
        let strings = sample::strings();
        let units = convert_units(
            &town_centre_family(),
            &mut Names::new(&strings),
            &mut Report::default(),
        );
        assert_eq!(units.families.get(&sample::TOWN_CENTER), Some(&621));
        let trains = |name: &str| get(&units.types, name).trains.clone();
        let built = units.names[&621].clone();
        assert!(trains("town_center").contains(&"villager".to_string()));
        assert_eq!(
            trains(&built),
            trains("town_center"),
            "the building a villager builds trains what the starting one does"
        );
        assert_eq!(
            get(&units.types, &built).dropsite,
            get(&units.types, "town_center").dropsite,
            "and takes the same resources"
        );
    }

    #[test]
    fn a_family_is_its_head_and_everything_naming_it() {
        let families = std::collections::BTreeMap::from([(109, 621), (71, 621), (63, 487)]);
        assert_eq!(super::family_of(&families, 109), vec![71, 109, 621]);
        assert_eq!(super::family_of(&families, 621), vec![71, 109, 621]);
        assert_eq!(super::family_of(&families, 63), vec![63, 487]);
        assert_eq!(super::family_of(&families, 12), vec![12], "alone");
    }

    #[test]
    fn a_shared_pair_keeps_each_unit_to_its_own_building() {
        // DE's pairs: this militia is the barracks', another unit the town centre's.
        let shared = crate::shared::SharedBuildings(vec![crate::shared::Pair {
            first: MILITIA as i16,
            first_building: sample::BARRACKS as i16,
            second: 999,
            second_building: sample::TOWN_CENTER as i16,
        }]);
        let strings = sample::strings();
        let types = super::convert_units_with(
            &militia_in_two_buildings(),
            &shared,
            &mut Names::new(&strings),
            &mut Report::default(),
        )
        .types;
        assert!(
            get(&types, "barracks")
                .trains
                .contains(&"militia".to_string())
        );
        assert!(
            !get(&types, "town_center")
                .trains
                .contains(&"militia".to_string())
        );
        assert!(get(&types, "militia").train_times.is_empty());
    }

    fn approx(v: Fixed, expected: f64) -> bool {
        (v.raw() as f64 / 65536.0 - expected).abs() < 1e-4
    }

    #[test]
    fn only_tech_tree_units_the_villager_and_resources_are_kept() {
        let (types, _) = units();
        let mut names: Vec<_> = types.iter().map(|t| t.name.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                "archer",
                "barracks",
                "man_at_arms",
                "militia",
                "town_center",
                "tree",
                "villager"
            ]
        );
    }

    /// The sample file with a town centre that holds five units, and garrison
    /// tasks for the villager and the militia, but not the archer.
    fn garrison_dat(garrison_type: i8) -> crate::dat::Dat {
        use crate::dat::units::{BuildingPart, UnitCommand};
        let mut dat = sample::dat();
        for civ in &mut dat.civs {
            for (id, class) in [
                (sample::VILLAGER, 4),
                (sample::MILITIA, 6),
                (sample::ARCHER, 0),
            ] {
                if let Some(Some(u)) = civ.units.get_mut(id) {
                    u.object.head.unit_class = class;
                }
            }
            if let Some(Some(tc)) = civ.units.get_mut(sample::TOWN_CENTER) {
                tc.object.head.garrison_capacity = 5;
                tc.object.head.unit_class = 3;
                tc.building = Some(BuildingPart {
                    garrison_type,
                    garrison_heal_rate: 0.1,
                    ..Default::default()
                });
            }
        }
        dat.unit_tasks = vec![None; 900];
        let enter = vec![UnitCommand {
            kind: 3,
            class_id: 3,
            ..Default::default()
        }];
        dat.unit_tasks[sample::VILLAGER] = Some(enter.clone());
        dat.unit_tasks[sample::MILITIA] = Some(enter);
        dat
    }

    fn garrison_types(dat: &crate::dat::Dat) -> Vec<UnitType> {
        let strings = sample::strings();
        convert_units(dat, &mut Names::new(&strings), &mut Report::default()).types
    }

    #[test]
    fn a_town_center_shoots_its_second_projectile_as_arrows() {
        use crate::dat::units::{BuildingPart, CombatPart, CombatTail, HitType};
        let mut dat = garrison_dat(0x0B);
        for civ in &mut dat.civs {
            // The arrow: any unit with a speed.
            if let Some(Some(m)) = civ.units.get_mut(sample::MILITIA) {
                m.speed = Some(7.0);
            }
            if let Some(Some(tc)) = civ.units.get_mut(sample::TOWN_CENTER) {
                tc.building = Some(BuildingPart::default());
                tc.combat = Some(CombatPart {
                    attacks: vec![HitType {
                        class: 3,
                        amount: 5,
                    }],
                    tail: CombatTail {
                        attack_speed: 2.0,
                        weapon_range_max: 6.0,
                        projectile_id0: -1,
                        ..Default::default()
                    },
                    ..Default::default()
                });
                tc.creatable.as_mut().unwrap().tail.projectile_id1 = sample::MILITIA as i32;
            }
        }
        let types = garrison_types(&dat);
        let attack = get(&types, "town_center").attack.as_ref().unwrap();
        assert!(attack.ranged);
        assert_eq!(attack.projectile.unwrap().speed, Fixed::from_int(7));
    }

    #[test]
    fn a_building_holds_the_units_that_have_a_garrison_task_for_it() {
        let types = garrison_types(&garrison_dat(0x0B));
        let g = get(&types, "town_center")
            .garrison
            .as_ref()
            .expect("a garrison");
        assert_eq!(g.capacity, 5);
        assert_eq!(
            g.accepts,
            vec!["militia", "villager"],
            "not the archer: no task"
        );
        assert!(approx(g.heal, 0.1));
        assert!(get(&types, "villager").garrison.is_none());
    }

    #[test]
    fn archers_get_in_when_they_have_a_garrison_task() {
        // DE's help text: ranged soldiers garrison in the town centre.
        let mut dat = garrison_dat(0x0B);
        let enter = dat.unit_tasks[sample::VILLAGER].clone();
        dat.unit_tasks[sample::ARCHER] = enter;
        let types = garrison_types(&dat);
        let g = get(&types, "town_center").garrison.as_ref().unwrap();
        assert_eq!(g.accepts, vec!["archer", "militia", "villager"]);
    }

    #[test]
    fn a_garrison_type_says_which_classes_go_in() {
        use super::may_garrison;
        // The Town Centre's 11: villagers, infantry, foot archers and monks.
        for class in [4, 6, 0, 44, 18] {
            assert!(may_garrison(11, class), "class {class}");
        }
        assert!(!may_garrison(11, 12), "cavalry, only the castle's 15");
        assert!(may_garrison(15, 12));
        assert!(!may_garrison(15, 13), "siege weapons never");
    }

    #[test]
    fn a_building_without_a_garrison_type_holds_nothing() {
        let types = garrison_types(&garrison_dat(0));
        assert!(get(&types, "town_center").garrison.is_none());
    }

    #[test]
    fn villagers_gather_at_their_task_rates_and_build() {
        let (types, _) = units();
        let v = get(&types, "villager");
        assert_eq!((v.hp, v.cost.food, v.pop_cost), (25, 50, 0));
        let g = v.gatherer.as_ref().unwrap();
        assert_eq!(g.capacity, 10);
        assert!(approx(g.rate(ResourceKind::Wood).unwrap(), 0.39));
        assert!(approx(g.rate(ResourceKind::Food).unwrap(), 0.31));
        let mut builds = v.builds.clone();
        builds.sort();
        assert_eq!(builds, vec!["barracks", "town_center"]);
    }

    #[test]
    fn buildings_take_resources_train_and_house() {
        let (types, _) = units();
        let tc = get(&types, "town_center");
        assert_eq!(
            tc.dropsite,
            vec![
                ResourceKind::Food,
                ResourceKind::Wood,
                ResourceKind::Gold,
                ResourceKind::Stone
            ]
        );
        assert_eq!(tc.trains, vec!["villager"]);
        assert_eq!(
            (tc.pop_space, tc.footprint, tc.cost.wood, tc.cost.stone),
            (5, Some(4), 275, 100)
        );
        assert_eq!(tc.create_time, Some(Fixed::from_int(150)));
        assert_eq!(
            get(&types, "barracks").trains,
            vec!["archer", "militia", "man_at_arms"]
        );
    }

    #[test]
    #[ignore = "unconfirmed in DE: measure huskarl vs archer to see which duplicate attack entry DE applies"]
    fn the_applied_duplicate_attack_entry() {}

    #[test]
    fn a_repeated_class_keeps_the_largest_amount() {
        use super::hits;
        use crate::dat::units::HitType;
        let archer = 15;
        let records = [
            HitType {
                class: archer,
                amount: 6,
            },
            HitType {
                class: 4,
                amount: 10,
            },
            HitType {
                class: archer,
                amount: 0,
            },
        ];
        let mut report = Report::default();
        let merged: Vec<_> = hits(&records, &mut report)
            .iter()
            .map(|h| (h.class.clone(), h.amount))
            .collect();
        assert_eq!(
            merged,
            vec![("archer".to_owned(), 6), ("melee".to_owned(), 10)]
        );
        assert_eq!(
            report.count("repeated attack class: kept the largest (unconfirmed in DE)"),
            1
        );
    }

    #[test]
    fn soldiers_keep_every_class() {
        let (types, report) = units();
        let m = get(&types, "militia");
        let attack = m.attack.as_ref().unwrap();
        let hits: Vec<_> = attack
            .hits
            .iter()
            .map(|h| (h.class.as_str(), h.amount))
            .collect();
        assert_eq!(hits, vec![("melee", 4), ("building", 2)]);
        assert!(!attack.ranged);
        assert_eq!(attack.reload, Fixed::from_int(2));
        let armor: Vec<_> = m
            .armor
            .iter()
            .map(|h| (h.class.as_str(), h.amount))
            .collect();
        assert_eq!(armor, vec![("melee", 0), ("pierce", 1)]);
        assert_eq!(m.default_armor, 10000);
        assert_eq!((m.cost.food, m.cost.gold, m.pop_cost), (60, 20, 1));
        assert!(approx(m.speed.unwrap(), 0.9));
        assert_eq!(
            report.count("attack classes other than melee and pierce"),
            0
        );
    }

    #[test]
    fn resources_supply_and_block_a_tile() {
        let (types, _) = units();
        let tree = get(&types, "tree");
        assert_eq!(
            tree.supply.map(|s| (s.kind, s.amount)),
            Some((ResourceKind::Wood, 100))
        );
        assert_eq!(tree.footprint, Some(1));
    }

    #[test]
    fn animals_and_farms_hold_food_but_villagers_never() {
        use crate::dat::units::ResourceStorage;
        let mut dat = sample::dat();
        let mut sheep = sample::unit(70, 594, 5501, "SHEEP");
        sheep.object.head.unit_class = 58;
        sheep.object.head.resource_storage[0] = ResourceStorage {
            kind: 0,
            amount: 100.0,
            used_mode: 0,
        };
        dat.civs[0].units[594] = Some(sheep);
        let mut farm = sample::unit(80, 50, 5502, "FARM");
        farm.object.head.unit_class = 49;
        farm.object.head.resource_storage[0] = ResourceStorage {
            kind: 0,
            amount: 15.0,
            used_mode: 0,
        };
        dat.civs[1].units[50] = Some(farm);
        dat.tech_tree
            .buildings
            .push(crate::dat::techs::BuildingNode {
                id: 50,
                ..Default::default()
            });
        let villager = dat.civs[1].units[sample::VILLAGER].as_mut().unwrap();
        villager.object.head.resource_storage[1] = ResourceStorage {
            kind: 0,
            amount: 10.0,
            used_mode: 0,
        };
        let strings = sample::strings();
        let mut report = Report::default();
        let types = convert_units(&dat, &mut Names::new(&strings), &mut report).types;
        let supply = |name: &str| get(&types, name).supply.map(|s| (s.kind, s.amount));
        // A live animal holds no food: its own amount is for its carcass.
        assert_eq!(supply("sheep"), None);
        let sheep = get(&types, "sheep");
        assert_eq!(sheep.animal, Some(oar_data::Animal::Stands));
        assert_eq!(sheep.carcass_food, None, "no carcass in the sample data");
        assert_eq!(supply("farm"), Some((ResourceKind::Food, 175)));
        assert_eq!(supply("villager"), None);
    }

    #[test]
    fn impossible_values_are_clamped_and_counted() {
        let mut dat = sample::dat();
        let militia = dat.civs[1].units[MILITIA].as_mut().unwrap();
        militia.object.head.hit_points = -5;
        militia.object.head.radius_x = f32::NAN;
        militia.combat.as_mut().unwrap().tail.attack_speed = 0.0;
        let strings = sample::strings();
        let mut report = Report::default();
        let types = convert_units(&dat, &mut Names::new(&strings), &mut report).types;
        let m = get(&types, "militia");
        assert_eq!(m.hp, 1);
        assert!(m.radius > Fixed::ZERO);
        assert!(m.attack.as_ref().unwrap().reload > Fixed::ZERO);
        assert_eq!(report.count("values out of range, clamped"), 3);
    }
}
