//! Which converted names the `.dat` ids in random map scripts became.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Converted names by `.dat` id, written by the converter as `maps/ids.ron`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapIds {
    pub units: BTreeMap<u32, String>,
    pub terrains: BTreeMap<u32, String>,
    /// The tree unit each terrain grows, such as forests.
    pub terrain_trees: BTreeMap<u32, String>,
}
