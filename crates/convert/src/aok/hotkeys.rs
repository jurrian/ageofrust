//! The Age of Kings' default hotkeys. Each unit, building and technology of
//! its data file names the string that holds its key (the letter the button
//! answers to); the table groups those keys by the building that makes the
//! thing, as the game's command panel wants them.

use std::collections::BTreeMap;

use oar_data::hotkeys::{Hotkey, Hotkeys};

use crate::dat::Dat;
use crate::strings::Strings;

/// The buildings of a villager's economic menu; every other building a
/// villager builds is in the military menu (`U-HUD-3`: the data file gives
/// each building its button slot in the builder's panel but not which of the
/// two menus it is in, as the slots of both menus overlap).
const ECONOMIC: [&str; 12] = [
    "house",
    "mill",
    "mining_camp",
    "lumber_camp",
    "dock",
    "farm",
    "blacksmith",
    "market",
    "monastery",
    "university",
    "town_center",
    "wonder",
];

/// The key a data file's string number stands for: a single letter or digit.
fn key_of(text: &BTreeMap<u32, String>, id: i32) -> Option<String> {
    let s = text.get(&u32::try_from(id).ok().filter(|&n| n > 0)?)?;
    let s = s.trim();
    (s.chars().count() == 1 && s.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| s.to_ascii_uppercase())
}

fn hotkey(action: &str, key: &str, context: Option<&str>, target: &str) -> Hotkey {
    Hotkey {
        action: action.to_string(),
        key: key.to_string(),
        context: context.map(str::to_string),
        targets: vec![target.to_string()],
        ..Hotkey::default()
    }
}

fn plain(action: &str, key: &str) -> Hotkey {
    Hotkey {
        action: action.to_string(),
        key: key.to_string(),
        ..Hotkey::default()
    }
}

/// The table for the rules in `dat`, with the language file's text `text`.
pub fn table(dat: &Dat, strings: &Strings, text: &BTreeMap<u32, String>) -> Hotkeys {
    let units = crate::map::unit_names(dat, strings);
    let techs = crate::map::tech_names(dat, strings);
    let mut out = Hotkeys::default();
    for (&id, name) in &units {
        let Some(unit) = dat.civs.iter().find_map(|c| c.units.get(id)?.as_ref()) else {
            continue;
        };
        let key = key_of(text, unit.object.head.hot_keys);
        let action = format!("{}_{}", name.to_uppercase(), "MAKE");
        if unit.unit_type == 80
            && (key.is_some()
                || unit
                    .creatable
                    .as_ref()
                    .is_some_and(|c| c.locations().next().is_some()))
        {
            // A building: its key is in the builder's panel. A builder's
            // building whose key is not a single letter (walls, towers, the
            // gate) still gets its menu, with no key.
            let key = key.clone().unwrap_or_default();
            let context = if ECONOMIC.contains(&name.as_str()) {
                "economic"
            } else {
                "military"
            };
            out.groups
                .entry("villager".to_string())
                .or_default()
                .push(hotkey(&action, &key, Some(context), name));
        }
        let Some(key) = key else { continue };
        for location in unit.creatable.iter().flat_map(|c| c.locations()) {
            let Some(building) = usize::try_from(location.building_id)
                .ok()
                .and_then(|b| units.get(&b))
            else {
                continue;
            };
            out.groups
                .entry(building.clone())
                .or_default()
                .push(hotkey(&action, &key, None, name));
        }
    }
    for (&id, name) in &techs {
        let Some(tech) = dat.techs.get(id) else {
            continue;
        };
        let Some(key) = key_of(text, tech.location.hotkey) else {
            continue;
        };
        let Some(building) = usize::try_from(tech.location.research_location_id)
            .ok()
            .and_then(|b| units.get(&b))
        else {
            continue;
        };
        out.groups.entry(building.clone()).or_default().push(hotkey(
            &format!("{}_RESEARCH", name.to_uppercase()),
            &key,
            None,
            name,
        ));
    }
    // The command panel's own keys and the game's (`U-HUD-3`: AoK's well
    // known defaults; the original table is in its executable).
    out.commands = vec![
        plain("BUILD_ECONOMIC", "Q"),
        plain("BUILD_MILITARY", "W"),
        plain("REPAIR", "R"),
        plain("STOP", "S"),
        plain("GARRISON", "G"),
        plain("UNGARRISON", "U"),
        // The defaults its executable sets (`00472ef0`, group 4).
        plain("TOWN_BELL", "B"),
        plain("BACK_TO_WORK", "W"),
        plain("DELETE_UNIT", "Delete"),
    ];
    for n in 1..=9 {
        let digit = n.to_string();
        out.shared.push(plain(&format!("SELECT_GROUP{n}"), &digit));
        out.shared
            .push(plain(&format!("CREATE_GROUP{n}"), &format!("Ctrl+{digit}")));
        out.shared.push(plain(
            &format!("APPEND_GROUP{n}"),
            &format!("Shift+{digit}"),
        ));
    }
    out.shared.push(plain("NEXT_IDLE_VILLAGER", "."));
    out
}
