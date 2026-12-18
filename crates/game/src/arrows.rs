//! A cosmetic arrow for every ranged hit: a thin line that flies from the
//! shooter to its target. The hit itself lands the moment it is shot, in the
//! simulation; the arrow only shows it. Real projectiles come with milestone 4c.

use std::collections::BTreeMap;

use bevy::prelude::*;
use oar_sim::{Task, UnitId};

use crate::{AppState, Game, view};

/// How long an arrow flies, in seconds.
const FLIGHT: f32 = 0.3;

/// An arrow in the air.
#[derive(Component)]
pub struct Arrow {
    from: Vec2,
    to: Vec2,
    born: f32,
}

/// Starts an arrow for every unit whose reload has just started over.
pub fn shoot(
    mut commands: Commands,
    game: Res<Game>,
    time: Res<Time>,
    mut before: Local<BTreeMap<UnitId, u32>>,
) {
    let sim = &game.sim;
    for unit in sim.units() {
        let now = unit.cooldown();
        let was = before.insert(unit.id, now).unwrap_or(0);
        if now <= was {
            continue;
        }
        let Task::Attack { target } = unit.task() else {
            continue;
        };
        let (Some(goal), true) = (sim.unit(target), sim.shoots(unit.id, target)) else {
            continue;
        };
        if !game.fog.shows(sim, game.player, unit) && !game.fog.shows(sim, game.player, goal) {
            continue;
        }
        let from = view::screen_of(unit.pos);
        let to = view::screen_of(goal.pos);
        commands.spawn((
            Arrow {
                from,
                to,
                born: time.elapsed_secs(),
            },
            Sprite::from_color(Color::srgb(0.45, 0.3, 0.12), Vec2::new(14.0, 1.5)),
            Transform::from_translation(from.extend(2.0)),
            DespawnOnExit(AppState::Playing),
        ));
    }
    // Forget units that are gone.
    before.retain(|id, _| sim.unit(*id).is_some());
}

/// Moves the arrows along their flight and removes the ones that landed.
pub fn fly(
    mut commands: Commands,
    time: Res<Time>,
    mut arrows: Query<(Entity, &Arrow, &mut Transform)>,
) {
    for (entity, arrow, mut transform) in &mut arrows {
        let t = (time.elapsed_secs() - arrow.born) / FLIGHT;
        if t >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let at = arrow.from.lerp(arrow.to, t);
        let along = arrow.to - arrow.from;
        transform.translation = at.extend(2.0);
        transform.rotation = Quat::from_rotation_z(along.y.atan2(along.x));
    }
}
