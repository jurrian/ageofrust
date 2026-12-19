//! DE's default hotkeys, from `hotkeys.json` in its data folder.
//!
//! Each entry names the units and technologies it makes by string number: a
//! unit's creation string plus 10000, or a technology's name string plus
//! 11000. The converter turns those into names of the converted data.

use std::collections::{BTreeMap, BTreeSet};

use oar_data::hotkeys::{Hotkey, Hotkeys};
use serde::Deserialize;

/// Where DE keeps its hotkeys, relative to the game folder.
pub const PATH: &str = "resources/_common/dat/hotkeys.json";

/// The scheme DE starts with.
const SCHEME: &str = "definitive";

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    shared_hotkey_group_list: Vec<Group>,
    #[serde(default)]
    hotkey_group_list: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    data_name: String,
    #[serde(default)]
    hotkey_list: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    data_name: String,
    #[serde(default)]
    defaults_list: Vec<Default>,
    #[serde(default)]
    context: Option<String>,
    #[serde(default)]
    string_index_list: Vec<u32>,
}

#[derive(Deserialize)]
struct Default {
    name: String,
    key: String,
    #[serde(default)]
    alternate: bool,
    #[serde(default)]
    shift: bool,
    #[serde(default)]
    control: bool,
    #[serde(default)]
    alt: bool,
}

/// Reads DE's hotkeys. `targets` gives, for each string number, the converted
/// names it stands for; `panels` are the converted unit types that may have a
/// panel of their own (`villager` for `VILLAGER_HOTKEYS`).
pub fn parse(
    json: &str,
    targets: &BTreeMap<u32, Vec<String>>,
    panels: &BTreeSet<String>,
) -> Result<Hotkeys, String> {
    let file: File = serde_json::from_str(json).map_err(|e| format!("hotkeys.json: {e}"))?;
    let mut out = Hotkeys::default();
    for group in file.shared_hotkey_group_list {
        out.shared.extend(read_keys(group.hotkey_list, targets));
    }
    for group in file.hotkey_group_list {
        let keys = read_keys(group.hotkey_list, targets);
        if group.data_name == "UNIT_COMMAND_HOTKEYS" {
            out.commands = keys;
        } else if let Some(panel) = group
            .data_name
            .strip_suffix("_HOTKEYS")
            .map(str::to_lowercase)
            .filter(|p| panels.contains(p))
        {
            out.groups.insert(panel, keys);
        }
    }
    Ok(out)
}

/// The entries that have a default key in the scheme.
fn read_keys(list: Vec<Entry>, targets: &BTreeMap<u32, Vec<String>>) -> Vec<Hotkey> {
    list.into_iter()
        .filter_map(|e| {
            // The default key of the scheme; a second, alternate key is left out.
            let d = e
                .defaults_list
                .into_iter()
                .find(|d| d.name == SCHEME && !d.alternate)?;
            let mut names: Vec<String> = e
                .string_index_list
                .iter()
                .filter_map(|id| targets.get(id))
                .flatten()
                .cloned()
                .collect();
            names.sort();
            names.dedup();
            Some(Hotkey {
                action: e.data_name,
                key: d.key,
                context: e.context,
                targets: names,
                shift: d.shift,
                ctrl: d.control,
                alt: d.alt,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::parse;

    const JSON: &str = r#"{
      "hotkey_group_list": [
        {"data_name": "UNIT_COMMAND_HOTKEYS", "hotkey_list": [
          {"data_name": "STOP", "defaults_list": [
            {"name": "classic", "key": "S"}, {"name": "definitive", "key": "G"}]},
          {"data_name": "BUILD_ECONOMIC", "defaults_list": [{"name": "definitive", "key": "Q"}]}
        ]},
        {"data_name": "VILLAGER_HOTKEYS", "hotkey_list": [
          {"data_name": "VILLAGER_BUILD_HOUSE", "context": "economic",
           "defaults_list": [{"name": "classic", "key": "H"}, {"name": "definitive", "key": "Q"}],
           "string_index_list": [16344, 16345]},
          {"data_name": "VILLAGER_BUILD_BARRACKS", "context": "military",
           "defaults_list": [{"name": "definitive", "key": "Q"}],
           "string_index_list": [16135]},
          {"data_name": "ONLY_IN_CLASSIC", "defaults_list": [{"name": "classic", "key": "Z"}]},
          {"data_name": "GATHER_ON_SELF",
           "defaults_list": [{"name": "definitive", "key": "T", "alternate": true}]}
        ]},
        {"data_name": "TOWN_CENTER_HOTKEYS", "hotkey_list": [
          {"data_name": "TOWN_CENTER_CREATE_VILLAGER",
           "defaults_list": [{"name": "definitive", "key": "Q"}], "string_index_list": [16121]},
          {"data_name": "TOWN_CENTER_LOOM",
           "defaults_list": [{"name": "definitive", "key": "A", "control": true}],
           "string_index_list": [18022]}
        ]},
        {"data_name": "CAMPAIGN_HOTKEYS", "hotkey_list": [
          {"data_name": "X", "defaults_list": [{"name": "definitive", "key": "X"}]}
        ]}
      ]
    }"#;

    fn targets() -> BTreeMap<u32, Vec<String>> {
        [
            (16344, vec!["house".to_string()]),
            (16135, vec!["barracks".to_string()]),
            (16121, vec!["villager".to_string()]),
            (18022, vec!["loom".to_string()]),
        ]
        .into()
    }

    fn panels() -> BTreeSet<String> {
        ["villager", "town_center"].map(String::from).into()
    }

    #[test]
    fn the_definitive_scheme_is_read_with_what_each_key_makes() {
        let h = parse(JSON, &targets(), &panels()).unwrap();
        assert_eq!(h.command("STOP").unwrap().key, "G", "not classic's S");
        let house = h.for_target("villager", "house").unwrap();
        assert_eq!(
            (house.key.as_str(), house.context.as_deref()),
            ("Q", Some("economic"))
        );
        let barracks = h.for_target("villager", "barracks").unwrap();
        assert_eq!(
            (barracks.key.as_str(), barracks.context.as_deref()),
            ("Q", Some("military"))
        );
        assert_eq!(h.for_target("town_center", "villager").unwrap().key, "Q");
        let loom = h.for_target("town_center", "loom").unwrap();
        assert!(loom.ctrl && !loom.shift, "modifiers are kept");
    }

    #[test]
    fn entries_without_a_default_key_or_for_unknown_panels_are_left_out() {
        let h = parse(JSON, &targets(), &panels()).unwrap();
        let villager = &h.groups["villager"];
        assert!(villager.iter().all(|k| k.action != "ONLY_IN_CLASSIC"));
        assert!(
            villager.iter().all(|k| k.action != "GATHER_ON_SELF"),
            "alternates too"
        );
        assert!(!h.groups.contains_key("campaign"), "no such unit type");
    }

    #[test]
    fn broken_json_is_an_error_that_names_the_file() {
        let error = parse("{", &targets(), &panels()).unwrap_err();
        assert!(error.contains("hotkeys.json"), "{error}");
    }

    #[test]
    fn the_games_own_keys_are_read_from_the_shared_groups() {
        let json = r#"{"shared_hotkey_group_list": [
          {"data_name": "GROUP_COMMAND_HOTKEYS", "hotkey_list": [
            {"data_name": "CREATE_GROUP1", "defaults_list": [
              {"name": "definitive", "key": "1", "control": true}]},
            {"data_name": "SELECT_GROUP1", "defaults_list": [
              {"name": "definitive", "key": "1"}]},
            {"data_name": "UNSELECT", "defaults_list": []}]}],
          "hotkey_group_list": []}"#;
        let keys = super::parse(json, &BTreeMap::new(), &BTreeSet::new()).unwrap();
        let create = keys.shared("CREATE_GROUP1").unwrap();
        assert_eq!(
            (create.key.as_str(), create.ctrl, create.shift),
            ("1", true, false)
        );
        assert!(!keys.shared("SELECT_GROUP1").unwrap().ctrl);
        assert!(keys.shared("UNSELECT").is_none(), "no key, no entry");
    }
}
