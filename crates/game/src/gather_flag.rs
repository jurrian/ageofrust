//! The flag at the gather point of a selected building, as The Age of Kings
//! shows it: one waving flag, only for the building's owner, only while the
//! building is selected. It shows on fogged and unexplored ground too.

use bevy::prelude::*;
use oar_core::Phys2;
use oar_sim::{PlayerId, Sim, TICKS_PER_SECOND, UnitId};

use crate::{Game, content, sprites, view};

/// The Age of Kings draws the flag with the colour table of its first player
/// (blue), whoever owns the building (`00524810`).
const FLAG_COLOR: usize = 0;

/// A flag drawn on the map.
#[derive(Component)]
pub struct GatherFlag;

/// Where flags stand: the gather points of the selected buildings of
/// `player`. A building that is its own gather point shows none.
fn points<'a>(
    sim: &Sim,
    player: PlayerId,
    selected: impl IntoIterator<Item = &'a UnitId>,
) -> Vec<Phys2> {
    let mut points: Vec<Phys2> = Vec::new();
    for unit in selected.into_iter().filter_map(|&id| sim.unit(id)) {
        let (Some(point), Some(size)) = (unit.gather_point(), sim.type_of(unit).footprint) else {
            continue;
        };
        let own = oar_sim::grid::footprint_tiles(unit.pos.tile(), size).any(|t| t == point.tile());
        if unit.owner == Some(player) && !own && !points.contains(&point) {
            points.push(point);
        }
    }
    points
}

/// Places, animates and removes the flags.
pub fn draw(
    mut commands: Commands,
    game: Res<Game>,
    content: Res<content::Content>,
    mut cache: ResMut<sprites::SheetCache>,
    mut images: ResMut<Assets<Image>>,
    mut flags: Query<(Entity, &mut Sprite, &mut Transform), With<GatherFlag>>,
) {
    let flag = content.sprites.as_ref().and_then(|sheets| {
        let name = sheets.manifest.gather_flag.as_ref()?;
        let graphic = sheets.manifest.graphics.get(name)?;
        // It waves in game time, so it stops with a paused game.
        let elapsed = game.sim.tick() as f32 / TICKS_PER_SECOND as f32;
        let frame = *graphic
            .frames
            .get(sprites::frame_index(graphic, 0, elapsed))?;
        let image = cache.get(&sheets.dir, name, FLAG_COLOR, &mut images)?;
        Some((image, frame))
    });
    let mut old = flags.iter_mut();
    if let Some((image, frame)) = flag {
        let rect = Rect::new(
            frame.x as f32,
            frame.y as f32,
            (frame.x + frame.w) as f32,
            (frame.y + frame.h) as f32,
        );
        for point in points(&game.sim, game.player, &game.selected) {
            let at = view::screen_of(point);
            // In the depth order of the units, in front of what stands there.
            let depth = 1.0 - at.y * 1e-5 + 1e-6;
            let place = Transform::from_translation(
                (at + sprites::frame_offset(&frame, 0, 0)).extend(depth),
            );
            let picture = Sprite {
                image: image.clone(),
                rect: Some(rect),
                ..default()
            };
            match old.next() {
                Some((_, mut sprite, mut transform)) => {
                    if sprite.image != picture.image || sprite.rect != picture.rect {
                        *sprite = picture;
                    }
                    transform.set_if_neq(place);
                }
                None => {
                    commands.spawn((
                        GatherFlag,
                        picture,
                        place,
                        DespawnOnExit(crate::AppState::Playing),
                    ));
                }
            }
        }
    }
    for (entity, ..) in old {
        commands.entity(entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_data::GameData;
    use oar_sim::{Command, CommandPayload, Sim, UnitId};

    use super::points;
    use crate::sandbox;

    #[test]
    fn a_selected_building_flies_its_flag_unless_it_is_its_own_gather_point() {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        let mut sim = Sim::new(data.clone(), &sandbox::setup(&data)).unwrap();
        let centre = sim
            .units()
            .iter()
            .find(|u| sim.type_of(u).name == "town_center")
            .unwrap();
        let (id, pos, player): (UnitId, _, _) = (centre.id, centre.pos, centre.owner.unwrap());
        let mut away = pos;
        away.ne += oar_core::Fixed::from_int(6);
        let set = |sim: &mut Sim, at| {
            let command = Command {
                tick: sim.tick(),
                player,
                payload: CommandPayload::SetGatherPoint {
                    buildings: vec![id],
                    at,
                },
            };
            sim.step(&[command]).unwrap();
        };
        assert!(points(&sim, player, [&id]).is_empty());
        set(&mut sim, away);
        assert_eq!(points(&sim, player, [&id]), [away]);
        assert!(points(&sim, player, []).is_empty());
        set(&mut sim, pos);
        assert!(points(&sim, player, [&id]).is_empty());
    }
}
