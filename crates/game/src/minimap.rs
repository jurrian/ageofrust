//! The minimap: the map seen from above, shaped like its isometric view.
//!
//! The image is the screen projection of the whole map, scaled down, so the
//! map is a diamond in it and the camera's view is a plain rectangle.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::RelativeCursorPosition;
use oar_core::Tile;
use oar_sim::grid::footprint_tiles;

use crate::fog::TileFog;
use crate::{AppState, Game, HudNode, unit_color, view};

/// Minimap pixels per tile along the map's diagonal.
const PIXELS_PER_TILE: u32 = 2;

/// Width of the minimap on screen; its height is half of it.
const WIDTH: f32 = 280.0;

/// Colour of tiles nobody has explored.
const UNEXPLORED: [u8; 4] = [5, 5, 8, 255];

/// The minimap's UI node.
#[derive(Component)]
pub struct Minimap;

/// The image the minimap shows.
#[derive(Resource)]
pub struct MinimapImage(Handle<Image>);

/// Position in the minimap node, from (-0.5, -0.5) at the top left to
/// (0.5, 0.5) at the bottom right, of the map position (`ne`, `se`) in tiles.
pub fn tile_to_minimap(ne: f32, se: f32, width: u16, height: u16) -> Vec2 {
    let diagonal = f32::from(width) + f32::from(height);
    let x = (ne + se) / diagonal - 0.5;
    let y = (f32::from(width) - (ne - se)) / diagonal - 0.5;
    Vec2::new(x, y)
}

/// The map position in tiles at a position in the minimap node; `None` off the map.
pub fn minimap_to_tile(pos: Vec2, width: u16, height: u16) -> Option<(f32, f32)> {
    let diagonal = f32::from(width) + f32::from(height);
    let sum = (pos.x + 0.5) * diagonal;
    let difference = f32::from(width) - (pos.y + 0.5) * diagonal;
    let (ne, se) = ((sum + difference) / 2.0, (sum - difference) / 2.0);
    let inside = (0.0..=f32::from(width)).contains(&ne) && (0.0..=f32::from(height)).contains(&se);
    inside.then_some((ne, se))
}

/// Size of the minimap image in pixels.
fn image_size(width: u16, height: u16) -> UVec2 {
    let diagonal = u32::from(width) + u32::from(height);
    UVec2::new(2 * diagonal * PIXELS_PER_TILE, diagonal * PIXELS_PER_TILE)
}

/// Creates the minimap image and its node in the bottom-right corner.
pub fn spawn(mut commands: Commands, game: Res<Game>, mut images: ResMut<Assets<Image>>) {
    let map = game.sim.map();
    let size = image_size(map.width(), map.height());
    let mut image = Image::new_fill(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    let handle = images.add(image);
    commands.spawn((
        Minimap,
        HudNode,
        DespawnOnExit(AppState::Playing),
        ImageNode::new(handle.clone()),
        RelativeCursorPosition::default(),
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(12.0),
            bottom: Val::Px(12.0),
            width: Val::Px(WIDTH),
            height: Val::Px(WIDTH / 2.0),
            ..default()
        },
    ));
    commands.insert_resource(MinimapImage(handle));
}

/// Redraws the minimap: terrain under the fog, the units the fog shows and
/// the camera's view.
pub fn draw(
    game: Res<Game>,
    minimap: Res<MinimapImage>,
    mut images: ResMut<Assets<Image>>,
    camera: Single<(&Transform, &Projection), With<Camera2d>>,
) {
    let Some(mut image) = images.get_mut(&minimap.0) else {
        return;
    };
    let sim = &game.sim;
    let map = sim.map();
    let (width, height) = (map.width(), map.height());

    let mut tiles = vec![UNEXPLORED; usize::from(width) * usize::from(height)];
    for se in 0..i32::from(height) {
        for ne in 0..i32::from(width) {
            let tile = Tile::new(ne, se);
            let terrain = &sim.data().terrains[usize::from(map.get(tile).expect("tile on map").0)];
            let [r, g, b] = terrain.color;
            let dim = |c: u8| (u16::from(c) * 9 / 20) as u8;
            let i = map.index(tile).expect("tile on map");
            tiles[i] = match game.fog.tile(tile) {
                TileFog::Visible => [r, g, b, 255],
                TileFog::Explored => [dim(r), dim(g), dim(b), 255],
                TileFog::Unexplored => UNEXPLORED,
            };
        }
    }
    for unit in sim
        .units()
        .iter()
        .filter(|u| game.fog.shows(sim, game.player, u))
    {
        let color = unit_color(sim, unit).to_srgba().to_u8_array();
        let size = sim.type_of(unit).footprint.unwrap_or(1);
        for t in footprint_tiles(unit.pos.tile(), size) {
            if let Some(i) = map.index(t) {
                tiles[i] = color;
            }
        }
    }

    let size = image_size(width, height);
    let (transform, projection) = *camera;
    let frame = match projection {
        Projection::Orthographic(o) => {
            let to_pixels = |p: Vec2| {
                let (ne, se) = view::screen_to_phys(transform.translation.truncate() + p);
                (tile_to_minimap(ne, se, width, height) + 0.5) * size.as_vec2()
            };
            // Screen y points up, image y down.
            Some(Rect::from_corners(
                to_pixels(Vec2::new(o.area.min.x, o.area.max.y)),
                to_pixels(Vec2::new(o.area.max.x, o.area.min.y)),
            ))
        }
        _ => None,
    };

    let Some(data) = image.data.as_mut() else {
        return;
    };
    for y in 0..size.y {
        for x in 0..size.x {
            let centre = (UVec2::new(x, y).as_vec2() + 0.5) / size.as_vec2() - 0.5;
            let mut color = match minimap_to_tile(centre, width, height) {
                Some((ne, se)) => map
                    .index(Tile::new(ne.floor() as i32, se.floor() as i32))
                    .map_or([0, 0, 0, 0], |i| tiles[i]),
                None => [0, 0, 0, 0],
            };
            if let Some(f) = frame {
                // The frame's edges, as whole pixels.
                let (left, right) = (f.min.x.floor(), f.max.x.floor());
                let (top, bottom) = (f.min.y.floor(), f.max.y.floor());
                let (px, py) = (x as f32, y as f32);
                let on_side = (px == left || px == right) && (top..=bottom).contains(&py);
                let on_edge = (py == top || py == bottom) && (left..=right).contains(&px);
                if on_side || on_edge {
                    color = [255, 255, 255, 255];
                }
            }
            let i = usize::try_from((y * size.x + x) * 4).expect("image fits memory");
            data[i..i + 4].copy_from_slice(&color);
        }
    }
}

/// Clicking or dragging on the minimap moves the camera there.
pub fn click(
    buttons: Res<ButtonInput<MouseButton>>,
    game: Res<Game>,
    minimap: Single<&RelativeCursorPosition, With<Minimap>>,
    mut camera: Single<&mut Transform, With<Camera2d>>,
) {
    if !buttons.pressed(MouseButton::Left) || !minimap.cursor_over() {
        return;
    }
    let map = game.sim.map();
    let Some(pos) = minimap.normalized else {
        return;
    };
    if let Some((ne, se)) = minimap_to_tile(pos, map.width(), map.height()) {
        camera.translation = view::phys_to_screen(ne, se).extend(camera.translation.z);
    }
}

#[cfg(test)]
mod tests {
    use bevy::math::Vec2;

    use super::{minimap_to_tile, tile_to_minimap};

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn map_corners_are_the_diamond_corners() {
        // Node positions run from (-0.5, -0.5) top left to (0.5, 0.5) bottom right.
        assert!(
            close(tile_to_minimap(0.0, 0.0, 48, 48), Vec2::new(-0.5, 0.0)),
            "west"
        );
        assert!(
            close(tile_to_minimap(48.0, 0.0, 48, 48), Vec2::new(0.0, -0.5)),
            "north"
        );
        assert!(
            close(tile_to_minimap(0.0, 48.0, 48, 48), Vec2::new(0.0, 0.5)),
            "south"
        );
        assert!(
            close(tile_to_minimap(48.0, 48.0, 48, 48), Vec2::new(0.5, 0.0)),
            "east"
        );
        assert!(
            close(tile_to_minimap(24.0, 24.0, 48, 48), Vec2::ZERO),
            "centre"
        );
    }

    #[test]
    fn minimap_positions_map_back_to_tiles() {
        for (ne, se) in [(3.5, 7.25), (40.0, 1.0), (24.0, 24.0)] {
            let back = minimap_to_tile(tile_to_minimap(ne, se, 48, 32), 48, 32).unwrap();
            assert!(
                (back.0 - ne).abs() < 1e-3 && (back.1 - se).abs() < 1e-3,
                "{ne},{se} -> {back:?}"
            );
        }
    }

    #[test]
    fn corners_outside_the_diamond_are_off_the_map() {
        assert_eq!(minimap_to_tile(Vec2::new(-0.45, -0.45), 48, 48), None);
        assert_eq!(minimap_to_tile(Vec2::new(0.45, 0.45), 48, 48), None);
        assert!(minimap_to_tile(Vec2::new(0.0, 0.0), 48, 48).is_some());
    }
}
