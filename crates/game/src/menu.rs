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
    /// Show the page to save the game.
    OpenSave,
    /// Show the page to load a game.
    OpenLoad,
    /// Back to the first page of the in-game menu.
    Back,
    /// Save under the name in the name field.
    SaveAs,
    /// A listed slot: saved over on the save page, loaded on the load page.
    Slot(usize),
    /// Choose the next civilisation in the lobby.
    CycleCiv,
    /// The host starts the game from the lobby.
    StartGame,
    /// The host chooses another number of players.
    CyclePlayers,
    /// The host chooses the next map.
    CycleMap,
    /// Choose the computer's next difficulty level.
    CycleDifficulty,
}

/// The difficulty the computer players of the next single player game play at.
#[derive(Resource, Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct ChosenDifficulty(pub oar_sim::Difficulty);

/// The level after `difficulty`, the easiest after the hardest.
fn next_difficulty(difficulty: oar_sim::Difficulty) -> oar_sim::Difficulty {
    let all = oar_sim::Difficulty::ALL;
    let at = all.iter().position(|&d| d == difficulty).unwrap_or(0);
    all[(at + 1) % all.len()]
}

/// The difficulty button's text, with The Age of Kings' name for the level.
fn difficulty_label(difficulty: oar_sim::Difficulty) -> String {
    format!("  Difficulty: {}  ", difficulty.name())
}

/// Which page of the in-game menu shows.
#[derive(Resource, Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum MenuPage {
    #[default]
    Main,
    Save,
    Load,
}

/// Where the menu saves and loads games.
#[derive(Resource)]
pub struct SavesFolder(pub Option<std::path::PathBuf>);

impl Default for SavesFolder {
    fn default() -> Self {
        SavesFolder(crate::saves::saves_dir())
    }
}

impl SavesFolder {
    fn list(&self) -> Vec<crate::saves::SlotInfo> {
        self.0
            .as_deref()
            .map(|dir| crate::saves::list_slots(dir, &crate::version::full()))
            .unwrap_or_default()
    }
}

/// The save slots the save and load pages list, read when a page opens.
#[derive(Resource, Default)]
struct Slots(Vec<crate::saves::SlotInfo>);

/// How a slot reads in the list: its name, how long the game had run, the
/// version that saved it, and why it cannot be loaded if it cannot.
fn slot_label(slot: &crate::saves::SlotInfo) -> String {
    use oar_sim::save::Compat;
    let Ok(h) = &slot.header else {
        return format!("{} (broken file)", slot.file);
    };
    let minutes = h.tick / u64::from(oar_sim::TICKS_PER_SECOND) / 60;
    let mut text = format!("{}  -  {minutes} min  -  version {}", h.name, h.version);
    match slot.compat {
        Some(Compat::Incompatible { .. }) => text.push_str("  (another major version)"),
        Some(Compat::TooNew { .. }) => text.push_str("  (newer save format)"),
        _ => {}
    }
    text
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
    /// The name to save the game under.
    SaveName,
}

/// Why the last choice failed or the last game ended, shown on the start screen.
#[derive(Resource, Default, Debug)]
pub struct MenuStatus(pub String);

/// The in-game menu panel, and the page it shows.
#[derive(Component)]
struct GameMenu(MenuPage);

/// The status line's text.
#[derive(Component)]
struct StatusLine;

/// Adds the start screen.
pub fn add(app: &mut App) {
    app.init_resource::<MenuStatus>()
        .init_resource::<MenuPage>()
        .init_resource::<Slots>()
        .init_resource::<SavesFolder>()
        .init_resource::<ChosenDifficulty>()
        .add_systems(OnEnter(AppState::Menu), spawn)
        .add_systems(
            Update,
            (show_status, show_difficulty, hover).run_if(in_state(AppState::Menu)),
        )
        .add_systems(
            Update,
            (toggle, show_game_menu, show_status, hover)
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
    difficulty: Res<ChosenDifficulty>,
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
                        // In one row: a button more would push the last
                        // ones off a low window.
                        panel
                            .spawn(Node {
                                column_gap: px(8.0),
                                justify_content: JustifyContent::SpaceBetween,
                                ..default()
                            })
                            .with_children(|row| {
                                button(row, skin, Action::Play, "  Play the sandbox  ");
                                let level = difficulty_label(difficulty.0);
                                button(row, skin, Action::CycleDifficulty, &level);
                            });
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

pub(crate) fn label(panel: &mut ChildSpawnerCommands, text: &str) {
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

pub(crate) fn title(panel: &mut ChildSpawnerCommands, text: &str) {
    panel.spawn((
        Text::new(text),
        TextFont::from_font_size(24.0),
        Node {
            align_self: AlignSelf::Center,
            margin: px(8.0).bottom(),
            ..default()
        },
    ));
}

pub(crate) fn button(
    panel: &mut ChildSpawnerCommands,
    skin: Option<&Skin>,
    action: Action,
    text: &str,
) {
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
    mut page: ResMut<MenuPage>,
    mut slots: ResMut<Slots>,
    folder: Res<SavesFolder>,
    content: Res<crate::content::Content>,
    cameras: Query<(&Transform, &Projection), With<Camera2d>>,
    mut commands: Commands,
    mut notice: ResMut<crate::lobby::Notice>,
    mut difficulty: ResMut<ChosenDifficulty>,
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
        Action::CycleDifficulty => {
            difficulty.0 = next_difficulty(difficulty.0);
            return;
        }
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
            *page = MenuPage::Main;
            next.set(AppState::Menu);
            return;
        }
        Action::OpenSave | Action::OpenLoad | Action::Back => {
            *page = match action {
                Action::OpenSave => MenuPage::Save,
                Action::OpenLoad => MenuPage::Load,
                _ => MenuPage::Main,
            };
            status.0.clear();
            if *page != MenuPage::Main {
                slots.0 = folder.list();
            }
            return;
        }
        Action::CycleCiv => {
            if let Some(mut game) = game {
                crate::lobby::cycle_civ(&mut game);
            }
            return;
        }
        Action::CyclePlayers | Action::CycleMap => {
            if let Some(mut game) = game {
                match action {
                    Action::CyclePlayers => crate::lobby::cycle_players(&mut game, &content),
                    _ => crate::lobby::cycle_map(&mut game, &content),
                }
            }
            return;
        }
        Action::StartGame => {
            if let Some(mut game) = game
                && let Err(e) = crate::lobby::start_hosted(&mut game, &content)
            {
                notice.0 = e;
            }
            return;
        }
        Action::SaveAs | Action::Slot(_) => {
            let Some(game) = game else { return };
            let slot_name = |i: usize| {
                slots
                    .0
                    .get(i)
                    .and_then(|s| s.header.as_ref().ok())
                    .map(|h| h.name.clone())
            };
            match (action, *page) {
                (Action::Slot(i), MenuPage::Load) => {
                    let Some(name) = slot_name(i) else { return };
                    match crate::saves::prepare_load(folder.0.as_deref(), &name, &game.data, None) {
                        Ok(pending) => {
                            commands.insert_resource(pending);
                            *page = MenuPage::Main;
                            status.0.clear();
                            // Entering the state again builds the game from the save.
                            next.set(AppState::Playing);
                        }
                        Err(e) => status.0 = e,
                    }
                }
                _ => {
                    let name = match action {
                        Action::Slot(i) => slot_name(i).unwrap_or_default(),
                        _ => text(Field::SaveName).trim().to_string(),
                    };
                    let camera = cameras
                        .iter()
                        .next()
                        .map_or([0.0, 0.0, 1.0], |(t, p)| crate::saves::camera_of(t, p));
                    status.0 = match save_game(&game, camera, &name, folder.0.as_deref()) {
                        Ok(()) => format!("Saved \"{name}\"."),
                        Err(e) => e,
                    };
                    slots.0 = folder.list();
                }
            }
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

/// Writes the game to the slot `name`.
fn save_game(
    game: &Game,
    camera: [f32; 3],
    name: &str,
    dir: Option<&std::path::Path>,
) -> Result<(), String> {
    if name.is_empty() {
        return Err("Give the save a name.".into());
    }
    let saved_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let file = crate::saves::capture(game, camera, name, saved_at)?;
    let dir = dir.ok_or("There is no saves folder on this system.")?;
    crate::saves::save_slot(dir, &file)
}

fn show_status(status: Res<MenuStatus>, mut line: Query<&mut Text, With<StatusLine>>) {
    if status.is_changed() {
        for mut text in &mut line {
            text.0.clone_from(&status.0);
        }
    }
}

fn show_difficulty(
    difficulty: Res<ChosenDifficulty>,
    buttons: Query<(&MenuButton, &Children)>,
    mut texts: Query<&mut Text>,
) {
    if !difficulty.is_changed() {
        return;
    }
    for (button, children) in &buttons {
        if button.0 != Action::CycleDifficulty {
            continue;
        }
        for &child in children {
            if let Ok(mut text) = texts.get_mut(child) {
                text.0 = difficulty_label(difficulty.0);
            }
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

/// Shows the in-game menu while it is open, on the page that is chosen.
fn show_game_menu(
    mut commands: Commands,
    game: Res<Game>,
    volumes: Res<Volumes>,
    skin: Option<Res<Skin>>,
    mut page: ResMut<MenuPage>,
    slots: Res<Slots>,
    shown: Query<(Entity, &GameMenu)>,
) {
    let skin = skin.as_deref();
    if !game.menu_open {
        page.set_if_neq(MenuPage::Main);
    }
    match (game.menu_open, shown.single()) {
        (true, Ok((menu, GameMenu(on)))) if *on != *page || slots.is_changed() => {
            commands.entity(menu).despawn();
        }
        (true, Err(_)) => {
            let title = match *page {
                MenuPage::Save => "Save game",
                MenuPage::Load => "Load game",
                MenuPage::Main if game.paused() => "Paused",
                MenuPage::Main => "Menu (the game goes on)",
            };
            let can_save = matches!(
                game.net,
                crate::net::Net::Offline | crate::net::Net::Playing(_)
            ) && !game.script;
            let can_load = matches!(game.net, crate::net::Net::Offline) && !game.script;
            let on = *page;
            commands
                .spawn((
                    GameMenu(on),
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
                        width: px(if on == MenuPage::Main { 320.0 } else { 520.0 }),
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
                                match on {
                                    MenuPage::Main => {
                                        button(panel, skin, Action::Resume, "Resume");
                                        if can_save {
                                            button(panel, skin, Action::OpenSave, "Save game");
                                            if can_load {
                                                button(panel, skin, Action::OpenLoad, "Load game");
                                            }
                                        }
                                        volume_rows(panel, &volumes, BUTTON, skin);
                                        button(panel, skin, Action::Leave, "Leave game");
                                        button(panel, skin, Action::Quit, "Quit");
                                    }
                                    MenuPage::Save => {
                                        panel.spawn((
                                            StatusLine,
                                            Text::new(""),
                                            TextFont::from_font_size(14.0),
                                            TextColor(STATUS),
                                        ));
                                        label(panel, "Name");
                                        field(panel, Field::SaveName, "Save", true);
                                        button(panel, skin, Action::SaveAs, "Save");
                                        if !slots.0.is_empty() {
                                            label(panel, "Save over");
                                            slot_buttons(panel, skin, &slots);
                                        }
                                        button(panel, skin, Action::Back, "Back");
                                    }
                                    MenuPage::Load => {
                                        panel.spawn((
                                            StatusLine,
                                            Text::new(""),
                                            TextFont::from_font_size(14.0),
                                            TextColor(STATUS),
                                        ));
                                        if slots.0.is_empty() {
                                            label(panel, "There are no saved games yet.");
                                        } else {
                                            slot_buttons(panel, skin, &slots);
                                        }
                                        button(panel, skin, Action::Back, "Back");
                                    }
                                }
                            });
                    });
                });
        }
        (false, Ok((menu, _))) => commands.entity(menu).despawn(),
        _ => {}
    }
}

/// One button for each of the saves that can be read, newest first.
fn slot_buttons(panel: &mut ChildSpawnerCommands, skin: Option<&Skin>, slots: &Slots) {
    for (i, slot) in slots.0.iter().enumerate().take(12) {
        button(panel, skin, Action::Slot(i), &slot_label(slot));
    }
}
