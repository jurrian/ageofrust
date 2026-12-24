//! The simulation's arrows and other missiles. Where one starts, where it is
//! aimed and when it lands are decided by the simulation (`shots`); the game
//! draws it between the last two ticks like the units, as The Age of Kings
//! flies it (`00406830`, `00406b70`): in an arc from the shooter's weapon
//! height, the graphic picked by its direction and its pitch, with its shadow
//! on the ground below.

use bevy::prelude::*;
use oar_data::SpriteGraphic;
use oar_sim::shots::ShotPhase;

use crate::{AppState, Game, view};

/// Screen pixels one tile of height rises: an elevation step.
const HEIGHT_PX: f32 = view::TILE_H / 2.0;

/// The height a volley's extra projectiles are aimed at: the middle of a unit.
const EXTRA_AIM_HEIGHT: f32 = 1.0;

/// How high in the draw order: missiles above the units, shadows below them.
const FLYING_Z: f32 = 2.0;
const SHADOW_Z: f32 = 0.9;

/// A missile sprite, or its shadow, for the shot at this place in
/// `Sim::projectiles`.
#[derive(Component)]
pub struct Arrow {
    shot: usize,
    shadow: bool,
}

/// The flight of one shot, heights in tiles.
#[derive(Clone, Copy, Debug)]
pub struct Flight {
    /// Where it leaves from and lands, on the ground, on screen.
    pub from: Vec2,
    pub aim: Vec2,
    /// The ground it covers, in tiles.
    pub tiles: f32,
    pub from_height: f32,
    pub aim_height: f32,
    /// The data's arc.
    pub arc: f32,
}

impl Flight {
    /// How far the middle of the flight rises over the straight line: a
    /// negative arc grows with the square of the distance, a positive one
    /// with the distance (`00406830`).
    fn rise(&self) -> f32 {
        let distance = self.tiles.hypot(self.from_height - self.aim_height);
        if self.arc > 0.0 {
            self.arc * distance
        } else {
            -self.arc * distance * distance
        }
    }

    /// The height a `fraction` (0 to 1) of the way.
    pub fn height(&self, fraction: f32) -> f32 {
        let line = self.from_height + (self.aim_height - self.from_height) * fraction;
        line + self.rise() * 4.0 * fraction * (1.0 - fraction)
    }

    /// Where the missile's shadow is, on the ground.
    pub fn ground(&self, fraction: f32) -> Vec2 {
        self.from.lerp(self.aim, fraction)
    }

    /// Where the missile is.
    pub fn at(&self, fraction: f32) -> Vec2 {
        self.ground(fraction) + Vec2::new(0.0, self.height(fraction) * HEIGHT_PX)
    }

    /// The frame of a graphic with `frames` pitches, the first pointing up and
    /// the last down, as AoK picks it: by the angle between the ground speed
    /// and half the climb (`00406b70`).
    pub fn pitch_frame(&self, fraction: f32, frames: u16) -> u16 {
        let climb = self.aim_height - self.from_height + self.rise() * 4.0 * (1.0 - 2.0 * fraction);
        let angle = self.tiles.atan2(climb * 0.5);
        let frame = (angle / std::f32::consts::PI * f32::from(frames)) as u16;
        frame.min(frames.saturating_sub(1))
    }
}

/// Where a shot is drawn.
struct Pose {
    flight: Flight,
    fraction: f32,
    /// Seconds in the air, for a graphic that animates.
    elapsed: f32,
    seen: bool,
    /// The converted graphic of the projectile and its player colour.
    missile: Option<(String, usize)>,
}

/// The converted graphic of the projectile `shot` flies as (the arrow, the
/// stone of a mangonel), with the colour of its player.
fn pose_of(game: &Game, shot: &oar_sim::shots::Shot, now: f32, tick: f32) -> Option<Pose> {
    let ShotPhase::Flying {
        from,
        aim,
        launched,
        arrives,
    } = shot.phase
    else {
        return None;
    };
    let sim = &game.sim;
    let t = sim.unit_type(shot.owner, shot.unit_type);
    let attack = if shot.hunting {
        t.gatherer.as_ref()?.hunt.as_ref()?
    } else {
        t.attack.as_ref()?
    };
    let projectile = attack.projectile?;
    let length = arrives.saturating_sub(launched).max(1) as f32;
    let fraction = ((now - launched as f32) / length).clamp(0.0, 1.0);
    let spread = shot.extra || projectile.muzzle.spread_first;
    let flight = Flight {
        from: view::screen_of(from),
        aim: view::screen_of(aim),
        tiles: (aim - from).length().to_f32(),
        from_height: projectile.muzzle.height.to_f32(),
        aim_height: if spread { EXTRA_AIM_HEIGHT } else { 0.0 },
        arc: projectile.arc.to_f32(),
    };
    // A missile that reaches its target building stops at the wall.
    let mut in_target = false;
    if let Some(target) = sim.unit(shot.target)
        && let Some(size) = sim.type_of(target).footprint
    {
        let (ne, se) = view::screen_to_phys(flight.ground(fraction));
        let anchor = target.pos.tile();
        let inside = |v: f32, a: i32| v >= a as f32 && v < (a + i32::from(size)) as f32;
        in_target = inside(ne, anchor.ne) && inside(se, anchor.se);
    }
    Some(Pose {
        flight,
        fraction,
        elapsed: (now - launched as f32).max(0.0) * tick,
        seen: !in_target && (game.fog.sees(from) || game.fog.sees(aim)),
        missile: projectile.sprite.map(|id| {
            (
                oar_data::missile_name(id),
                shot.owner.map_or(0, |p| usize::from(p.0)),
            )
        }),
    })
}

/// The frame of `graphic` for the pose: the direction of the flight, and the
/// pitch for a still graphic with several frames, or else the animation.
fn frame_of(graphic: &SpriteGraphic, pose: &Pose) -> usize {
    let along = pose.flight.aim - pose.flight.from;
    let facing = crate::sprites::facing(along.x, along.y, graphic.angles);
    if graphic.frame_time.to_f32() > 0.0 {
        crate::sprites::frame_index(graphic, facing, pose.elapsed)
    } else {
        let pitch = pose
            .flight
            .pitch_frame(pose.fraction, graphic.frames_per_angle);
        crate::sprites::frame_index(graphic, facing, 0.0) + usize::from(pitch)
    }
}

/// The shadow graphic of the missile graphic `name`: its delta.
fn shadow_of<'a>(manifest: &'a oar_data::SpriteManifest, name: &str) -> Option<&'a str> {
    let graphic = manifest.graphics.get(name)?;
    let delta = graphic.deltas.iter().find(|d| d.graphic != name)?;
    Some(&delta.graphic)
}

/// Makes `sprite` show the shot's projectile (or its shadow): its converted
/// graphic once the sheet is ready, or else the plain bolt.
fn style(
    sprite: &mut Sprite,
    transform: &mut Transform,
    pose: &Pose,
    shadow: bool,
    content: &crate::content::Content,
    cache: &mut crate::sprites::SheetCache,
    images: &mut Assets<Image>,
) {
    let (at, z) = if shadow {
        (pose.flight.ground(pose.fraction), SHADOW_Z)
    } else {
        (pose.flight.at(pose.fraction), FLYING_Z)
    };
    let drawn = (|| {
        let sheets = content.sprites.as_ref()?;
        let (name, player) = pose.missile.as_ref()?;
        let idle = sheets.manifest.units.get(name)?.idle.as_deref()?;
        let name = if shadow {
            shadow_of(&sheets.manifest, idle)?
        } else {
            idle
        };
        let graphic = sheets.manifest.graphics.get(name)?;
        let frame = *graphic.frames.get(frame_of(graphic, pose))?;
        let image = cache.get(&sheets.dir, name, *player, images)?;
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
        transform.translation = (at + crate::sprites::frame_offset(&frame, 0, 0)).extend(z);
        transform.rotation = Quat::IDENTITY;
    } else if shadow {
        sprite.color = Color::NONE;
    } else {
        let ahead = pose.flight.at((pose.fraction + 0.05).min(1.0));
        let back = pose.flight.at((pose.fraction - 0.05).max(0.0));
        transform.translation = at.extend(z);
        transform.rotation = Quat::from_rotation_z((ahead - back).to_angle());
    }
}

/// The plain brown bolt shown until a projectile's own graphic is ready.
fn bolt() -> Sprite {
    Sprite::from_color(Color::srgb(0.45, 0.3, 0.12), Vec2::new(14.0, 1.5))
}

fn visibility_of(seen: bool) -> Visibility {
    if seen {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Spawns, moves and removes the missile sprites to match the shots in the air.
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
    let tick = crate::content::tick_duration(&game.data).as_secs_f32();
    let alpha = (game.accumulator.as_secs_f32() / tick).min(1.0);
    // Units are drawn from the tick before to this one, so an arrow is too.
    let now = sim.tick().saturating_sub(1) as f32 + alpha;
    let poses: Vec<Option<Pose>> = sim
        .projectiles()
        .iter()
        .map(|shot| pose_of(&game, shot, now, tick))
        .collect();
    let mut have = vec![[false; 2]; poses.len()];
    for (entity, arrow, mut sprite, mut transform, mut visibility) in &mut arrows {
        let part = usize::from(arrow.shadow);
        match poses.get(arrow.shot) {
            Some(Some(pose)) if !have[arrow.shot][part] => {
                have[arrow.shot][part] = true;
                style(
                    &mut sprite,
                    &mut transform,
                    pose,
                    arrow.shadow,
                    &content,
                    &mut cache,
                    &mut images,
                );
                *visibility = visibility_of(pose.seen);
            }
            _ => commands.entity(entity).despawn(),
        }
    }
    for (i, pose) in poses.iter().enumerate() {
        let Some(pose) = pose else {
            continue;
        };
        for shadow in [false, true] {
            if have[i][usize::from(shadow)] {
                continue;
            }
            let mut sprite = bolt();
            if shadow {
                sprite.color = Color::NONE;
            }
            let mut transform = Transform::default();
            style(
                &mut sprite,
                &mut transform,
                pose,
                shadow,
                &content,
                &mut cache,
                &mut images,
            );
            commands.spawn((
                Arrow { shot: i, shadow },
                sprite,
                transform,
                visibility_of(pose.seen),
                DespawnOnExit(AppState::Playing),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An archer's arrow over 4 tiles.
    fn arrow() -> Flight {
        Flight {
            from: Vec2::ZERO,
            aim: Vec2::new(384.0, 0.0),
            tiles: 4.0,
            from_height: 1.5,
            aim_height: 0.0,
            arc: -0.06,
        }
    }

    #[test]
    fn an_arrow_leaves_the_bow_rises_and_comes_down_point_first() {
        let f = arrow();
        assert_eq!(f.at(0.0), Vec2::new(0.0, 36.0), "at bow height");
        assert_eq!(f.at(1.0), Vec2::new(384.0, 0.0), "at the target's feet");
        // Halfway: half the drop, and 0.06 x the distance squared above that.
        let middle = 0.75 + 0.06 * (16.0 + 2.25);
        assert!((f.height(0.5) - middle).abs() < 1e-3);
        // 11 pitches: the first up, the sixth level, the last down.
        let (first, middle, last) = (
            f.pitch_frame(0.0, 11),
            f.pitch_frame(0.4, 11),
            f.pitch_frame(1.0, 11),
        );
        assert!(
            first < 5 && middle == 5 && last > 5,
            "{first} {middle} {last}"
        );
    }
}
