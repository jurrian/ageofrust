//! DE's HUD: the panels of the player's civ style, placed where DE's layout
//! files put them. DE lays out for a 3840 x 2160 canvas; the HUD is authored
//! in 720p units, a third of that, and `UiScale` follows the window height.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy::ui_widgets::Button;
use oar_sim::{PlayerId, Rejection, Sim};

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
pub fn track_ui_scale(
    windows: Query<&Window>,
    mut scale: ResMut<UiScale>,
    aok: Option<Res<crate::aok_hud::AokHud>>,
) {
    let Some(window) = windows.iter().next() else {
        return;
    };
    let wanted = aok.map_or_else(
        || ui_scale_for(window.height()),
        |a| a.scale_for(window.height()),
    );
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

pub(crate) fn label(number: BarNumber, size: f32) -> impl Bundle {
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
                        .with_child(label(badge, 14.0));
                    }
                });
                bar.spawn((
                    Node {
                        align_items: AlignItems::Center,
                        ..place(x + 51.0, 60.0, label_width, 34.0, Align::CentreLeft)
                    },
                    Pickable::IGNORE,
                ))
                .with_child(label(number, 18.0));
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
                PanelAction::Idle,
                skin_art_button(skin.idle.clone()),
                place(1080.0, 57.0, 70.0, 70.0, Align::CentreCentre),
                Tooltip("Select the next idle villager (.)".to_string()),
            ));
            bar.spawn((
                Node {
                    justify_content: JustifyContent::End,
                    ..place(1044.0, 56.0, 60.0, 32.0, Align::TopLeft)
                },
                Pickable::IGNORE,
            ))
            .with_child(label(BarNumber::Idle, 14.0));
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
            .with_child(label(BarNumber::Age, 19.0));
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
pub(crate) fn skin_art_button(art: ButtonArt) -> impl Bundle {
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
    mut numbers: Query<(&BarNumber, &mut Text, &mut TextColor)>,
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
    // The population number flashes red while the game says houses are needed.
    let full = game.feedback.as_ref().is_some_and(|(m, _)| {
        [Rejection::NeedHouses, Rejection::PopulationLimit]
            .iter()
            .any(|r| *m == r.to_string())
    });
    for (number, mut text, mut color) in &mut numbers {
        let wanted = if full && *number == BarNumber::Population {
            Color::srgb(1.0, 0.2, 0.2)
        } else {
            Color::WHITE
        };
        if color.0 != wanted {
            color.0 = wanted;
        }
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

/// Where DE puts the command grid in the command panel, in design pixels,
/// and the size and spacing of its buttons.
pub const GRID: (f32, f32) = (50.0, 78.0);
pub const GRID_BUTTON: f32 = 80.0;
pub const GRID_GAP: f32 = 14.0;
/// Buttons in a row of the grid.
pub const GRID_COLUMNS: f32 = 5.0;

/// Where the selection panel starts: right after the command panel's frame.
const SELECTION_LEFT: f32 = 540.0;

/// A part of the selection panel.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelPart {
    /// Everything: hidden while nothing is selected.
    Content,
    Name,
    Owner,
    Portrait,
    HpBar,
    HpFill,
    HpText,
    AttackRow,
    AttackText,
    RangeRow,
    RangeText,
    ArmourRow,
    ArmourText,
    Details,
}

/// The grid the queue's icons were built in and what they showed.
type QueueShown = (Option<Entity>, Vec<(String, bool)>);

/// The row of icons of a building's queue.
#[derive(Component)]
pub struct QueueGrid;

/// A queue icon, which cancels its place in the queue when clicked.
#[derive(Component, Clone, Copy)]
pub struct QueueSlot(pub u8);

/// A click on a queue icon cancels that item of the selected building.
pub fn on_queue_click(
    event: On<bevy::ui_widgets::Activate>,
    slots: Query<&QueueSlot>,
    game: Option<ResMut<Game>>,
) {
    let (Ok(slot), Some(mut game)) = (slots.get(event.entity), game) else {
        return;
    };
    let described = game.described();
    let mut ids = described.iter();
    if let (Some(&building), None) = (ids.next(), ids.next()) {
        game.pending
            .push(oar_sim::CommandPayload::CancelProduction {
                building,
                index: slot.0,
            });
    }
}

/// The progress bar on the front item of the queue.
#[derive(Component)]
pub struct QueueProgress;

/// Side of a queue icon and the gap between two, in design pixels.
const QUEUE_ICON: f32 = 64.0;
const QUEUE_GAP: f32 = 8.0;
/// Icons in a row of the queue; the queue holds fifteen.
const QUEUE_COLUMNS: f32 = 8.0;

/// The command panel with the grid for the action buttons, and the
/// selection panel, in the bottom left corner.
pub fn spawn_bottom_left(commands: &mut Commands, skin: &Skin, art: &StyleArt) {
    let corner = |left: f32, width: f32| Node {
        position_type: PositionType::Absolute,
        left: d(left),
        bottom: px(0.0),
        width: d(width),
        height: d(413.0),
        ..default()
    };
    commands
        .spawn((
            HudNode,
            DespawnOnExit(AppState::Playing),
            RelativeCursorPosition::default(),
            ImageNode::new(art.command_panel.clone()),
            corner(0.0, 660.0),
        ))
        .with_children(|panel| {
            panel.spawn((
                crate::action_ui::ActionGrid,
                Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: d(GRID_GAP),
                    row_gap: d(GRID_GAP),
                    align_content: AlignContent::FlexStart,
                    ..place(
                        GRID.0,
                        GRID.1,
                        GRID_COLUMNS * (GRID_BUTTON + GRID_GAP) - GRID_GAP,
                        3.0 * (GRID_BUTTON + GRID_GAP),
                        Align::TopLeft,
                    )
                },
            ));
        });
    commands
        .spawn((
            HudNode,
            DespawnOnExit(AppState::Playing),
            RelativeCursorPosition::default(),
            ImageNode::new(art.selection_panel.clone()),
            corner(SELECTION_LEFT, 1368.0),
        ))
        .with_children(|panel| {
            let text = |part: SelPart, size: f32| {
                (
                    part,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(size),
                        ..default()
                    },
                    TextColor(Color::srgb(0.16, 0.09, 0.04)),
                )
            };
            panel
                .spawn((
                    SelPart::Content,
                    place(0.0, 0.0, 1368.0, 413.0, Align::TopLeft),
                ))
                .with_children(|content| {
                    content
                        .spawn((
                            Node {
                                align_items: AlignItems::Center,
                                ..place(68.0, 114.0, 600.0, 42.0, Align::CentreLeft)
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child(text(SelPart::Name, 19.0));
                    content
                        .spawn((
                            Node {
                                justify_content: JustifyContent::End,
                                align_items: AlignItems::Center,
                                ..place(620.0, 114.0, 560.0, 42.0, Align::CentreLeft)
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child((
                            SelPart::Owner,
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Px(14.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.2, 0.45, 0.95)),
                        ));
                    content.spawn((
                        SelPart::Portrait,
                        ImageNode::default(),
                        place(70.0, 150.0, 120.0, 120.0, Align::TopLeft),
                    ));
                    content
                        .spawn((
                            SelPart::HpBar,
                            BackgroundColor(Color::srgb(0.05, 0.05, 0.05)),
                            place(70.0, 278.0, 120.0, 14.0, Align::TopLeft),
                        ))
                        .with_child((
                            SelPart::HpFill,
                            BackgroundColor(Color::srgb(0.25, 0.7, 0.3)),
                            Node {
                                width: percent(100.0),
                                height: percent(100.0),
                                ..default()
                            },
                        ));
                    content
                        .spawn((
                            Node {
                                align_items: AlignItems::Center,
                                ..place(65.0, 320.0, 200.0, 40.0, Align::CentreLeft)
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child(text(SelPart::HpText, 15.0));
                    let rows = [
                        (SelPart::AttackRow, SelPart::AttackText, 1),
                        (SelPart::RangeRow, SelPart::RangeText, 3),
                        (SelPart::ArmourRow, SelPart::ArmourText, 2),
                    ];
                    for (n, (row, value, icon)) in rows.into_iter().enumerate() {
                        content
                            .spawn((
                                row,
                                place(340.0, 150.0 + 56.0 * n as f32, 200.0, 50.0, Align::TopLeft),
                                Pickable::IGNORE,
                            ))
                            .with_children(|row| {
                                row.spawn((
                                    ImageNode::new(skin.stats[icon].clone()),
                                    place(0.0, 0.0, 50.0, 50.0, Align::TopLeft),
                                ));
                                row.spawn((
                                    Node {
                                        align_items: AlignItems::Center,
                                        ..place(60.0, 0.0, 140.0, 50.0, Align::TopLeft)
                                    },
                                    Pickable::IGNORE,
                                ))
                                .with_child(text(value, 16.0));
                            });
                    }
                    content.spawn((
                        QueueGrid,
                        Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: d(QUEUE_GAP),
                            row_gap: d(QUEUE_GAP),
                            align_content: AlignContent::FlexStart,
                            ..place(
                                580.0,
                                150.0,
                                QUEUE_COLUMNS * (QUEUE_ICON + QUEUE_GAP),
                                2.0 * (QUEUE_ICON + QUEUE_GAP),
                                Align::TopLeft,
                            )
                        },
                    ));
                    content
                        .spawn((
                            Node {
                                align_items: AlignItems::Start,
                                ..place(580.0, 300.0, 600.0, 90.0, Align::TopLeft)
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child(text(SelPart::Details, 15.0));
                });
        });
}

/// The minimap's corner buttons: where DE puts them in its map panel, and
/// what they will do.
const MINIMAP_BUTTONS: [(f32, f32, &str); 4] = [
    (185.0, 129.0, "Flare"),
    (776.0, 129.0, "Player scores"),
    (185.0, 318.0, "Minimap colours"),
    (776.0, 318.0, "Minimap filter"),
];

/// The map panel at the bottom right, around the minimap the game already
/// has, with DE's four corner buttons as placeholders.
pub fn spawn_bottom_right(
    commands: &mut Commands,
    skin: &Skin,
    art: &StyleArt,
    minimap: Option<Entity>,
) {
    let mut panel = commands.spawn((
        HudNode,
        DespawnOnExit(AppState::Playing),
        RelativeCursorPosition::default(),
        ImageNode::new(art.map_panel.clone()),
        Node {
            position_type: PositionType::Absolute,
            right: px(0.0),
            bottom: px(0.0),
            width: d(860.0),
            height: d(413.0),
            ..default()
        },
    ));
    panel.with_children(|panel| {
        for (n, (x, y, tip)) in MINIMAP_BUTTONS.into_iter().enumerate() {
            panel.spawn((
                skin_art_button(skin.minimap_buttons[n].clone()),
                place(x, y, 69.0, 69.0, Align::CentreCentre),
                Tooltip(format!("{tip}: {}", NOT_IMPLEMENTED.to_lowercase())),
            ));
        }
    });
    if let Some(minimap) = minimap {
        let panel = panel.id();
        // The map view sits in the middle of the panel, under the buttons.
        commands
            .entity(minimap)
            .remove::<BackgroundColor>()
            .insert(Node {
                overflow: Overflow::clip(),
                ..place(472.0, 216.0, 720.0, 360.0, Align::CentreCentre)
            });
        commands.entity(panel).insert_children(0, &[minimap]);
    }
}

/// The list of players above the minimap, and a placeholder for the control
/// groups: DE has both; their numbers and groups come later.
pub fn spawn_players(
    commands: &mut Commands,
    skin: &Skin,
    rows: &[crate::hud::PlayerRow],
    local: u8,
    bottom: Val,
    control_groups: bool,
) {
    commands
        .spawn((
            HudNode,
            DespawnOnExit(AppState::Playing),
            Node {
                position_type: PositionType::Absolute,
                right: px(4.0),
                bottom,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::End,
                row_gap: px(2.0),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|list| {
            for row in rows {
                let color =
                    crate::PLAYER_COLORS[usize::from(row.number - 1) % crate::PLAYER_COLORS.len()];
                list.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(4.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|line| {
                    let mut name = row.name.clone();
                    if row.number - 1 != local {
                        name = format!("{name} ({})", row.civ);
                    }
                    line.spawn((
                        Text::new(if row.defeated {
                            format!("{name} (defeated)")
                        } else {
                            name
                        }),
                        TextFont::from_font_size(13.0),
                        TextColor(color),
                    ));
                    line.spawn((
                        BackgroundColor(color),
                        Node {
                            width: px(16.0),
                            height: px(16.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                    ))
                    .with_child((
                        Text::new(row.number.to_string()),
                        TextFont::from_font_size(12.0),
                        TextColor(Color::BLACK),
                    ));
                });
            }
        });
    if !control_groups {
        return;
    }
    // Control groups are not implemented yet: DE's add button, as a placeholder.
    commands.spawn((
        HudNode,
        DespawnOnExit(AppState::Playing),
        Button,
        Hovered::default(),
        ImageNode::new(skin.control_group_add.image(ButtonState::Normal)),
        ArtButton(skin.control_group_add.clone()),
        Tooltip(format!(
            "Control groups: {}",
            NOT_IMPLEMENTED.to_lowercase()
        )),
        Node {
            position_type: PositionType::Absolute,
            right: d(870.0),
            bottom: px(4.0),
            width: d(80.0),
            height: d(80.0),
            ..default()
        },
    ));
}

/// What a button of the menu panel does.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelAction {
    /// Opens or closes the game menu.
    Menu,
    /// Selects the next idle villager.
    Idle,
    /// Nothing yet.
    Later,
}

/// The menu buttons' positions in DE's menu panel, their names and sizes.
const MENU_BUTTONS: [(f32, &str); 5] = [
    (673.0, "Menu (F10)"),
    (586.0, "Settings"),
    (500.0, "Diplomacy"),
    (413.0, "Chat"),
    (325.0, "Objectives"),
];

/// The menu panel at the top right: the menu button, which works, the
/// settings, diplomacy, chat and objectives buttons, and the civ's tech tree
/// button, which are placeholders.
pub fn spawn_top_right(commands: &mut Commands, skin: &Skin, art: &StyleArt, crest: ButtonArt) {
    commands
        .spawn((
            HudNode,
            DespawnOnExit(AppState::Playing),
            RelativeCursorPosition::default(),
            ImageNode::new(art.menu_panel.clone()),
            Node {
                position_type: PositionType::Absolute,
                right: px(0.0),
                top: px(0.0),
                width: d(756.0),
                height: d(276.0),
                ..default()
            },
        ))
        .with_children(|panel| {
            for (n, (x, tip)) in MENU_BUTTONS.into_iter().enumerate() {
                let (action, tip) = if n == 0 {
                    (PanelAction::Menu, tip.to_string())
                } else {
                    (
                        PanelAction::Later,
                        format!("{tip}: {}", NOT_IMPLEMENTED.to_lowercase()),
                    )
                };
                panel.spawn((
                    action,
                    skin_art_button(skin.menu_buttons[n].clone()),
                    place(x, 56.0, 64.0, 64.0, Align::CentreCentre),
                    Tooltip(tip),
                ));
            }
            panel.spawn((
                PanelAction::Later,
                skin_art_button(crest),
                place(166.0, 56.0, 104.0, 104.0, Align::CentreCentre),
                Tooltip(format!("Tech tree: {}", NOT_IMPLEMENTED.to_lowercase())),
            ));
        });
}

/// A click on a button of the menu panel.
pub fn on_panel_button(
    event: On<bevy::ui_widgets::Activate>,
    buttons: Query<&PanelAction>,
    game: Option<ResMut<Game>>,
) {
    let (Ok(action), Some(mut game)) = (buttons.get(event.entity), game) else {
        return;
    };
    match action {
        PanelAction::Menu => game.menu_open = !game.menu_open,
        PanelAction::Idle => crate::input::focus_idle_villager(&mut game),
        PanelAction::Later => {}
    }
}

/// Rebuilds the queue's icons when what is queued changes, and keeps the
/// progress bar of the front one.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
pub fn update_queue(
    mut commands: Commands,
    game: Res<Game>,
    skin: Option<Res<Skin>>,
    mut icons: ResMut<crate::skin::Icons>,
    mut images: ResMut<Assets<Image>>,
    grid: Query<Entity, With<QueueGrid>>,
    mut bars: Query<&mut Node, With<QueueProgress>>,
    mut shown: Local<QueueShown>,
) {
    let (Some(skin), Ok(grid)) = (skin, grid.single()) else {
        return;
    };
    let queue = crate::hud::selection_info(&game.sim, &game.described())
        .map(|i| i.queue)
        .unwrap_or_default();
    let wanted: Vec<(String, bool)> = queue.iter().map(|q| (q.name.clone(), q.tech)).collect();
    if shown.0 != Some(grid) || shown.1 != wanted {
        *shown = (Some(grid), wanted);
        commands.entity(grid).despawn_children();
        commands.entity(grid).with_children(|grid| {
            for (place, item) in queue.iter().enumerate() {
                grid.spawn((
                    Button,
                    QueueSlot(u8::try_from(place).unwrap_or(u8::MAX)),
                    ImageNode::new(skin.icon_button.image(ButtonState::Normal)),
                    Hovered::default(),
                    Tooltip(format!("Cancel {}", item.name.replace('_', " "))),
                    Node {
                        width: d(QUEUE_ICON),
                        height: d(QUEUE_ICON),
                        ..default()
                    },
                ))
                .with_children(|slot| {
                    if let Some(icon) = icons.get(&skin, item.tech, &item.name, &mut images) {
                        slot.spawn((
                            ImageNode::new(icon),
                            place_in(QUEUE_ICON, 6.0),
                            Pickable::IGNORE,
                        ));
                    }
                    if place == 0 {
                        // The front item shows how far it is.
                        slot.spawn((
                            BackgroundColor(Color::srgb(0.05, 0.05, 0.05)),
                            Node {
                                position_type: PositionType::Absolute,
                                left: d(6.0),
                                right: d(6.0),
                                bottom: d(3.0),
                                height: d(8.0),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child((
                            QueueProgress,
                            BackgroundColor(Color::srgb(0.25, 0.7, 0.3)),
                            Node {
                                width: percent(0.0),
                                height: percent(100.0),
                                ..default()
                            },
                        ));
                    }
                });
            }
        });
    }
    if let (Some(front), Ok(mut bar)) = (queue.first(), bars.single_mut()) {
        let wanted = percent(front.percent.unwrap_or(0).clamp(0, 100) as f32);
        if bar.width != wanted {
            bar.width = wanted;
        }
    }
}

/// An icon filling a square slot of `side` design pixels, inset by `inset`.
fn place_in(side: f32, inset: f32) -> Node {
    place(
        inset,
        inset,
        side - 2.0 * inset,
        side - 2.0 * inset,
        Align::TopLeft,
    )
}

/// What [`update_selection`] changes of the selection panel.
type SelTexts<'w, 's> = Query<'w, 's, (&'static SelPart, &'static mut Text)>;

/// Shows what is selected in the selection panel.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
pub fn update_selection(
    game: Res<Game>,
    launch: Res<crate::Launch>,
    skin: Option<Res<Skin>>,
    mut icons: ResMut<crate::skin::Icons>,
    mut images: ResMut<Assets<Image>>,
    mut texts: SelTexts,
    mut visibility: Query<(&SelPart, &mut Visibility)>,
    mut portrait: Query<(&SelPart, &mut ImageNode)>,
    mut fills: Query<(&SelPart, &mut Node)>,
    mut colors: Query<(&SelPart, &mut TextColor)>,
) {
    let Some(skin) = skin else { return };
    let info = crate::hud::selection_info(&game.sim, &game.described());
    let shown = |part: SelPart| match (&info, part) {
        (None, _) => false,
        (Some(i), SelPart::Portrait) => i.portrait.is_some(),
        (Some(i), SelPart::HpBar) => i.hp.is_some(),
        (Some(i), SelPart::AttackRow) => i.attack.is_some(),
        (Some(i), SelPart::RangeRow) => i.attack.is_some_and(|a| a.1 > 0),
        (Some(i), SelPart::ArmourRow) => i.armour.is_some(),
        (Some(_), _) => true,
    };
    for (part, mut v) in &mut visibility {
        v.set_if_neq(if shown(*part) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let Some(info) = info else { return };
    let civ_of =
        |p: u8| crate::hud::pretty(&game.sim.data().civ(game.sim.civ(oar_sim::PlayerId(p))).name);
    let owner = match info.owner {
        Some(p) if p == game.player.0 => format!("{} ({})", launch.name, civ_of(p)),
        Some(p) => format!("Player {} ({})", u16::from(p) + 1, civ_of(p)),
        None => String::new(),
    };
    for (part, mut text) in &mut texts {
        let new = match part {
            SelPart::Name => info.title.clone(),
            SelPart::Owner => owner.clone(),
            SelPart::HpText => info.hp.map_or(String::new(), |(h, m)| format!("{h}/{m}")),
            SelPart::AttackText => info.attack.map_or(String::new(), |a| a.0.to_string()),
            SelPart::RangeText => info.attack.map_or(String::new(), |a| a.1.to_string()),
            SelPart::ArmourText => info
                .armour
                .map_or(String::new(), |a| format!("{}/{}", a.0, a.1)),
            SelPart::Details => {
                let mut lines = info.details.clone();
                lines.extend(
                    info.members
                        .iter()
                        .map(|(name, n)| format!("{n} {}", name.replace('_', " "))),
                );
                lines.join("\n")
            }
            _ => continue,
        };
        if text.0 != new {
            text.0 = new;
        }
    }
    // The owner's name is in the owner's colour.
    if let Some(p) = info.owner {
        let wanted = TextColor(crate::PLAYER_COLORS[usize::from(p) % crate::PLAYER_COLORS.len()]);
        for (part, mut color) in &mut colors {
            if *part == SelPart::Owner && color.0 != wanted.0 {
                *color = wanted;
            }
        }
    }
    for (part, mut image) in &mut portrait {
        if *part != SelPart::Portrait {
            continue;
        }
        if let Some(name) = &info.portrait
            && let Some(handle) = icons.get(&skin, false, name, &mut images)
            && image.image != handle
        {
            image.image = handle;
        }
    }
    for (part, mut node) in &mut fills {
        if *part == SelPart::HpFill
            && let Some((hp, max)) = info.hp
        {
            let wanted = percent(100.0 * hp as f32 / max.max(1) as f32);
            if node.width != wanted {
                node.width = wanted;
            }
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
