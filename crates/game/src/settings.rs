//! Player settings kept between runs: sound volumes, changed in the menus.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use serde::{Deserialize, Serialize};

/// A volume channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Master,
    Music,
    Effects,
    Ambience,
}

impl Channel {
    pub const ALL: [Channel; 4] = [
        Channel::Master,
        Channel::Music,
        Channel::Effects,
        Channel::Ambience,
    ];

    fn label(self) -> &'static str {
        match self {
            Channel::Master => "Volume",
            Channel::Music => "Music",
            Channel::Effects => "Sound effects",
            Channel::Ambience => "Ambience",
        }
    }
}

/// The highest volume step.
pub const MAX_STEP: u8 = 10;

/// Volume steps, 0 (silent) to [`MAX_STEP`].
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Volumes {
    pub master: u8,
    pub music: u8,
    pub effects: u8,
    pub ambience: u8,
}

impl Default for Volumes {
    fn default() -> Self {
        Volumes {
            master: 8,
            music: 6,
            effects: 8,
            ambience: 6,
        }
    }
}

impl Volumes {
    pub fn step(&self, channel: Channel) -> u8 {
        match channel {
            Channel::Master => self.master,
            Channel::Music => self.music,
            Channel::Effects => self.effects,
            Channel::Ambience => self.ambience,
        }
    }

    /// Moves a channel `delta` steps, within 0 to [`MAX_STEP`].
    pub fn change(&mut self, channel: Channel, delta: i8) {
        let step = match channel {
            Channel::Master => &mut self.master,
            Channel::Music => &mut self.music,
            Channel::Effects => &mut self.effects,
            Channel::Ambience => &mut self.ambience,
        };
        *step = step.saturating_add_signed(delta).min(MAX_STEP);
    }

    /// The linear gain of a channel, master volume included.
    pub fn gain(&self, channel: Channel) -> f32 {
        let fraction = |step: u8| f32::from(step.min(MAX_STEP)) / f32::from(MAX_STEP);
        let master = fraction(self.master);
        match channel {
            Channel::Master => master,
            _ => master * fraction(self.step(channel)),
        }
    }
}

/// What `settings.ron` holds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub volumes: Volumes,
    /// W, A, S and D pan the camera too. Off, they stay free for hotkeys;
    /// the arrow keys always pan.
    pub wasd_pan: bool,
}

/// Where settings live: the platform's config folder.
pub fn settings_path() -> Option<PathBuf> {
    let env = |k: &str| std::env::var(k).ok();
    let base = match std::env::consts::OS {
        "windows" => PathBuf::from(env("APPDATA")?),
        "macos" => PathBuf::from(env("HOME")?).join("Library/Application Support"),
        _ => match env("XDG_CONFIG_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(env("HOME")?).join(".config"),
        },
    };
    Some(base.join("ageofrust").join("settings.ron"))
}

/// The settings in `path`, or the defaults when it is missing or unreadable.
pub fn load(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| ron::from_str(&text).ok())
        .unwrap_or_default()
}

/// Writes the settings to `path`, creating its folder.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = ron::ser::to_string_pretty(settings, ron::ser::PrettyConfig::default())
        .map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

/// Where the running game saves its settings; `None` keeps them in memory,
/// as with `--mute` or in tests.
#[derive(Resource, Clone, Default)]
pub struct SettingsFile(pub Option<PathBuf>);

/// A − or + button of a volume row.
#[derive(Component, Clone, Copy)]
pub struct VolumeButton(pub Channel, pub i8);

/// The text of a volume row.
#[derive(Component, Clone, Copy)]
pub struct VolumeLabel(pub Channel);

fn row_text(volumes: &Volumes, channel: Channel) -> String {
    format!(
        "{}  {}%",
        channel.label(),
        u32::from(volumes.step(channel)) * 100 / u32::from(MAX_STEP)
    )
}

/// Adds one row per channel to a menu panel.
pub fn volume_rows(
    panel: &mut ChildSpawnerCommands,
    volumes: &Volumes,
    button_color: Color,
    skin: Option<&crate::skin::Skin>,
) {
    for channel in Channel::ALL {
        panel
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(8.0),
                ..default()
            })
            .with_children(|row| {
                for (delta, text) in [(-1, "-"), (1, "+")] {
                    if delta == 1 {
                        row.spawn((
                            VolumeLabel(channel),
                            Text::new(row_text(volumes, channel)),
                            TextFont::from_font_size(16.0),
                            Node {
                                flex_grow: 1.0,
                                ..default()
                            },
                        ));
                    }
                    let mut button = row.spawn((
                        VolumeButton(channel, delta),
                        Button,
                        bevy::picking::hover::Hovered::default(),
                        Node {
                            width: px(36.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            padding: px(4.0).all(),
                            ..default()
                        },
                    ));
                    match skin {
                        Some(skin) => {
                            button.insert((
                                crate::skin::SkinButton,
                                skin.button.node(crate::skin::ButtonState::Normal),
                            ));
                        }
                        None => {
                            button.insert(BackgroundColor(button_color));
                        }
                    }
                    button.with_child((Text::new(text), TextFont::from_font_size(18.0)));
                }
            });
    }
}

/// Changes a volume when its button is pressed and saves the settings.
pub fn press_volume(
    event: On<Activate>,
    buttons: Query<&VolumeButton>,
    mut volumes: ResMut<Volumes>,
    file: Res<SettingsFile>,
    wasd: Option<Res<crate::bindings::WasdPan>>,
) {
    let Ok(&VolumeButton(channel, delta)) = buttons.get(event.entity) else {
        return;
    };
    volumes.change(channel, delta);
    if let Some(path) = &file.0
        && let Err(e) = save(
            path,
            &Settings {
                volumes: *volumes,
                wasd_pan: wasd.is_some_and(|w| w.0),
            },
        )
    {
        warn!("settings not saved to {}: {e}", path.display());
    }
}

/// Keeps the volume rows' text up to date.
pub fn show_volumes(volumes: Res<Volumes>, mut labels: Query<(&VolumeLabel, &mut Text)>) {
    for (label, mut text) in &mut labels {
        let wanted = row_text(&volumes, label.0);
        if text.0 != wanted {
            text.0 = wanted;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Channel, MAX_STEP, Settings, Volumes, load, save};

    #[test]
    fn volumes_stay_in_range_and_include_the_master() {
        let mut v = Volumes::default();
        v.change(Channel::Music, 20);
        assert_eq!(v.music, MAX_STEP);
        v.change(Channel::Music, -30);
        assert_eq!(v.music, 0);
        assert_eq!(v.gain(Channel::Music), 0.0);
        v.music = 5;
        v.master = 10;
        assert!((v.gain(Channel::Music) - 0.5).abs() < 1e-6);
        v.master = 5;
        assert!((v.gain(Channel::Music) - 0.25).abs() < 1e-6);
        assert!((v.gain(Channel::Master) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn settings_survive_a_save_and_bad_files_give_the_defaults() {
        let dir = std::env::temp_dir().join(format!("oar-settings-{}", std::process::id()));
        let path = dir.join("nested").join("settings.ron");
        assert_eq!(load(&path), Settings::default(), "missing file");
        let mut settings = Settings::default();
        settings.volumes.music = 2;
        save(&path, &settings).unwrap();
        assert_eq!(load(&path), settings);
        std::fs::write(&path, "garbage").unwrap();
        assert_eq!(load(&path), Settings::default());
        std::fs::write(&path, "(volumes: (music: 3))").unwrap();
        assert_eq!(load(&path).volumes.music, 3, "missing fields keep defaults");
        assert_eq!(load(&path).volumes.master, Volumes::default().master);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
