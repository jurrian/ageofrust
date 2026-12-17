//! Camera control, selection and orders.

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use std::collections::BTreeSet;

use oar_core::Phys2;
use oar_sim::grid::footprint_tiles;
use oar_sim::{CommandPayload, Sim, UnitId};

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

/// Right click on a resource site sends the selected gatherers there and the
/// other selected units next to it; elsewhere it orders a move.
pub fn order(buttons: Res<ButtonInput<MouseButton>>, cursor: Cursor, mut game: ResMut<Game>) {
    if !buttons.just_pressed(MouseButton::Right) || game.selected.is_empty() {
        return;
    }
    let Some(pos) = cursor.world() else {
        return;
    };
    let target = view::phys_of(pos);
    let mut walk: Vec<UnitId> = game.selected.iter().copied().collect();
    if let Some(site) = pick_target(&game.sim, target) {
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
}

/// The resource site whose footprint contains `at`, if any.
pub fn pick_target(sim: &Sim, at: Phys2) -> Option<UnitId> {
    let tile = at.tile();
    sim.units()
        .iter()
        .filter(|u| u.supply_left.is_some_and(|n| n > 0))
        .find(|u| {
            let size = sim.data().unit_type(u.unit_type).footprint.unwrap_or(1);
            footprint_tiles(u.pos.tile(), size).any(|t| t == tile)
        })
        .map(|u| u.id)
}

/// Splits `units` into those that can gather from `site` and the rest.
fn split_gatherers(
    sim: &Sim,
    units: &BTreeSet<UnitId>,
    site: UnitId,
) -> (Vec<UnitId>, Vec<UnitId>) {
    let kind = sim
        .unit(site)
        .and_then(|s| sim.data().unit_type(s.unit_type).supply)
        .map(|s| s.kind);
    units.iter().copied().partition(|&id| {
        let gatherer = sim
            .unit(id)
            .and_then(|u| sim.data().unit_type(u.unit_type).gatherer.as_ref());
        kind.zip(gatherer).is_some_and(|(k, g)| g.rate(k).is_some())
    })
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::GameData;
    use oar_sim::{Sim, UnitId};

    use super::{pick_target, split_gatherers};
    use crate::sandbox;

    fn sim() -> Sim {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        Sim::new(data.clone(), &sandbox::setup(&data)).unwrap()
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
        assert_eq!(pick_target(&sim, sim.unit(tree).unwrap().pos), Some(tree));
        assert_eq!(pick_target(&sim, Tile::new(0, 0).center()), None);
    }

    #[test]
    fn only_gatherers_are_sent_to_gather() {
        let sim = sim();
        let selection: BTreeSet<_> = [named(&sim, "villager"), named(&sim, "scout")].into();
        let (gather, walk) = split_gatherers(&sim, &selection, named(&sim, "tree"));
        assert_eq!(gather, vec![named(&sim, "villager")]);
        assert_eq!(walk, vec![named(&sim, "scout")]);
    }
}
