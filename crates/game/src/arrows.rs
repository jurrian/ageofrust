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

/// Where a shot is drawn: its place, which way it points, whether it is
/// seen, and the graphic and player colour of its projectile, if converted.
type Pose = (Vec2, f32, bool, Option<(String, usize)>);

/// The converted graphic of the projectile `shot` flies as (the arrow, the
/// stone of a mangonel), with the colour of its player.
fn missile_of(sim: &oar_sim::Sim, shot: &oar_sim::shots::Shot) -> Option<(String, usize)> {
    let t = sim.unit_type(shot.owner, shot.unit_type);
    let attack = if shot.hunting {
        t.gatherer.as_ref()?.hunt.as_ref()?
    } else {
        t.attack.as_ref()?
    };
    let id = attack.projectile?.sprite?;
    Some((
        oar_data::missile_name(id),
        shot.owner.map_or(0, |p| usize::from(p.0)),
    ))
}

/// Makes `sprite` show the shot's projectile: its converted graphic facing
/// the way it flies, once the sheet is ready, or else the plain bolt.
fn style(
    sprite: &mut Sprite,
    transform: &mut Transform,
    (at, angle, _, missile): &Pose,
    content: &crate::content::Content,
    cache: &mut crate::sprites::SheetCache,
    images: &mut Assets<Image>,
) {
    let drawn = (|| {
        let sheets = content.sprites.as_ref()?;
        let (name, player) = missile.as_ref()?;
        let unit = sheets.manifest.units.get(name)?;
        let graphic = sheets.manifest.graphics.get(unit.idle.as_ref()?)?;
        let v = Vec2::from_angle(*angle);
        let facing = crate::sprites::facing(v.x, v.y, graphic.angles);
        let frame = *graphic
            .frames
            .get(crate::sprites::frame_index(graphic, facing, 0.0))?;
        let image = cache.get(&sheets.dir, unit.idle.as_ref()?, *player, images)?;
        (frame.w > 0 && frame.h > 0).then_some((frame, image))
    })();
    if let Some((frame, image)) = drawn {
        sprite.image = image;
        sprite.rect = Some(Rect::new(
            frame.x as f32,
            frame.y as f32,
            (frame.x + frame.w) as f32,
            (frame.y + frame.h) as f32,
        ));
        sprite.custom_size = None;
        sprite.color = Color::WHITE;
        transform.translation = (*at + crate::sprites::frame_offset(&frame, 0, 0)).extend(2.0);
        transform.rotation = Quat::IDENTITY;
    } else {
        transform.translation = at.extend(2.0);
        transform.rotation = Quat::from_rotation_z(*angle);
    }
}

/// The plain brown bolt shown until a projectile's own graphic is ready.
fn bolt() -> Sprite {
    Sprite::from_color(Color::srgb(0.45, 0.3, 0.12), Vec2::new(14.0, 1.5))
}

/// Spawns, moves and removes the arrow sprites to match the shots in the air.
#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its parameters as system params"
)]
pub fn draw(
    mut commands: Commands,
    game: Res<Game>,
    content: Res<crate::content::Content>,
    mut cache: ResMut<crate::sprites::SheetCache>,
    mut images: ResMut<Assets<Image>>,
    mut arrows: Query<(Entity, &Arrow, &mut Sprite, &mut Transform, &mut Visibility)>,
) {
    let sim = &game.sim;
    let tick = crate::content::tick_duration(&game.data);
    let alpha = (game.accumulator.as_secs_f32() / tick.as_secs_f32()).min(1.0);
    // Units are drawn from the tick before to this one, so an arrow is too.
    let now = sim.tick().saturating_sub(1) as f32 + alpha;
    let mut poses: Vec<Option<Pose>> = Vec::new();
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
        poses.push(Some((at, angle, seen, missile_of(sim, shot))));
    }
    let mut have = vec![false; poses.len()];
    for (entity, arrow, mut sprite, mut transform, mut visibility) in &mut arrows {
        match poses.get(arrow.0) {
            Some(Some(pose)) if !have[arrow.0] => {
                have[arrow.0] = true;
                style(
                    &mut sprite,
                    &mut transform,
                    pose,
                    &content,
                    &mut cache,
                    &mut images,
                );
                *visibility = if pose.2 {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
            _ => commands.entity(entity).despawn(),
        }
    }
    for (i, pose) in poses.iter().enumerate() {
        let Some(pose) = pose else {
            continue;
        };
        if have[i] {
            continue;
        }
        let (mut sprite, mut transform) = (bolt(), Transform::default());
        style(
            &mut sprite,
            &mut transform,
            pose,
            &content,
            &mut cache,
            &mut images,
        );
        commands.spawn((
            Arrow(i),
            sprite,
            transform,
            if pose.2 {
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
