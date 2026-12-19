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
    /// Names of the techs its players have from the start, without effects:
    /// the effects are already among [`Civ::bonuses`]. Only techs that other
    /// techs require are listed, such as DE's "Khmer requirement".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub starting_techs: Vec<String>,
    /// [`Civ::starting_techs`], resolved on load.
    #[serde(skip)]
    pub starting_tech_ids: Vec<TechId>,
    /// Name of the scout its players start with (DE's slot 263).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starting_scout: Option<String>,
    /// The start values of the player slots the rules read (see
    /// [`crate::slot`]), by slot number.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<u16, Fixed>,
    /// Changes to the player slots its players get when the game starts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slot_effects: Vec<crate::SlotEffect>,
    /// Technologies that cost this civilisation more or less than the
    /// technology says: the change per resource, in food, wood, gold, stone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tech_costs: Vec<TechCostChange>,
}

impl Civ {
    /// The start value of a resource slot, by name.
    pub fn resource(&self, name: &str) -> Option<Fixed> {
        self.resources.get(name).copied()
    }
}

/// A civilisation's change to the price of one technology.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TechCostChange {
    /// The technology's name.
    pub tech: String,
    /// Added to its price: food, wood, gold, stone. The price never goes below 0.
    pub change: [i32; 4],
}
