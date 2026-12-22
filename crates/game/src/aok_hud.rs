//! The Age of Kings' HUD: its own interface pictures (`interfac.drs`, cut by
//! the converter into `ui/aokhud/<width>/`), with the resource strip at the
//! top left, the age and the menu buttons in the top strip, and one panel
//! across the bottom: the command grid in the dark part, the selection and
//! the queue on the parchment, the minimap in the diamond. The layout is in
//! pixels of the picture that fits the window (`U-HUD-2`); `UiScale` makes
//! them the window's.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use oar_data::Ruleset;

use crate::de_hud::{BarNumber, PanelAction, QueueGrid, SelPart, Tooltip, TooltipLine};
use crate::skin::Skin;
use crate::{AppState, Game, HudNode};

/// The sizes of the pictures: width, height.
const SIZES: [(f32, f32); 3] = [(800.0, 600.0), (1024.0, 768.0), (1280.0, 1024.0)];

/// The black number fields of the resource strip, and where its boxes begin.
const FIELDS: [(f32, f32); 5] = [
    (28.0, 76.0),
    (101.0, 153.0),
    (188.0, 230.0),
    (255.0, 305.0),
    (339.0, 384.0),
];
const BOX_STARTS: [f32; 5] = [0.0, 78.0, 155.0, 233.0, 310.0];

/// A rectangle in pixels of the picture: x, y, width, height.
type Rect4 = (f32, f32, f32, f32);

/// Where the parts of the bottom panel are in the picture of each size,
/// measured from its top row: the dark area of the commands, the parchment
/// and the diamond of the minimap.
fn bottom_rects(width: f32) -> (Rect4, Rect4, Rect4) {
    if width < 900.0 {
        (
            (5.0, 9.0, 204.0, 125.0),
            (222.0, 12.0, 278.0, 120.0),
            (511.0, 10.0, 266.0, 133.0),
        )
    } else if width < 1100.0 {
        (
            (28.0, 22.0, 217.0, 135.0),
            (285.0, 12.0, 385.0, 140.0),
            (688.0, 6.0, 325.0, 163.0),
        )
    } else {
        (
            (27.0, 30.0, 285.0, 165.0),
            (350.0, 20.0, 490.0, 185.0),
            (868.0, 10.0, 396.0, 198.0),
        )
    }
}

/// The HUD of the Age of Kings as it is laid out: while it exists, the
/// layout is in the pixels of its picture and the map is seen above the
/// bottom panel.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AokHud {
    /// Width and height of the chosen picture.
    pub size: (f32, f32),
    /// Height of the bottom panel in picture pixels.
    pub bottom: f32,
    /// Side of a button of the command grid.
    pub button: f32,
}

impl AokHud {
    /// The `UiScale` that makes the picture's height the window's.
    pub fn scale_for(&self, window_height: f32) -> f32 {
        (window_height / self.size.1).max(0.25)
    }
}

/// The size of picture that fits a window of this height: the smallest that
/// is not scaled up by more than a tenth.
pub fn size_for(window_height: f32) -> (f32, f32) {
    SIZES
        .into_iter()
        .find(|s| s.1 * 1.1 >= window_height)
        .unwrap_or(SIZES[2])
}

/// The loaded pictures.
struct Art {
    top_left: Handle<Image>,
    top_fill: Handle<Image>,
    left: Handle<Image>,
    mid: Handle<Image>,
    right: Handle<Image>,
    top: f32,
    bottom: f32,
    left_width: f32,
    right_width: f32,
}

fn load_art(skin: &Skin, civ: &str, size: (f32, f32), images: &mut Assets<Image>) -> Option<Art> {
    let ui = skin.panels.parent()?.parent()?;
    let dir = ui.join("aokhud").join(format!("{}", size.0 as u32));
    let n = skin.style_of(civ);
    let mut load = |piece: &str| {
        let image = crate::sprites::load_png(&dir.join(format!("{n}_{piece}.png")))?;
        let dims = (image.width() as f32, image.height() as f32);
        Some((images.add(image), dims))
    };
    let (top_left, top_dims) = load("top_left")?;
    let (top_fill, _) = load("top_fill")?;
    let (left, left_dims) = load("bottom_left")?;
    let (mid, _) = load("bottom_mid")?;
    let (right, right_dims) = load("bottom_right")?;
    Some(Art {
        top_left,
        top_fill,
        left,
        mid,
        right,
        top: top_dims.1,
        bottom: left_dims.1,
        left_width: left_dims.0,
        right_width: right_dims.0,
    })
}

/// A node at a place of the picture, in its pixels.
fn at(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}

/// The side of the command grid's buttons for a dark area `w` wide.
fn button_side(w: f32) -> f32 {
    (w / 5.2).floor()
}

/// Spawns the HUD; `false` when the pictures are not in the converted data.
#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "one function lays out the whole HUD, as de_hud does in parts"
)]
pub fn spawn(
    commands: &mut Commands,
    skin: &Skin,
    civ: &str,
    window_height: f32,
    images: &mut Assets<Image>,
    minimap: Option<Entity>,
    players: &[crate::hud::PlayerRow],
    local: u8,
) -> bool {
    let size = size_for(window_height);
    let Some(art) = load_art(skin, civ, size, images) else {
        return false;
    };
    let (dark, parch, diamond) = bottom_rects(size.0);
    let side = button_side(dark.2);
    commands.insert_resource(AokHud {
        size,
        bottom: art.bottom,
        button: side,
    });
    let width = size.0;
    // The top strip: the resource boxes, the strip that goes on to the
    // right, and what is on them.
    commands
        .spawn((
            HudNode,
            DespawnOnExit(AppState::Playing),
            RelativeCursorPosition::default(),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                right: px(0.0),
                top: px(0.0),
                height: px(art.top),
                ..default()
            },
        ))
        .with_children(|bar| {
            // A picture between two edges is stretched by a node around it.
            bar.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(BOXES),
                    right: px(0.0),
                    top: px(0.0),
                    height: px(art.top),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_child((
                ImageNode::new(art.top_fill.clone()).with_mode(NodeImageMode::Stretch),
                Node {
                    width: percent(100.0),
                    height: percent(100.0),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            bar.spawn((
                ImageNode::new(art.top_left.clone()),
                at(0.0, 0.0, BOXES, art.top),
                Pickable::IGNORE,
            ));
            let numbers = [
                BarNumber::Stock(1),
                BarNumber::Stock(0),
                BarNumber::Stock(2),
                BarNumber::Stock(3),
                BarNumber::Population,
            ];
            let tips = ["Wood", "Food", "Gold", "Stone", "Population"];
            for (i, number) in numbers.into_iter().enumerate() {
                let (from, to) = FIELDS[i];
                bar.spawn((
                    at(BOX_STARTS[i], 0.0, to + 1.0 - BOX_STARTS[i], art.top),
                    Hovered::default(),
                    Tooltip(tips[i].to_string()),
                ));
                bar.spawn((
                    Node {
                        justify_content: JustifyContent::End,
                        align_items: AlignItems::Center,
                        padding: UiRect::right(px(3.0)),
                        ..at(from, 0.0, to - from, art.top)
                    },
                    Pickable::IGNORE,
                ))
                .with_child(crate::de_hud::label(number, 11.0 + (width - 800.0) / 160.0));
            }
            // The age, in the middle.
            bar.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(BOXES + 40.0),
                    right: px(5.0 * (art.top - 1.0) + 12.0),
                    top: px(0.0),
                    height: px(art.top),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_child(crate::de_hud::label(BarNumber::Age, 12.0));
            // The idle villager button, after the boxes.
            let b = art.top - 4.0;
            bar.spawn((
                PanelAction::Idle,
                crate::de_hud::skin_art_button(skin.idle.clone()),
                at(BOXES + 6.0, 2.0, b, b),
                Tooltip("Select the next idle villager (.)".to_string()),
            ));
            bar.spawn((
                Node {
                    justify_content: JustifyContent::End,
                    align_items: AlignItems::End,
                    ..at(BOXES + 6.0, 2.0, b, b)
                },
                Pickable::IGNORE,
            ))
            .with_child(crate::de_hud::label(BarNumber::Idle, 8.0));
            // The menu buttons, at the right: the menu button works.
            let tips = ["Menu (F10)", "Settings", "Diplomacy", "Chat", "Objectives"];
            for (n, tip) in tips.into_iter().enumerate() {
                let (action, tip) = if n == 0 {
                    (PanelAction::Menu, tip.to_string())
                } else {
                    (
                        PanelAction::Later,
                        format!("{tip}: {}", crate::de_hud::NOT_IMPLEMENTED.to_lowercase()),
                    )
                };
                let from_right = 4.0 + (4 - n) as f32 * (b + 3.0);
                bar.spawn((
                    action,
                    crate::de_hud::skin_art_button(skin.menu_buttons[n].clone()),
                    Node {
                        position_type: PositionType::Absolute,
                        right: px(from_right),
                        top: px(2.0),
                        width: px(b),
                        height: px(b),
                        ..default()
                    },
                    Tooltip(tip),
                ));
            }
        });
    commands.spawn((
        TooltipLine,
        HudNode,
        DespawnOnExit(AppState::Playing),
        Text::new(""),
        TextFont::from_font_size(10.0),
        TextShadow::default(),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.75)),
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            left: px(4.0),
            top: px(art.top + 3.0),
            padding: UiRect::axes(px(4.0), px(2.0)),
            ..default()
        },
        Pickable::IGNORE,
    ));
    // The list of players above the bottom panel.
    crate::de_hud::spawn_players(commands, skin, players, local, px(art.bottom + 2.0), false);
    // The bottom panel.
    let panel = commands
        .spawn((
            HudNode,
            DespawnOnExit(AppState::Playing),
            RelativeCursorPosition::default(),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                right: px(0.0),
                bottom: px(0.0),
                height: px(art.bottom),
                ..default()
            },
        ))
        .id();
    commands.entity(panel).with_children(|panel| {
        let (left_w, right_w) = (art.left_width, art.right_width);
        panel
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(left_w),
                    right: px(right_w),
                    top: px(0.0),
                    height: px(art.bottom),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_child((
                ImageNode::new(art.mid.clone()).with_mode(NodeImageMode::Stretch),
                Node {
                    width: percent(100.0),
                    height: percent(100.0),
                    ..default()
                },
                Pickable::IGNORE,
            ));
        panel.spawn((
            ImageNode::new(art.left.clone()),
            at(0.0, 0.0, left_w, art.bottom),
            Pickable::IGNORE,
        ));
        panel.spawn((
            ImageNode::new(art.right.clone()),
            Node {
                position_type: PositionType::Absolute,
                right: px(0.0),
                top: px(0.0),
                width: px(right_w),
                height: px(art.bottom),
                ..default()
            },
            Pickable::IGNORE,
        ));
        // The command grid in the dark area.
        let gap = ((dark.2 - 5.0 * side) / 6.0).floor().max(1.0);
        let grid_w = 5.0 * side + 4.0 * gap;
        let grid_h = 3.0 * side + 2.0 * gap;
        panel.spawn((
            crate::action_ui::ActionGrid,
            Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(gap),
                row_gap: px(gap),
                align_content: AlignContent::FlexStart,
                ..at(
                    dark.0 + (dark.2 - grid_w) / 2.0,
                    dark.1 + (dark.3 - grid_h) / 2.0,
                    grid_w,
                    grid_h,
                )
            },
        ));
        // The selection on the parchment: its edges follow the stretch.
        let k = parch.3 / 135.0;
        let text = |part: SelPart, size: f32| {
            (
                part,
                Text::new(""),
                TextFont::from_font_size(size * k),
                TextColor(Color::srgb(0.16, 0.09, 0.04)),
            )
        };
        let rel = |x: f32, y: f32, w: f32, h: f32| at(x * k, y * k, w * k, h * k);
        panel
            .spawn((
                SelPart::Content,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(parch.0),
                    right: px(width - parch.0 - parch.2),
                    top: px(parch.1 + 5.0),
                    height: px(parch.3 - 5.0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|content| {
                content
                    .spawn((
                        Node {
                            align_items: AlignItems::Center,
                            ..rel(8.0, 3.0, 220.0, 16.0)
                        },
                        Pickable::IGNORE,
                    ))
                    .with_child(text(SelPart::Name, 12.0));
                content
                    .spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            right: px(6.0 * k),
                            top: px(3.0 * k),
                            height: px(16.0 * k),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_child((
                        SelPart::Owner,
                        Text::new(""),
                        TextFont::from_font_size(9.0 * k),
                        TextColor(Color::srgb(0.2, 0.45, 0.95)),
                    ));
                content.spawn((
                    SelPart::Portrait,
                    ImageNode::default(),
                    rel(8.0, 24.0, 50.0, 50.0),
                ));
                content
                    .spawn((
                        SelPart::HpBar,
                        BackgroundColor(Color::srgb(0.05, 0.05, 0.05)),
                        rel(8.0, 78.0, 50.0, 6.0),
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
                            ..rel(8.0, 86.0, 80.0, 14.0)
                        },
                        Pickable::IGNORE,
                    ))
                    .with_child(text(SelPart::HpText, 10.0));
                let rows = [
                    (SelPart::AttackRow, SelPart::AttackText, 1),
                    (SelPart::RangeRow, SelPart::RangeText, 3),
                    (SelPart::ArmourRow, SelPart::ArmourText, 2),
                ];
                for (n, (row, value, icon)) in rows.into_iter().enumerate() {
                    content
                        .spawn((
                            row,
                            rel(70.0, 24.0 + 17.0 * n as f32, 80.0, 15.0),
                            Pickable::IGNORE,
                        ))
                        .with_children(|row| {
                            row.spawn((
                                ImageNode::new(skin.stats[icon].clone()),
                                at(0.0, 0.0, 14.0 * k, 14.0 * k),
                            ));
                            row.spawn((
                                Node {
                                    align_items: AlignItems::Center,
                                    ..at(17.0 * k, 0.0, 62.0 * k, 14.0 * k)
                                },
                                Pickable::IGNORE,
                            ))
                            .with_child(text(value, 10.0));
                        });
                }
                content
                    .spawn((
                        Node {
                            align_items: AlignItems::Start,
                            ..rel(70.0, 78.0, 90.0, 52.0)
                        },
                        Pickable::IGNORE,
                    ))
                    .with_child(text(SelPart::Details, 9.0));
                content.spawn((
                    QueueGrid,
                    Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: px(3.0 * k),
                        row_gap: px(3.0 * k),
                        align_content: AlignContent::FlexStart,
                        ..rel(170.0, 24.0, 6.0 * 33.0, 3.0 * 33.0)
                    },
                ));
            });
        // The minimap in its diamond, and the buttons in the corners.
        let q = (diamond.2 * 0.075).max(16.0);
        let tips = [
            ("Flare", 0.0, 0.0),
            ("Player scores", 1.0, 0.0),
            ("Minimap colours", 0.0, 1.0),
            ("Minimap filter", 1.0, 1.0),
        ];
        for (n, (tip, right, bottom)) in tips.into_iter().enumerate() {
            let mut node = Node {
                position_type: PositionType::Absolute,
                width: px(q),
                height: px(q),
                ..default()
            };
            // The panel's right part is fixed to the window's right edge.
            let edge = width - diamond.0 - diamond.2;
            node.right = px(if right > 0.5 {
                edge + 2.0
            } else {
                edge + diamond.2 - q - 2.0
            });
            if bottom > 0.5 {
                node.bottom = px(6.0);
            } else {
                node.top = px(10.0);
            }
            panel.spawn((
                crate::de_hud::skin_art_button(skin.minimap_buttons[n].clone()),
                node,
                Tooltip(format!(
                    "{tip}: {}",
                    crate::de_hud::NOT_IMPLEMENTED.to_lowercase()
                )),
            ));
        }
    });
    if let Some(minimap) = minimap {
        commands.entity(panel).add_child(minimap);
        commands
            .entity(minimap)
            .remove::<BackgroundColor>()
            .insert(Node {
                position_type: PositionType::Absolute,
                right: px(width - diamond.0 - diamond.2),
                top: px(diamond.1),
                width: px(diamond.2),
                height: px(diamond.3),
                overflow: Overflow::clip(),
                ..default()
            });
    }
    true
}

/// Where the resource boxes end.
pub const BOXES: f32 = 388.0;

/// Whether this game plays by The Age of Kings' rules.
pub fn is_aok(game: &Game) -> bool {
    game.sim.data().ruleset == Ruleset::Aok
}

/// Moves the camera's point of view up, so what it centres on is the middle
/// of the area above the bottom panel. The panel hides what is below it.
pub fn fit_camera(
    windows: Query<&Window>,
    hud: Option<Res<AokHud>>,
    scale: Res<UiScale>,
    mut projection: Single<&mut Projection, With<Camera2d>>,
) {
    let (Some(hud), Some(window)) = (hud, windows.iter().next()) else {
        return;
    };
    let Projection::Orthographic(ortho) = &mut **projection else {
        return;
    };
    let covered = (hud.bottom * scale.0 / window.height()).clamp(0.0, 0.9);
    let wanted = Vec2::new(0.5, 0.5 + covered / 2.0);
    if ortho.viewport_origin != wanted {
        ortho.viewport_origin = wanted;
    }
}

/// Gives the camera its middle back, and the menus their scale.
pub fn leave(mut commands: Commands, mut projection: Query<&mut Projection, With<Camera2d>>) {
    commands.remove_resource::<AokHud>();
    for mut projection in &mut projection {
        if let Projection::Orthographic(ortho) = &mut *projection {
            ortho.viewport_origin = Vec2::new(0.5, 0.5);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_gets_the_picture_that_fits_it() {
        assert_eq!(size_for(600.0).0, 800.0);
        assert_eq!(size_for(720.0).0, 1024.0);
        assert_eq!(size_for(768.0).0, 1024.0);
        assert_eq!(size_for(1080.0).0, 1280.0);
        // The grid's buttons fit the dark area.
        let (dark, _, diamond) = bottom_rects(1024.0);
        assert!(5.0 * button_side(dark.2) <= dark.2);
        assert!((diamond.2 - 2.0 * diamond.3).abs() <= 2.0);
    }
}
