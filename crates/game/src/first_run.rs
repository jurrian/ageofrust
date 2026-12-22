//! The first start without a copy of The Age of Kings to convert: a plain
//! screen asks for the player's own copy (an installed folder, the CD's folder
//! or an ISO file of the disc), converts it with progress text, and starts the
//! game again on the converted data.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use oar_data::Ruleset;

use crate::AppState;

const PANEL: Color = Color::srgba(0.08, 0.08, 0.11, 0.95);
const BUTTON: Color = Color::srgb(0.18, 0.22, 0.32);
const BUTTON_HOVERED: Color = Color::srgb(0.26, 0.32, 0.46);

/// What the screen is doing, shared with the thread that asks and converts.
#[derive(Default)]
struct Work {
    /// A file dialog is open or a conversion runs: the buttons wait.
    busy: bool,
    /// The conversion finished: the game starts again.
    done: bool,
    /// The last progress line or the reason a choice failed.
    message: String,
}

/// The screen's state.
#[derive(Resource)]
struct FirstRun {
    work: Arc<Mutex<Work>>,
}

#[derive(Component, Clone, Copy)]
enum Choice {
    Folder,
    Iso,
    Quit,
}

#[derive(Component)]
struct StatusText;

/// Adds the screen, shown in [`AppState::FirstRun`].
pub fn add(app: &mut App, _ruleset: Ruleset) {
    app.insert_resource(FirstRun {
        work: Arc::default(),
    })
    .add_systems(OnEnter(AppState::FirstRun), spawn)
    .add_systems(
        Update,
        (show_status, hover, restart_when_done).run_if(in_state(AppState::FirstRun)),
    )
    .add_observer(activate);
}

fn spawn(mut commands: Commands) {
    commands
        .spawn((
            DespawnOnExit(AppState::FirstRun),
            Node {
                width: percent(100.0),
                height: percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: px(560.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(12.0),
                    padding: px(28.0).all(),
                    ..default()
                },
                BackgroundColor(PANEL),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("The Age of Kings is needed"),
                    TextFont::from_font_size(30.0),
                ));
                panel.spawn((
                    Text::new(
                        "ageofrust plays by the rules of The Age of Kings and needs your own copy of the game: \
                         the folder it is installed in, the CD or its folder, or an ISO file of your own disc. \
                         Nothing of it is stored in the game's files; it is converted once into your user data folder.\n\n\
                         The instructions are in the README, in the section \"Getting The Age of Kings\".",
                    ),
                    TextFont::from_font_size(16.0),
                ));
                button(panel, Choice::Folder, "Choose folder…");
                button(panel, Choice::Iso, "Choose ISO file…");
                button(panel, Choice::Quit, "Quit");
                panel.spawn((
                    StatusText,
                    Text::new(""),
                    TextFont::from_font_size(15.0),
                    TextColor(Color::srgb(0.95, 0.8, 0.5)),
                ));
            });
        });
}

fn button(panel: &mut ChildSpawnerCommands, choice: Choice, text: &str) {
    panel
        .spawn((
            choice,
            Button,
            Hovered::default(),
            BackgroundColor(BUTTON),
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                min_height: px(44.0),
                ..default()
            },
        ))
        .with_child((Text::new(text), TextFont::from_font_size(18.0)));
}

type Hovering = (With<Choice>, Changed<Hovered>);

fn hover(mut buttons: Query<(&Hovered, &mut BackgroundColor), Hovering>) {
    for (hovered, mut color) in &mut buttons {
        color.0 = if hovered.get() {
            BUTTON_HOVERED
        } else {
            BUTTON
        };
    }
}

fn show_status(first: Res<FirstRun>, mut text: Query<&mut Text, With<StatusText>>) {
    let message = first
        .work
        .lock()
        .map(|w| w.message.clone())
        .unwrap_or_default();
    for mut text in &mut text {
        if text.0 != message {
            text.0.clone_from(&message);
        }
    }
}

fn activate(
    event: On<Activate>,
    buttons: Query<&Choice>,
    first: Res<FirstRun>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(&choice) = buttons.get(event.entity) else {
        return;
    };
    if matches!(choice, Choice::Quit) {
        exit.write(AppExit::Success);
        return;
    }
    {
        let Ok(mut work) = first.work.lock() else {
            return;
        };
        if work.busy {
            return;
        }
        work.busy = true;
        work.message.clear();
    }
    let work = first.work.clone();
    std::thread::spawn(move || {
        let say = |line: String| {
            if let Ok(mut w) = work.lock() {
                w.message = line;
            }
        };
        let dialog = rfd::FileDialog::new().set_title("The Age of Kings");
        let picked: Option<PathBuf> = match choice {
            Choice::Folder => dialog.pick_folder(),
            _ => dialog
                .add_filter("ISO image of the disc", &["iso", "ISO"])
                .pick_file(),
        };
        let Some(picked) = picked else {
            if let Ok(mut w) = work.lock() {
                w.busy = false;
            }
            return;
        };
        say(format!(
            "Converting {}: this takes a few minutes…",
            picked.display()
        ));
        let result = crate::content::convert_chosen_aok(&picked, &mut |line| {
            eprintln!("{line}");
            say(line);
        });
        if let Ok(mut w) = work.lock() {
            match result {
                Ok(()) => w.done = true,
                Err(e) => {
                    eprintln!("{e}");
                    w.message = e;
                    w.busy = false;
                }
            }
        }
    });
}

/// After the conversion the game starts again, now with converted data.
fn restart_when_done(first: Res<FirstRun>, mut exit: MessageWriter<AppExit>) {
    if first.work.lock().is_ok_and(|w| w.done) {
        match std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .args(std::env::args().skip(1))
                .spawn()
        }) {
            Ok(_) => {
                exit.write(AppExit::Success);
            }
            Err(e) => {
                if let Ok(mut w) = first.work.lock() {
                    w.done = false;
                    w.busy = false;
                    w.message = format!("The game is converted; start it again ({e}).");
                }
            }
        }
    }
}
