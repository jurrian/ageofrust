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

/// What of a shot a sprite shows. `body` 0 is the missile that hurts, the
/// rest a siege weapon's harmless stones.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Part {
    Missile(u8),
    Shadow(u8),
    /// The puff at this place along a body's trail.
    Puff(u8, u16),
}

/// A sprite of the shot at this place in `Sim::projectiles`.
#[derive(Component)]
pub struct Arrow {
    shot: usize,
    part: Part,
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

/// Seconds a puff of a graphic without an animation stays.
const PUFF_SECONDS: f32 = 0.3;

/// Where a shot is drawn.
#[derive(Clone)]
struct Pose {
    flight: Flight,
    fraction: f32,
    /// Seconds in the air, for a graphic that animates.
    elapsed: f32,
    seen: bool,
    /// The converted graphic of the projectile and its player colour.
    missile: Option<(String, usize)>,
    /// The puffs behind it, and the stones flying with it.
    trail: Option<oar_data::Trail>,
    debris: Option<oar_data::Debris>,
    /// Half the sides of the area the stones spread over, on screen.
    spread: Vec2,
    /// Tells this shot's stones apart from another's.
    seed: u64,
}

/// A number from -1 to 1 that depends only on `seed`: the stones keep their
/// places from frame to frame and nothing here touches the simulation's
/// randomness.
fn jitter(seed: u64) -> f32 {
    let mut x = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) % 2001) as f32 / 1000.0 - 1.0
}

/// Everything to draw for one shot: the missile, its shadow, a siege weapon's
/// stones scattered around it, and the puffs behind each of them. `length` is
/// the seconds the flight takes.
fn parts_of(pose: &Pose, length: f32) -> Vec<(Part, Pose)> {
    let mut bodies = vec![pose.clone()];
    if let (Some(debris), Some((_, player))) = (pose.debris, &pose.missile) {
        for k in 1..=u64::from(debris.count) {
            let mut stone = pose.clone();
            let offset = |axis: u64| jitter(pose.seed ^ (k << 8) ^ axis);
            stone.flight.aim += Vec2::new(offset(1), offset(2)) * pose.spread;
            // They leave the sling a little apart, too.
            stone.flight.from += Vec2::new(offset(3), offset(4)) * pose.spread * 0.2;
            stone.flight.arc *= 1.0 + offset(5) * 0.15;
            stone.missile = Some((oar_data::missile_name(debris.sprite), *player));
            stone.trail = debris.trail;
            bodies.push(stone);
        }
    }
    let mut parts = Vec::new();
    for (body, at) in bodies.into_iter().enumerate() {
        let body = body as u8;
        if let (Some(trail), Some((_, player))) = (at.trail, &at.missile) {
            let spacing = trail.spacing.to_f32() / at.flight.tiles.max(0.1);
            let behind = (at.fraction / spacing) as u16;
            for m in 1..=behind {
                let mut puff = at.clone();
                puff.fraction = f32::from(m) * spacing;
                puff.elapsed = (at.fraction - puff.fraction) * length;
                puff.missile = Some((oar_data::missile_name(trail.sprite), *player));
                parts.push((Part::Puff(body, m), puff));
            }
        }
        parts.push((Part::Shadow(body), at.clone()));
        parts.push((Part::Missile(body), at));
    }
    parts
}

/// The converted graphic of the projectile `shot` flies as (the arrow, the
/// stone of a mangonel), with the colour of its player.
fn pose_of(game: &Game, shot: &oar_sim::shots::Shot, now: f32, tick: f32) -> Option<(Pose, f32)> {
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
    let pose = Pose {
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
        trail: projectile.trail,
        debris: projectile.debris,
        spread: Vec2::new(
            projectile.muzzle.spread_width.to_f32() * view::TILE_W / 2.0,
            projectile.muzzle.spread_length.to_f32() * view::TILE_H / 2.0,
        ),
        seed: (u64::from(shot.shooter.0) << 32) ^ u64::from(launched as u32),
    };
    Some((pose, length * tick))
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
    part: Part,
    content: &crate::content::Content,
    cache: &mut crate::sprites::SheetCache,
    images: &mut Assets<Image>,
) {
    let shadow = matches!(part, Part::Shadow(_));
    let puff = matches!(part, Part::Puff(..));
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
        if puff {
            // A puff plays once where it was left.
            let frame_time = graphic.frame_time.to_f32();
            let lasts = if frame_time > 0.0 {
                frame_time * f32::from(graphic.frames_per_angle)
            } else {
                PUFF_SECONDS
            };
            if pose.elapsed >= lasts {
                return None;
            }
        }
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
    } else if shadow || puff {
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
    let mut wanted: std::collections::HashMap<(usize, Part), Pose> = sim
        .projectiles()
        .iter()
        .enumerate()
        .filter_map(|(i, shot)| Some((i, pose_of(&game, shot, now, tick)?)))
        .flat_map(|(i, (pose, length))| {
            parts_of(&pose, length)
                .into_iter()
                .map(move |(part, pose)| ((i, part), pose))
        })
        .collect();
    for (entity, arrow, mut sprite, mut transform, mut visibility) in &mut arrows {
        match wanted.remove(&(arrow.shot, arrow.part)) {
            Some(pose) => {
                style(
                    &mut sprite,
                    &mut transform,
                    &pose,
                    arrow.part,
                    &content,
                    &mut cache,
                    &mut images,
                );
                *visibility = visibility_of(pose.seen);
            }
            None => commands.entity(entity).despawn(),
        }
    }
    for ((shot, part), pose) in wanted {
        let mut sprite = bolt();
        if !matches!(part, Part::Missile(_)) {
            sprite.color = Color::NONE;
        }
        let mut transform = Transform::default();
        style(
            &mut sprite,
            &mut transform,
            &pose,
            part,
            &content,
            &mut cache,
            &mut images,
        );
        commands.spawn((
            Arrow { shot, part },
            sprite,
            transform,
            visibility_of(pose.seen),
            DespawnOnExit(AppState::Playing),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_siege_shot_scatters_stones_that_keep_their_places_and_leave_puffs() {
        let trail = oar_data::Trail {
            sprite: 2,
            spacing: oar_core::Fixed::ONE,
        };
        let pose = Pose {
            flight: arrow(),
            fraction: 0.6,
            elapsed: 0.6,
            seen: true,
            missile: Some(("missile_1".into(), 0)),
            trail: Some(trail),
            debris: Some(oar_data::Debris {
                count: 5,
                sprite: 3,
                trail: Some(trail),
            }),
            spread: Vec2::splat(30.0),
            seed: 7,
        };
        let parts = parts_of(&pose, 1.0);
        let count = |f: fn(&Part) -> bool| parts.iter().filter(|(p, _)| f(p)).count();
        assert_eq!(count(|p| matches!(p, Part::Missile(_))), 6);
        // 2.4 of 4 tiles flown: two puffs behind each.
        assert_eq!(count(|p| matches!(p, Part::Puff(..))), 12);
        let aims = |parts: &[(Part, Pose)]| {
            parts
                .iter()
                .filter(|(p, _)| matches!(p, Part::Missile(_)))
                .map(|(_, p)| p.flight.aim)
                .collect::<Vec<_>>()
        };
        assert_eq!(aims(&parts), aims(&parts_of(&pose, 1.0)));
        assert_ne!(aims(&parts)[1], aims(&parts)[2]);
    }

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
