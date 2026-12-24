//! The buttons of the actions panel: DE's icon buttons for what the
//! selection can build, train and research. A click does what the hotkey does.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};

use crate::hud::{ActionButton, action_buttons};
use crate::input::{ActionKind, perform};
use crate::skin::{ButtonState, IconFrame, Icons, Skin};
use crate::{AppState, Game};

/// Side of an icon button, in DE's design pixels.
const SIZE: f32 = crate::de_hud::GRID_BUTTON;

/// The container the buttons sit in.
#[derive(Component)]
pub struct ActionGrid;

/// An action button: what it does. What it says when hovered is its tooltip.
#[derive(Component, Clone, Debug)]
pub struct ActionNode {
    pub kind: ActionKind,
}

/// How a button is described: `Villager [V], 50 food`.
pub fn label(b: &ActionButton) -> String {
    match b.kind {
        ActionKind::NextPage => return "Next page".into(),
        ActionKind::OpenMenu(menu) => {
            let word = menu.word();
            let key = if b.key.is_empty() {
                String::new()
            } else {
                format!(" [{}]", b.key)
            };
            return format!("{}{} buildings{key}", word[..1].to_uppercase(), &word[1..]);
        }
        ActionKind::CloseMenu => return "Back [Esc]".into(),
        ActionKind::Goods { .. } => return format!("{} for {} gold", b.name, b.cost),
        _ => {}
    }
    let reseed = matches!(b.kind, ActionKind::Reseed(_));
    let mut name = b.name.replace('_', " ");
    if reseed {
        name = format!("Reseed {name}");
    }
    let bell = match b.kind {
        ActionKind::TownBell { ring: true, .. } => Some("Ring town bell"),
        ActionKind::TownBell { ring: false, .. } => Some("Town bell: back to work"),
        ActionKind::BackToWork(_) => Some("Back to work"),
        _ => None,
    };
    if let Some(name) = bell {
        return format!("{name} [{}]", b.key);
    }
    if matches!(b.kind, ActionKind::Unload(_)) {
        return "Unload the garrison".into();
    }
    if let Some(first) = name.get(..1).filter(|_| !reseed) {
        name = first.to_uppercase() + &name[1..];
    }
    let key = if b.key.is_empty() {
        String::new()
    } else {
        format!(" [{}]", b.key)
    };
    let cost = if b.cost.is_empty() {
        String::new()
    } else {
        format!(", {}", b.cost)
    };
    let locked = if b.unlocked {
        ""
    } else {
        " (not available yet)"
    };
    format!("{name}{key}{cost}{locked}")
}

/// The tooltip of a button: its label, and for a technology that the game
/// does not carry out in full yet, that it is not implemented yet. Such a
/// technology can still be researched, for what of it the game does.
fn tooltip(sim: &oar_sim::Sim, player: oar_sim::PlayerId, b: &ActionButton) -> String {
    let mut text = label(b);
    if let ActionKind::Research(_, tech) = b.kind {
        if !b.unlocked {
            let why = sim.missing_requirements(player, tech);
            text = text.replace(" (not available yet)", "");
            if let Some(why) = why {
                text = format!("{text} ({why})");
            }
        }
        if sim.data().tech(tech).unimplemented {
            text = format!("{text} ({})", crate::de_hud::NOT_IMPLEMENTED.to_lowercase());
        }
    }
    text
}

/// The grid the buttons were built in and what they offered, with whether
/// each was affordable and its price.
type Shown = (Option<Entity>, Vec<(ActionKind, bool, String)>);

/// The buttons shown now, on the current page: DE's menus and keys when the
/// converted data has DE's hotkeys, else the plain list.
pub fn visible_buttons(
    game: &Game,
    hotkeys: Option<&oar_data::hotkeys::Hotkeys>,
) -> Vec<ActionButton> {
    let flat = action_buttons(&game.sim, game.player, &game.selected);
    let buttons = match hotkeys {
        Some(keys) => {
            crate::hud::de_buttons(&game.sim, &game.selected, flat, keys, game.build_menu)
        }
        None => flat,
    };
    crate::hud::page_of(&buttons, game.action_page)
}

/// Adds the action buttons' systems and click handler.
pub fn add(app: &mut App) {
    app.init_resource::<Icons>()
        .add_systems(
            Update,
            (sync_buttons, crate::skin::skin_icon_frames)
                .chain()
                .run_if(in_state(AppState::Playing)),
        )
        .add_observer(on_action);
}

/// Rebuilds the buttons when what the selection offers, or what it can
/// afford, changes.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
fn sync_buttons(
    mut commands: Commands,
    game: Res<Game>,
    content: Res<crate::content::Content>,
    wasd: Option<Res<crate::bindings::WasdPan>>,
    skin: Option<Res<Skin>>,
    mut icons: ResMut<Icons>,
    mut images: ResMut<Assets<Image>>,
    grid: Query<Entity, With<ActionGrid>>,
    aok: Option<Res<crate::aok_hud::AokHud>>,
    mut shown: Local<Shown>,
    mut warned: Local<Vec<(String, String)>>,
) {
    let (Some(skin), Ok(grid)) = (skin, grid.single()) else {
        return;
    };
    let mut buttons = visible_buttons(&game, content.hotkeys.as_deref());
    // A key the always-on layer owns does nothing here, so it is not shown.
    let wasd = wasd.map(|w| *w).unwrap_or_default();
    for b in &mut buttons {
        let owned = crate::input::key_code(&b.key).is_some_and(|(code, mods)| {
            crate::bindings::is_global(content.hotkeys.as_deref(), wasd, code, mods)
        });
        if owned {
            b.key.clear();
        }
    }
    for pair in crate::bindings::shown_collisions(&buttons) {
        if !warned.contains(&pair) {
            warn!(
                "hotkeys: {} and {} share a key on one page; the first one wins",
                pair.0, pair.1
            );
            warned.push(pair);
        }
    }
    let wanted: Vec<(ActionKind, bool, String)> = buttons
        .iter()
        .map(|b| (b.kind, b.affordable && b.unlocked, b.cost.clone()))
        .collect();
    if shown.0 == Some(grid) && shown.1 == wanted {
        return;
    }
    *shown = (Some(grid), wanted);
    commands.entity(grid).despawn_children();
    // The buttons' side in pixels: DE's design size, or the Age of Kings' grid.
    let side = aok.map_or(SIZE / crate::de_hud::DESIGN, |a| a.button);
    let k = side * crate::de_hud::DESIGN / SIZE;
    commands.entity(grid).with_children(|grid| {
        let places = crate::hud::grid_places(game.sim.data(), &buttons);
        let market = buttons
            .iter()
            .any(|b| matches!(b.kind, ActionKind::Goods { .. }));
        for (place, b) in places.iter().enumerate() {
            let Some(b) = b else {
                let cell = Node {
                    width: Val::Px(side),
                    height: Val::Px(side),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                };
                let label = crate::hud::MARKET_LABELS
                    .iter()
                    .find(|&&(at, _)| market && at == place);
                let mut cell = grid.spawn(cell);
                if let Some(&(_, word)) = label {
                    cell.with_child((
                        Text::new(word),
                        TextFont::from_font_size(12.0),
                        TextShadow::default(),
                    ));
                }
                continue;
            };
            let tech = matches!(b.kind, ActionKind::Research(..));
            let icon = if matches!(b.kind, ActionKind::NextPage) {
                Some(skin.next_page.clone())
            } else {
                icons.get(&skin, tech, &b.name, &mut images)
            };
            let tint = if b.affordable && b.unlocked {
                Color::WHITE
            } else {
                Color::srgba(0.45, 0.45, 0.45, 0.8)
            };
            grid.spawn((
                ActionNode { kind: b.kind },
                crate::de_hud::Tooltip(tooltip(&game.sim, game.player, b)),
                Button,
                Hovered::default(),
                IconFrame,
                skin.icon_button.node(ButtonState::Normal),
                Node {
                    width: Val::Px(side),
                    height: Val::Px(side),
                    ..default()
                },
            ))
            .with_children(|button| {
                match icon {
                    Some(icon) => {
                        button.spawn((
                            ImageNode::new(icon).with_color(tint),
                            crate::de_hud::place(
                                8.0 * k,
                                8.0 * k,
                                (SIZE - 16.0) * k,
                                (SIZE - 16.0) * k,
                                crate::de_hud::Align::TopLeft,
                            ),
                        ));
                    }
                    None => {
                        // No icon in the data: the name's start stands in.
                        let short: String = b.name.chars().take(4).collect();
                        button.spawn((
                            Text::new(short),
                            TextFont::from_font_size(10.0),
                            TextColor(tint),
                            crate::de_hud::place(
                                6.0 * k,
                                28.0 * k,
                                (SIZE - 12.0) * k,
                                30.0 * k,
                                crate::de_hud::Align::TopLeft,
                            ),
                        ));
                    }
                }
                // The Market shows the price where the key would be.
                let price = matches!(b.kind, ActionKind::Goods { .. });
                let corner = if price { &b.cost } else { &b.key };
                if !corner.is_empty() {
                    button.spawn((
                        Text::new(corner.clone()),
                        TextFont::from_font_size(if price { 11.0 } else { 9.0 }),
                        TextShadow::default(),
                        Node {
                            position_type: PositionType::Absolute,
                            right: crate::de_hud::d(8.0 * k),
                            bottom: crate::de_hud::d(4.0 * k),
                            ..default()
                        },
                    ));
                }
            });
        }
    });
}

/// A click on an action button does the action.
fn on_action(event: On<Activate>, nodes: Query<&ActionNode>, game: Option<ResMut<Game>>) {
    let (Ok(node), Some(mut game)) = (nodes.get(event.entity), game) else {
        return;
    };
    perform(&mut game, node.kind);
}

#[cfg(test)]
mod tests {
    use super::label;
    use crate::hud::ActionButton;
    use crate::input::ActionKind;
    use oar_data::UnitTypeId;

    fn button(name: &str, key: &str, cost: &str) -> ActionButton {
        ActionButton {
            kind: ActionKind::Train(UnitTypeId(0)),
            name: name.into(),
            key: key.into(),
            cost: cost.into(),
            affordable: true,
            unlocked: true,
        }
    }

    #[test]
    fn a_button_is_named_with_its_key_and_cost() {
        assert_eq!(
            label(&button("town_center", "T", "150 wood, 100 stone")),
            "Town center [T], 150 wood, 100 stone"
        );
        assert_eq!(label(&button("villager", "V", "")), "Villager [V]");
    }
}
