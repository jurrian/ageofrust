//! Camera control, selection and orders.

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, MonitorSelection, PrimaryWindow, WindowMode};
use std::collections::BTreeSet;

use oar_core::{Phys2, Tile};
use oar_data::{TechId, UnitTypeId};
use oar_sim::grid::footprint_tiles;
use oar_sim::{CommandPayload, PlayerId, Sim, UnitId};

use crate::fog::Fog;
use crate::{Game, PointerOverUi, view};

/// Camera pan speed in screen pixels per second at zoom 1.
const PAN_SPEED: f32 = 900.0;
/// How close to the window's edge, in logical pixels, the pointer scrolls
/// (U-SCROLL-1).
const EDGE_MARGIN: f32 = 4.0;
/// Drags shorter than this, in screen pixels, count as clicks.
const CLICK_SLOP: f32 = 6.0;
/// Two clicks within this many seconds, and `CLICK_SLOP * 2` pixels, are a double click.
const DOUBLE_CLICK_SECS: f64 = 0.4;

/// The last click that selected an own unit: when, where, and which type.
#[derive(Default)]
pub struct LastClick(Option<(f64, Vec2, UnitTypeId)>);

/// A double click on an own unit selects every unit of the same type that
/// is inside `view` (`units` are own units as id, type and screen position).
fn same_type_in_view(
    units: impl IntoIterator<Item = (UnitId, UnitTypeId, Vec2)>,
    view: Rect,
    clicked: UnitTypeId,
) -> Vec<UnitId> {
    units
        .into_iter()
        .filter(|&(_, t, at)| t == clicked && view.contains(at))
        .map(|(id, _, _)| id)
        .collect()
}

/// Which way the pointer at `at` scrolls a window of `size`: -1, 0 or 1 on
/// each axis, y up. As in The Age of Kings the two axes add up, so a corner
/// scrolls both ways at full speed.
fn edge_direction(at: Vec2, size: Vec2) -> Vec2 {
    let side = |at: f32, size: f32| {
        if at < EDGE_MARGIN {
            -1.0
        } else if at >= size - EDGE_MARGIN {
            1.0
        } else {
            0.0
        }
    };
    Vec2::new(side(at.x, size.x), -side(at.y, size.y))
}

/// The pointer's part of the scrolling. As in The Age of Kings, the HUD does
/// not stop it, and it rests while a mouse button is held or another window
/// has the focus.
fn edge_scroll(window: &Window, buttons: &ButtonInput<MouseButton>) -> Vec2 {
    if !window.focused || buttons.any_pressed([MouseButton::Left, MouseButton::Right]) {
        return Vec2::ZERO;
    }
    window
        .cursor_position()
        .map_or(Vec2::ZERO, |at| edge_direction(at, window.size()))
}

/// Keeps the pointer inside the window while a match is played, so that it
/// stops at the edges and scrolls there. The game menu, the lobby, leaving the
/// match and switching to another window free it.
pub fn confine_cursor(
    game: Option<Res<Game>>,
    window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
) {
    let (window, mut options) = window.into_inner();
    // macOS cannot confine; bevy would lock the pointer in place instead.
    let confine = !cfg!(target_os = "macos")
        && window.focused
        && game.is_some_and(|g| !g.menu_open && !g.in_lobby());
    let wanted = if confine {
        CursorGrabMode::Confined
    } else {
        CursorGrabMode::None
    };
    if options.grab_mode != wanted {
        options.grab_mode = wanted;
    }
}

/// Pans with the arrow keys (and WASD when the settings ask for it) and with
/// the pointer at the window's edges, zooms with the mouse wheel.
#[allow(clippy::too_many_arguments)]
pub fn camera(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut wheel: MessageReader<MouseWheel>,
    content: Res<crate::content::Content>,
    wasd: Option<Res<crate::bindings::WasdPan>>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
) {
    let (mut transform, mut projection) = camera.into_inner();
    let Projection::Orthographic(ortho) = &mut *projection else {
        return;
    };

    let mut dir = Vec2::ZERO;
    // The letters pan only when asked for, and not as part of Ctrl+ or Alt+ keys.
    let letters = wasd.is_some_and(|w| w.0)
        && !keys.any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
        ]);
    for (letter, arrow, d) in [
        (KeyCode::KeyW, KeyCode::ArrowUp, Vec2::Y),
        (KeyCode::KeyS, KeyCode::ArrowDown, Vec2::NEG_Y),
        (KeyCode::KeyA, KeyCode::ArrowLeft, Vec2::NEG_X),
        (KeyCode::KeyD, KeyCode::ArrowRight, Vec2::X),
    ] {
        if keys.pressed(arrow) || (letters && keys.pressed(letter)) {
            dir += d;
        }
    }
    let pan = dir.normalize_or_zero() + edge_scroll(&window, &buttons);
    transform.translation += (pan * PAN_SPEED * ortho.scale * time.delta_secs()).extend(0.0);

    for event in wheel.read() {
        let lines = match event.unit {
            MouseScrollUnit::Line => event.y,
            MouseScrollUnit::Pixel => event.y / 40.0,
        };
        ortho.scale = (ortho.scale * 0.9f32.powf(lines)).clamp(0.25, 4.0);
    }

    // DE's zoom keys: ZOOM_IN2, ZOOM_OUT2 and RESET_ZOOM.
    if let Some(table) = content.hotkeys.as_deref() {
        let held = Modifiers {
            shift: keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight),
            ctrl: keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight),
            alt: keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight),
        };
        let pressed = |action: &str| {
            table.shared(action).is_some_and(|h| {
                let wanted = Modifiers {
                    shift: h.shift,
                    ctrl: h.ctrl,
                    alt: h.alt,
                };
                key_code(&h.key).is_some_and(|(code, _)| keys.just_pressed(code)) && wanted == held
            })
        };
        if pressed("ZOOM_IN2") {
            ortho.scale = (ortho.scale * 0.9).clamp(0.25, 4.0);
        }
        if pressed("ZOOM_OUT2") {
            ortho.scale = (ortho.scale / 0.9).clamp(0.25, 4.0);
        }
        if pressed("RESET_ZOOM") {
            ortho.scale = 1.0;
        }
    }
}

/// F11 switches between a window and full screen, in the menus too.
pub fn toggle_fullscreen(
    keys: Res<ButtonInput<KeyCode>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if keys.just_pressed(KeyCode::F11) {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}

/// Keeps the middle of the view on the map, as The Age of Kings does
/// (`004aca30`), however it was moved: keys, edges or the minimap.
pub fn keep_view_on_map(
    game: Res<Game>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&mut Transform, &Projection), With<Camera2d>>,
) {
    let (mut transform, projection) = camera.into_inner();
    let Projection::Orthographic(ortho) = projection else {
        return;
    };
    // The middle of what is seen is off the camera's place when the bottom
    // panel covers part of the window.
    let offset = (Vec2::splat(0.5) - ortho.viewport_origin) * window.size() * ortho.scale;
    let center = transform.translation.truncate() + offset;
    let map = game.sim.map();
    let kept = view::on_map(center, map.width(), map.height());
    // Only a real move marks the camera changed.
    if kept.distance(center) > 0.01 {
        transform.translation = (kept - offset).extend(transform.translation.z);
    }
}

/// Where a left-button drag started, in world (screen-space) coordinates.
#[derive(Default)]
pub struct DragStart(Option<Vec2>);

/// Left click selects the clicked own unit; left drag selects own units in the box.
#[allow(clippy::too_many_arguments)]
pub fn select(
    buttons: Res<ButtonInput<MouseButton>>,
    mut drag: Local<DragStart>,
    mut last: Local<LastClick>,
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    cursor: Cursor,
    over_ui: Res<PointerOverUi>,
    mut game: ResMut<Game>,
    mut cues: ResMut<crate::audio::Cues>,
    mut gizmos: Gizmos,
) {
    // A drag starts only in the world, but may end over the HUD.
    if game.placing.is_some() || (over_ui.0 && drag.0.is_none()) {
        return;
    }
    let Some(pos) = cursor.world() else {
        return;
    };
    if buttons.just_pressed(MouseButton::Left) {
        drag.0 = Some(pos);
    }
    let Some(start) = drag.0 else {
        return;
    };
    let rect = Rect::from_corners(start, pos);
    if buttons.pressed(MouseButton::Left) {
        gizmos.rect_2d(
            Isometry2d::from_translation(rect.center()),
            rect.size(),
            Color::WHITE,
        );
        return;
    }
    drag.0 = None;

    let game = &mut *game;
    let own = game
        .sim
        .units()
        .iter()
        .filter(|u| u.owner == Some(game.player));
    let is_click = rect.width().max(rect.height()) < CLICK_SLOP;
    let mut picked: Vec<_> = if is_click {
        pick_own(&game.sim, game.player, pos).into_iter().collect()
    } else {
        own.clone()
            .filter(|u| rect.contains(view::screen_of(u.pos)))
            .map(|u| u.id)
            .collect()
    };
    // A second click on the same type, soon and near, takes all of that type on screen.
    let now = time.elapsed_secs_f64();
    let clicked_type = picked
        .first()
        .and_then(|&id| game.sim.unit(id))
        .map(|u| u.unit_type);
    let previous = last.0.take();
    if is_click && let Some(t) = clicked_type {
        let double = previous.is_some_and(|(at, p, pt)| {
            pt == t && now - at <= DOUBLE_CLICK_SECS && p.distance(pos) <= CLICK_SLOP * 2.0
        });
        if double {
            if let Some(view) = cursor.view() {
                picked = same_type_in_view(
                    own.map(|u| (u.id, u.unit_type, view::screen_of(u.pos))),
                    view,
                    t,
                );
            }
            if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
                picked.extend(game.selected.iter().copied());
            }
        } else {
            last.0 = Some((now, pos, t));
        }
    }
    if let Some(first) = picked.first().and_then(|&id| game.sim.unit(id)) {
        voice(&mut cues, game, first.id, crate::audio::Occasion::Select);
    }
    // A click on something that is not the player's, and that they see,
    // shows its figures without selecting it.
    let clicked = rect.width().max(rect.height()) < CLICK_SLOP;
    game.inspected = if picked.is_empty() && clicked {
        pick_any(&game.sim, &game.fog, game.player, pos)
    } else {
        None
    };
    game.selected = picked.into_iter().collect();
    game.action_page = 0;
    game.build_menu = None;
}

/// Queues `unit`'s sound for `occasion`, in its owner's voice.
pub(crate) fn voice(
    cues: &mut crate::audio::Cues,
    game: &Game,
    unit: UnitId,
    occasion: crate::audio::Occasion,
) {
    if let Some(unit) = game.sim.unit(unit) {
        let civ = crate::audio::civ_of(&game.sim, &game.setup, unit.owner);
        cues.push(&game.sim.type_of(unit).name, civ, occasion);
    }
}

/// The player's own unit drawn under the screen position `at`, if any.
///
/// A unit is clicked on its body, which stands above its position on the
/// ground; a building on any tile of its footprint. A unit in front of a
/// building wins, and of several units the one nearest the click.
pub fn pick_own(sim: &Sim, player: PlayerId, at: Vec2) -> Option<UnitId> {
    pick_where(sim, at, |u| u.owner == Some(player))
}

/// The unit among those `accept`s whose body or footprint is under the
/// screen position `at`: a unit on its body, a building or resource on its
/// footprint; units in front win, then the one nearest the click.
fn pick_where(sim: &Sim, at: Vec2, accept: impl Fn(&oar_sim::Unit) -> bool) -> Option<UnitId> {
    let tile = view::phys_of(at).tile();
    sim.units()
        .iter()
        .filter(|u| accept(u))
        .filter_map(|u| {
            let feet = view::screen_of(u.pos);
            match sim.type_of(u).footprint {
                Some(size) => footprint_tiles(u.pos.tile(), size)
                    .any(|t| t == tile)
                    .then_some((u.id, f32::MAX)),
                None => {
                    let d = at - feet;
                    let on_body =
                        d.x.abs() <= BODY_HALF_WIDTH && (-BODY_BELOW..=BODY_ABOVE).contains(&d.y);
                    on_body.then(|| {
                        let middle = Vec2::new(0.0, BODY_ABOVE / 2.0);
                        (u.id, (d - middle).length_squared())
                    })
                }
            }
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

/// Any unit, building or resource the player sees under the screen position
/// `at`, whoever it belongs to: for looking at, not for giving orders.
pub fn pick_any(sim: &Sim, fog: &Fog, player: PlayerId, at: Vec2) -> Option<UnitId> {
    pick_where(sim, at, |u| fog.shows(sim, player, u))
}

/// The player's building under `at` that holds some of the `selected` units,
/// if any: where a right click sends them inside.
pub fn pick_garrison(
    sim: &Sim,
    player: PlayerId,
    at: Phys2,
    selected: &BTreeSet<UnitId>,
) -> Option<UnitId> {
    let tile = at.tile();
    sim.units()
        .iter()
        .filter(|b| b.owner == Some(player) && b.is_complete())
        .filter(|b| {
            let size = sim.type_of(b).footprint.unwrap_or(1);
            footprint_tiles(b.pos.tile(), size).any(|t| t == tile)
        })
        .find(|b| {
            sim.type_of(b).garrison.as_ref().is_some_and(|g| {
                selected
                    .iter()
                    .filter_map(|&id| sim.unit(id))
                    .any(|u| g.takes(u.unit_type))
            })
        })
        .map(|b| b.id)
}

/// How far a unit's body reaches, in screen pixels at normal zoom: half its
/// width, and below and above its position on the ground.
const BODY_HALF_WIDTH: f32 = 20.0;
const BODY_BELOW: f32 = 10.0;
const BODY_ABOVE: f32 = 60.0;

/// Right click on a resource site sends the selected gatherers there and the
/// other selected units next to it; elsewhere it orders a move.
pub fn order(
    buttons: Res<ButtonInput<MouseButton>>,
    cursor: Cursor,
    over_ui: Res<PointerOverUi>,
    mut game: ResMut<Game>,
    mut cues: ResMut<crate::audio::Cues>,
) {
    if over_ui.0
        || !buttons.just_pressed(MouseButton::Right)
        || game.selected.is_empty()
        || game.placing.is_some()
    {
        return;
    }
    let Some(pos) = cursor.world() else {
        return;
    };
    let target = view::phys_of(pos);
    // Selected buildings that train set their gather point there.
    let trainers: Vec<UnitId> = game
        .selected
        .iter()
        .copied()
        .filter(|&id| {
            game.sim.unit(id).is_some_and(|u| {
                u.owner == Some(game.player) && !game.sim.type_of(u).train_ids.is_empty()
            })
        })
        .collect();
    let mut walk: Vec<UnitId> = game
        .selected
        .iter()
        .copied()
        .filter(|id| !trainers.contains(id))
        .collect();
    // A unit under the cursor, such as a sheep beside the town centre, wins
    // over the building whose tiles the click is on.
    let under = pick_any(&game.sim, &game.fog, game.player, pos);
    if !trainers.is_empty() {
        // On an object, The Age of Kings records the object's own position,
        // not where on its picture the click was (`005c56b0`).
        let at = under
            .and_then(|id| game.sim.unit(id))
            .map_or(target, |u| u.pos);
        game.pending.push(CommandPayload::SetGatherPoint {
            buildings: trainers.clone(),
            at,
        });
    }
    if let Some(building) = pick_garrison(&game.sim, game.player, target, &game.selected)
        .filter(|&b| under.is_none_or(|u| u == b))
    {
        // Units a building holds go inside; the others walk to it.
        let takes = |id: &UnitId| {
            game.sim.unit(*id).is_some_and(|u| {
                game.sim
                    .type_of(game.sim.unit(building).expect("picked building exists"))
                    .garrison
                    .as_ref()
                    .is_some_and(|g| g.takes(u.unit_type))
            })
        };
        let (inside, rest): (Vec<UnitId>, Vec<UnitId>) = walk.iter().partition(|id| takes(id));
        game.pending.push(CommandPayload::Garrison {
            units: inside,
            building,
        });
        walk = rest;
    } else if let Some((farm, at, builders)) =
        under.and_then(|clicked| rebuild_order(&game.sim, game.player, clicked, &walk))
    {
        // A right click on one's dead farm rebuilds it ("Right-click to
        // rebuild this Farm", AoK string 3930): a new farm is placed over it.
        walk.retain(|id| !builders.contains(id));
        game.pending.push(CommandPayload::Build {
            units: builders,
            unit_type: farm,
            at,
        });
    } else if let Some(clicked) = pick_any(&game.sim, &game.fog, game.player, pos).filter(|_| {
        // With AoK's data every unit lists its tasks: the right-click follows them.
        game.selected.iter().all(|&id| {
            game.sim
                .unit(id)
                .is_some_and(|u| !game.sim.type_of(u).tasks.is_empty())
        })
    }) {
        walk = order_by_tasks(&mut game, clicked, walk);
    } else if let Some(animal) = pick_animal(&game.sim, &game.fog, game.player, target) {
        // Hunters hunt it; other fighters attack it; the rest walk.
        let hunters;
        let attack;
        (hunters, attack, walk) = animal_orders(&game.sim, &game.selected, animal);
        if !hunters.is_empty() {
            game.pending.push(CommandPayload::Gather {
                units: hunters,
                target: animal,
            });
        }
        if !attack.is_empty() {
            game.pending.push(CommandPayload::Attack {
                units: attack,
                target: animal,
            });
        }
    } else if let Some(enemy) = pick_enemy(&game.sim, &game.fog, game.player, target) {
        let attack;
        (attack, walk) = split_attackers(&game.sim, &game.selected);
        if !attack.is_empty() {
            game.pending.push(CommandPayload::Attack {
                units: attack,
                target: enemy,
            });
        }
        // Monks with all their faith convert what the player's rules allow.
        if game.sim.may_convert(game.player, enemy) {
            let (monks, rest): (Vec<UnitId>, Vec<UnitId>) = walk
                .into_iter()
                .partition(|&id| game.sim.is_ready_to_convert(id));
            walk = rest;
            if !monks.is_empty() {
                game.pending.push(CommandPayload::Convert {
                    units: monks,
                    target: enemy,
                });
            }
        }
    } else if let Some(building) = pick_damaged_building(&game.sim, game.player, target) {
        let (builders, rest): (Vec<UnitId>, Vec<UnitId>) =
            game.selected.iter().copied().partition(|&id| {
                game.sim
                    .unit(id)
                    .is_some_and(|u| !game.sim.type_of(u).build_ids.is_empty())
            });
        walk = rest;
        if !builders.is_empty() {
            game.pending.push(CommandPayload::Repair {
                units: builders,
                target: building,
            });
        }
    } else if let Some(relic) =
        pick_relic(&game.sim, &game.fog, game.player, target, &game.selected)
    {
        let (monks, rest): (Vec<UnitId>, Vec<UnitId>) =
            game.selected.iter().copied().partition(|&id| {
                game.sim
                    .unit(id)
                    .is_some_and(|u| game.sim.type_of(u).lifts.is_some())
            });
        walk = rest;
        if !monks.is_empty() {
            game.pending.push(CommandPayload::PickUp {
                units: monks,
                relic,
            });
        }
    } else if let Some(house) = pick_relic_house(&game.sim, game.player, target, &game.selected) {
        let (monks, rest): (Vec<UnitId>, Vec<UnitId>) =
            game.selected.iter().copied().partition(|&id| {
                game.sim
                    .unit(id)
                    .is_some_and(|u| game.sim.type_of(u).deposits.is_some())
            });
        walk = rest;
        if !monks.is_empty() {
            game.pending.push(CommandPayload::Deposit {
                units: monks,
                building: house,
            });
        }
    } else if let Some(market) =
        pick_trade_building(&game.sim, &game.fog, game.player, target, &game.selected)
    {
        let (traders, rest): (Vec<UnitId>, Vec<UnitId>) =
            game.selected.iter().copied().partition(|&id| {
                game.sim.unit(id).is_some_and(|u| {
                    game.sim.type_of(u).trader.as_ref().is_some_and(|t| {
                        game.sim
                            .unit(market)
                            .is_some_and(|m| t.between == game.sim.type_of(m).name)
                    })
                })
            });
        walk = rest;
        if !traders.is_empty() {
            game.pending.push(CommandPayload::Trade {
                units: traders,
                market,
            });
        }
    } else if let Some(wounded) = pick_wounded_friend(&game.sim, game.player, target) {
        let (healers, rest): (Vec<UnitId>, Vec<UnitId>) =
            game.selected.iter().copied().partition(|&id| {
                id != wounded
                    && game
                        .sim
                        .unit(id)
                        .is_some_and(|u| game.sim.type_of(u).healer.is_some())
            });
        walk = rest;
        if !healers.is_empty() {
            game.pending.push(CommandPayload::Heal {
                units: healers,
                target: wounded,
            });
        }
    } else if let Some(site) = pick_target(&game.sim, &game.fog, game.player, target) {
        let gather;
        (gather, walk) = split_gatherers(&game.sim, &game.selected, site);
        if !gather.is_empty() {
            game.pending.push(CommandPayload::Gather {
                units: gather,
                target: site,
            });
        }
    }
    if !walk.is_empty() {
        game.pending.push(CommandPayload::Move {
            units: walk,
            target,
        });
    }
    if let Some(&first) = game.selected.first() {
        voice(&mut cues, &game, first, crate::audio::Occasion::Command);
    }
}

/// What the mouse cursor shows over the world: the picture of what a right
/// click there would do for the selected units.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CursorKind {
    #[default]
    Pointer,
    Attack,
    Gather,
    Build,
    Garrison,
}

impl CursorKind {
    /// The name of the converted cursor image.
    pub fn file(self) -> &'static str {
        match self {
            CursorKind::Pointer => "pointer",
            CursorKind::Attack => "attack",
            CursorKind::Gather => "gather",
            CursorKind::Build => "build",
            CursorKind::Garrison => "garrison",
        }
    }
}

/// The cursor for the screen position `pos`, deciding by the rules of
/// [`order`]: the same pickers, so the cursor shows what a right click does.
/// Nothing selected shows the pointer, as in The Age of Kings.
pub fn cursor_kind(
    sim: &Sim,
    fog: &Fog,
    player: PlayerId,
    selected: &BTreeSet<UnitId>,
    pos: Vec2,
) -> CursorKind {
    if selected.is_empty() {
        return CursorKind::Pointer;
    }
    let at = view::phys_of(pos);
    let under = pick_any(sim, fog, player, pos);
    if pick_garrison(sim, player, at, selected).is_some_and(|b| under.is_none_or(|u| u == b)) {
        return CursorKind::Garrison;
    }
    let tasked = selected.iter().all(|&id| {
        sim.unit(id)
            .is_some_and(|u| !sim.type_of(u).tasks.is_empty())
    });
    let builders = || {
        selected
            .iter()
            .filter_map(|&id| sim.unit(id))
            .any(|u| !sim.type_of(u).build_ids.is_empty())
    };
    if let Some(clicked) = under.filter(|_| tasked) {
        let damaged_own = sim.unit(clicked).is_some_and(|b| {
            let t = sim.type_of(b);
            b.owner == Some(player) && t.footprint.is_some() && (!b.is_complete() || b.hp < t.hp)
        });
        let kinds = selected
            .iter()
            .filter_map(|&id| sim.task_for(id, clicked))
            .map(|r| r.kind);
        let mut best = CursorKind::Pointer;
        for k in kinds {
            let kind = match k {
                5 | 110 | 21 | 121 => CursorKind::Gather,
                7..=9 | 125 => CursorKind::Attack,
                101 | 106 => CursorKind::Build,
                _ => CursorKind::Pointer,
            };
            // Fighting wins over working when the selection mixes both.
            if best == CursorKind::Pointer || kind == CursorKind::Attack {
                best = kind;
            }
        }
        if best == CursorKind::Pointer && damaged_own && builders() {
            best = CursorKind::Build;
        }
        return best;
    }
    if let Some(animal) = pick_animal(sim, fog, player, at) {
        let (hunters, attack, _) = animal_orders(sim, selected, animal);
        return if !hunters.is_empty() {
            CursorKind::Gather
        } else if !attack.is_empty() {
            CursorKind::Attack
        } else {
            CursorKind::Pointer
        };
    }
    if pick_enemy(sim, fog, player, at).is_some() {
        let (attack, _) = split_attackers(sim, selected);
        return if attack.is_empty() {
            CursorKind::Pointer
        } else {
            CursorKind::Attack
        };
    }
    if pick_damaged_building(sim, player, at).is_some() && builders() {
        return CursorKind::Build;
    }
    if let Some(site) = pick_target(sim, fog, player, at)
        && !split_gatherers(sim, selected, site).0.is_empty()
    {
        return CursorKind::Gather;
    }
    CursorKind::Pointer
}

/// The resource site the player sees whose footprint contains `at`, if any.
pub fn pick_target(sim: &Sim, fog: &Fog, player: PlayerId, at: Phys2) -> Option<UnitId> {
    let tile = at.tile();
    sim.units()
        .iter()
        .filter(|u| u.supply_left.is_some_and(|n| n > 0) && fog.shows(sim, player, u))
        .find(|u| {
            let size = sim.type_of(u).footprint.unwrap_or(1);
            footprint_tiles(u.pos.tile(), size).any(|t| t == tile)
        })
        .map(|u| u.id)
}

/// How a right-click on an animal sorts the selection: the hunters that
/// hunt it, the units that attack it, and those that only walk to it.
pub fn animal_orders(
    sim: &Sim,
    selected: &BTreeSet<UnitId>,
    animal: UnitId,
) -> (Vec<UnitId>, Vec<UnitId>, Vec<UnitId>) {
    let (hunters, rest): (Vec<UnitId>, Vec<UnitId>) = selected.iter().copied().partition(|&id| {
        sim.unit(id).is_some_and(|u| {
            sim.type_of(u)
                .gatherer
                .as_ref()
                .is_some_and(|g| g.hunt.is_some())
        })
    });
    // Nobody attacks their own livestock: the others walk to it.
    if sim.unit(animal).is_some_and(|a| a.owner.is_some()) {
        return (hunters, Vec::new(), rest);
    }
    let rest: BTreeSet<UnitId> = rest.into_iter().collect();
    let (attack, walk) = split_attackers(sim, &rest);
    (hunters, attack, walk)
}

/// A live animal the player sees under `at`: gaia's, or the player's own
/// livestock, which a villager can slaughter.
pub fn pick_animal(sim: &Sim, fog: &Fog, player: PlayerId, at: Phys2) -> Option<UnitId> {
    sim.units()
        .iter()
        .filter(|u| {
            u.owner.is_none_or(|o| o == player)
                && u.hp > 0
                && sim.type_of(u).animal.is_some()
                && fog.shows(sim, player, u)
        })
        .find(|u| {
            (u.pos - at).length() <= sim.type_of(u).radius.max(oar_core::Fixed::from_ratio(1, 2))
        })
        .map(|u| u.id)
}

/// Another player's unit the player sees under `at`: inside a building's
/// footprint, or within a unit's radius.
pub fn pick_enemy(sim: &Sim, fog: &Fog, player: PlayerId, at: Phys2) -> Option<UnitId> {
    let tile = at.tile();
    sim.units()
        .iter()
        .filter(|u| u.owner.is_some_and(|o| o != player) && fog.shows(sim, player, u))
        .find(|u| {
            let t = sim.type_of(u);
            match t.footprint {
                Some(size) => footprint_tiles(u.pos.tile(), size).any(|f| f == tile),
                None => (u.pos - at).length() <= t.radius,
            }
        })
        .map(|u| u.id)
}

/// Sends each of `units` to do to `clicked` what the first of its tasks that
/// accepts it says (`Sim::task_for`); returns those with no task for it, which
/// walk there. Repairing a damaged building of one's own is not a listed task.
fn order_by_tasks(game: &mut Game, clicked: UnitId, units: Vec<UnitId>) -> Vec<UnitId> {
    let mut groups: std::collections::BTreeMap<u16, Vec<UnitId>> = Default::default();
    let mut rest = Vec::new();
    let damaged_own = game.sim.unit(clicked).is_some_and(|b| {
        let t = game.sim.type_of(b);
        b.owner == Some(game.player) && t.footprint.is_some() && (!b.is_complete() || b.hp < t.hp)
    });
    for id in units {
        let kind = game.sim.task_for(id, clicked).map(|r| r.kind);
        let builder = game
            .sim
            .unit(id)
            .is_some_and(|u| !game.sim.type_of(u).build_ids.is_empty());
        let healer = game
            .sim
            .unit(id)
            .is_some_and(|u| game.sim.type_of(u).healer.is_some());
        let wounded = game
            .sim
            .unit(clicked)
            .is_some_and(|w| w.owner == Some(game.player))
            && game.sim.may_heal(clicked);
        // The data's trade task takes any building of its kind; the
        // executable trades only with another player's.
        let kind = kind.filter(|&k| {
            k != 111
                || game
                    .sim
                    .unit(clicked)
                    .is_some_and(|m| m.owner != Some(game.player))
        });
        match kind {
            Some(k) => groups.entry(k).or_default().push(id),
            None if damaged_own && builder => groups.entry(106).or_default().push(id),
            // Healing, like garrisoning and repair, is no pick of the task list.
            None if wounded && healer && id != clicked => groups.entry(105).or_default().push(id),
            None => rest.push(id),
        }
    }
    for (kind, units) in groups {
        let payload = match kind {
            5 | 110 | 21 | 121 => CommandPayload::Gather {
                units,
                target: clicked,
            },
            7 | 8 | 9 | 125 => CommandPayload::Attack {
                units,
                target: clicked,
            },
            101 | 106 => CommandPayload::Repair {
                units,
                target: clicked,
            },
            104 => CommandPayload::Convert {
                units,
                target: clicked,
            },
            105 => CommandPayload::Heal {
                units,
                target: clicked,
            },
            111 => CommandPayload::Trade {
                units,
                market: clicked,
            },
            132 => CommandPayload::PickUp {
                units,
                relic: clicked,
            },
            136 => CommandPayload::Deposit {
                units,
                building: clicked,
            },
            _ => {
                rest.extend(units);
                continue;
            }
        };
        game.pending.push(payload);
    }
    rest
}

/// The relic the player sees under `at`, if a selected monk can lift it.
fn pick_relic(
    sim: &Sim,
    fog: &Fog,
    player: PlayerId,
    at: Phys2,
    selected: &BTreeSet<UnitId>,
) -> Option<UnitId> {
    let lifts = selected
        .iter()
        .filter_map(|&id| sim.unit(id))
        .any(|u| sim.type_of(u).lifts.is_some());
    if !lifts {
        return None;
    }
    sim.units()
        .iter()
        .filter(|u| u.owner.is_none() && sim.type_of(u).relic && fog.shows(sim, player, u))
        .find(|u| {
            (u.pos - at).length() <= sim.type_of(u).radius.max(oar_core::Fixed::from_ratio(1, 2))
        })
        .map(|u| u.id)
}

/// The finished Monastery of the player's under `at`, if a selected monk
/// carries a relic that goes there.
fn pick_relic_house(
    sim: &Sim,
    player: PlayerId,
    at: Phys2,
    selected: &BTreeSet<UnitId>,
) -> Option<UnitId> {
    let tile = at.tile();
    sim.units()
        .iter()
        .filter(|b| b.owner == Some(player) && b.is_complete())
        .filter(|b| {
            footprint_tiles(b.pos.tile(), sim.type_of(b).footprint.unwrap_or(1)).any(|t| t == tile)
        })
        .find(|b| {
            selected.iter().filter_map(|&id| sim.unit(id)).any(|u| {
                sim.type_of(u)
                    .deposits
                    .as_ref()
                    .is_some_and(|d| d.target == sim.type_of(b).name)
            })
        })
        .map(|b| b.id)
}

/// The other player's finished building under `at`, seen by the player, that
/// a selected trade cart or cog trades with.
fn pick_trade_building(
    sim: &Sim,
    fog: &Fog,
    player: PlayerId,
    at: Phys2,
    selected: &BTreeSet<UnitId>,
) -> Option<UnitId> {
    let tile = at.tile();
    sim.units()
        .iter()
        .filter(|b| b.owner.is_some_and(|o| o != player) && b.is_complete())
        .filter(|b| fog.shows(sim, player, b))
        .filter(|b| {
            footprint_tiles(b.pos.tile(), sim.type_of(b).footprint.unwrap_or(1)).any(|t| t == tile)
        })
        .find(|b| {
            selected.iter().filter_map(|&id| sim.unit(id)).any(|u| {
                sim.type_of(u)
                    .trader
                    .as_ref()
                    .is_some_and(|t| t.between == sim.type_of(b).name)
            })
        })
        .map(|b| b.id)
}

/// The finished, damaged building of the player's whose footprint holds `at`.
fn pick_damaged_building(sim: &Sim, player: PlayerId, at: Phys2) -> Option<UnitId> {
    let tile = at.tile();
    sim.units()
        .iter()
        .filter(|u| u.owner == Some(player))
        .find(|u| {
            let t = sim.type_of(u);
            // A foundation is helped to be built; a finished building is repaired.
            (!u.is_complete() || u.hp < t.hp)
                && t.footprint
                    .is_some_and(|size| footprint_tiles(u.pos.tile(), size).any(|f| f == tile))
        })
        .map(|u| u.id)
}

/// The wounded unit of the player's, not a building, under `at`, if any.
fn pick_wounded_friend(sim: &Sim, player: PlayerId, at: Phys2) -> Option<UnitId> {
    sim.units()
        .iter()
        .filter(|u| u.owner == Some(player) && sim.may_heal(u.id))
        .find(|u| (u.pos - at).length() <= sim.type_of(u).radius)
        .map(|u| u.id)
}

/// Splits `units` into those that can attack and the rest.
fn split_attackers(sim: &Sim, units: &BTreeSet<UnitId>) -> (Vec<UnitId>, Vec<UnitId>) {
    units.iter().copied().partition(|&id| {
        sim.unit(id)
            .is_some_and(|u| sim.type_of(u).attack.is_some())
    })
}

/// For a right click on `clicked`, the player's own leftover of a building
/// (a dead farm): the building to place over it, where, and those of `units`
/// that build it.
fn rebuild_order(
    sim: &Sim,
    player: PlayerId,
    clicked: UnitId,
    units: &[UnitId],
) -> Option<(oar_data::UnitTypeId, oar_core::Tile, Vec<UnitId>)> {
    let dead = sim.unit(clicked).filter(|u| u.owner == Some(player))?;
    let farm = sim
        .data()
        .unit_types
        .iter()
        .position(|t| t.footprint.is_some() && t.leaves_id == Some(dead.unit_type))?;
    let farm = oar_data::UnitTypeId(u16::try_from(farm).ok()?);
    let builders: Vec<UnitId> = units
        .iter()
        .copied()
        .filter(|&id| {
            sim.unit(id)
                .is_some_and(|u| sim.type_of(u).build_ids.contains(&farm))
        })
        .collect();
    (!builders.is_empty()).then_some((farm, dead.pos.tile(), builders))
}

/// Splits `units` into those that can gather from `site` and the rest.
fn split_gatherers(
    sim: &Sim,
    units: &BTreeSet<UnitId>,
    site: UnitId,
) -> (Vec<UnitId>, Vec<UnitId>) {
    let kind = sim
        .unit(site)
        .and_then(|s| sim.type_of(s).supply)
        .map(|s| s.kind);
    units.iter().copied().partition(|&id| {
        let gatherer = sim.unit(id).and_then(|u| sim.type_of(u).gatherer.as_ref());
        kind.zip(gatherer).is_some_and(|(k, g)| g.rate(k).is_some())
    })
}

/// Keys for buildings to place with the selected villagers.
pub(crate) const BUILD_KEYS: [(KeyCode, &str); 5] = [
    (KeyCode::KeyH, "house"),
    (KeyCode::KeyB, "barracks"),
    (KeyCode::KeyT, "town_center"),
    (KeyCode::KeyR, "archery_range"),
    (KeyCode::KeyK, "blacksmith"),
];

/// Keys for units to train in the selected buildings.
pub(crate) const TRAIN_KEYS: [(KeyCode, &str); 3] = [
    (KeyCode::KeyV, "villager"),
    (KeyCode::KeyM, "militia"),
    (KeyCode::KeyE, "archer"),
];

/// The letter or digit printed on a key.
pub fn key_name(key: KeyCode) -> String {
    let name = format!("{key:?}");
    name.strip_prefix("Key")
        .or_else(|| name.strip_prefix("Digit"))
        .unwrap_or(&name)
        .to_string()
}

/// Build keys enter placement for the selected builders; train keys queue a unit
/// in every selected building that trains it.
pub fn hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    mut game: ResMut<Game>,
    content: Res<crate::content::Content>,
    wasd: Option<Res<crate::bindings::WasdPan>>,
) {
    let wasd = wasd.map(|w| *w).unwrap_or_default();
    // Nothing to do on most frames.
    if keys.get_just_pressed().next().is_none() {
        return;
    }
    let game = &mut *game;
    // Delete deletes the selection, with no question asked.
    if keys.just_pressed(KeyCode::Delete) && !game.selected.is_empty() {
        let units = game.selected.iter().copied().collect();
        game.pending.push(CommandPayload::Delete { units });
        return;
    }
    if let Some(table) = content.hotkeys.as_deref() {
        // DE's keys: the buttons on show, with their own keys.
        let held = Modifiers {
            shift: keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight),
            ctrl: keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight),
            alt: keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight),
        };
        let pressed = crate::action_ui::visible_buttons(game, Some(table))
            .into_iter()
            .find(|b| {
                // The always-on layer (camera, groups, menu) owns its keys.
                key_code(&b.key).is_some_and(|(code, needs)| {
                    keys.just_pressed(code)
                        && needs == held
                        && !crate::bindings::is_global(Some(table), wasd, code, needs)
                })
            });
        if let Some(button) = pressed {
            perform(game, button.kind);
        }
        if keys.just_pressed(KeyCode::Escape) && game.placing.take().is_none() {
            game.build_menu = None;
            game.action_page = 0;
        }
        if keys.just_pressed(KeyCode::Period) {
            focus_idle_villager(game);
        }
        return;
    }
    let data = game.sim.data().clone();
    for (key, name) in BUILD_KEYS {
        let unit_type = data.unit_type_id(name).expect("sandbox data has the type");
        if keys.just_pressed(key) {
            perform(game, ActionKind::Build(unit_type));
            return;
        }
    }
    for (key, name) in TRAIN_KEYS {
        let unit_type = data.unit_type_id(name).expect("sandbox data has the type");
        if keys.just_pressed(key) {
            perform(game, ActionKind::Train(unit_type));
            return;
        }
    }
    let options = research_options(&game.sim, game.player, &game.selected);
    for (n, (building, tech)) in options.into_iter().enumerate().take(RESEARCH_KEYS.len()) {
        if keys.just_pressed(RESEARCH_KEYS[n]) {
            perform(game, ActionKind::Research(building, tech));
        }
    }
    if keys.just_pressed(KeyCode::Escape) && game.placing.take().is_none() {
        game.build_menu = None;
        game.action_page = 0;
    }
    if keys.just_pressed(KeyCode::Period) {
        focus_idle_villager(game);
    }
}

/// Keys for the research options, in [`research_options`] order.
pub(crate) const RESEARCH_KEYS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

/// The techs the selected buildings can research now, costs aside, as
/// (building, tech) in selection then data order.
pub fn research_options(
    sim: &Sim,
    player: PlayerId,
    selected: &BTreeSet<UnitId>,
) -> Vec<(UnitId, TechId)> {
    let techs =
        (0..sim.data().techs.len()).map(|t| TechId(u16::try_from(t).expect("tech IDs fit u16")));
    let mut options: Vec<(UnitId, TechId)> = selected
        .iter()
        .flat_map(|&b| {
            techs
                .clone()
                .filter(move |&t| sim.research_listed(player, b, t))
                .map(move |t| (b, t))
        })
        .collect();
    // The data's own order of the panel's buttons.
    options.sort_by_key(|&(_, t)| sim.data().tech(t).research_button);
    options
}

/// While placing, shows the footprint under the cursor (green where it fits);
/// left click orders the selected builders to build there, right click cancels.
pub fn place(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    cursor: Cursor,
    over_ui: Res<PointerOverUi>,
    mut game: ResMut<Game>,
    mut gizmos: Gizmos,
) {
    if over_ui.0 {
        return;
    }
    let Some(unit_type) = game.placing else {
        game.placing_line = None;
        return;
    };
    if buttons.just_pressed(MouseButton::Right) {
        // The first right click drops a half-dragged wall, the next the building.
        if game.placing_line.take().is_none() {
            game.placing = None;
        }
        return;
    }
    let Some(pos) = cursor.world() else {
        return;
    };
    let size = game
        .sim
        .data()
        .unit_type(unit_type)
        .footprint
        .expect("buildings have a footprint");
    let at = placement_anchor(view::phys_of(pos).tile(), size);
    let wall = game.sim.data().unit_type(unit_type).class == oar_sim::build::WALL_CLASS;
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let outline = |gizmos: &mut Gizmos, at: Tile, color: Color| {
        for t in footprint_tiles(at, size) {
            let corners = [(0, 0), (1, 0), (1, 1), (0, 1), (0, 0)]
                .map(|(ne, se)| view::phys_to_screen((t.ne + ne) as f32, (t.se + se) as f32));
            gizmos.linestrip_2d(corners, color);
        }
    };
    let (green, red) = (Color::srgb(0.2, 0.9, 0.3), Color::srgb(0.9, 0.2, 0.2));
    if wall {
        // Walls are dragged out: press at one end, release at the other.
        if buttons.just_pressed(MouseButton::Left) {
            game.placing_line = Some((at, at));
        }
        if let Some((from, _)) = game.placing_line {
            game.placing_line = Some((from, at));
            for t in oar_sim::build::line_tiles(from, at) {
                outline(
                    &mut gizmos,
                    t,
                    if game.sim.can_place(unit_type, t) {
                        green
                    } else {
                        red
                    },
                );
            }
            if buttons.just_released(MouseButton::Left) {
                let units = able_to(&game.sim, &game.selected, Ability::Build(unit_type));
                game.pending.push(CommandPayload::BuildLine {
                    units,
                    unit_type,
                    from,
                    to: at,
                });
                game.placing_line = None;
                if !shift {
                    game.placing = None;
                }
            }
        } else {
            outline(
                &mut gizmos,
                at,
                if game.sim.can_place(unit_type, at) {
                    green
                } else {
                    red
                },
            );
        }
        return;
    }
    outline(
        &mut gizmos,
        at,
        if game.sim.can_place(unit_type, at) {
            green
        } else {
            red
        },
    );
    if buttons.just_pressed(MouseButton::Left) {
        let units = able_to(&game.sim, &game.selected, Ability::Build(unit_type));
        game.pending.push(CommandPayload::Build {
            units,
            unit_type,
            at,
        });
        if !shift {
            game.placing = None;
        }
    }
}

/// The west-corner tile that centres a footprint of `size` on `cursor`.
pub fn placement_anchor(cursor: Tile, size: u8) -> Tile {
    let back = i32::from(size.saturating_sub(1) / 2);
    Tile::new(cursor.ne - back, cursor.se - back)
}

/// Something a selected unit may be able to do.
#[derive(Clone, Copy)]
pub enum Ability {
    /// Build this type.
    Build(UnitTypeId),
    /// Train this type (complete buildings only).
    Train(UnitTypeId),
}

/// What an action button or its hotkey asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    /// Place a building of this type.
    Build(UnitTypeId),
    /// Train this type in the selected buildings.
    Train(UnitTypeId),
    /// Research this technology in this building.
    Research(UnitId, TechId),
    /// Show the next page of the buttons.
    NextPage,
    /// Pay to fill this emptied farm again.
    Reseed(UnitId),
    /// Let everything inside this building out.
    Unload(UnitId),
    /// Ring, or call off, the bell of this Town Center.
    TownBell { building: UnitId, ring: bool },
    /// Let the villagers inside this building out, back to their work.
    BackToWork(UnitId),
    /// Give the selected units this stance (0 aggressive ... 3 no attack).
    Stance(u8),
    /// Buy or sell a lot of this resource at the Market.
    Goods {
        buy: bool,
        resource: oar_data::ResourceKind,
    },
    /// Send 100 of this resource to a player.
    Tribute {
        to: PlayerId,
        resource: oar_data::ResourceKind,
    },
    /// Open one of a builder's menus of buildings.
    OpenMenu(BuildMenu),
    /// Leave the menu of buildings.
    CloseMenu,
}

/// A builder's menu of buildings, as DE splits them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildMenu {
    Economic,
    Military,
}

impl BuildMenu {
    /// DE's word for it, as in its hotkey data.
    pub fn word(self) -> &'static str {
        match self {
            BuildMenu::Economic => "economic",
            BuildMenu::Military => "military",
        }
    }
}

/// The modifier keys a hotkey needs held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// A DE key name as a key and the modifiers it needs, such as `Q`,
/// `Ctrl+A`, `VK_SPACE` or `F5`.
pub fn key_code(name: &str) -> Option<(KeyCode, Modifiers)> {
    let mut modifiers = Modifiers::default();
    let mut key = name;
    // `Ctrl+Shift+A`: every part but the last is a modifier.
    while let Some((head, rest)) = key.split_once('+') {
        match head.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers.ctrl = true,
            "shift" => modifiers.shift = true,
            "alt" => modifiers.alt = true,
            _ => return None,
        }
        key = rest;
    }
    let upper = key.to_ascii_uppercase();
    let code = match upper.as_str() {
        "A" => KeyCode::KeyA,
        "B" => KeyCode::KeyB,
        "C" => KeyCode::KeyC,
        "D" => KeyCode::KeyD,
        "E" => KeyCode::KeyE,
        "F" => KeyCode::KeyF,
        "G" => KeyCode::KeyG,
        "H" => KeyCode::KeyH,
        "I" => KeyCode::KeyI,
        "J" => KeyCode::KeyJ,
        "K" => KeyCode::KeyK,
        "L" => KeyCode::KeyL,
        "M" => KeyCode::KeyM,
        "N" => KeyCode::KeyN,
        "O" => KeyCode::KeyO,
        "P" => KeyCode::KeyP,
        "Q" => KeyCode::KeyQ,
        "R" => KeyCode::KeyR,
        "S" => KeyCode::KeyS,
        "T" => KeyCode::KeyT,
        "U" => KeyCode::KeyU,
        "V" => KeyCode::KeyV,
        "W" => KeyCode::KeyW,
        "X" => KeyCode::KeyX,
        "Y" => KeyCode::KeyY,
        "Z" => KeyCode::KeyZ,
        "0" => KeyCode::Digit0,
        "1" => KeyCode::Digit1,
        "2" => KeyCode::Digit2,
        "3" => KeyCode::Digit3,
        "4" => KeyCode::Digit4,
        "5" => KeyCode::Digit5,
        "6" => KeyCode::Digit6,
        "7" => KeyCode::Digit7,
        "8" => KeyCode::Digit8,
        "9" => KeyCode::Digit9,
        "F1" => KeyCode::F1,
        "F2" => KeyCode::F2,
        "F3" => KeyCode::F3,
        "F4" => KeyCode::F4,
        "F5" => KeyCode::F5,
        "F6" => KeyCode::F6,
        "F7" => KeyCode::F7,
        "F8" => KeyCode::F8,
        "F9" => KeyCode::F9,
        "F10" => KeyCode::F10,
        "F11" => KeyCode::F11,
        "F12" => KeyCode::F12,
        "VK_SPACE" | "SPACE" => KeyCode::Space,
        "VK_DELETE" | "DELETE" => KeyCode::Delete,
        "VK_ESCAPE" | "ESC" | "ESCAPE" => KeyCode::Escape,
        "VK_TAB" | "TAB" => KeyCode::Tab,
        "VK_RETURN" | "ENTER" => KeyCode::Enter,
        "VK_HOME" | "HOME" => KeyCode::Home,
        "VK_PERIOD" | "VK_OEM_PERIOD" | "." => KeyCode::Period,
        "VK_OEM_COMMA" | "," => KeyCode::Comma,
        "VK_OEM_PLUS" => KeyCode::Equal,
        "VK_OEM_MINUS" => KeyCode::Minus,
        "VK_BACK" => KeyCode::Backspace,
        _ => return None,
    };
    Some((code, modifiers))
}

/// What carrying out an action does.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Start placing a building of this type.
    Place(UnitTypeId),
    /// Send these commands.
    Send(Vec<CommandPayload>),
    /// The selection cannot do it.
    Nothing,
    /// Show the next page of the buttons.
    NextPage,
    /// Show this menu of buildings, or none.
    Menu(Option<BuildMenu>),
}

/// What doing `kind` with `selected` comes to.
pub fn outcome(sim: &Sim, selected: &BTreeSet<UnitId>, kind: ActionKind) -> Outcome {
    match kind {
        ActionKind::Build(unit_type) => {
            if able_to(sim, selected, Ability::Build(unit_type)).is_empty() {
                Outcome::Nothing
            } else {
                Outcome::Place(unit_type)
            }
        }
        ActionKind::Train(unit_type) => {
            let commands: Vec<CommandPayload> = able_to(sim, selected, Ability::Train(unit_type))
                .into_iter()
                .map(|building| CommandPayload::Train {
                    building,
                    unit_type,
                })
                .collect();
            if commands.is_empty() {
                Outcome::Nothing
            } else {
                Outcome::Send(commands)
            }
        }
        ActionKind::Research(building, tech) => {
            Outcome::Send(vec![CommandPayload::Research { building, tech }])
        }
        ActionKind::NextPage => Outcome::NextPage,
        ActionKind::Reseed(farm) => Outcome::Send(vec![CommandPayload::Reseed { farm }]),
        ActionKind::Stance(stance) => {
            let units: Vec<UnitId> = selected.iter().copied().collect();
            Outcome::Send(vec![CommandPayload::SetStance { units, stance }])
        }
        ActionKind::Goods {
            buy: true,
            resource,
        } => Outcome::Send(vec![CommandPayload::Buy { resource }]),
        ActionKind::Goods {
            buy: false,
            resource,
        } => Outcome::Send(vec![CommandPayload::Sell { resource }]),
        ActionKind::Tribute { to, resource } => Outcome::Send(vec![CommandPayload::Tribute {
            to,
            resource,
            amount: 100,
        }]),
        ActionKind::OpenMenu(menu) => Outcome::Menu(Some(menu)),
        ActionKind::CloseMenu => Outcome::Menu(None),
        ActionKind::TownBell { building, ring } => {
            Outcome::Send(vec![CommandPayload::TownBell { building, ring }])
        }
        ActionKind::BackToWork(building) => {
            Outcome::Send(vec![CommandPayload::BackToWork { building }])
        }
        ActionKind::Unload(building) => {
            Outcome::Send(vec![CommandPayload::Ungarrison { building }])
        }
    }
}

/// Selects the next idle villager and brings it into view.
pub fn focus_idle_villager(game: &mut Game) {
    let after = (game.selected.len() == 1)
        .then(|| game.selected.first().copied())
        .flatten();
    if let Some(id) = crate::hud::next_idle_villager(&game.sim, game.player, after) {
        game.selected = [id].into();
        game.inspected = None;
        game.action_page = 0;
        game.focus = Some(id);
    }
}

/// Carries out an action for the player: starts placing, or queues commands.
pub fn perform(game: &mut Game, kind: ActionKind) {
    match outcome(&game.sim, &game.selected, kind) {
        Outcome::Place(unit_type) => {
            game.placing = Some(unit_type);
            // DE goes back to the command panel once a building is chosen.
            game.build_menu = None;
        }
        Outcome::Send(commands) => game.pending.extend(commands),
        Outcome::NextPage => game.action_page += 1,
        Outcome::Menu(menu) => {
            game.build_menu = menu;
            game.action_page = 0;
        }
        Outcome::Nothing => {}
    }
}

/// The units of `selected` that can do `ability`.
pub fn able_to(sim: &Sim, selected: &BTreeSet<UnitId>, ability: Ability) -> Vec<UnitId> {
    selected
        .iter()
        .filter_map(|&id| sim.unit(id))
        .filter(|u| {
            let t = sim.type_of(u);
            match ability {
                Ability::Build(b) => t.build_ids.contains(&b),
                Ability::Train(b) => u.is_complete() && t.train_ids.contains(&b),
            }
        })
        .map(|u| u.id)
        .collect()
}

/// The mouse cursor in world coordinates.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Cursor<'w, 's> {
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
    camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform)>,
}

impl Cursor<'_, '_> {
    /// The cursor position in world coordinates, if it is over the window.
    pub fn world(&self) -> Option<Vec2> {
        let (camera, transform) = *self.camera;
        camera
            .viewport_to_world_2d(transform, self.window.cursor_position()?)
            .ok()
    }

    /// The part of the world the window shows.
    pub fn view(&self) -> Option<Rect> {
        let (camera, transform) = *self.camera;
        let size = self.window.size();
        let a = camera.viewport_to_world_2d(transform, Vec2::ZERO).ok()?;
        let b = camera.viewport_to_world_2d(transform, size).ok()?;
        Some(Rect::from_corners(a, b))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn f11_switches_full_screen_on_and_off() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        use bevy::window::{PrimaryWindow, WindowMode};

        let mut world = World::new();
        let window = world.spawn((Window::default(), PrimaryWindow)).id();
        for full in [true, false] {
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(KeyCode::F11);
            world.insert_resource(keys);
            world.run_system_once(super::toggle_fullscreen).unwrap();
            let mode = world.get::<Window>(window).unwrap().mode;
            assert_eq!(mode != WindowMode::Windowed, full);
        }
    }

    use super::{CursorKind, cursor_kind, edge_direction};
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::GameData;
    use oar_sim::{Sim, UnitId};

    use bevy::math::{Rect, Vec2};
    use oar_data::UnitTypeId;

    use oar_sim::CommandPayload;

    use super::{
        Ability, ActionKind, Outcome, able_to, outcome, pick_any, pick_enemy, pick_garrison,
        pick_own, pick_target, placement_anchor, research_options, split_attackers,
        split_gatherers,
    };
    use crate::fog::Fog;
    use crate::sandbox;
    use crate::view;

    fn sim() -> Sim {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        Sim::new(data.clone(), &sandbox::setup(&data)).unwrap()
    }

    /// A fog that shows the whole map.
    fn revealed(sim: &Sim) -> Fog {
        let mut fog = Fog::new(sim.map().width(), sim.map().height());
        fog.reveal_all();
        fog
    }

    /// The sandbox with a sheep that a villager hunts, and three sheep: one
    /// of gaia's, one of the player's and one of the enemy's.
    fn sim_with_sheep() -> (Sim, UnitId, UnitId, UnitId) {
        let text = include_str!("../../../assets/sandbox.ron")
            .replacen(
                "    ],\n    techs: [",
                "        (name: \"sheep\", default_armor: 0, hp: 7, speed: 0.7, radius: 0.3,
            armor: [(class: \"melee\", amount: 0), (class: \"pierce\", amount: 0)],
            animal: Stands, carcass_food: 100, leaves: \"sheep_carcass\"),
        (name: \"sheep_carcass\", default_armor: 0, hp: 1, radius: 0.3,
            supply: (kind: Food, amount: 100), lifetime: 300),
    ],\n    techs: [",
                1,
            )
            .replacen(
                "capacity: 10,",
                "capacity: 100, hunt: (hits: [(class: \"melee\", amount: 3)], ranged: true, range: 3, reload: 2), hunt_rate: 0.41,",
                1,
            );
        let data = Arc::new(GameData::from_ron(&text).unwrap());
        let sheep = data.unit_type_id("sheep").unwrap();
        let mut setup = sandbox::setup(&data);
        let first = setup.units.len() as u32;
        for (n, owner) in [
            None,
            Some(sandbox::LOCAL_PLAYER),
            Some(oar_sim::PlayerId(1)),
        ]
        .into_iter()
        .enumerate()
        {
            setup.units.push(oar_sim::StartUnit {
                owner,
                unit_type: sheep,
                pos: Tile::new(3 + 3 * n as i32, 3).center(),
            });
        }
        let sim = Sim::new(data, &setup).unwrap();
        (sim, UnitId(first), UnitId(first + 1), UnitId(first + 2))
    }

    #[test]
    fn a_player_s_own_sheep_can_be_picked_like_a_wild_animal_but_not_an_enemy_s() {
        use super::pick_animal;
        let (sim, gaia, own, enemy) = sim_with_sheep();
        let fog = revealed(&sim);
        let at = |id| sim.unit(id).unwrap().pos;
        let pick = |id| pick_animal(&sim, &fog, sandbox::LOCAL_PLAYER, at(id));
        assert_eq!(pick(gaia), Some(gaia), "a wild one");
        assert_eq!(pick(own), Some(own), "the player's own livestock");
        assert_eq!(
            pick(enemy),
            None,
            "an enemy's sheep is an enemy unit, for pick_enemy"
        );
    }

    #[test]
    fn a_villager_hunts_an_own_sheep_while_a_soldier_only_walks_to_it() {
        use super::animal_orders;
        let (sim, gaia, own, _) = sim_with_sheep();
        let villager = named(&sim, "villager");
        let militia = named(&sim, "militia");
        let both: BTreeSet<UnitId> = [villager, militia].into();
        // A wild sheep: the villager hunts it and the soldier attacks it.
        let (hunt, attack, walk) = animal_orders(&sim, &both, gaia);
        assert_eq!(
            (hunt, attack, walk),
            (vec![villager], vec![militia], vec![])
        );
        // An own one cannot be attacked, so the soldier walks.
        let (hunt, attack, walk) = animal_orders(&sim, &both, own);
        assert_eq!(
            (hunt, attack, walk),
            (vec![villager], vec![], vec![militia])
        );
    }

    #[test]
    fn hidden_units_cannot_be_targeted() {
        let sim = sim();
        let mut fog = Fog::new(sim.map().width(), sim.map().height());
        fog.update(&sim, sandbox::LOCAL_PLAYER);
        let militia = named(&sim, "militia");
        assert!(
            !fog.shows(&sim, sandbox::LOCAL_PLAYER, sim.unit(militia).unwrap()),
            "the enemy starts out of sight"
        );
        let at = sim.unit(militia).unwrap().pos;
        assert_eq!(pick_enemy(&sim, &fog, sandbox::LOCAL_PLAYER, at), None);
        assert_eq!(
            pick_enemy(&sim, &revealed(&sim), sandbox::LOCAL_PLAYER, at),
            Some(militia)
        );
    }

    /// The sandbox with a garrison for the town centre.
    fn sim_with_garrison() -> Sim {
        let text = include_str!("../../../assets/sandbox.ron").replace(
            "cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8,",
            "cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8, garrison: (capacity: 5, accepts: [\"villager\", \"militia\"]),",
        );
        let data = Arc::new(GameData::from_ron(&text).unwrap());
        Sim::new(data.clone(), &sandbox::setup(&data)).unwrap()
    }

    #[test]
    fn a_right_click_on_an_own_building_that_holds_the_selection_garrisons_it() {
        let sim = sim_with_garrison();
        let me = sandbox::LOCAL_PLAYER;
        let centre = own(&sim, "town_center");
        let inside = sim.unit(centre).unwrap().pos;
        let villagers = one(&sim, "villager");
        assert_eq!(pick_garrison(&sim, me, inside, &villagers), Some(centre));
        // Nothing of the selection fits: a scout is not accepted by this garrison.
        let scout = one(&sim, "scout");
        assert_eq!(pick_garrison(&sim, me, inside, &scout), None);
        // Ground that is not a building.
        let away = Tile::new(30, 30).center();
        assert_eq!(pick_garrison(&sim, me, away, &villagers), None);
        // Another building that holds nothing.
        let house = sim.units().iter().find(|u| sim.type_of(u).name == "house");
        if let Some(house) = house {
            assert_eq!(pick_garrison(&sim, me, house.pos, &villagers), None);
        }
    }

    #[test]
    fn an_unload_action_lets_the_units_out() {
        let sim = sim();
        let building = UnitId(0);
        assert_eq!(
            outcome(&sim, &BTreeSet::new(), ActionKind::Unload(building)),
            Outcome::Send(vec![CommandPayload::Ungarrison { building }])
        );
    }

    fn one(sim: &Sim, name: &str) -> BTreeSet<UnitId> {
        [own(sim, name)].into()
    }

    #[test]
    fn de_key_names_become_keys_with_their_modifiers() {
        use super::{Modifiers, key_code};
        use bevy::input::keyboard::KeyCode;
        let plain = Modifiers::default();
        assert_eq!(key_code("Q"), Some((KeyCode::KeyQ, plain)));
        assert_eq!(
            key_code("z"),
            Some((KeyCode::KeyZ, plain)),
            "case does not matter"
        );
        assert_eq!(key_code("5"), Some((KeyCode::Digit5, plain)));
        assert_eq!(key_code("F5"), Some((KeyCode::F5, plain)));
        assert_eq!(key_code("VK_OEM_PLUS"), Some((KeyCode::Equal, plain)));
        assert_eq!(key_code("VK_OEM_MINUS"), Some((KeyCode::Minus, plain)));
        assert_eq!(key_code("VK_BACK"), Some((KeyCode::Backspace, plain)));
        assert_eq!(key_code("VK_SPACE"), Some((KeyCode::Space, plain)));
        assert_eq!(key_code("VK_DELETE"), Some((KeyCode::Delete, plain)));
        assert_eq!(
            key_code("Ctrl+A"),
            Some((
                KeyCode::KeyA,
                Modifiers {
                    ctrl: true,
                    ..plain
                }
            ))
        );
        assert_eq!(
            key_code("Ctrl+Shift+VK_SPACE"),
            Some((
                KeyCode::Space,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    alt: false
                }
            ))
        );
        assert_eq!(key_code(""), None);
        assert_eq!(key_code("Esc"), Some((KeyCode::Escape, plain)));
        assert_eq!(key_code("VK_NOT_A_KEY"), None);
    }

    #[test]
    fn menu_actions_open_and_close_a_menu_without_commands() {
        use super::BuildMenu;
        let sim = sim();
        assert_eq!(
            outcome(
                &sim,
                &BTreeSet::new(),
                ActionKind::OpenMenu(BuildMenu::Military)
            ),
            Outcome::Menu(Some(BuildMenu::Military))
        );
        assert_eq!(
            outcome(&sim, &BTreeSet::new(), ActionKind::CloseMenu),
            Outcome::Menu(None)
        );
    }

    #[test]
    fn a_reseed_action_sends_the_reseed_command() {
        let sim = sim();
        let farm = UnitId(0);
        assert_eq!(
            outcome(&sim, &BTreeSet::new(), ActionKind::Reseed(farm)),
            Outcome::Send(vec![CommandPayload::Reseed { farm }])
        );
    }

    #[test]
    fn the_next_page_action_changes_no_game_state_itself() {
        let sim = sim();
        assert_eq!(
            outcome(&sim, &BTreeSet::new(), ActionKind::NextPage),
            Outcome::NextPage
        );
    }

    #[test]
    fn a_build_action_starts_placing_if_a_builder_is_selected() {
        let sim = sim();
        let house = sim.data().unit_type_id("house").unwrap();
        assert_eq!(
            outcome(&sim, &one(&sim, "villager"), ActionKind::Build(house)),
            Outcome::Place(house)
        );
        assert_eq!(
            outcome(&sim, &one(&sim, "town_center"), ActionKind::Build(house)),
            Outcome::Nothing,
            "a town centre builds nothing"
        );
    }

    #[test]
    fn a_train_action_sends_one_command_per_building_that_can() {
        let sim = sim();
        let villager = sim.data().unit_type_id("villager").unwrap();
        let centre = own(&sim, "town_center");
        let mixed: BTreeSet<UnitId> = [centre, own(&sim, "villager")].into();
        assert_eq!(
            outcome(&sim, &mixed, ActionKind::Train(villager)),
            Outcome::Send(vec![CommandPayload::Train {
                building: centre,
                unit_type: villager
            }])
        );
        assert_eq!(
            outcome(&sim, &one(&sim, "villager"), ActionKind::Train(villager)),
            Outcome::Nothing
        );
    }

    #[test]
    fn a_research_action_sends_the_research_command() {
        let sim = sim();
        let centre = own(&sim, "town_center");
        let (building, tech) =
            research_options(&sim, sandbox::LOCAL_PLAYER, &one(&sim, "town_center"))[0];
        assert_eq!(building, centre);
        assert_eq!(
            outcome(
                &sim,
                &one(&sim, "town_center"),
                ActionKind::Research(building, tech)
            ),
            Outcome::Send(vec![CommandPayload::Research { building, tech }])
        );
    }

    fn own(sim: &Sim, name: &str) -> UnitId {
        sim.units()
            .iter()
            .find(|u| {
                u.owner == Some(sandbox::LOCAL_PLAYER)
                    && sim.data().unit_type(u.unit_type).name == name
            })
            .unwrap_or_else(|| panic!("an own {name}"))
            .id
    }

    #[test]
    fn a_double_click_takes_the_same_type_on_screen_only() {
        let (a, b) = (UnitTypeId(1), UnitTypeId(2));
        let view = Rect::from_corners(Vec2::ZERO, Vec2::new(100.0, 100.0));
        let units = [
            (UnitId(0), a, Vec2::new(10.0, 10.0)),
            (UnitId(1), a, Vec2::new(500.0, 10.0)),
            (UnitId(2), b, Vec2::new(20.0, 20.0)),
            (UnitId(3), a, Vec2::new(90.0, 90.0)),
        ];
        assert_eq!(
            super::same_type_in_view(units, view, a),
            vec![UnitId(0), UnitId(3)]
        );
    }

    #[test]
    fn clicking_a_unit_s_body_selects_it() {
        let sim = sim();
        let villager = own(&sim, "villager");
        let feet = view::screen_of(sim.unit(villager).unwrap().pos);
        // The sprite stands above the unit's position: chest height, and just
        // beside it.
        for offset in [
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 30.0),
            Vec2::new(12.0, 45.0),
        ] {
            assert_eq!(
                pick_own(&sim, sandbox::LOCAL_PLAYER, feet + offset),
                Some(villager),
                "{offset}"
            );
        }
    }

    #[test]
    fn clicking_beside_or_far_above_a_unit_selects_nothing() {
        let sim = sim();
        let villager = own(&sim, "villager");
        let feet = view::screen_of(sim.unit(villager).unwrap().pos);
        for offset in [
            Vec2::new(60.0, 20.0),
            Vec2::new(0.0, 120.0),
            Vec2::new(0.0, -60.0),
        ] {
            assert_ne!(
                pick_own(&sim, sandbox::LOCAL_PLAYER, feet + offset),
                Some(villager),
                "{offset}"
            );
        }
    }

    #[test]
    fn clicking_inside_a_building_selects_it() {
        let sim = sim();
        let town_center = own(&sim, "town_center");
        let t = sim.unit(town_center).unwrap();
        let size = f32::from(sim.type_of(t).footprint.unwrap());
        // The middle of the footprint, as the building is drawn.
        let middle =
            view::phys_to_screen((size - 1.0) / 2.0, (size - 1.0) / 2.0) + view::screen_of(t.pos);
        assert_eq!(
            pick_own(&sim, sandbox::LOCAL_PLAYER, middle),
            Some(town_center)
        );
    }

    #[test]
    fn anything_the_player_sees_can_be_looked_at() {
        let sim = sim();
        let me = sandbox::LOCAL_PLAYER;
        let seen = revealed(&sim);
        // A tree, drawn on its footprint tile.
        let tree = named(&sim, "tree");
        let tree_at = view::screen_of(sim.unit(tree).unwrap().pos);
        assert_eq!(pick_any(&sim, &seen, me, tree_at), Some(tree));
        // An enemy soldier, on its body.
        let enemy = named(&sim, "militia");
        let body = view::screen_of(sim.unit(enemy).unwrap().pos) + Vec2::new(0.0, 25.0);
        assert_eq!(pick_any(&sim, &seen, me, body), Some(enemy));
        // Own units too.
        let villager = own(&sim, "villager");
        let own_body = view::screen_of(sim.unit(villager).unwrap().pos) + Vec2::new(0.0, 25.0);
        assert_eq!(pick_any(&sim, &seen, me, own_body), Some(villager));
        assert_eq!(
            pick_any(&sim, &seen, me, Vec2::new(-5000.0, 5000.0)),
            None,
            "empty ground"
        );
    }

    #[test]
    fn what_the_fog_hides_cannot_be_looked_at() {
        let sim = sim();
        let mut fog = Fog::new(sim.map().width(), sim.map().height());
        fog.update(&sim, sandbox::LOCAL_PLAYER);
        let enemy = named(&sim, "militia");
        let body = view::screen_of(sim.unit(enemy).unwrap().pos) + Vec2::new(0.0, 25.0);
        assert_eq!(pick_any(&sim, &fog, sandbox::LOCAL_PLAYER, body), None);
    }

    #[test]
    fn other_players_units_are_not_picked() {
        let sim = sim();
        let enemy = named(&sim, "militia");
        let at = view::screen_of(sim.unit(enemy).unwrap().pos) + Vec2::new(0.0, 20.0);
        assert_ne!(pick_own(&sim, sandbox::LOCAL_PLAYER, at), Some(enemy));
    }

    fn named(sim: &Sim, name: &str) -> UnitId {
        sim.units()
            .iter()
            .find(|u| sim.data().unit_type(u.unit_type).name == name)
            .unwrap()
            .id
    }

    #[test]
    fn pick_target_finds_sites_under_the_cursor() {
        let sim = sim();
        let tree = named(&sim, "tree");
        assert_eq!(
            pick_target(
                &sim,
                &revealed(&sim),
                sandbox::LOCAL_PLAYER,
                sim.unit(tree).unwrap().pos
            ),
            Some(tree)
        );
        assert_eq!(
            pick_target(
                &sim,
                &revealed(&sim),
                sandbox::LOCAL_PLAYER,
                Tile::new(0, 0).center()
            ),
            None
        );
    }

    #[test]
    fn placement_centres_the_footprint_on_the_cursor() {
        assert_eq!(placement_anchor(Tile::new(10, 10), 1), Tile::new(10, 10));
        assert_eq!(placement_anchor(Tile::new(10, 10), 2), Tile::new(10, 10));
        assert_eq!(placement_anchor(Tile::new(10, 10), 3), Tile::new(9, 9));
        assert_eq!(placement_anchor(Tile::new(10, 10), 4), Tile::new(9, 9));
    }

    #[test]
    fn only_able_units_build_or_train() {
        let sim = sim();
        let house = sim.data().unit_type_id("house").unwrap();
        let villager = sim.data().unit_type_id("villager").unwrap();
        let selection: BTreeSet<_> = [
            named(&sim, "villager"),
            named(&sim, "scout"),
            named(&sim, "town_center"),
        ]
        .into();
        assert_eq!(
            able_to(&sim, &selection, Ability::Build(house)),
            vec![named(&sim, "villager")]
        );
        assert_eq!(
            able_to(&sim, &selection, Ability::Train(villager)),
            vec![named(&sim, "town_center")]
        );
    }

    #[test]
    fn houses_fit_on_open_grass_but_not_on_trees() {
        let sim = sim();
        let house = sim.data().unit_type_id("house").unwrap();
        assert!(sim.can_place(house, Tile::new(20, 6)));
        let tree = sim.unit(named(&sim, "tree")).unwrap().pos.tile();
        assert!(!sim.can_place(house, tree));
    }

    #[test]
    fn pick_enemy_finds_other_players_units_only() {
        let sim = sim();
        let militia = named(&sim, "militia");
        let at = sim.unit(militia).unwrap().pos;
        assert_eq!(
            pick_enemy(&sim, &revealed(&sim), sandbox::LOCAL_PLAYER, at),
            Some(militia)
        );
        let own = sim.unit(named(&sim, "villager")).unwrap().pos;
        assert_eq!(
            pick_enemy(&sim, &revealed(&sim), sandbox::LOCAL_PLAYER, own),
            None
        );
        let tree = sim.unit(named(&sim, "tree")).unwrap().pos;
        assert_eq!(
            pick_enemy(&sim, &revealed(&sim), sandbox::LOCAL_PLAYER, tree),
            None
        );
    }

    #[test]
    fn cursor_shows_what_a_right_click_would_do() {
        let sim = sim();
        let fog = revealed(&sim);
        let over = |selected: &[&str], name: &str| {
            let selected: BTreeSet<_> = selected.iter().map(|n| named(&sim, n)).collect();
            let at = sim.unit(named(&sim, name)).unwrap().pos;
            cursor_kind(
                &sim,
                &fog,
                sandbox::LOCAL_PLAYER,
                &selected,
                view::screen_of(at),
            )
        };
        assert_eq!(
            over(&[], "militia"),
            CursorKind::Pointer,
            "nothing selected"
        );
        assert_eq!(over(&["villager"], "tree"), CursorKind::Gather);
        assert_eq!(over(&["scout"], "militia"), CursorKind::Attack);
    }

    #[test]
    fn only_armed_units_are_sent_to_attack() {
        let sim = sim();
        let selection: BTreeSet<_> = [
            named(&sim, "villager"),
            named(&sim, "scout"),
            named(&sim, "town_center"),
        ]
        .into();
        let (attack, walk) = split_attackers(&sim, &selection);
        assert_eq!(attack, vec![named(&sim, "villager"), named(&sim, "scout")]);
        assert_eq!(walk, vec![named(&sim, "town_center")]);
    }

    #[test]
    fn research_options_list_what_selected_buildings_can_research_now() {
        let sim = sim();
        let tc = named(&sim, "town_center");
        let tech = |n: &str| sim.data().tech_id(n).unwrap();
        let selection: BTreeSet<_> = [tc, named(&sim, "villager")].into();
        assert_eq!(
            research_options(&sim, sandbox::LOCAL_PLAYER, &selection),
            vec![(tc, tech("loom")), (tc, tech("feudal_age"))],
            "wheelbarrow and the rest need the Feudal Age"
        );
        assert!(research_options(&sim, sandbox::LOCAL_PLAYER, &BTreeSet::new()).is_empty());
    }

    #[test]
    fn only_gatherers_are_sent_to_gather() {
        let sim = sim();
        let selection: BTreeSet<_> = [named(&sim, "villager"), named(&sim, "scout")].into();
        let (gather, walk) = split_gatherers(&sim, &selection, named(&sim, "tree"));
        assert_eq!(gather, vec![named(&sim, "villager")]);
        assert_eq!(walk, vec![named(&sim, "scout")]);
    }

    #[test]
    fn the_pointer_scrolls_at_the_edges_and_corners() {
        let size = Vec2::new(1280.0, 720.0);
        for (at, way) in [
            ((640.0, 360.0), (0.0, 0.0)),
            ((0.0, 360.0), (-1.0, 0.0)),
            ((1279.0, 360.0), (1.0, 0.0)),
            ((640.0, 0.0), (0.0, 1.0)),
            ((640.0, 719.0), (0.0, -1.0)),
            ((0.0, 0.0), (-1.0, 1.0)),
            ((1279.0, 719.0), (1.0, -1.0)),
        ] {
            assert_eq!(edge_direction(at.into(), size), Vec2::from(way), "{at:?}");
        }
    }
}
