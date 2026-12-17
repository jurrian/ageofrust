//! Camera control, selection and orders.

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use oar_sim::CommandPayload;

use crate::sandbox::LOCAL_PLAYER;
use crate::{Game, view};

/// Camera pan speed in screen pixels per second at zoom 1.
const PAN_SPEED: f32 = 900.0;
/// Drags shorter than this, in screen pixels, count as clicks.
const CLICK_SLOP: f32 = 6.0;

/// Pans with WASD or arrow keys, zooms with the mouse wheel.
pub fn camera(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut wheel: MessageReader<MouseWheel>,
    camera: Single<(&mut Transform, &mut Projection), With<Camera2d>>,
) {
    let (mut transform, mut projection) = camera.into_inner();
    let Projection::Orthographic(ortho) = &mut *projection else {
        return;
    };

    let mut dir = Vec2::ZERO;
    for (keys_for, d) in [
        ([KeyCode::KeyW, KeyCode::ArrowUp], Vec2::Y),
        ([KeyCode::KeyS, KeyCode::ArrowDown], Vec2::NEG_Y),
        ([KeyCode::KeyA, KeyCode::ArrowLeft], Vec2::NEG_X),
        ([KeyCode::KeyD, KeyCode::ArrowRight], Vec2::X),
    ] {
        if keys.any_pressed(keys_for) {
            dir += d;
        }
    }
    transform.translation +=
        (dir.normalize_or_zero() * PAN_SPEED * ortho.scale * time.delta_secs()).extend(0.0);

    for event in wheel.read() {
        let lines = match event.unit {
            MouseScrollUnit::Line => event.y,
            MouseScrollUnit::Pixel => event.y / 40.0,
        };
        ortho.scale = (ortho.scale * 0.9f32.powf(lines)).clamp(0.25, 4.0);
    }
}

/// Where a left-button drag started, in world (screen-space) coordinates.
#[derive(Default)]
pub struct DragStart(Option<Vec2>);

/// Left click selects the clicked own unit; left drag selects own units in the box.
pub fn select(
    buttons: Res<ButtonInput<MouseButton>>,
    mut drag: Local<DragStart>,
    cursor: Cursor,
    mut game: ResMut<Game>,
    mut gizmos: Gizmos,
) {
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
        .filter(|u| u.owner == Some(LOCAL_PLAYER));
    let picked: Vec<_> = if rect.width().max(rect.height()) < CLICK_SLOP {
        let clicked = view::phys_of(pos);
        own.filter(|u| {
            let radius = game.sim.data().unit_type(u.unit_type).radius;
            (u.pos - clicked).length() <= radius
        })
        .map(|u| u.id)
        .take(1)
        .collect()
    } else {
        own.filter(|u| rect.contains(view::screen_of(u.pos)))
            .map(|u| u.id)
            .collect()
    };
    game.selected = picked.into_iter().collect();
}

/// Right click orders the selected units to walk to the clicked point.
pub fn order_move(buttons: Res<ButtonInput<MouseButton>>, cursor: Cursor, mut game: ResMut<Game>) {
    if !buttons.just_pressed(MouseButton::Right) || game.selected.is_empty() {
        return;
    }
    let Some(pos) = cursor.world() else {
        return;
    };
    let units = game.selected.iter().copied().collect();
    game.pending.push(CommandPayload::Move {
        units,
        target: view::phys_of(pos),
    });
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
}
