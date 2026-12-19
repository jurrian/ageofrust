//! The sounds, graphics and terrain of *The Age of Kings*' `empires2.dat`
//! (`VER 5.7`, data version 11.5).

use crate::reader::{Field, Reader, Result};
use crate::record;

/// A name stored as a fixed `char[n]`.
pub fn name(r: &mut Reader<'_>, n: usize, field: &str) -> Result<String> {
    r.fixed_string(n, field)
}

/// A name stored with an `i16` length in front.
pub fn sized_name(r: &mut Reader<'_>, field: &str) -> Result<String> {
    let len = r.i16(field)?;
    let len = r.count(i64::from(len), field)?;
    r.fixed_string(len, field)
}

record! {
    /// One file a sound may play.
    pub struct SoundItem {
        pub file_name: [u8; 13],
        pub resource_id: i32,
        pub probability: i16,
        pub civilization: i16,
        pub icon_set: i16,
    }
}

/// A sound: a set of files, one of which plays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub id: i16,
    pub play_delay: i16,
    pub cache_time: i32,
    pub items: Vec<SoundItem>,
}

/// The sounds.
pub fn read_sounds(r: &mut Reader<'_>) -> Result<Vec<Sound>> {
    let n = r.i16("sound_count")?;
    let n = r.count(i64::from(n), "sound_count")?;
    r.array(n, |r| {
        let id = r.i16("Sound.id")?;
        let play_delay = r.i16("Sound.play_delay")?;
        let files = r.i16("Sound.file_count")?;
        let files = r.count(i64::from(files), "Sound.file_count")?;
        let cache_time = r.i32("Sound.cache_time")?;
        let items = r.array(files, |r| SoundItem::read(r, "SoundItem"))?;
        Ok(Sound {
            id,
            play_delay,
            cache_time,
            items,
        })
    })
}

record! {
    /// One layer of a graphic: another graphic drawn at an offset.
    pub struct GraphicDelta {
        pub graphic_id: i16,
        pub padding1: i16,
        pub sprite_ptr: i32,
        pub offset_x: i16,
        pub offset_y: i16,
        pub display_angle: i16,
        pub padding2: i16,
    }
}

record! {
    /// A sound played at a frame of a graphic's angle.
    pub struct AngleSound {
        pub frame: i16,
        pub sound: i16,
        pub frame2: i16,
        pub sound2: i16,
        pub frame3: i16,
        pub sound3: i16,
    }
}

/// An animation: a sprite sheet with frames, angles and timing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graphic {
    pub name: String,
    pub file_name: String,
    pub slp: i32,
    pub layer: u8,
    pub player_color: i16,
    pub transparent_selection: u8,
    pub coordinates: [i16; 4],
    pub sound_id: i16,
    pub angle_sounds_used: u8,
    pub frame_count: i16,
    pub angle_count: i16,
    pub speed_multiplier: f32,
    /// Seconds one frame shows.
    pub frame_duration: f32,
    pub replay_delay: f32,
    pub sequence_type: u8,
    pub id: i16,
    pub mirroring_mode: u8,
    pub editor_flag: u8,
    pub deltas: Vec<GraphicDelta>,
    pub angle_sounds: Vec<AngleSound>,
}

fn read_graphic(r: &mut Reader<'_>) -> Result<Graphic> {
    let name = name(r, 21, "Graphic.name")?;
    let file_name = self::name(r, 13, "Graphic.file_name")?;
    let slp = r.i32("Graphic.slp")?;
    r.skip(2, "Graphic.loaded and old colour flag")?;
    let layer = r.u8("Graphic.layer")?;
    let player_color = r.i16("Graphic.player_color")?;
    let transparent_selection = r.u8("Graphic.transparent_selection")?;
    let coordinates = <[i16; 4]>::read(r, "Graphic.coordinates")?;
    let delta_count = r.i16("Graphic.delta_count")?;
    let delta_count = r.count(i64::from(delta_count), "Graphic.delta_count")?;
    let sound_id = r.i16("Graphic.sound_id")?;
    let angle_sounds_used = r.u8("Graphic.angle_sounds_used")?;
    let frame_count = r.i16("Graphic.frame_count")?;
    let angle_count = r.i16("Graphic.angle_count")?;
    let speed_multiplier = r.f32("Graphic.speed_multiplier")?;
    let frame_duration = r.f32("Graphic.frame_duration")?;
    let replay_delay = r.f32("Graphic.replay_delay")?;
    let sequence_type = r.u8("Graphic.sequence_type")?;
    let id = r.i16("Graphic.id")?;
    let mirroring_mode = r.u8("Graphic.mirroring_mode")?;
    let editor_flag = r.u8("Graphic.editor_flag")?;
    let deltas = r.array(delta_count, |r| GraphicDelta::read(r, "GraphicDelta"))?;
    let angle_sounds = if angle_sounds_used != 0 {
        let n = r.count(i64::from(angle_count), "Graphic.angle_count")?;
        r.array(n, |r| AngleSound::read(r, "AngleSound"))?
    } else {
        Vec::new()
    };
    Ok(Graphic {
        name,
        file_name,
        slp,
        layer,
        player_color,
        transparent_selection,
        coordinates,
        sound_id,
        angle_sounds_used,
        frame_count,
        angle_count,
        speed_multiplier,
        frame_duration,
        replay_delay,
        sequence_type,
        id,
        mirroring_mode,
        editor_flag,
        deltas,
        angle_sounds,
    })
}

/// The graphics, indexed by id; `None` where the file has no graphic.
pub fn read_graphics(r: &mut Reader<'_>) -> Result<Vec<Option<Graphic>>> {
    let n = r.i16("graphic_count")?;
    let n = r.count(i64::from(n), "graphic_count")?;
    let pointers = r.array(n, |r| r.i32("graphic pointer"))?;
    pointers
        .into_iter()
        .map(|p| {
            if p == 0 {
                Ok(None)
            } else {
                read_graphic(r).map(Some)
            }
        })
        .collect()
}

/// How many frames and angles one tile type of a terrain shows.
pub type FrameData = [i16; 3];

/// Tile types a terrain or a border has graphics for.
const TILE_TYPES: usize = 19;
/// Slots for units a terrain places by itself.
const TERRAIN_UNITS: usize = 30;

/// A terrain: its look, and how it blends with the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Terrain {
    pub enabled: u8,
    pub random: u8,
    pub name: String,
    pub file_name: String,
    pub slp: i32,
    pub shape_ptr: i32,
    pub sound_id: i32,
    pub blend_priority: i32,
    pub blend_type: i32,
    pub colors: [u8; 3],
    pub cliff_colors: [u8; 2],
    pub passable_terrain: u8,
    pub impassable_terrain: u8,
    pub is_animated: u8,
    pub animation_frames: i16,
    pub pause_frames: i16,
    pub interval: f32,
    pub pause_between_loops: f32,
    pub elevation_graphics: Vec<FrameData>,
    pub terrain_to_draw: i16,
    pub terrain_dimensions: [i16; 2],
    /// Which terrain each other terrain blends into this one with.
    pub borders: Vec<i16>,
    pub terrain_unit_id: Vec<i16>,
    pub terrain_unit_density: Vec<i16>,
    pub terrain_unit_centering: Vec<u8>,
    pub number_of_terrain_units_used: i16,
}

/// The animation fields every terrain and border starts with after its colours.
fn skip_animation(r: &mut Reader<'_>) -> Result<()> {
    // frame, draw frame, animate-last, frame-changed, drawn
    r.skip(2 + 2 + 4 + 1 + 1, "terrain animation state")
}

fn read_terrain(r: &mut Reader<'_>, terrains: usize) -> Result<Terrain> {
    let enabled = r.u8("Terrain.enabled")?;
    let random = r.u8("Terrain.random")?;
    let name = name(r, 13, "Terrain.name")?;
    let file_name = self::name(r, 13, "Terrain.file_name")?;
    let slp = r.i32("Terrain.slp")?;
    let shape_ptr = r.i32("Terrain.shape_ptr")?;
    let sound_id = r.i32("Terrain.sound_id")?;
    let blend_priority = r.i32("Terrain.blend_priority")?;
    let blend_type = r.i32("Terrain.blend_type")?;
    let colors = <[u8; 3]>::read(r, "Terrain.colors")?;
    let cliff_colors = <[u8; 2]>::read(r, "Terrain.cliff_colors")?;
    let passable_terrain = r.u8("Terrain.passable_terrain")?;
    let impassable_terrain = r.u8("Terrain.impassable_terrain")?;
    let is_animated = r.u8("Terrain.is_animated")?;
    let animation_frames = r.i16("Terrain.animation_frames")?;
    let pause_frames = r.i16("Terrain.pause_frames")?;
    let interval = r.f32("Terrain.interval")?;
    let pause_between_loops = r.f32("Terrain.pause_between_loops")?;
    skip_animation(r)?;
    let elevation_graphics = r.array(TILE_TYPES, |r| FrameData::read(r, "Terrain.elevation"))?;
    let terrain_to_draw = r.i16("Terrain.terrain_to_draw")?;
    let terrain_dimensions = <[i16; 2]>::read(r, "Terrain.dimensions")?;
    let borders = r.array(terrains, |r| r.i16("Terrain.borders"))?;
    let terrain_unit_id = r.array(TERRAIN_UNITS, |r| r.i16("Terrain.unit_id"))?;
    let terrain_unit_density = r.array(TERRAIN_UNITS, |r| r.i16("Terrain.unit_density"))?;
    let terrain_unit_centering = r.array(TERRAIN_UNITS, |r| r.u8("Terrain.unit_centering"))?;
    let number_of_terrain_units_used = r.i16("Terrain.units_used")?;
    r.skip(2, "Terrain.phantom")?;
    Ok(Terrain {
        enabled,
        random,
        name,
        file_name,
        slp,
        shape_ptr,
        sound_id,
        blend_priority,
        blend_type,
        colors,
        cliff_colors,
        passable_terrain,
        impassable_terrain,
        is_animated,
        animation_frames,
        pause_frames,
        interval,
        pause_between_loops,
        elevation_graphics,
        terrain_to_draw,
        terrain_dimensions,
        borders,
        terrain_unit_id,
        terrain_unit_density,
        terrain_unit_centering,
        number_of_terrain_units_used,
    })
}

/// A terrain border: the edge graphics where one terrain meets another.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainBorder {
    pub enabled: u8,
    pub random: u8,
    pub name: String,
    pub file_name: String,
    pub slp: i32,
    pub shape_ptr: i32,
    pub sound_id: i32,
    pub colors: [u8; 3],
    pub is_animated: u8,
    /// Per tile type, twelve frame sets.
    pub borders: Vec<Vec<FrameData>>,
    pub draw_terrain: i16,
    pub underlay_terrain: i16,
    pub border_style: i16,
}

fn read_border(r: &mut Reader<'_>) -> Result<TerrainBorder> {
    let enabled = r.u8("TerrainBorder.enabled")?;
    let random = r.u8("TerrainBorder.random")?;
    let name = name(r, 13, "TerrainBorder.name")?;
    let file_name = self::name(r, 13, "TerrainBorder.file_name")?;
    let slp = r.i32("TerrainBorder.slp")?;
    let shape_ptr = r.i32("TerrainBorder.shape_ptr")?;
    let sound_id = r.i32("TerrainBorder.sound_id")?;
    let colors = <[u8; 3]>::read(r, "TerrainBorder.colors")?;
    let is_animated = r.u8("TerrainBorder.is_animated")?;
    // animation frames, pause frames, interval, pause between loops
    r.skip(2 + 2 + 4 + 4, "TerrainBorder.animation")?;
    skip_animation(r)?;
    let borders = r.array(TILE_TYPES, |r| {
        r.array(12, |r| FrameData::read(r, "TerrainBorder.frames"))
    })?;
    Ok(TerrainBorder {
        enabled,
        random,
        name,
        file_name,
        slp,
        shape_ptr,
        sound_id,
        colors,
        is_animated,
        borders,
        draw_terrain: r.i16("TerrainBorder.draw_terrain")?,
        underlay_terrain: r.i16("TerrainBorder.underlay_terrain")?,
        border_style: r.i16("TerrainBorder.border_style")?,
    })
}

/// The map, its terrains and their borders.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainBlock {
    pub map_width: i32,
    pub map_height: i32,
    pub world_width: i32,
    pub world_height: i32,
    /// Width, height and vertical offset of each tile type.
    pub tile_sizes: Vec<[i16; 3]>,
    pub terrains: Vec<Terrain>,
    pub borders: Vec<TerrainBorder>,
    pub tile_width: i16,
    pub tile_height: i16,
    pub tile_half_height: i16,
    pub tile_half_width: i16,
    pub elevation_height: i16,
}

/// Reads the terrain block; `terrains` is the terrain count from the file's header.
pub fn read_terrain_block(r: &mut Reader<'_>, terrains: usize) -> Result<TerrainBlock> {
    // virtual function and map pointers
    r.skip(8, "TerrainBlock.pointers")?;
    let map_width = r.i32("TerrainBlock.map_width")?;
    let map_height = r.i32("TerrainBlock.map_height")?;
    let world_width = r.i32("TerrainBlock.world_width")?;
    let world_height = r.i32("TerrainBlock.world_height")?;
    let tile_sizes = r.array(TILE_TYPES, |r| <[i16; 3]>::read(r, "TileSize"))?;
    r.skip(2, "TerrainBlock.padding")?;
    let terrain_list = r.array(terrains, |r| read_terrain(r, terrains))?;
    let borders = r.array(16, read_border)?;
    // row offset pointer, the map's four corners and the two bounds one past
    r.skip(4 + 6 * 4, "TerrainBlock.bounds")?;
    // terrains used, borders used, max terrain
    r.skip(3 * 2, "TerrainBlock.used")?;
    let tile_width = r.i16("TerrainBlock.tile_width")?;
    let tile_height = r.i16("TerrainBlock.tile_height")?;
    let tile_half_height = r.i16("TerrainBlock.tile_half_height")?;
    let tile_half_width = r.i16("TerrainBlock.tile_half_width")?;
    let elevation_height = r.i16("TerrainBlock.elevation_height")?;
    // current row and column, the block's rows and columns
    r.skip(6 * 2, "TerrainBlock.cursor")?;
    // search map pointers, any-frame-change, map-visible, fog
    r.skip(4 + 4 + 1 + 1 + 1, "TerrainBlock.flags")?;
    r.skip(21, "TerrainBlock.bytes")?;
    r.skip(157 * 4, "TerrainBlock.pointers 2")?;
    Ok(TerrainBlock {
        map_width,
        map_height,
        world_width,
        world_height,
        tile_sizes,
        terrains: terrain_list,
        borders,
        tile_width,
        tile_height,
        tile_half_height,
        tile_half_width,
        elevation_height,
    })
}
