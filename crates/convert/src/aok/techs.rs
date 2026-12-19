//! Technologies and their effects in *The Age of Kings*.

use super::world::{name, sized_name};
use crate::reader::{Field, Reader, Result};
use crate::record;

record! {
    /// An amount of a resource a technology costs.
    pub struct TechResourceCost {
        pub kind: i16,
        pub amount: i16,
        pub flag: u8,
    }
}

/// A technology: what it needs, what it costs and which effect bundle it applies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tech {
    pub required_techs: [i16; 6],
    pub costs: [TechResourceCost; 3],
    pub required_tech_count: i16,
    pub civ: i16,
    pub full_tech_mode: i16,
    pub research_location: i16,
    pub language_dll_name: i16,
    pub language_dll_description: i16,
    pub research_time: i16,
    pub effect_id: i16,
    pub kind: i16,
    pub icon_id: i16,
    pub button_id: u8,
    pub language_dll_help: i32,
    pub language_dll_techtree: i32,
    pub hotkey: i32,
    pub name: String,
}

/// The technologies.
pub fn read_techs(r: &mut Reader<'_>) -> Result<Vec<Tech>> {
    let n = r.i16("tech_count")?;
    let n = r.count(i64::from(n), "tech_count")?;
    r.array(n, |r| {
        Ok(Tech {
            required_techs: <[i16; 6]>::read(r, "Tech.required_techs")?,
            costs: <[TechResourceCost; 3]>::read(r, "Tech.costs")?,
            required_tech_count: r.i16("Tech.required_tech_count")?,
            civ: r.i16("Tech.civ")?,
            full_tech_mode: r.i16("Tech.full_tech_mode")?,
            research_location: r.i16("Tech.research_location")?,
            language_dll_name: r.i16("Tech.language_dll_name")?,
            language_dll_description: r.i16("Tech.language_dll_description")?,
            research_time: r.i16("Tech.research_time")?,
            effect_id: r.i16("Tech.effect_id")?,
            kind: r.i16("Tech.kind")?,
            icon_id: r.i16("Tech.icon_id")?,
            button_id: r.u8("Tech.button_id")?,
            language_dll_help: r.i32("Tech.language_dll_help")?,
            language_dll_techtree: r.i32("Tech.language_dll_techtree")?,
            hotkey: r.i32("Tech.hotkey")?,
            name: sized_name(r, "Tech.name")?,
        })
    })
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
    let n = r.i32("effect_bundle_count")?;
    let n = r.count(i64::from(n), "effect_bundle_count")?;
    r.array(n, |r| {
        let name = name(r, 31, "EffectBundle.name")?;
        let count = r.i16("EffectBundle.effect_count")?;
        let count = r.count(i64::from(count), "EffectBundle.effect_count")?;
        let effects = r.array(count, |r| Effect::read(r, "Effect"))?;
        Ok(EffectBundle { name, effects })
    })
}
