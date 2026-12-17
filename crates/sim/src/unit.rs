//! Units: the movable things players own.

use oar_core::{Fixed, Hasher, Phys2, StateHash};
use oar_data::{GameData, ResourceKind, UnitTypeId};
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
    /// The player controlling it; `None` for gaia (nature).
    pub owner: Option<PlayerId>,
    /// What kind of unit it is.
    pub unit_type: UnitTypeId,
    /// Where it is.
    pub pos: Phys2,
    /// Resource left in a site; `None` for units that are not sites.
    pub supply_left: Option<u32>,
    /// Resource a gatherer carries.
    pub carrying: Option<(ResourceKind, Fixed)>,
    /// Hit points left; the unit is removed at 0.
    pub hp: u32,
    /// Ticks until it can hit again.
    pub(crate) cooldown: u32,
    /// Seconds of construction done on a foundation; `None` once complete.
    pub construction: Option<Fixed>,
    pub(crate) task: Task,
    pub(crate) path: Vec<Phys2>,
    /// Unit types waiting to be trained, the front one in training.
    pub(crate) queue: Vec<UnitTypeId>,
    /// Seconds spent training the front of the queue.
    pub(crate) progress: Fixed,
}

/// What a unit is doing; tasks with a path walk it first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Task {
    /// Nothing.
    Idle,
    /// Walking to a point.
    Move,
    /// Walking to or gathering from a site.
    Gather {
        /// The site.
        site: UnitId,
    },
    /// Carrying resources from a site to a dropsite.
    Deliver {
        /// The site to return to.
        site: UnitId,
        /// Where the resources go.
        dropsite: UnitId,
    },
    /// Chasing and hitting an enemy.
    Attack {
        /// The enemy.
        target: UnitId,
    },
    /// Walking to or constructing a foundation.
    Build {
        /// The foundation.
        site: UnitId,
    },
}

impl Unit {
    /// A complete, idle unit as it starts or appears.
    pub(crate) fn new(
        id: UnitId,
        owner: Option<PlayerId>,
        unit_type: UnitTypeId,
        pos: Phys2,
        data: &GameData,
    ) -> Unit {
        Unit {
            id,
            owner,
            unit_type,
            pos,
            supply_left: data.unit_type(unit_type).supply.map(|s| s.amount),
            carrying: None,
            hp: data.unit_type(unit_type).hp,
            cooldown: 0,
            construction: None,
            task: Task::Idle,
            path: Vec::new(),
            queue: Vec::new(),
            progress: Fixed::ZERO,
        }
    }

    /// Whether construction is finished; units that are not built are always complete.
    pub fn is_complete(&self) -> bool {
        self.construction.is_none()
    }

    /// Unit types waiting to be trained, the front one in training.
    pub fn queue(&self) -> &[UnitTypeId] {
        &self.queue
    }

    /// Seconds spent training the front of the queue.
    pub fn progress(&self) -> Fixed {
        self.progress
    }

    /// Whether the unit is walking somewhere.
    pub fn is_moving(&self) -> bool {
        !self.path.is_empty()
    }

    /// What the unit is doing.
    pub fn task(&self) -> Task {
        self.task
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
        self.owner.map(|p| p.0).hash_state(h);
        self.unit_type.hash_state(h);
        self.pos.hash_state(h);
        self.supply_left.hash_state(h);
        self.construction.hash_state(h);
        self.carrying
            .map(|(k, a)| (k.index() as u8, a))
            .hash_state(h);
        let (tag, first, second) = match self.task {
            Task::Idle => (0u8, None, None),
            Task::Move => (1, None, None),
            Task::Gather { site } => (2, Some(site), None),
            Task::Deliver { site, dropsite } => (3, Some(site), Some(dropsite)),
            Task::Build { site } => (4, Some(site), None),
            Task::Attack { target } => (5, Some(target), None),
        };
        tag.hash_state(h);
        first.hash_state(h);
        second.hash_state(h);
        (self.hp, self.cooldown).hash_state(h);
        self.path.hash_state(h);
        self.queue
            .iter()
            .map(|t| t.0)
            .collect::<Vec<u16>>()
            .hash_state(h);
        self.progress.hash_state(h);
    }
}
