//! The menus: the start screen to play alone, host or join a game, and the
//! in-game menu to resume, leave or quit.

use bevy::input_focus::AutoFocus;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{EditableText, TextCursorStyle};
use bevy::ui::RelativeCursorPosition;
use bevy::ui_widgets::{Activate, Button, TextInput};

use crate::settings::{Volumes, volume_rows};
use crate::skin::{Skin, SkinButton};

use crate::net::{Choice, menu_mode};
use crate::{AppState, Game, HudNode, Launch};

/// The port offered for hosting.
pub const DEFAULT_PORT: u16 = 47000;

const PANEL: Color = Color::srgba(0.08, 0.08, 0.11, 0.95);
const BUTTON: Color = Color::srgb(0.18, 0.22, 0.32);
const BUTTON_HOVERED: Color = Color::srgb(0.26, 0.32, 0.46);
const FIELD: Color = Color::srgb(0.12, 0.12, 0.16);
const BORDER: Color = Color::srgb(0.4, 0.4, 0.5);
const STATUS: Color = Color::srgb(0.95, 0.6, 0.4);

/// What a menu button does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Play the sandbox alone.
    Play,
    /// Host a game on the port field's port.
    Host,
    /// Join the game at the address field's address.
    Join,
    /// Close the game.
    Quit,
    /// Close the in-game menu.
    Resume,
    /// End the game and return to the start screen.
    Leave,
}

/// A button of the menus.
#[derive(Component, Clone, Copy, Debug)]
pub struct MenuButton(pub Action);

/// A text field of the start screen.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    /// The player's name.
    Name,
    /// The port to host on.
    Port,
    /// The address to join.
    Address,
}

/// Why the last choice failed or the last game ended, shown on the start screen.
#[derive(Resource, Default, Debug)]
pub struct MenuStatus(pub String);

/// The in-game menu panel.
#[derive(Component)]
struct GameMenu;

/// The status line's text.
#[derive(Component)]
struct StatusLine;

/// Adds the start screen.
pub fn add(app: &mut App) {
    app.init_resource::<MenuStatus>()
        .add_systems(OnEnter(AppState::Menu), spawn)
        .add_systems(
            Update,
            (show_status, hover).run_if(in_state(AppState::Menu)),
        )
        .add_systems(
            Update,
            (toggle, show_game_menu, hover)
                .chain()
                .before(crate::input::hotkeys)
                .run_if(in_state(AppState::Playing)),
        )
        .add_observer(activate);
}

fn spawn(
    mut commands: Commands,
    launch: Res<Launch>,
    volumes: Res<Volumes>,
    skin: Option<Res<Skin>>,
) {
    let skin = skin.as_deref();
    commands
        .spawn((
            DespawnOnExit(AppState::Menu),
            Node {
                width: percent(100.0),
                height: percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            let mut frame = root.spawn(Node {
                width: px(420.0),
                ..default()
            });
            match skin {
                Some(skin) => frame.insert(skin.panel_node()),
                None => frame.insert(BackgroundColor(PANEL)),
            };
            frame.with_children(|frame| {
                frame
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(10.0),
                        padding: px(28.0).all(),
                        flex_grow: 1.0,
                        ..default()
                    })
                    .with_children(|panel| {
                        panel.spawn((
                            Text::new("ageofrust"),
                            TextFont::from_font_size(40.0),
                            Node {
                                align_self: AlignSelf::Center,
                                ..default()
                            },
                        ));
                        // The version, so a player knows what they run and what
                        // an opponent has to match.
                        panel.spawn((
                            Text::new(crate::version::full()),
                            TextFont::from_font_size(14.0),
                            TextColor(Color::srgb(0.6, 0.6, 0.65)),
                            Node {
                                margin: px(12.0).bottom(),
                                align_self: AlignSelf::Center,
                                ..default()
                            },
                        ));
                        // Below the title, where a long warning is seen: at the
                        // bottom it would run off the window.
                        panel.spawn((
                            StatusLine,
                            Text::new(""),
                            TextFont::from_font_size(14.0),
                            TextColor(STATUS),
                        ));
                        label(panel, "Name");
                        field(panel, Field::Name, &launch.name, true);
                        button(panel, skin, Action::Play, "Play the sandbox");
                        label(panel, "Port");
                        field(panel, Field::Port, &DEFAULT_PORT.to_string(), false);
                        button(panel, skin, Action::Host, "Host a game");
                        label(panel, "Address (host:port)");
                        field(
                            panel,
                            Field::Address,
                            &format!("127.0.0.1:{DEFAULT_PORT}"),
                            false,
                        );
                        button(panel, skin, Action::Join, "Join a game");
                        label(panel, "Sound");
                        volume_rows(panel, &volumes, BUTTON, skin);
                        button(panel, skin, Action::Quit, "Quit");
                    });
            });
        });
}

fn label(panel: &mut ChildSpawnerCommands, text: &str) {
    panel.spawn((
        Text::new(text),
        TextFont::from_font_size(15.0),
        Node {
            margin: px(6.0).top(),
            ..default()
        },
    ));
}

fn field(panel: &mut ChildSpawnerCommands, kind: Field, value: &str, focus: bool) {
    let mut field = panel.spawn((
        kind,
        TextInput,
        EditableText::new(value),
        TextCursorStyle::default(),
        TextFont::from_font_size(18.0),
        Node {
            border: px(1.0).all(),
            padding: px(6.0).all(),
            ..default()
        },
        BackgroundColor(FIELD),
        BorderColor::all(BORDER),
    ));
    if focus {
        field.insert(AutoFocus);
    }
}

fn button(panel: &mut ChildSpawnerCommands, skin: Option<&Skin>, action: Action, text: &str) {
    let mut button = panel.spawn((
        MenuButton(action),
        Button,
        Hovered::default(),
        Node {
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            min_height: px(44.0),
            ..default()
        },
    ));
    match skin {
        Some(skin) => {
            button.insert((
                SkinButton,
                skin.button.node(crate::skin::ButtonState::Normal),
            ));
        }
        None => {
            button.insert(BackgroundColor(BUTTON));
        }
    }
    button.with_child((
        Text::new(text),
        TextFont::from_font_size(18.0),
        TextShadow::default(),
    ));
}

/// Carries out a pressed menu button.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy observer takes its parameters as system params"
)]
fn activate(
    event: On<Activate>,
    buttons: Query<&MenuButton>,
    fields: Query<(&Field, &EditableText)>,
    mut launch: ResMut<Launch>,
    game: Option<ResMut<Game>>,
    mut status: ResMut<MenuStatus>,
    mut next: ResMut<NextState<AppState>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(&MenuButton(action)) = buttons.get(event.entity) else {
        return;
    };
    let text = |kind| {
        fields
            .iter()
            .find(|(f, _)| **f == kind)
            .map(|(_, t)| t.value().to_string())
            .unwrap_or_default()
    };
    let choice = match action {
        Action::Play => Choice::Play,
        Action::Host => Choice::Host,
        Action::Join => Choice::Join,
        Action::Quit => {
            exit.write(AppExit::Success);
            return;
        }
        Action::Resume => {
            if let Some(mut game) = game {
                game.menu_open = false;
            }
            return;
        }
        Action::Leave => {
            next.set(AppState::Menu);
            return;
        }
    };
    match menu_mode(choice, &text(Field::Port), &text(Field::Address)) {
        Ok(mode) => {
            let name = text(Field::Name).trim().to_string();
            launch.mode = mode;
            if !name.is_empty() {
                launch.name = name;
            }
            status.0.clear();
            next.set(AppState::Playing);
        }
        Err(e) => status.0 = e,
    }
}

fn show_status(status: Res<MenuStatus>, mut line: Query<&mut Text, With<StatusLine>>) {
    if status.is_changed() {
        for mut text in &mut line {
            text.0.clone_from(&status.0);
        }
    }
}

#[allow(clippy::type_complexity)]
fn hover(
    mut buttons: Query<
        (&Hovered, &mut BackgroundColor),
        (With<MenuButton>, Without<SkinButton>, Changed<Hovered>),
    >,
) {
    for (hovered, mut color) in &mut buttons {
        color.0 = if hovered.get() {
            BUTTON_HOVERED
        } else {
            BUTTON
        };
    }
}

/// F10 opens and closes the in-game menu, and so does Esc when it is not
/// cancelling a placement.
pub fn toggle(keys: Res<ButtonInput<KeyCode>>, mut game: ResMut<Game>) {
    // Esc first cancels a placement, then leaves a build menu, and only then
    // opens the menu.
    let escape =
        keys.just_pressed(KeyCode::Escape) && game.placing.is_none() && game.build_menu.is_none();
    if keys.just_pressed(KeyCode::F10) || escape {
        game.menu_open = !game.menu_open;
    }
}

/// Shows the in-game menu while it is open.
fn show_game_menu(
    mut commands: Commands,
    game: Res<Game>,
    volumes: Res<Volumes>,
    skin: Option<Res<Skin>>,
    shown: Query<Entity, With<GameMenu>>,
) {
    let skin = skin.as_deref();
    match (game.menu_open, shown.single()) {
        (true, Err(_)) => {
            let title = if game.paused() {
                "Paused"
            } else {
                "Menu (the game goes on)"
            };
            commands
                .spawn((
                    GameMenu,
                    HudNode,
                    RelativeCursorPosition::default(),
                    DespawnOnExit(AppState::Playing),
                    Node {
                        position_type: PositionType::Absolute,
                        width: percent(100.0),
                        height: percent(100.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
                    GlobalZIndex(10),
                ))
                .with_children(|root| {
                    let mut frame = root.spawn(Node {
                        width: px(320.0),
                        ..default()
                    });
                    match skin {
                        Some(skin) => frame.insert(skin.panel_node()),
                        None => frame.insert(BackgroundColor(PANEL)),
                    };
                    frame.with_children(|frame| {
                        frame
                            .spawn(Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: px(10.0),
                                padding: px(24.0).all(),
                                flex_grow: 1.0,
                                ..default()
                            })
                            .with_children(|panel| {
                                panel.spawn((
                                    Text::new(title),
                                    TextFont::from_font_size(24.0),
                                    Node {
                                        align_self: AlignSelf::Center,
                                        margin: px(8.0).bottom(),
                                        ..default()
                                    },
                                ));
                                button(panel, skin, Action::Resume, "Resume");
                                volume_rows(panel, &volumes, BUTTON, skin);
                                button(panel, skin, Action::Leave, "Leave game");
                                button(panel, skin, Action::Quit, "Quit");
                            });
                    });
                });
        }
        (false, Ok(menu)) => commands.entity(menu).despawn(),
        _ => {}
    }
}
