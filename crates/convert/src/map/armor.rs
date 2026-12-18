//! DE's armour class numbers and their names.

use std::collections::BTreeSet;

use oar_data::{ArmorClass, Civ, Tech, UnitType};

/// DE's armour class names by number, as openage's DE2 lookup (which extends
/// AoC and HD) has them.
const NAMES: [(u16, &str); 36] = [
    (0, "wonder"),
    (1, "infantry"),
    (2, "turtle_ship"),
    (3, "pierce"),
    (4, "melee"),
    (5, "war_elephant"),
    (8, "cavalry"),
    (11, "building_no_port"),
    (13, "stone_defense"),
    (14, "animal_predator"),
    (15, "archer"),
    (16, "ship_camel_saboteur"),
    (17, "ram"),
    (18, "tree"),
    (19, "unique_unit"),
    (20, "siege_weapon"),
    (21, "building"),
    (22, "wall"),
    (23, "gunpowder"),
    (24, "boar"),
    (25, "monk"),
    (26, "castle"),
    (27, "spearman"),
    (28, "cavalry_archer"),
    (29, "eagle_warrior"),
    (30, "camel"),
    (31, "anti_leitis"),
    (32, "condottiero"),
    (33, "anti_gunpowder"),
    (34, "fishing_ship"),
    (35, "mameluke"),
    (36, "hero"),
    (37, "siege_ballista"),
    (38, "skirmisher"),
    (39, "camel_rider"),
    (40, "class_40"),
];

/// The name of armour class `number`; `class_<N>` if DE's table has none.
pub fn class_name(number: u16) -> String {
    NAMES.iter().find(|(n, _)| *n == number).map_or_else(
        || format!("class_{number}"),
        |(_, name)| (*name).to_string(),
    )
}

/// The number of the class called `name`: the inverse of [`class_name`].
pub fn number(name: &str) -> Option<u16> {
    if let Some((n, _)) = NAMES.iter().find(|(_, class)| *class == name) {
        return Some(*n);
    }
    name.strip_prefix("class_")?.parse().ok()
}

/// Every class the units, techs and civs name, sorted by number.
pub fn armor_classes(types: &[UnitType], techs: &[Tech], civs: &[Civ]) -> Vec<ArmorClass> {
    let mut names = BTreeSet::new();
    for t in types {
        let hits = t.attack.iter().flat_map(|a| &a.hits).chain(&t.armor);
        names.extend(hits.map(|h| h.class.clone()));
    }
    let effects = techs
        .iter()
        .flat_map(|t| &t.effects)
        .chain(civs.iter().flat_map(|c| &c.bonuses));
    names.extend(effects.filter_map(|e| e.class.clone()));
    let mut classes: Vec<ArmorClass> = names
        .into_iter()
        .filter_map(|name| {
            Some(ArmorClass {
                number: number(&name)?,
                name,
            })
        })
        .collect();
    classes.sort_by_key(|c| c.number);
    classes
}

#[cfg(test)]
mod tests {
    use super::{class_name, number};

    #[test]
    fn names_follow_the_table_and_fall_back_to_the_number() {
        assert_eq!(class_name(8), "cavalry");
        assert_eq!(class_name(31), "anti_leitis");
        assert_eq!(class_name(99), "class_99");
    }

    #[test]
    fn number_is_the_inverse() {
        assert_eq!(number("class_99"), Some(99));
        assert_eq!(number("cavalry"), Some(8));
        assert_eq!(number("nonsense"), None);
    }
}
