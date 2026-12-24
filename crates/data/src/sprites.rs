//! Sprite sheets converted from the game: what each sheet holds and which
//! graphics each unit type uses.

use std::collections::BTreeMap;

use oar_core::Fixed;
use serde::{Deserialize, Serialize};

/// The sprite sheets of a conversion.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteManifest {
    /// By graphic name; the sheet is `<name>.png`, its mask `<name>_mask.png`.
    pub graphics: BTreeMap<String, SpriteGraphic>,
    /// By unit type name.
    pub units: BTreeMap<String, UnitGraphics>,
    /// The flag a building shows while a relic is inside (The Age of Kings'
    /// monastery flag), by graphic name. See `U-RELIC-FLAG-1`.
    #[serde(default)]
    pub relic_flag: Option<String>,
    /// The flag at a selected building's gather point, by graphic name.
    #[serde(default)]
    pub gather_flag: Option<String>,
}

/// One animated graphic: frames angle by angle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteGraphic {
    /// Directions it is drawn from.
    pub angles: u16,
    pub frames_per_angle: u16,
    /// Seconds per frame; zero for a still graphic.
    pub frame_time: Fixed,
    /// Its angles are variants, such as a forest's trees: a new object shows
    /// one of them at random (bit 4 of the `.dat`'s sequence type).
    #[serde(default)]
    pub random_facet: bool,
    /// `angles * frames_per_angle` frames, angle by angle.
    pub frames: Vec<SpriteFrame>,
    /// Graphics drawn with this one, such as the parts of a building. A
    /// delta naming this graphic itself draws it at that offset instead of
    /// at the anchor.
    pub deltas: Vec<SpriteDelta>,
    /// Whether a player colour mask sheet exists.
    pub mask: bool,
    pub sheet_width: u32,
    pub sheet_height: u32,
}

/// Where one frame is in its sheet, and the pixel of it that sits on the
/// unit's position. An empty frame has zero width and height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteFrame {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub anchor_x: i32,
    pub anchor_y: i32,
}

/// Another graphic drawn at an offset in pixels.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpriteDelta {
    pub graphic: String,
    pub offset_x: i32,
    pub offset_y: i32,
}

/// The graphics a unit type shows, by what it is doing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitGraphics {
    pub idle: Option<String>,
    pub walk: Option<String>,
    pub attack: Option<String>,
    pub death: Option<String>,
    /// Further parts of a building, drawn with its idle graphic at a pixel
    /// offset, in drawing order.
    #[serde(default)]
    pub annexes: Vec<SpriteDelta>,
    /// The flags a building shows while units are garrisoned in it: the
    /// deltas of its garrison graphic.
    #[serde(default)]
    pub garrison_flags: Vec<SpriteDelta>,
    /// The villager's graphics per job: `food`, `wood`, `gold`, `stone`, `build`.
    #[serde(default)]
    pub jobs: BTreeMap<String, JobGraphics>,
}

/// A villager's graphics while doing one job.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobGraphics {
    pub idle: Option<String>,
    pub walk: Option<String>,
    pub work: Option<String>,
    /// Walking with a load.
    pub carry: Option<String>,
}

/// The name a projectile unit's graphics have in [`SpriteManifest::units`]:
/// projectiles are not unit types, so they are named by their source id.
pub fn missile_name(id: u16) -> String {
    format!("missile-{id}")
}
