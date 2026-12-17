//! Civilizations: each player's set of bonuses and unavailable techs and units.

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
}
