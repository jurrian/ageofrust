//! Units: the movable things players own.

use oar_core::{Hasher, Phys2, StateHash};
use oar_data::UnitTypeId;
use serde::{Deserialize, Serialize};

use crate::command::PlayerId;

/// Identifies a unit for the whole game; never reused.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct UnitId(pub u32);

/// A unit in the game.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unit {
    /// Its identity.
    pub id: UnitId,
    /// The player controlling it.
    pub owner: PlayerId,
    /// What kind of unit it is.
    pub unit_type: UnitTypeId,
    /// Where it is.
    pub pos: Phys2,
    pub(crate) path: Vec<Phys2>,
}

impl Unit {
    /// Whether the unit is walking somewhere.
    pub fn is_moving(&self) -> bool {
        !self.path.is_empty()
    }

    /// The waypoints still ahead, the last being the destination.
    pub fn path(&self) -> &[Phys2] {
        &self.path
    }
}

impl StateHash for UnitId {
    fn hash_state(&self, h: &mut Hasher) {
        self.0.hash_state(h);
    }
}

impl StateHash for Unit {
    fn hash_state(&self, h: &mut Hasher) {
        self.id.hash_state(h);
        self.owner.0.hash_state(h);
        self.unit_type.hash_state(h);
        self.pos.hash_state(h);
        self.path.hash_state(h);
    }
}
