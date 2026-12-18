//! The buttons of the actions panel: DE's icon buttons for what the
//! selection can build, train and research. A click does what the hotkey does.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};

use crate::hud::{ActionButton, action_buttons};
use crate::input::{ActionKind, perform};
use crate::skin::{ButtonState, IconFrame, Icons, Skin};
use crate::{AppState, Game};

/// Side of an icon button on screen, in pixels.
const SIZE: f32 = 64.0;

/// The container the buttons sit in.
#[derive(Component)]
pub struct ActionGrid;

/// The line that names the hovered button.
#[derive(Component)]
pub struct ActionHint;

/// An action button: what it does and what it says when hovered.
#[derive(Component, Clone, Debug)]
pub struct ActionNode {
    pub kind: ActionKind,
    pub label: String,
}

/// How a button is described: `Villager [V], 50 food`.
pub fn label(b: &ActionButton) -> String {
    let mut name = b.name.replace('_', " ");
    if let Some(first) = name.get(..1) {
        name = first.to_uppercase() + &name[1..];
    }
    if b.cost.is_empty() {
        format!("{name} [{}]", b.key)
    } else {
        format!("{name} [{}], {}", b.key, b.cost)
    }
}

/// The grid the buttons were built in and what they offered, with whether
/// each was affordable.
type Shown = (Option<Entity>, Vec<(ActionKind, bool)>);

/// Adds the action buttons' systems and click handler.
pub fn add(app: &mut App) {
    app.init_resource::<Icons>()
        .add_systems(
            Update,
            (sync_buttons, show_hint, crate::skin::skin_icon_frames)
                .chain()
                .run_if(in_state(AppState::Playing)),
        )
        .add_observer(on_action);
}

/// Rebuilds the buttons when what the selection offers, or what it can
/// afford, changes.
fn sync_buttons(
    mut commands: Commands,
    game: Res<Game>,
    skin: Option<Res<Skin>>,
    mut icons: ResMut<Icons>,
    mut images: ResMut<Assets<Image>>,
    grid: Query<Entity, With<ActionGrid>>,
    mut shown: Local<Shown>,
) {
    let (Some(skin), Ok(grid)) = (skin, grid.single()) else {
        return;
    };
    let buttons = action_buttons(&game.sim, game.player, &game.selected);
    let wanted: Vec<(ActionKind, bool)> = buttons.iter().map(|b| (b.kind, b.affordable)).collect();
    if shown.0 == Some(grid) && shown.1 == wanted {
        return;
    }
    *shown = (Some(grid), wanted);
    commands.entity(grid).despawn_children();
    commands.entity(grid).with_children(|grid| {
        for b in &buttons {
            let tech = matches!(b.kind, ActionKind::Research(..));
            let icon = icons.get(&skin, tech, &b.name, &mut images);
            let tint = if b.affordable {
                Color::WHITE
            } else {
                Color::srgba(0.45, 0.45, 0.45, 0.8)
            };
            grid.spawn((
                ActionNode {
                    kind: b.kind,
                    label: label(b),
                },
                Button,
                Hovered::default(),
                IconFrame,
                skin.icon_button.node(ButtonState::Normal),
                Node {
                    width: px(SIZE),
                    height: px(SIZE),
                    ..default()
                },
            ))
            .with_children(|button| {
                match icon {
                    Some(icon) => {
                        button.spawn((
                            ImageNode::new(icon).with_color(tint),
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(7.0),
                                top: px(7.0),
                                width: px(SIZE - 14.0),
                                height: px(SIZE - 14.0),
                                ..default()
                            },
                        ));
                    }
                    None => {
                        // No icon in the data: the name's start stands in.
                        let short: String = b.name.chars().take(4).collect();
                        button.spawn((
                            Text::new(short),
                            TextFont::from_font_size(13.0),
                            TextColor(tint),
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(6.0),
                                top: px(22.0),
                                ..default()
                            },
                        ));
                    }
                }
                button.spawn((
                    Text::new(b.key.clone()),
                    TextFont::from_font_size(12.0),
                    TextShadow::default(),
                    Node {
                        position_type: PositionType::Absolute,
                        right: px(6.0),
                        bottom: px(3.0),
                        ..default()
                    },
                ));
            });
        }
    });
}

/// Names the button under the mouse.
fn show_hint(
    buttons: Query<(&Hovered, &ActionNode)>,
    mut hint: Query<&mut Text, With<ActionHint>>,
) {
    let Ok(mut text) = hint.single_mut() else {
        return;
    };
    let new = buttons
        .iter()
        .find(|(h, _)| h.get())
        .map_or("", |(_, n)| n.label.as_str());
    if text.0 != new {
        new.clone_into(&mut text.0);
    }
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
