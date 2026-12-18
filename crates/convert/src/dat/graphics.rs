//! The file's first sections: terrain restrictions, player colours, sounds
//! and graphics.

use crate::reader::{Field, Reader, Result};
use crate::record;

record! {
    /// How much a terrain slows or harms one kind of unit, and its walking graphics.
    pub struct TerrainPassGraphic {
        pub exit_tile: i32,
        pub enter_tile: i32,
        pub walk_tile: i32,
        pub replication_amount: i32,
    }
}

/// Which terrains one class of units may enter, per terrain.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainRestriction {
    /// Per terrain: 0 if impassable, else a damage multiplier.
    pub accessible: Vec<f32>,
    /// Per terrain.
    pub pass_graphics: Vec<TerrainPassGraphic>,
}

/// The terrain restrictions, which come with the terrain count.
pub fn read_terrain_restrictions(r: &mut Reader<'_>) -> Result<(u16, Vec<TerrainRestriction>)> {
    let count = r.u16("terrain_restriction_count")?;
    let terrain_count = r.u16("terrain_count")?;
    let n = usize::from(count);
    let terrains = usize::from(terrain_count);
    r.skip(8 * n, "terrain restriction pointers")?;
    let restrictions = r.array(n, |r| {
        Ok(TerrainRestriction {
            accessible: r.array(terrains, |r| r.f32("TerrainRestriction.accessible"))?,
            pass_graphics: r.array(terrains, |r| {
                TerrainPassGraphic::read(r, "TerrainPassGraphic")
            })?,
        })
    })?;
    Ok((terrain_count, restrictions))
}

record! {
    /// A player's colours.
    pub struct PlayerColor {
        pub id: i32,
        pub player_color_base: i32,
        pub outline_color: i32,
        pub unit_selection_color1: i32,
        pub unit_selection_color2: i32,
        pub minimap_color1: i32,
        pub minimap_color2: i32,
        pub minimap_color3: i32,
        pub statistics_text_color: i32,
    }
}

/// The player colours.
pub fn read_player_colors(r: &mut Reader<'_>) -> Result<Vec<PlayerColor>> {
    let n = r.u16("player_color_count")?;
    r.array(usize::from(n), |r| PlayerColor::read(r, "PlayerColor"))
}

record! {
    /// One file a sound may play.
    pub struct SoundItem {
        pub name: String,
        pub resource_id: i32,
        pub probability: i16,
        pub civilization_id: i16,
        pub icon_set: i16,
    }
}

/// A sound: files to choose from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub sound_id: i16,
    pub play_delay: i16,
    pub cache_time: i32,
    pub total_probability: i16,
    pub items: Vec<SoundItem>,
}

/// The sounds.
pub fn read_sounds(r: &mut Reader<'_>) -> Result<Vec<Sound>> {
    let n = r.u16("sound_count")?;
    r.array(usize::from(n), |r| {
        let sound_id = r.i16("Sound.sound_id")?;
        let play_delay = r.i16("Sound.play_delay")?;
        let file_count = r.u16("Sound.file_count")?;
        Ok(Sound {
            sound_id,
            play_delay,
            cache_time: r.i32("Sound.cache_time")?,
            total_probability: r.i16("Sound.total_probability")?,
            items: r.array(usize::from(file_count), |r| SoundItem::read(r, "SoundItem"))?,
        })
    })
}

record! {
    /// A graphic drawn as part of another.
    pub struct GraphicDelta {
        pub graphic_id: i16,
        pub padding_1: i16,
        pub sprite_ptr: i32,
        pub offset_x: i16,
        pub offset_y: i16,
        pub display_angle: i16,
        pub padding_2: i16,
    }
}

record! {
    /// Sounds an attack graphic plays at three delays, for one angle.
    pub struct GraphicAttackSound {
        pub sound_delay0: i16,
        pub sound_id0: i16,
        pub wwise_sound0: u32,
        pub sound_delay1: i16,
        pub wwise_sound1: u32,
        pub sound_id1: i16,
        pub sound_delay2: i16,
        pub wwise_sound2: u32,
        pub sound_id2: i16,
    }
}

record! {
    /// The fixed part of a graphic.
    pub struct GraphicHead {
        pub name: String,
        pub filename: String,
        pub particle_effect_name: String,
        pub slp_id: i32,
        pub is_loaded: i8,
        pub old_color_flag: i8,
        pub layer: i8,
        pub player_color_force_id: i8,
        pub adapt_color: i8,
        pub transparent_selection: u8,
        pub coordinates: [i16; 4],
        pub delta_count: u16,
        pub sound_id: i16,
        pub wwise_sound_id: u32,
        pub attack_sound_used: u8,
        pub frame_count: u16,
        pub angle_count: u16,
        pub speed_adjust: f32,
        pub frame_rate: f32,
        pub replay_delay: f32,
        pub sequence_type: i8,
        pub graphic_id: i16,
        pub mirroring_mode: i8,
        pub editor_flag: i8,
    }
}

/// A graphic: a sprite sheet with its animation, deltas and sounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graphic {
    /// The internal name.
    pub name: String,
    /// The sprite file's name, without extension.
    pub filename: String,
    /// Everything else of the fixed part.
    pub head: GraphicHead,
    /// Graphics drawn with this one.
    pub deltas: Vec<GraphicDelta>,
    /// Per angle, if the graphic plays attack sounds.
    pub attack_sounds: Vec<GraphicAttackSound>,
}

/// The graphics; those with a zero offset in the table are absent.
pub fn read_graphics(r: &mut Reader<'_>) -> Result<Vec<Option<Graphic>>> {
    let n = usize::from(r.u16("graphic_count")?);
    let offsets = r.array(n, |r| r.u32("graphic offsets"))?;
    offsets
        .into_iter()
        .map(|offset| {
            if offset == 0 {
                return Ok(None);
            }
            let head = GraphicHead::read(r, "Graphic")?;
            let deltas = r.array(usize::from(head.delta_count), |r| {
                GraphicDelta::read(r, "GraphicDelta")
            })?;
            let sounds = if head.attack_sound_used == 0 {
                0
            } else {
                usize::from(head.angle_count)
            };
            let attack_sounds = r.array(sounds, |r| {
                GraphicAttackSound::read(r, "GraphicAttackSound")
            })?;
            Ok(Some(Graphic {
                name: head.name.clone(),
                filename: head.filename.clone(),
                head,
                deltas,
                attack_sounds,
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Graphic, read_graphics, read_sounds};
    use crate::dat::bytes::Bytes;
    use crate::reader::Reader;

    #[test]
    fn sounds_hold_their_files() {
        let bytes = Bytes::default()
            .i16(1) // count
            .i16(7) // sound id
            .i16(0) // play delay
            .i16(1) // file count
            .i32(300_000) // cache time
            .i16(100) // total probability
            .string("villager_male")
            .i32(5) // resource id
            .i16(100) // probability
            .i16(-1) // civilisation
            .i16(-1); // icon set
        let mut r = Reader::new(&bytes.0);
        let sounds = read_sounds(&mut r).unwrap();
        assert_eq!(sounds[0].sound_id, 7);
        assert_eq!(sounds[0].items[0].name, "villager_male");
        assert_eq!(r.remaining(), 0);
    }

    fn graphic(name: &str, deltas: i16, angles: i16, attack_sounds: bool) -> Bytes {
        let mut b = Bytes::default()
            .string(name)
            .string("file")
            .string("")
            .i32(-1) // slp
            .zeros(6) // loaded, colour flag, layer, forced colour, adapt colour, transparent selection
            .zeros(8) // coordinates
            .i16(deltas)
            .i16(-1) // sound
            .i32(0) // wwise sound
            .i8(i8::from(attack_sounds))
            .i16(10) // frames
            .i16(angles)
            .f32(1.0)
            .f32(0.1)
            .f32(0.0)
            .i8(0) // sequence type
            .i16(3) // id
            .i8(0)
            .i8(0);
        for _ in 0..deltas {
            b = b.i16(1).zeros(2).i32(0).i16(4).i16(5).i16(-1).zeros(2);
        }
        if attack_sounds {
            for _ in 0..angles {
                b = b.zeros(24);
            }
        }
        b
    }

    #[test]
    fn graphics_with_a_zero_offset_are_absent() {
        let mut bytes = Bytes::default().i16(3).i32(1).i32(0).i32(1);
        bytes.0.extend(graphic("archer", 2, 8, true).0);
        bytes.0.extend(graphic("idle", 0, 1, false).0);
        let mut r = Reader::new(&bytes.0);
        let graphics = read_graphics(&mut r).unwrap();
        assert_eq!(graphics.len(), 3);
        let archer: &Graphic = graphics[0].as_ref().unwrap();
        assert_eq!((archer.name.as_str(), archer.deltas.len()), ("archer", 2));
        assert_eq!(archer.deltas[1].offset_y, 5);
        assert_eq!(archer.attack_sounds.len(), 8);
        assert!(graphics[1].is_none());
        assert_eq!(graphics[2].as_ref().unwrap().name, "idle");
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn truncated_graphics_name_the_field() {
        let mut bytes = Bytes::default().i16(1).i32(1);
        bytes.0.extend(&graphic("archer", 0, 1, false).0[..30]);
        let e = read_graphics(&mut Reader::new(&bytes.0)).unwrap_err();
        assert!(e.field.starts_with("GraphicHead."), "{e}");
    }
}
