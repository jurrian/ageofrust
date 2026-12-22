//! Every key the game responds to, by UI context, and the check that no two
//! actions share a key in one context.
//!
//! The rule: the always-on layer (`global`: camera panning, control groups and
//! the other game-wide keys, menu, delete) wins over a context's keys. A
//! context key must not reuse a key of that layer, nor another key of its own
//! context. A context is a selection and the page its buttons are on, such as
//! `villager:economic`.

use bevy::prelude::*;
use oar_data::hotkeys::Hotkeys;

use crate::input::{BUILD_KEYS, Modifiers, RESEARCH_KEYS, TRAIN_KEYS, key_code};

/// The always-on layer's context name.
pub const GLOBAL: &str = "global";

/// Whether W, A, S and D pan the camera, from the settings. Off by default, so
/// the letters belong to the hotkeys; the arrow keys always pan.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WasdPan(pub bool);

/// One key of one action in one context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub context: String,
    pub code: KeyCode,
    pub mods: Modifiers,
    pub action: String,
}

fn bind(context: &str, code: KeyCode, action: &str) -> Binding {
    Binding {
        context: context.into(),
        code,
        mods: Modifiers::default(),
        action: action.into(),
    }
}

fn from_table(context: &str, h: &oar_data::hotkeys::Hotkey) -> Option<Binding> {
    let (code, _) = key_code(&h.key)?;
    Some(Binding {
        context: context.into(),
        code,
        mods: Modifiers {
            shift: h.shift,
            ctrl: h.ctrl,
            alt: h.alt,
        },
        action: h.action.clone(),
    })
}

/// The keys that work whatever is selected.
pub fn global_bindings(table: Option<&Hotkeys>, wasd: WasdPan) -> Vec<Binding> {
    let mut out = vec![
        bind(GLOBAL, KeyCode::ArrowUp, "pan up"),
        bind(GLOBAL, KeyCode::ArrowDown, "pan down"),
        bind(GLOBAL, KeyCode::ArrowLeft, "pan left"),
        bind(GLOBAL, KeyCode::ArrowRight, "pan right"),
        bind(GLOBAL, KeyCode::Escape, "cancel or menu"),
        bind(GLOBAL, KeyCode::F10, "menu"),
        bind(GLOBAL, KeyCode::Delete, "DELETE_UNIT"),
        bind(GLOBAL, KeyCode::Period, "NEXT_IDLE_VILLAGER"),
    ];
    if wasd.0 {
        out.push(bind(GLOBAL, KeyCode::KeyW, "pan up"));
        out.push(bind(GLOBAL, KeyCode::KeyS, "pan down"));
        out.push(bind(GLOBAL, KeyCode::KeyA, "pan left"));
        out.push(bind(GLOBAL, KeyCode::KeyD, "pan right"));
    }
    if let Some(table) = table {
        // The shared keys the game acts on; DE's list holds more, which the
        // game does not read.
        const USED: [&str; 6] = [
            "CREATE_GROUP",
            "APPEND_GROUP",
            "SELECT_",
            "GOTO_",
            "NEXT_IDLE",
            "ZOOM_",
        ];
        out.extend(
            table
                .shared
                .iter()
                .filter(|h| {
                    USED.iter().any(|u| h.action.starts_with(u)) || h.action == "RESET_ZOOM"
                })
                .filter_map(|h| from_table(GLOBAL, h)),
        );
    }
    out
}

/// The keys of each selection and page.
pub fn context_bindings(table: Option<&Hotkeys>) -> Vec<Binding> {
    let mut out = Vec::new();
    let Some(table) = table else {
        for (code, name) in BUILD_KEYS {
            out.push(bind("villager", code, &format!("build {name}")));
        }
        for (code, name) in TRAIN_KEYS {
            out.push(bind("building", code, &format!("train {name}")));
        }
        for (n, code) in RESEARCH_KEYS.into_iter().enumerate() {
            out.push(bind("building", code, &format!("research {}", n + 1)));
        }
        return out;
    };
    for (panel, keys) in &table.groups {
        // A page of its own (a builder's economic or military buildings) has
        // its own context. The rest share the top page, whose buttons depend
        // on the tech state, so they are checked as shown (see `shown_collisions`).
        for h in keys {
            if let Some(page) = h.context.as_deref() {
                out.extend(from_table(&format!("{panel}:{page}"), h));
            }
        }
    }
    out
}

/// Pairs of actions that share a key in one context, as `(context, a, b)`.
pub fn collisions(table: Option<&Hotkeys>, wasd: WasdPan) -> Vec<(String, String, String)> {
    let global = global_bindings(table, wasd);
    let context = context_bindings(table);
    let mut contexts: Vec<&str> = context.iter().map(|b| b.context.as_str()).collect();
    contexts.sort();
    contexts.dedup();
    let mut out = Vec::new();
    let mut check = |name: &str, list: Vec<&Binding>| {
        for (i, a) in list.iter().enumerate() {
            for b in &list[i + 1..] {
                if (a.code, a.mods) == (b.code, b.mods) && a.action != b.action {
                    let pair = (name.to_string(), a.action.clone(), b.action.clone());
                    if !out.contains(&pair) {
                        out.push(pair);
                    }
                }
            }
        }
    };
    check(GLOBAL, global.iter().collect());
    for name in contexts {
        let own = context.iter().filter(|b| b.context == name);
        check(name, global.iter().chain(own).collect());
    }
    out
}

/// Whether the always-on layer owns this key, so a context key on it must not fire.
pub fn is_global(table: Option<&Hotkeys>, wasd: WasdPan, code: KeyCode, mods: Modifiers) -> bool {
    global_bindings(table, wasd)
        .iter()
        .any(|b| (b.code, b.mods) == (code, mods))
}

/// Pairs of buttons on one page that share a key, as `(a, b)` button names.
pub fn shown_collisions(buttons: &[crate::hud::ActionButton]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (i, a) in buttons.iter().enumerate() {
        for b in &buttons[i + 1..] {
            if !a.key.is_empty() && a.key == b.key {
                out.push((a.name.clone(), b.name.clone()));
            }
        }
    }
    out
}

/// Logs each collision of a loaded table, naming both actions; the first
/// stays in force.
pub fn warn_of_collisions(table: Option<&Hotkeys>, wasd: WasdPan) {
    for (context, a, b) in collisions(table, wasd) {
        warn!("hotkeys: {a} and {b} share a key in {context}; the first one wins");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oar_data::hotkeys::Hotkey;

    fn key(action: &str, key: &str, context: Option<&str>) -> Hotkey {
        Hotkey {
            action: action.into(),
            key: key.into(),
            context: context.map(String::from),
            ..Hotkey::default()
        }
    }

    #[test]
    fn no_two_actions_share_a_key_in_one_context() {
        // The sandbox's own keys never collide, WASD panning on or off.
        for wasd in [WasdPan(false), WasdPan(true)] {
            assert_eq!(collisions(None, wasd), vec![], "sandbox, {wasd:?}");
        }
        // A table with the same letter on two pages is fine; on one page, or on a pan key, not.
        let table = Hotkeys {
            groups: [(
                "villager".to_string(),
                vec![
                    key("HOUSE", "Q", Some("economic")),
                    key("BARRACKS", "Q", Some("military")),
                    key("MILL", "W", Some("economic")),
                    key("FARM", "W", Some("economic")),
                ],
            )]
            .into(),
            commands: vec![key("STOP", "G", None)],
            shared: vec![key("SELECT_GROUP1", "1", None)],
        };
        assert_eq!(
            collisions(Some(&table), WasdPan(false)),
            vec![("villager:economic".into(), "MILL".into(), "FARM".into())]
        );
        let on = collisions(Some(&table), WasdPan(true));
        assert!(on.contains(&("villager:economic".into(), "pan up".into(), "MILL".into())));
        assert!(is_global(
            Some(&table),
            WasdPan(true),
            KeyCode::KeyW,
            Modifiers::default()
        ));
        assert!(!is_global(
            Some(&table),
            WasdPan(false),
            KeyCode::KeyW,
            Modifiers::default()
        ));
    }

    #[test]
    fn the_converted_table_keeps_clear_of_the_camera_and_groups() {
        // Only where a converted data folder exists on this machine. DE's
        // civilisation-only buildings share keys (never shown together), so
        // only the always-on layer is held to no collisions.
        let Ok(home) = std::env::var("HOME") else {
            return;
        };
        let path = std::path::Path::new(&home).join(".local/share/ageofrust/de2-f12/hotkeys.ron");
        let Some(table) = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| ron::from_str::<Hotkeys>(&t).ok())
        else {
            return;
        };
        let global: Vec<String> = global_bindings(Some(&table), WasdPan(false))
            .into_iter()
            .map(|b| b.action)
            .collect();
        let clashes: Vec<_> = collisions(Some(&table), WasdPan(false))
            .into_iter()
            .filter(|(_, a, b)| global.contains(a) || global.contains(b))
            .collect();
        assert_eq!(clashes, vec![]);
    }
}
