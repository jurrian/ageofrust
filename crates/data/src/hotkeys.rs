//! DE's default hotkeys, as the converter reads them from the game: which key
//! each command panel button has, and which menu of a builder it is in.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One hotkey of DE's default scheme.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkey {
    /// DE's name for the action, such as `VILLAGER_BUILD_HOUSE`.
    pub action: String,
    /// The key as DE names it: `Q`, `VK_SPACE`, `F5`.
    pub key: String,
    /// The menu it belongs to, `economic` or `military` for a villager's
    /// buildings.
    #[serde(default)]
    pub context: Option<String>,
    /// The converted names of the units and technologies it makes.
    #[serde(default)]
    pub targets: Vec<String>,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
}

/// All of DE's hotkeys, by the unit type whose panel they are for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkeys {
    /// By converted unit type name, such as `villager` or `town_center`.
    pub groups: BTreeMap<String, Vec<Hotkey>>,
    /// The commands every unit has: stop, garrison, unload and others.
    pub commands: Vec<Hotkey>,
    /// The keys of the whole game, not of a unit: control groups, jumping to
    /// buildings, selecting idle units, the game menus.
    #[serde(default)]
    pub shared: Vec<Hotkey>,
}

impl Hotkeys {
    /// The hotkey for making `target` in the panel of the unit type `group`.
    pub fn for_target(&self, group: &str, target: &str) -> Option<&Hotkey> {
        self.groups
            .get(group)?
            .iter()
            .find(|h| h.targets.iter().any(|t| t == target))
    }

    /// The hotkey of a command such as `STOP`.
    pub fn command(&self, action: &str) -> Option<&Hotkey> {
        self.commands.iter().find(|h| h.action == action)
    }

    /// The game-wide hotkey of an action such as `CREATE_GROUP1`.
    pub fn shared(&self, action: &str) -> Option<&Hotkey> {
        self.shared.iter().find(|h| h.action == action)
    }

    /// The hotkey of a panel action such as `BUILD_ECONOMIC`, which opens a
    /// builder's economic buildings.
    pub fn action(&self, action: &str) -> Option<&Hotkey> {
        self.command(action)
    }
}

#[cfg(test)]
mod tests {
    use super::{Hotkey, Hotkeys};

    fn key(action: &str, key: &str, context: Option<&str>, targets: &[&str]) -> Hotkey {
        Hotkey {
            action: action.into(),
            key: key.into(),
            context: context.map(String::from),
            targets: targets.iter().map(|t| t.to_string()).collect(),
            ..Hotkey::default()
        }
    }

    fn table() -> Hotkeys {
        Hotkeys {
            shared: Vec::new(),
            groups: [
                (
                    "villager".to_string(),
                    vec![
                        key("VILLAGER_BUILD_HOUSE", "Q", Some("economic"), &["house"]),
                        key(
                            "VILLAGER_BUILD_BARRACKS",
                            "Q",
                            Some("military"),
                            &["barracks"],
                        ),
                    ],
                ),
                (
                    "town_center".to_string(),
                    vec![key("TOWN_CENTER_CREATE_VILLAGER", "Q", None, &["villager"])],
                ),
            ]
            .into(),
            commands: vec![key("STOP", "G", None, &[])],
        }
    }

    #[test]
    fn a_hotkey_is_found_by_the_panel_and_what_it_makes() {
        let t = table();
        assert_eq!(t.for_target("villager", "house").unwrap().key, "Q");
        let barracks = t.for_target("villager", "barracks").unwrap();
        assert_eq!(
            (barracks.key.as_str(), barracks.context.as_deref()),
            ("Q", Some("military"))
        );
        assert_eq!(t.for_target("town_center", "villager").unwrap().key, "Q");
        assert!(
            t.for_target("town_center", "house").is_none(),
            "another panel's"
        );
        assert!(t.for_target("nobody", "house").is_none());
    }

    #[test]
    fn commands_are_found_by_their_name() {
        let t = table();
        assert_eq!(t.command("STOP").unwrap().key, "G");
        assert!(t.command("DANCE").is_none());
    }

    #[test]
    fn the_table_survives_ron() {
        let t = table();
        let text = ron::ser::to_string(&t).unwrap();
        assert_eq!(ron::from_str::<Hotkeys>(&text).unwrap(), t);
    }
}
