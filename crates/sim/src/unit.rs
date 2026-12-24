//! Units: the movable things players own.

use oar_core::{Fixed, Hasher, Phys2, StateHash};
use oar_data::{ResourceKind, TechId, UnitType, UnitTypeId};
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
    /// A melee attacker's attack animation: the ticks since its current loop
    /// began, plus 1; 0 while it is not swinging.
    pub(crate) swing: u32,
    /// Where its melee blow is: waiting, [`STROKE_ARMED`] or
    /// [`STROKE_RECOVERING`].
    pub(crate) stroke: u8,
    /// Seconds of construction done on a foundation; `None` once complete.
    pub construction: Option<Fixed>,
    pub(crate) task: Task,
    pub(crate) path: Vec<Phys2>,
    /// Unit types waiting to be trained, the front one in training.
    pub(crate) queue: Vec<Production>,
    /// Seconds spent training the front of the queue.
    pub(crate) progress: Fixed,
    /// Ticks until it vanishes by itself, for units with a lifetime such as
    /// stumps and carcasses; `None` for units that stay.
    pub(crate) decay: Option<u32>,
    /// Units inside a building. They are out of the world: nothing sees,
    /// hits or blocks them, and they come out when told to or when the
    /// building falls.
    pub(crate) garrisoned: Vec<Unit>,
    /// A monk's faith, 0 to 100: it converts at 100 and starts again from 0.
    pub(crate) faith: Fixed,
    /// The part of a hit point a monk has healed it so far.
    pub(crate) heal_progress: Fixed,
    /// The building a trader last traded at.
    pub(crate) trade_home: Option<UnitId>,
    /// Where the units a building trains walk to when they are done (its
    /// gather point); `None` leaves them where they appear.
    pub(crate) gather_point: Option<Phys2>,
    /// A siege weapon that has unpacked and shot: before it moves it packs
    /// up for `packing` ticks more.
    pub(crate) unpacked: bool,
    pub(crate) packing: u32,
    /// The hits it took in the last minute: the tick and the attacker's
    /// target category. An idle unit turns on the kinds that hit it.
    pub(crate) attacked: Vec<(u64, i8)>,
    /// Its stance: 0 aggressive, 1 defensive, 2 stand ground, 3 no attack.
    pub(crate) stance: u8,
    /// Whether it is fighting a target it picked itself, and where it stood
    /// when it did: a defensive or standing unit goes back there.
    pub(crate) auto_target: bool,
    pub(crate) home: Option<Phys2>,
    /// What a villager went into a building from, to take up again.
    pub(crate) work: Option<Work>,
    /// Whether the Town Center's bell has called into this building.
    pub(crate) bell: bool,
}

/// What a villager was doing when it went into a Town Center, tower or Castle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Work {
    /// What it worked on, if anything.
    pub(crate) target: Option<UnitId>,
    /// Where that was, else where the villager stood.
    pub(crate) pos: Phys2,
}

/// A blow that lands when the swing next passes its strike.
pub(crate) const STROKE_ARMED: u8 = 1;
/// A blow that has landed, in a swing that has not finished.
pub(crate) const STROKE_RECOVERING: u8 = 2;

/// Something a building makes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Production {
    /// Trains a unit.
    Unit(UnitTypeId),
    /// Researches a tech.
    Tech(TechId),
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
    /// Walking to a building to go inside.
    Garrison {
        /// The building.
        building: UnitId,
    },
    /// Walking to or constructing a foundation.
    Build {
        /// The foundation.
        site: UnitId,
    },
    /// Walking to an enemy, then chanting to convert it.
    Convert {
        /// The enemy.
        target: UnitId,
        /// Seconds chanted so far.
        elapsed: Fixed,
        /// Seconds until the next round.
        remaining: Fixed,
    },
    /// Walking to a wounded friend, then healing it.
    Heal {
        /// The wounded unit.
        target: UnitId,
    },
    /// Walking to a relic to pick it up.
    PickUp {
        /// The relic.
        relic: UnitId,
    },
    /// Carrying a relic to a Monastery.
    Deposit {
        /// The Monastery.
        building: UnitId,
    },
    /// Walking to a market or dock to trade there.
    Trade {
        /// The building.
        target: UnitId,
    },
    /// Walking to a damaged building of the player's, then repairing it.
    Repair {
        /// The building.
        target: UnitId,
    },
}

impl Unit {
    /// A complete, idle unit as it starts or appears.
    pub(crate) fn new(
        id: UnitId,
        owner: Option<PlayerId>,
        unit_type: UnitTypeId,
        pos: Phys2,
        t: &UnitType,
    ) -> Unit {
        Unit {
            id,
            owner,
            unit_type,
            pos,
            supply_left: t.supply.map(|s| s.amount),
            carrying: None,
            hp: t.hp,
            cooldown: 0,
            swing: 0,
            stroke: 0,
            construction: None,
            task: Task::Idle,
            path: Vec::new(),
            queue: Vec::new(),
            progress: Fixed::ZERO,
            decay: t.lifetime.map(crate::combat::ticks),
            garrisoned: Vec::new(),
            // Stand-in, see U-MONK-3 in `docs/de-unknowns.md`: a monk starts whole.
            faith: if t.converter.is_some() {
                Fixed::from_int(crate::monk::FAITH_FULL)
            } else {
                Fixed::ZERO
            },
            heal_progress: Fixed::ZERO,
            trade_home: None,
            gather_point: None,
            unpacked: false,
            packing: 0,
            attacked: Vec::new(),
            stance: 0,
            auto_target: false,
            home: None,
            work: None,
            bell: false,
        }
    }

    /// Whether its bell, or one that reached it, has been rung.
    pub fn bell_rung(&self) -> bool {
        self.bell
    }

    /// Where a building sends the units it trains.
    pub fn gather_point(&self) -> Option<Phys2> {
        self.gather_point
    }

    /// The units inside it.
    pub fn garrisoned(&self) -> &[Unit] {
        &self.garrisoned
    }

    /// Whether construction is finished; units that are not built are always complete.
    pub fn is_complete(&self) -> bool {
        self.construction.is_none()
    }

    /// Unit types waiting to be trained, the front one in training.
    pub fn queue(&self) -> &[Production] {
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

    /// Ticks until it can hit again; a jump up means it has just hit.
    pub fn cooldown(&self) -> u32 {
        self.cooldown
    }

    /// The ticks a melee attacker's attack animation has run in its current
    /// loop, plus 1; 0 while it is not swinging.
    pub fn swing(&self) -> u32 {
        self.swing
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
            Task::Garrison { building } => (6, Some(building), None),
            Task::Convert { target, .. } => (7, Some(target), None),
            Task::Heal { target } => (8, Some(target), None),
            Task::Repair { target } => (9, Some(target), None),
            Task::Trade { target } => (10, Some(target), None),
            Task::PickUp { relic } => (11, Some(relic), None),
            Task::Deposit { building } => (12, Some(building), None),
        };
        tag.hash_state(h);
        first.hash_state(h);
        second.hash_state(h);
        // What only monks have is hashed only where it is there, so that
        // games without monks keep the checksums they had.
        if let Task::Convert {
            elapsed, remaining, ..
        } = self.task
        {
            elapsed.hash_state(h);
            remaining.hash_state(h);
        }
        if self.trade_home.is_some() {
            self.trade_home.hash_state(h);
        }
        if let Some(p) = self.gather_point {
            p.hash_state(h);
        }
        // Only a stance other than aggressive uses these; games where every
        // unit is aggressive keep the checksums they had.
        if self.stance != 0 {
            (u32::from(self.stance), u32::from(self.auto_target)).hash_state(h);
            self.home.hash_state(h);
        }
        if !self.attacked.is_empty() {
            for &(t, c) in &self.attacked {
                (t, c as u32).hash_state(h);
            }
        }
        if self.unpacked || self.packing > 0 {
            (u32::from(self.unpacked), self.packing).hash_state(h);
        }
        if self.faith != Fixed::ZERO || self.heal_progress != Fixed::ZERO {
            self.faith.hash_state(h);
            self.heal_progress.hash_state(h);
        }
        (self.hp, self.cooldown).hash_state(h);
        // Only melee attackers that are swinging use these.
        if self.swing != 0 || self.stroke != 0 {
            (self.swing, u32::from(self.stroke)).hash_state(h);
        }
        self.path.hash_state(h);
        let queue: Vec<(u8, u16)> = self
            .queue
            .iter()
            .map(|p| match p {
                Production::Unit(t) => (0, t.0),
                Production::Tech(t) => (1, t.0),
            })
            .collect();
        queue.hash_state(h);
        self.progress.hash_state(h);
        // Nothing is added for the usual unit, so older states hash as before.
        if let Some(left) = self.decay {
            (0xDECAu16, left).hash_state(h);
        }
        // Only the bell and garrisons use these.
        if let Some(work) = self.work {
            0x3047u16.hash_state(h);
            work.target.hash_state(h);
            work.pos.hash_state(h);
        }
        if self.bell {
            0xBE11u16.hash_state(h);
        }
        // Who is inside, in order, and in what state; nothing is added for
        // the usual empty building, so older states hash as before.
        if !self.garrisoned.is_empty() {
            (self.garrisoned.len() as u64).hash_state(h);
            for inside in &self.garrisoned {
                inside.hash_state(h);
            }
        }
    }
}
