//! The simulation's arrows: one thin sprite for every shot in the air. Where
//! an arrow is and when it lands are decided by the simulation (`shots`); the
//! game only draws them, between the last two ticks like the units.
//!
//! The data's `arc` of a projectile has no known meaning yet (U-COMBAT-11 in
//! `docs/de-unknowns.md`), so the arrows fly straight.

use bevy::prelude::*;
use oar_sim::shots::ShotPhase;

use crate::{AppState, Game, view};

/// An arrow sprite, drawn for the shot at this place in `Sim::projectiles`.
#[derive(Component)]
pub struct Arrow(usize);

/// Where the arrow is on the screen, and which way it points, a `fraction`
/// (0 to 1) of the way from `from` to `to`. A positive `arc` lifts the middle
/// of the flight up the screen by that share of its length; the ends stay put.
pub fn arrow_pose(from: Vec2, to: Vec2, fraction: f32, arc: f32) -> (Vec2, f32) {
    let fraction = fraction.clamp(0.0, 1.0);
    let along = to - from;
    let lift = (fraction * std::f32::consts::PI).sin() * arc * along.length();
    let at = from.lerp(to, fraction) + Vec2::new(0.0, lift);
    let angle = if along.length_squared() > 0.0 {
        along.y.atan2(along.x)
    } else {
        0.0
    };
    (at, angle)
}

/// Spawns, moves and removes the arrow sprites to match the shots in the air.
pub fn draw(
    mut commands: Commands,
    game: Res<Game>,
    mut arrows: Query<(Entity, &Arrow, &mut Transform, &mut Visibility)>,
) {
    let sim = &game.sim;
    let tick = std::time::Duration::from_secs(1) / oar_sim::TICKS_PER_SECOND;
    let alpha = (game.accumulator.as_secs_f32() / tick.as_secs_f32()).min(1.0);
    // Units are drawn from the tick before to this one, so an arrow is too.
    let now = sim.tick().saturating_sub(1) as f32 + alpha;
    let mut poses: Vec<Option<(Vec2, f32, bool)>> = Vec::new();
    for shot in sim.projectiles() {
        let ShotPhase::Flying {
            from,
            aim,
            launched,
            arrives,
        } = shot.phase
        else {
            poses.push(None);
            continue;
        };
        let length = arrives.saturating_sub(launched).max(1) as f32;
        let fraction = ((now - launched as f32) / length).clamp(0.0, 1.0);
        let (at, angle) = arrow_pose(view::screen_of(from), view::screen_of(aim), fraction, 0.0);
        let seen = game.fog.sees(from) || game.fog.sees(aim);
        poses.push(Some((at, angle, seen)));
    }
    let mut have = vec![false; poses.len()];
    for (entity, arrow, mut transform, mut visibility) in &mut arrows {
        match poses.get(arrow.0) {
            Some(Some((at, angle, seen))) if !have[arrow.0] => {
                have[arrow.0] = true;
                transform.translation = at.extend(2.0);
                transform.rotation = Quat::from_rotation_z(*angle);
                *visibility = if *seen {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
            _ => commands.entity(entity).despawn(),
        }
    }
    for (i, pose) in poses.iter().enumerate() {
        let Some((at, angle, seen)) = pose else {
            continue;
        };
        if have[i] {
            continue;
        }
        commands.spawn((
            Arrow(i),
            Sprite::from_color(Color::srgb(0.45, 0.3, 0.12), Vec2::new(14.0, 1.5)),
            Transform::from_translation(at.extend(2.0))
                .with_rotation(Quat::from_rotation_z(*angle)),
            if *seen {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
            DespawnOnExit(AppState::Playing),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ends_stay_on_the_line_and_the_middle_lifts() {
        let (a, b) = (Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0));
        assert_eq!(arrow_pose(a, b, 0.0, 0.1).0, a);
        assert!((arrow_pose(a, b, 1.0, 0.1).0 - b).length() < 1e-3);
        let (mid, angle) = arrow_pose(a, b, 0.5, 0.1);
        assert!((mid.y - 10.0).abs() < 1e-3, "{mid}");
        assert!((mid.x - 50.0).abs() < 1e-3);
        assert_eq!(angle, 0.0);
        assert!(arrow_pose(a, b, 0.5, -0.1).0.y < 0.0);
    }

    #[test]
    fn a_flight_of_no_length_is_no_trouble() {
        let p = Vec2::new(3.0, 4.0);
        let (at, angle) = arrow_pose(p, p, 0.5, 0.3);
        assert_eq!(at, p);
        assert!(angle.is_finite());
    }
}
