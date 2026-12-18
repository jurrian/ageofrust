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

/// Width of the minimap on screen; its height is half of it.
const WIDTH: f32 = 280.0;

/// Size of the minimap image: twice its size on screen, whatever the map.
pub const IMAGE: UVec2 = UVec2::new(560, 280);

/// Seconds between two redraws of the image at most.
const REDRAW_EVERY: f32 = 0.25;

/// Colour of tiles nobody has explored.
const UNEXPLORED: [u8; 4] = [5, 5, 8, 255];

/// The minimap's UI node.
#[derive(Component)]
pub struct Minimap;

/// The box on the minimap around what the camera shows.
#[derive(Component)]
pub struct MinimapFrame;

/// The image the minimap shows, the tile under each of its pixels and when
/// it was last drawn, with what it showed then.
#[derive(Resource)]
pub struct MinimapImage {
    handle: Handle<Image>,
    tiles: Vec<u32>,
    drawn: Option<(f32, u64)>,
}

/// The map tile under each pixel's centre, row by row; `u32::MAX` off the
/// map.
pub fn pixel_tiles(map: &oar_sim::Map) -> Vec<u32> {
    let (width, height) = (map.width(), map.height());
    let mut tiles = Vec::with_capacity((IMAGE.x * IMAGE.y) as usize);
    for y in 0..IMAGE.y {
        for x in 0..IMAGE.x {
            let centre = (UVec2::new(x, y).as_vec2() + 0.5) / IMAGE.as_vec2() - 0.5;
            let tile = minimap_to_tile(centre, width, height)
                .and_then(|(ne, se)| map.index(Tile::new(ne.floor() as i32, se.floor() as i32)));
            tiles.push(tile.map_or(u32::MAX, |i| u32::try_from(i).expect("map index fits u32")));
        }
    }
    tiles
}

/// The camera's view as a box on the minimap, in fractions of its size
/// from the top left: the camera at `centre`, seeing `area` around it.
pub fn camera_frame(centre: Vec2, area: Rect, width: u16, height: u16) -> Rect {
    let to_minimap = |p: Vec2| {
        let (ne, se) = view::screen_to_phys(centre + p);
        tile_to_minimap(ne, se, width, height) + 0.5
    };
    // Screen y points up, minimap y down.
    Rect::from_corners(
        to_minimap(Vec2::new(area.min.x, area.max.y)),
        to_minimap(Vec2::new(area.max.x, area.min.y)),
    )
}

/// Whether to redraw an image last drawn at `last` (time, what it showed)
/// now that the game shows `version`.
pub fn redraw_due(last: Option<(f32, u64)>, now: f32, version: u64) -> bool {
    match last {
        None => true,
        Some((at, shown)) => shown != version && now - at >= REDRAW_EVERY,
    }
}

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

/// Creates the minimap image and its node in the bottom-right corner.
pub fn spawn(mut commands: Commands, game: Res<Game>, mut images: ResMut<Assets<Image>>) {
    let map = game.sim.map();
    let mut image = Image::new_fill(
        Extent3d {
            width: IMAGE.x,
            height: IMAGE.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    let handle = images.add(image);
    commands
        .spawn((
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
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .with_child((
            MinimapFrame,
            Node {
                position_type: PositionType::Absolute,
                border: px(1.0).all(),
                ..default()
            },
            BorderColor::all(Color::WHITE),
        ));
    commands.insert_resource(MinimapImage {
        handle,
        tiles: pixel_tiles(map),
        drawn: None,
    });
}

/// Keeps the camera's box on the minimap, and redraws the image a few
/// times a second: terrain under the fog and the units the fog shows.
pub fn draw(
    game: Res<Game>,
    time: Res<Time>,
    mut minimap: ResMut<MinimapImage>,
    mut images: ResMut<Assets<Image>>,
    camera: Single<(&Transform, &Projection), With<Camera2d>>,
    mut frame: Single<&mut Node, With<MinimapFrame>>,
) {
    let sim = &game.sim;
    let map = sim.map();
    let (width, height) = (map.width(), map.height());
    let (transform, projection) = *camera;
    if let Projection::Orthographic(o) = projection {
        let f = camera_frame(transform.translation.truncate(), o.area, width, height);
        let wanted = (
            percent(f.min.x * 100.0),
            percent(f.min.y * 100.0),
            percent(f.width() * 100.0),
            percent(f.height() * 100.0),
        );
        if (frame.left, frame.top, frame.width, frame.height) != wanted {
            (frame.left, frame.top, frame.width, frame.height) = wanted;
        }
    }

    let now = time.elapsed_secs();
    let version = sim
        .tick()
        .wrapping_mul(31)
        .wrapping_add(game.fog.generation());
    if !redraw_due(minimap.drawn, now, version) {
        return;
    }
    minimap.drawn = Some((now, version));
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
    let Some(mut image) = images.get_mut(&minimap.handle) else {
        return;
    };
    let Some(data) = image.data.as_mut() else {
        return;
    };
    for (pixel, &tile) in data.as_chunks_mut::<4>().0.iter_mut().zip(&minimap.tiles) {
        *pixel = tiles.get(tile as usize).copied().unwrap_or([0, 0, 0, 0]);
    }
}

/// The order for right-clicking the minimap at `pos` (from -0.5, -0.5 at its
/// top left to 0.5, 0.5): the selected units move there.
pub fn move_order(
    selected: &std::collections::BTreeSet<oar_sim::UnitId>,
    pos: Vec2,
    width: u16,
    height: u16,
) -> Option<oar_sim::CommandPayload> {
    if selected.is_empty() {
        return None;
    }
    let (ne, se) = minimap_to_tile(pos, width, height)?;
    Some(oar_sim::CommandPayload::Move {
        units: selected.iter().copied().collect(),
        target: view::phys_at(ne, se),
    })
}

/// Right-clicking on the minimap sends the selected units to that spot.
pub fn order(
    buttons: Res<ButtonInput<MouseButton>>,
    mut game: ResMut<Game>,
    mut cues: ResMut<crate::audio::Cues>,
    minimap: Single<&RelativeCursorPosition, With<Minimap>>,
) {
    if !buttons.just_pressed(MouseButton::Right)
        || !minimap.cursor_over()
        || game.menu_open
        || game.placing.is_some()
    {
        return;
    }
    let Some(pos) = minimap.normalized else {
        return;
    };
    let map = game.sim.map();
    let Some(order) = move_order(&game.selected, pos, map.width(), map.height()) else {
        return;
    };
    game.pending.push(order);
    if let Some(&first) = game.selected.first() {
        crate::input::voice(&mut cues, &game, first, crate::audio::Occasion::Command);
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
    use bevy::math::{Rect, Vec2};

    use std::collections::BTreeSet;

    use oar_sim::{CommandPayload, UnitId};

    use super::{
        IMAGE, camera_frame, minimap_to_tile, move_order, pixel_tiles, redraw_due, tile_to_minimap,
    };

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn right_clicking_the_minimap_sends_the_selected_units_there() {
        let selected: BTreeSet<UnitId> = [UnitId(3), UnitId(5)].into();
        let Some(CommandPayload::Move { units, target }) =
            move_order(&selected, Vec2::new(0.0, 0.0), 48, 32)
        else {
            panic!("a move order");
        };
        assert_eq!(units, vec![UnitId(3), UnitId(5)]);
        // The middle of the minimap is the middle of the map.
        assert!((target.ne.to_f32() - 24.0).abs() < 0.01, "{target:?}");
        assert!((target.se.to_f32() - 16.0).abs() < 0.01, "{target:?}");
    }

    #[test]
    fn no_order_off_the_map_or_without_a_selection() {
        let selected: BTreeSet<UnitId> = [UnitId(3)].into();
        assert!(
            move_order(&selected, Vec2::new(-0.45, -0.45), 48, 32).is_none(),
            "outside the diamond"
        );
        assert!(
            move_order(&BTreeSet::new(), Vec2::ZERO, 48, 32).is_none(),
            "nothing selected"
        );
    }

    #[test]
    fn the_camera_frame_is_a_box_in_fractions_of_the_minimap() {
        let map = (48, 48);
        let centre = crate::view::phys_to_screen(24.0, 24.0);
        let area = bevy::math::Rect::new(-100.0, -50.0, 100.0, 50.0);
        let f = camera_frame(centre, area, map.0, map.1);
        assert!(close(f.center(), Vec2::new(0.5, 0.5)), "{f:?}");
        assert!(f.width() > 0.0 && f.height() > 0.0);
        let wider = camera_frame(centre, Rect::new(-200.0, -50.0, 200.0, 50.0), map.0, map.1);
        assert!(
            (wider.width() - 2.0 * f.width()).abs() < 1e-4,
            "zooming out widens it"
        );
    }

    #[test]
    fn each_pixel_shows_the_tile_under_its_centre() {
        let map = oar_sim::Map::new(30, 20, oar_data::TerrainId(0));
        let tiles = pixel_tiles(&map);
        assert_eq!(tiles.len(), (IMAGE.x * IMAGE.y) as usize);
        let middle = (IMAGE.y / 2 * IMAGE.x + IMAGE.x / 2) as usize;
        // The map's middle falls on a pixel edge: either tile beside it.
        let near_middle: Vec<u32> = [(14, 9), (14, 10), (15, 9), (15, 10)]
            .iter()
            .map(|&(ne, se)| map.index(oar_core::Tile::new(ne, se)).unwrap() as u32)
            .collect();
        assert!(
            near_middle.contains(&tiles[middle]),
            "the centre pixel shows a middle tile"
        );
        assert_eq!(tiles[0], u32::MAX, "the top left corner is off the diamond");
    }

    #[test]
    fn the_image_is_redrawn_a_few_times_a_second_and_only_after_a_change() {
        assert!(redraw_due(None, 0.0, 5), "the first frame draws");
        assert!(!redraw_due(Some((1.0, 5)), 1.1, 6), "too soon");
        assert!(!redraw_due(Some((1.0, 5)), 2.0, 5), "nothing changed");
        assert!(redraw_due(Some((1.0, 5)), 1.3, 6));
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
