//! DE's HUD: the panels of the player's civ style, placed where DE's layout
//! files put them. DE lays out for a 3840 x 2160 canvas; the HUD is authored
//! in 720p units, a third of that, and `UiScale` follows the window height.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy::ui_widgets::Button;
use oar_sim::{PlayerId, Sim};

use crate::skin::{ArtButton, ButtonArt, ButtonState, Skin, StyleArt};
use crate::{AppState, Game, HudNode};

/// Design pixels per layout unit: DE's canvas is three times 720p.
pub const DESIGN: f32 = 3.0;

/// A length given in DE's design pixels.
pub fn d(design: f32) -> Val {
    Val::Px(design / DESIGN)
}

/// How a DE widget's `xorigin` and `yorigin` are meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    TopLeft,
    CentreLeft,
    CentreCentre,
}

/// The absolute node of a widget with DE's origin, size and alignment, in
/// the layout of its parent.
pub fn place(x: f32, y: f32, width: f32, height: f32, align: Align) -> Node {
    let (left, top) = match align {
        Align::TopLeft => (x, y),
        Align::CentreLeft => (x, y - height / 2.0),
        Align::CentreCentre => (x - width / 2.0, y - height / 2.0),
    };
    Node {
        position_type: PositionType::Absolute,
        left: d(left),
        top: d(top),
        width: d(width),
        height: d(height),
        ..default()
    }
}

/// The scale that makes 720 units fill the window height.
pub fn ui_scale_for(window_height: f32) -> f32 {
    (window_height / 720.0).max(0.25)
}

/// Keeps `UiScale` at the window height over 720.
pub fn track_ui_scale(windows: Query<&Window>, mut scale: ResMut<UiScale>) {
    let Some(window) = windows.iter().next() else {
        return;
    };
    let wanted = ui_scale_for(window.height());
    if (scale.0 - wanted).abs() > 1e-3 {
        scale.0 = wanted;
    }
}

/// The ages, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Age {
    Dark,
    Feudal,
    Castle,
    Imperial,
}

impl Age {
    /// The word in DE's file names and in the age bar.
    pub fn word(self) -> &'static str {
        match self {
            Age::Dark => "dark",
            Age::Feudal => "feudal",
            Age::Castle => "castle",
            Age::Imperial => "imperial",
        }
    }

    /// `Dark Age`.
    pub fn title(self) -> String {
        let word = self.word();
        format!("{}{} Age", word[..1].to_uppercase(), &word[1..])
    }

    pub const ALL: [Age; 4] = [Age::Dark, Age::Feudal, Age::Castle, Age::Imperial];
}

/// The age `player` has reached: the latest age technology researched.
pub fn age_of(sim: &Sim, player: PlayerId) -> Age {
    let reached = |name: &str| {
        sim.data()
            .tech_id(name)
            .is_some_and(|t| sim.has_researched(player, t))
    };
    [Age::Imperial, Age::Castle, Age::Feudal]
        .into_iter()
        .find(|a| reached(&format!("{}_age", a.word())))
        .unwrap_or(Age::Dark)
}

/// The file of an age shield: `shield_dark_age_asia_normal.png`.
pub fn shield_file(age: Age, style: &str, state: &str) -> String {
    format!(
        "shield_{}_age_{}_{state}.png",
        age.word(),
        style.to_lowercase()
    )
}

/// What the tooltip of a placeholder button says.
pub const NOT_IMPLEMENTED: &str = "Not implemented yet";

/// A tooltip shown while the mouse is over the node, which needs `Hovered`.
#[derive(Component, Clone, Debug)]
pub struct Tooltip(pub String);

/// The line the tooltips appear in.
#[derive(Component)]
pub struct TooltipLine;

/// Shows the tooltip of the hovered node, if any.
pub fn show_tooltip(
    hovered: Query<(&Hovered, &Tooltip)>,
    mut line: Query<(&mut Text, &mut Visibility), With<TooltipLine>>,
) {
    let Ok((mut text, mut visibility)) = line.single_mut() else {
        return;
    };
    let tip = hovered
        .iter()
        .find(|(h, _)| h.get())
        .map(|(_, t)| t.0.as_str());
    let shown = tip.unwrap_or("");
    if text.0 != shown {
        shown.clone_into(&mut text.0);
    }
    visibility.set_if_neq(if tip.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
}

/// The panel style art of the player's civ, kept while the game runs.
#[derive(Resource)]
pub struct DeStyle(pub StyleArt);

/// The root of the top bar.
#[derive(Component)]
pub struct DeTopBar;

/// The age shield button.
#[derive(Component)]
pub struct AgeShield;

/// A number in the top bar.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarNumber {
    /// A stockpile, by index in food, wood, gold, stone order.
    Stock(usize),
    /// The gatherers of a resource, by the same index.
    Gatherers(usize),
    Idle,
    Population,
    Age,
}

/// The order of the slots in DE's resource panel, as indices into food,
/// wood, gold, stone.
const SLOTS: [(usize, &str); 4] = [(1, "Wood"), (0, "Food"), (2, "Gold"), (3, "Stone")];

fn label(number: BarNumber, size: f32) -> impl Bundle {
    (
        number,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextShadow::default(),
    )
}

/// The top bar in DE's layout: the resource panel with a slot for each
/// resource and the population, the idle villager button, the age shield and
/// the age bar.
pub fn spawn_top_bar(commands: &mut Commands, skin: &Skin, art: &StyleArt) {
    // The strip carries the top edge on to the right of the panel.
    commands.spawn((
        HudNode,
        DespawnOnExit(AppState::Playing),
        ImageNode::new(art.top_strip.clone()).with_mode(NodeImageMode::Tiled {
            tile_x: true,
            tile_y: false,
            stretch_value: 1.0,
        }),
        Node {
            position_type: PositionType::Absolute,
            left: d(1660.0),
            right: px(0.0),
            top: px(0.0),
            height: d(54.0),
            ..default()
        },
    ));
    let frame = skin.icon_button.image(ButtonState::Normal);
    commands
        .spawn((
            DeTopBar,
            HudNode,
            DespawnOnExit(AppState::Playing),
            RelativeCursorPosition::default(),
            ImageNode::new(art.resource_panel.clone()),
            place(0.0, 0.0, 1750.0, 276.0, Align::TopLeft),
        ))
        .with_children(|bar| {
            let slot = |bar: &mut ChildSpawnerCommands,
                        x: f32,
                        icon: Handle<Image>,
                        tip: &str,
                        number: BarNumber,
                        badge: Option<BarNumber>,
                        label_width: f32| {
                bar.spawn((
                    place(x, 57.0, 84.0, 84.0, Align::CentreCentre),
                    ImageNode::new(frame.clone()),
                    Hovered::default(),
                    Tooltip(tip.to_string()),
                ))
                .with_children(|slot| {
                    slot.spawn((
                        ImageNode::new(icon),
                        place(42.0, 42.0, 68.0, 68.0, Align::CentreCentre),
                    ));
                    if let Some(badge) = badge {
                        slot.spawn((
                            Node {
                                justify_content: JustifyContent::End,
                                align_items: AlignItems::End,
                                ..place(16.0, 55.0, 60.0, 32.0, Align::TopLeft)
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child(label(badge, 13.0));
                    }
                });
                bar.spawn((
                    Node {
                        align_items: AlignItems::Center,
                        ..place(x + 51.0, 60.0, label_width, 34.0, Align::CentreLeft)
                    },
                    Pickable::IGNORE,
                ))
                .with_child(label(number, 16.0));
            };
            for (i, (stock, name)) in SLOTS.into_iter().enumerate() {
                slot(
                    bar,
                    57.0 + 200.0 * i as f32,
                    skin.resources[stock].clone(),
                    name,
                    BarNumber::Stock(stock),
                    Some(BarNumber::Gatherers(stock)),
                    100.0,
                );
            }
            slot(
                bar,
                856.0,
                skin.population.clone(),
                "Population",
                BarNumber::Population,
                None,
                130.0,
            );
            // Idle villagers: a button for later, with a count now.
            bar.spawn((
                skin_art_button(skin.idle.clone()),
                place(1080.0, 57.0, 70.0, 70.0, Align::CentreCentre),
                Tooltip(format!(
                    "Idle villagers: {}",
                    NOT_IMPLEMENTED.to_lowercase()
                )),
            ));
            bar.spawn((
                Node {
                    justify_content: JustifyContent::End,
                    ..place(1044.0, 56.0, 60.0, 32.0, Align::TopLeft)
                },
                Pickable::IGNORE,
            ))
            .with_child(label(BarNumber::Idle, 13.0));
            bar.spawn((
                AgeShield,
                skin_art_button(art.shields[0].clone()),
                place(1200.0, 62.0, 141.0, 122.0, Align::CentreCentre),
                Tooltip(format!(
                    "Advance to the next age: {}",
                    NOT_IMPLEMENTED.to_lowercase()
                )),
            ));
            bar.spawn((
                BackgroundColor(Color::BLACK),
                Node {
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..place(1250.0, 57.0, 378.0, 52.0, Align::CentreLeft)
                },
                Pickable::IGNORE,
            ))
            .with_child(label(BarNumber::Age, 17.0));
        });
    commands.spawn((
        TooltipLine,
        HudNode,
        DespawnOnExit(AppState::Playing),
        Text::new(""),
        TextFont::from_font_size(13.0),
        TextShadow::default(),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.75)),
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            left: px(8.0),
            top: d(290.0),
            padding: UiRect::axes(px(6.0), px(3.0)),
            ..default()
        },
        Pickable::IGNORE,
    ));
}

/// A button node that is a picture in four states.
fn skin_art_button(art: ButtonArt) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        ImageNode::new(art.image(ButtonState::Normal)),
        ArtButton(art),
    )
}

/// Fills in the numbers of the top bar and shows the age shield of the age
/// reached.
pub fn update_top_bar(
    game: Res<Game>,
    style: Option<Res<DeStyle>>,
    mut numbers: Query<(&BarNumber, &mut Text)>,
    mut shield: Query<&mut ArtButton, With<AgeShield>>,
) {
    if numbers.is_empty() {
        return;
    }
    let values = crate::hud::top_bar_values(&game.sim, game.player);
    let counts = crate::hud::top_bar_counts(&game.sim, game.player);
    let age = age_of(&game.sim, game.player);
    // The gatherer counts are in the bar's order, wood first.
    let gatherers = |stock: usize| {
        SLOTS
            .iter()
            .position(|&(s, _)| s == stock)
            .map_or(0, |slot| counts.gatherers[slot])
    };
    for (number, mut text) in &mut numbers {
        let new = match *number {
            BarNumber::Stock(i) => values.stockpile[i].clone(),
            BarNumber::Gatherers(i) => gatherers(i).to_string(),
            BarNumber::Idle => counts.idle_villagers.to_string(),
            BarNumber::Population => values.population.clone(),
            BarNumber::Age => age.title(),
        };
        if text.0 != new {
            text.0 = new;
        }
    }
    if let (Some(style), Ok(mut button)) = (style, shield.single_mut()) {
        let index = Age::ALL.iter().position(|&a| a == age).unwrap_or(0);
        let wanted = style.0.shields[index].image(ButtonState::Normal);
        if button.0.image(ButtonState::Normal) != wanted {
            button.0 = style.0.shields[index].clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bevy::prelude::Val;
    use oar_data::GameData;
    use oar_sim::Sim;

    use super::{Age, Align, age_of, d, place, shield_file, ui_scale_for};
    use crate::sandbox;

    #[test]
    fn design_pixels_are_a_third_of_720p_units() {
        assert_eq!(d(300.0), Val::Px(100.0));
    }

    #[test]
    fn a_widget_is_placed_by_its_alignment() {
        // The wood slot: 84 x 84 around (57, 57).
        let n = place(57.0, 57.0, 84.0, 84.0, Align::CentreCentre);
        assert_eq!((n.left, n.top), (d(15.0), d(15.0)));
        assert_eq!((n.width, n.height), (d(84.0), d(84.0)));
        // The age bar: 378 x 52, left edge at 1250, centred on 57.
        let n = place(1250.0, 57.0, 378.0, 52.0, Align::CentreLeft);
        assert_eq!((n.left, n.top), (d(1250.0), d(31.0)));
        let n = place(1044.0, 56.0, 60.0, 32.0, Align::TopLeft);
        assert_eq!((n.left, n.top), (d(1044.0), d(56.0)));
    }

    #[test]
    fn the_ui_follows_the_window_height_from_720() {
        assert_eq!(ui_scale_for(720.0), 1.0);
        assert_eq!(ui_scale_for(1080.0), 1.5);
        assert!(
            ui_scale_for(0.0) > 0.0,
            "a window with no height still scales"
        );
    }

    #[test]
    fn age_shields_are_named_like_des_files() {
        assert_eq!(
            shield_file(Age::Dark, "ASIA", "normal"),
            "shield_dark_age_asia_normal.png"
        );
        assert_eq!(
            shield_file(Age::Imperial, "WEST", "hover"),
            "shield_imperial_age_west_hover.png"
        );
        assert_eq!(Age::Feudal.title(), "Feudal Age");
    }

    #[test]
    fn a_new_player_is_in_the_dark_age() {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        let sim = Sim::new(data.clone(), &sandbox::setup(&data)).unwrap();
        assert_eq!(age_of(&sim, sandbox::LOCAL_PLAYER), Age::Dark);
    }
}
