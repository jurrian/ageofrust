//! The middle sections: the terrain block, random maps and effects.

use crate::reader::{Field, Reader, Result};
use crate::record;

record! {
    /// The size of one tile shape.
    pub struct TileSize {
        pub width: i16,
        pub height: i16,
        pub delta_z: i16,
    }
}

record! {
    /// A graphic for one elevation shape.
    pub struct FrameData {
        pub frame_count: i16,
        pub angle_count: i16,
        pub shape_id: i16,
    }
}

record! {
    /// A terrain.
    pub struct Terrain {
        pub enabled: i8,
        pub random: i8,
        pub is_water: i8,
        pub hide_in_editor: i8,
        pub string_id: i32,
        pub internal_name: String,
        pub filename: String,
        pub slp_id: i32,
        pub shape_ptr: i32,
        pub sound_id: i32,
        pub wwise_sound_id: u32,
        pub wwise_stop_sound_id: u32,
        pub blend_priority: i32,
        pub blend_mode: i32,
        pub overlay_mask_name: String,
        pub map_color_hi: u8,
        pub map_color_med: u8,
        pub map_color_low: u8,
        pub map_color_cliff_lt: u8,
        pub map_color_cliff_rt: u8,
        pub passable_terrain: i8,
        pub impassable_terrain: i8,
        pub is_animated: i8,
        pub animation_frame_count: i16,
        pub pause_frame_count: i16,
        pub interval: f32,
        pub pause_between_loops: f32,
        pub frame: i16,
        pub draw_frame: i16,
        pub animate_last: f32,
        pub frame_changed: i8,
        pub drawn: i8,
        pub elevation_graphics: [FrameData; 19],
        pub terrain_replacement_id: i16,
        pub terrain_to_draw0: i16,
        pub terrain_to_draw1: i16,
        pub terrain_unit_masked_density: [i16; 30],
        pub terrain_unit_id: [i16; 30],
        pub terrain_unit_density: [i16; 30],
        pub terrain_placement_flag: [i8; 30],
        pub terrain_units_used_count: i16,
        pub phantom: i16,
    }
}

/// The number of terrain slots in DE2 files.
pub const TERRAIN_SLOTS: usize = 200;

/// The terrain block between the graphics and the random maps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainBlock {
    pub tile_sizes: [TileSize; 19],
    pub terrains: Vec<Terrain>,
    pub terrain_count_additional: u16,
    pub borders_used: u16,
    pub max_terrain: i16,
    pub tile_width: i16,
    pub tile_height: i16,
    pub tile_half_height: i16,
    pub tile_half_width: i16,
    pub elev_height: i16,
}

/// Reads the terrain block.
pub fn read_terrain_block(r: &mut Reader<'_>) -> Result<TerrainBlock> {
    r.skip(6 * 4, "map pointers and sizes")?;
    let tile_sizes = <[TileSize; 19]>::read(r, "TileSize")?;
    r.skip(2, "padding")?;
    let terrains = r.array(TERRAIN_SLOTS, |r| Terrain::read(r, "Terrain"))?;
    r.skip(6 * 4, "map bounds")?;
    let block = TerrainBlock {
        tile_sizes,
        terrains,
        terrain_count_additional: r.u16("terrain_count_additional")?,
        borders_used: r.u16("borders_used")?,
        max_terrain: r.i16("max_terrain")?,
        tile_width: r.i16("tile_width")?,
        tile_height: r.i16("tile_height")?,
        tile_half_height: r.i16("tile_half_height")?,
        tile_half_width: r.i16("tile_half_width")?,
        elev_height: r.i16("elev_height")?,
    };
    // Current row and column, block bounds, search map pointers and flags.
    r.skip(6 * 2 + 2 * 4 + 3, "map state")?;
    Ok(block)
}

record! {
    /// A random map's summary.
    pub struct MapInfo {
        pub map_id: i32,
        pub border_south_west: i32,
        pub border_north_west: i32,
        pub border_north_east: i32,
        pub border_south_east: i32,
        pub border_usage: i32,
        pub water_shape: i32,
        pub base_terrain: i32,
        pub land_coverage: i32,
        pub unused_id: i32,
        pub base_zone_count: u32,
        pub base_zone_ptr: i32,
        pub map_terrain_count: u32,
        pub map_terrain_ptr: i32,
        pub map_unit_count: u32,
        pub map_unit_ptr: i32,
        pub map_elevation_count: u32,
        pub map_elevation_ptr: i32,
    }
}

record! {
    /// A land of a random map.
    pub struct MapLand {
        pub land_id: i32,
        pub terrain: i32,
        pub land_spacing: i32,
        pub base_size: i32,
        pub zone: i8,
        pub placement_type: i8,
        pub padding1: i16,
        pub base_x: i32,
        pub base_y: i32,
        pub land_proportion: i8,
        pub by_player_flag: i8,
        pub padding2: i16,
        pub start_area_radius: i32,
        pub terrain_edge_fade: i32,
        pub clumpiness: i32,
    }
}

record! {
    /// A terrain placed on a random map.
    pub struct MapTerrain {
        pub proportion: i32,
        pub terrain_id: i32,
        pub number_of_clumps: i32,
        pub edge_spacing: i32,
        pub placement_zone: i32,
        pub clumpiness: i32,
    }
}

record! {
    /// Units placed on a random map.
    pub struct MapUnit {
        pub unit_id: i32,
        pub host_terrain: i32,
        pub group_placing: i8,
        pub scale_flag: i8,
        pub padding1: i16,
        pub objects_per_group: i32,
        pub fluctuation: i32,
        pub groups_per_player: i32,
        pub group_radius: i32,
        pub own_at_start: i32,
        pub set_place_for_all_players: i32,
        pub min_distance_to_players: i32,
        pub max_distance_to_players: i32,
    }
}

record! {
    /// Elevation placed on a random map.
    pub struct MapElevation {
        pub proportion: i32,
        pub terrain: i32,
        pub clump_count: i32,
        pub base_terrain: i32,
        pub base_elevation: i32,
        pub tile_spacing: i32,
    }
}

/// One of the built-in random maps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RandomMap {
    pub info: MapInfo,
    pub lands: Vec<MapLand>,
    pub terrains: Vec<MapTerrain>,
    pub units: Vec<MapUnit>,
    pub elevations: Vec<MapElevation>,
}

fn list<T: Field>(r: &mut Reader<'_>, field: &str) -> Result<Vec<T>> {
    let n = r.u32(field)?;
    r.skip(4, field)?;
    let n = r.count(i64::from(n), field)?;
    r.array(n, |r| T::read(r, field))
}

/// The random maps: all summaries, then each map with its lists.
pub fn read_random_maps(r: &mut Reader<'_>) -> Result<Vec<RandomMap>> {
    let n = r.u32("random_map_count")?;
    r.skip(4, "random_map_ptr")?;
    let n = r.count(i64::from(n), "random_map_count")?;
    let infos = r.array(n, |r| MapInfo::read(r, "MapInfo"))?;
    infos
        .into_iter()
        .map(|info| {
            r.skip(9 * 4, "Map")?;
            Ok(RandomMap {
                info,
                lands: list(r, "MapLand")?,
                terrains: list(r, "MapTerrain")?,
                units: list(r, "MapUnit")?,
                elevations: list(r, "MapElevation")?,
            })
        })
        .collect()
}

record! {
    /// One effect command: what it does depends on `type_id`.
    pub struct Effect {
        pub type_id: u8,
        pub attr_a: i16,
        pub attr_b: i16,
        pub attr_c: i16,
        pub attr_d: f32,
    }
}

/// A named list of effects, applied by a technology or civilisation bonus.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectBundle {
    pub name: String,
    pub effects: Vec<Effect>,
}

/// The effect bundles.
pub fn read_effect_bundles(r: &mut Reader<'_>) -> Result<Vec<EffectBundle>> {
    let n = r.u32("effect_bundle_count")?;
    let n = r.count(i64::from(n), "effect_bundle_count")?;
    r.array(n, |r| {
        let name = r.string("EffectBundle.name")?;
        let count = r.u16("EffectBundle.effect_count")?;
        let effects = r.array(usize::from(count), |r| Effect::read(r, "Effect"))?;
        Ok(EffectBundle { name, effects })
    })
}

#[cfg(test)]
mod tests {
    use super::{EffectBundle, Terrain, read_effect_bundles, read_random_maps};
    use crate::dat::bytes::Bytes;
    use crate::reader::{Field, Reader};

    #[test]
    fn terrains_have_names_and_units() {
        let b = Bytes::default()
            .zeros(4) // enabled, random, water, hidden
            .i32(10) // string id
            .string("Grass1")
            .string("g_gr1")
            .i32(-1)
            .i32(0)
            .i32(-1)
            .zeros(16) // wwise sounds, blend priority and mode
            .string("")
            .zeros(7) // map colours, passable, impassable
            .zeros(1 + 2 + 2 + 4 + 4 + 2 + 2 + 4 + 1 + 1) // animation
            .zeros(19 * 6) // elevation graphics
            .i16(-1)
            .zeros(4)
            .zeros(30 * 2 * 3 + 30)
            .i16(2)
            .i16(0);
        let mut r = Reader::new(&b.0);
        let terrain = Terrain::read(&mut r, "Terrain").unwrap();
        assert_eq!(
            (terrain.internal_name.as_str(), terrain.filename.as_str()),
            ("Grass1", "g_gr1")
        );
        assert_eq!(terrain.terrain_units_used_count, 2);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn random_maps_hold_lands_terrains_units_and_elevations() {
        let info = Bytes::default().i32(33).zeros(4 * 17);
        let map = Bytes::default()
            .zeros(4 * 9)
            .i32(1) // lands
            .i32(0)
            .zeros(44)
            .i32(2) // terrains
            .i32(0)
            .zeros(2 * 24)
            .i32(1) // units
            .i32(0)
            .zeros(44)
            .i32(0) // elevations
            .i32(0);
        let mut b = Bytes::default().i32(1).i32(0);
        b.0.extend(info.0);
        b.0.extend(map.0);
        let mut r = Reader::new(&b.0);
        let maps = read_random_maps(&mut r).unwrap();
        assert_eq!(maps[0].info.map_id, 33);
        assert_eq!(
            (
                maps[0].lands.len(),
                maps[0].terrains.len(),
                maps[0].units.len()
            ),
            (1, 2, 1)
        );
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn effect_bundles_list_their_effects() {
        let b = Bytes::default()
            .i32(1)
            .string("Loom")
            .i16(2)
            .i8(4)
            .i16(83)
            .i16(-1)
            .i16(0)
            .f32(15.0)
            .i8(1)
            .i16(83)
            .i16(-1)
            .i16(8)
            .f32(1.0);
        let mut r = Reader::new(&b.0);
        let bundles: Vec<EffectBundle> = read_effect_bundles(&mut r).unwrap();
        assert_eq!(bundles[0].name, "Loom");
        assert_eq!(bundles[0].effects[0].type_id, 4);
        assert_eq!(bundles[0].effects[0].attr_d, 15.0);
        assert_eq!(bundles[0].effects[1].attr_c, 8);
        assert_eq!(r.remaining(), 0);
    }
}
