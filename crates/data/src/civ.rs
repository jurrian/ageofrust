//! Civilizations: each player's set of bonuses and unavailable techs and units.

use std::collections::BTreeMap;

use oar_core::Fixed;
use serde::{Deserialize, Serialize};

use crate::{Effect, TechId, UnitTypeId};

/// Index of a civilization in [`crate::GameData::civs`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct CivId(pub u16);

/// A civilization.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Civ {
    /// Unique name.
    pub name: String,
    /// Effects applied to its players' unit types when the game starts.
    #[serde(default)]
    pub bonuses: Vec<Effect>,
    /// Names of the techs and unit types its players cannot get.
    #[serde(default)]
    pub disabled: Vec<String>,
    /// The techs of [`Civ::disabled`], resolved on load.
    #[serde(skip)]
    pub disabled_techs: Vec<TechId>,
    /// The unit types of [`Civ::disabled`], resolved on load.
    #[serde(skip)]
    pub disabled_units: Vec<UnitTypeId>,
    /// DE's player resource slots that hold a rule's start value, by DE's own
    /// name in snake case (string `15000 + slot`), such as `trade_vig_rate`
    /// 0.3 or `relic_gold_production_rate` 30. Only slots whose meaning is
    /// known are kept; see `docs/de-hidden-sources.md`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resources: BTreeMap<String, Fixed>,
    /// Name of the scout its players start with (DE's slot 263).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starting_scout: Option<String>,
}

impl Civ {
    /// The start value of a resource slot, by name.
    pub fn resource(&self, name: &str) -> Option<Fixed> {
        self.resources.get(name).copied()
    }
}
