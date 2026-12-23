//! Player commands: the only input to the simulation.

use std::fmt;

use oar_core::{Phys2, Tile};
use oar_data::{TechId, UnitTypeId};
use serde::{Deserialize, Serialize};

use crate::unit::UnitId;

/// A simulation tick number, counted from 0.
pub type Tick = u64;

/// Simulation ticks per second of game time.
pub const TICKS_PER_SECOND: u32 = 20;

/// A player slot in a game, counted from 0.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct PlayerId(pub u8);

/// A command a player issued for a specific tick.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Command {
    /// The tick the command executes on.
    pub tick: Tick,
    /// The player who issued it.
    pub player: PlayerId,
    /// What to do.
    pub payload: CommandPayload,
}

/// What a command does.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum CommandPayload {
    /// The computer plays this player, at this level. Only before the game's
    /// first tick; later it does nothing.
    SetComputer {
        /// The level.
        difficulty: crate::computer::Difficulty,
    },
    /// The player gives up and is defeated.
    Resign,
    /// The units gather from the `target` site, delivering to the nearest dropsite.
    Gather {
        /// The gatherers.
        units: Vec<UnitId>,
        /// The site.
        target: UnitId,
    },
    /// The units place a foundation with its west corner at `at`, paying its cost,
    /// and construct it.
    Build {
        /// The builders.
        units: Vec<UnitId>,
        /// What to build.
        unit_type: UnitTypeId,
        /// The west-corner tile of its footprint.
        at: Tile,
    },
    /// The units lay a line of foundations (walls, which are dragged out) from
    /// the tile `from` to the tile `to`, paying for as many as the stockpile
    /// allows, and construct them in turn.
    BuildLine {
        /// The builders.
        units: Vec<UnitId>,
        /// What to build.
        unit_type: UnitTypeId,
        /// The tile of the first segment.
        from: Tile,
        /// The tile of the last segment.
        to: Tile,
    },
    /// The building queues a unit of `unit_type`, paying its cost.
    Train {
        /// The building.
        building: UnitId,
        /// What to train.
        unit_type: UnitTypeId,
    },
    /// The units chase and hit an enemy unit or building.
    Attack {
        /// The attackers.
        units: Vec<UnitId>,
        /// The enemy.
        target: UnitId,
    },
    /// The building queues research of `tech`, paying its cost.
    Research {
        /// The building.
        building: UnitId,
        /// What to research.
        tech: TechId,
    },
    /// The building drops the item at `index` of its queue (0 is the one in
    /// progress) and the owner gets its whole price back.
    CancelProduction {
        /// The building.
        building: UnitId,
        /// The place in the queue, front first.
        index: u8,
    },
    /// The units walk to `target`; units that cannot reach it ignore the command.
    Move {
        /// The units to move.
        units: Vec<UnitId>,
        /// Where to go.
        target: Phys2,
    },
    /// The units walk to `building` and go inside when they arrive, as far as
    /// it has room for their type.
    Garrison {
        /// The units to send in.
        units: Vec<UnitId>,
        /// The building.
        building: UnitId,
    },
    /// The player deletes their own units and buildings; each dies at once, as
    /// from damage, but no one is credited with it (`U-DELETE-1`).
    Delete {
        /// The units and buildings to delete.
        units: Vec<UnitId>,
    },
    /// Everything inside `building` comes out next to it.
    Ungarrison {
        /// The building.
        building: UnitId,
    },
    /// The player rings (`ring`) or calls off the bell of a Town Center: the
    /// villagers around it go into Town Centers, towers and Castles, and come
    /// out again to take up their work.
    TownBell {
        /// The Town Center.
        building: UnitId,
        /// Ring it, or call the villagers back to work.
        ring: bool,
    },
    /// The villagers inside `building` come out and take up their work.
    BackToWork {
        /// The building.
        building: UnitId,
    },
    /// The monks walk to an enemy unit and chant until it is converted, if
    /// the player's rules allow converting it.
    Convert {
        /// The monks.
        units: Vec<UnitId>,
        /// The enemy.
        target: UnitId,
    },
    /// The monks walk to a wounded unit of the player's and heal it.
    Heal {
        /// The monks.
        units: Vec<UnitId>,
        /// The wounded unit.
        target: UnitId,
    },
    /// The builders walk to a damaged building of the player's and repair
    /// it, paying half its cost over a full repair.
    Repair {
        /// The builders.
        units: Vec<UnitId>,
        /// The building.
        target: UnitId,
    },
    /// The player buys a lot of 100 food, wood or stone at the Market.
    Buy {
        /// What to buy.
        resource: oar_data::ResourceKind,
    },
    /// The player sells a lot of 100 food, wood or stone at the Market.
    Sell {
        /// What to sell.
        resource: oar_data::ResourceKind,
    },
    /// The player sends resources to another player, paying a fee on top.
    Tribute {
        /// The receiver.
        to: PlayerId,
        /// What to send.
        resource: oar_data::ResourceKind,
        /// How much arrives.
        amount: u32,
    },
    /// The units take a stance: 0 aggressive, 1 defensive, 2 stand ground,
    /// 3 no attack.
    SetStance {
        /// The units.
        units: Vec<UnitId>,
        /// The stance.
        stance: u8,
    },
    /// The buildings send the units they train to `at` when they are done.
    SetGatherPoint {
        /// The buildings.
        buildings: Vec<UnitId>,
        /// Where their units go.
        at: Phys2,
    },
    /// Monks walk to a relic and pick it up.
    PickUp {
        /// The monks.
        units: Vec<UnitId>,
        /// The relic.
        relic: UnitId,
    },
    /// Monks carrying relics take them to a Monastery.
    Deposit {
        /// The monks.
        units: Vec<UnitId>,
        /// The Monastery.
        building: UnitId,
    },
    /// Trade carts or cogs shuttle between their buildings and the one named.
    Trade {
        /// The traders.
        units: Vec<UnitId>,
        /// The market or dock to trade with.
        market: UnitId,
    },
    /// The player pays a supplier's price to fill it again, such as a farm
    /// that ran out of food.
    Reseed {
        /// The emptied supplier.
        farm: UnitId,
    },
    /// The player typed a cheat code. The game only issues it in a single-player
    /// game after the cheats were enabled (`U-CHEAT-1`).
    Cheat(Cheat),
}

/// What a cheat code does; the codes themselves are the game's (`cheats.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Cheat {
    /// The player gets 1000 of a resource.
    Give(oar_data::ResourceKind),
    /// Every other player is defeated.
    Win,
    /// All units and buildings of the other players die.
    BlackDeath,
}

impl CommandPayload {
    /// The units a command orders, if it orders units.
    pub fn units(&self) -> Option<&[UnitId]> {
        match self {
            CommandPayload::Gather { units, .. }
            | CommandPayload::Build { units, .. }
            | CommandPayload::BuildLine { units, .. }
            | CommandPayload::Attack { units, .. }
            | CommandPayload::Move { units, .. }
            | CommandPayload::Garrison { units, .. }
            | CommandPayload::Convert { units, .. }
            | CommandPayload::Heal { units, .. }
            | CommandPayload::Repair { units, .. }
            | CommandPayload::Trade { units, .. }
            | CommandPayload::PickUp { units, .. }
            | CommandPayload::Deposit { units, .. } => Some(units),
            _ => None,
        }
    }
}

/// Why the simulation refused a malformed set of commands; nothing of it applies.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CommandError {
    /// The command was for a different tick than the one being simulated.
    WrongTick {
        /// The tick being simulated.
        expected: Tick,
        /// The tick named by the command.
        got: Tick,
    },
    /// The command names a player that is not in the game.
    UnknownPlayer(PlayerId),
}

/// A command, or part of one, that the game state did not allow when it executed.
///
/// Commands are issued ticks before they execute, so a valid order can become
/// impossible on the way; every client skips it the same way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rejected {
    /// The player who issued the command.
    pub player: PlayerId,
    /// What was not allowed.
    pub reason: Rejection,
}

/// Why a command or one of its units was skipped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rejection {
    /// The unit does not exist (any more).
    UnknownUnit(UnitId),
    /// The player does not own the unit.
    NotOwner(UnitId),
    /// The unit cannot gather from the target: it is no gatherer, or the target
    /// has no resource it can gather.
    CannotGather(UnitId),
    /// The unit cannot build that type.
    CannotBuild(UnitId),
    /// The footprint is off the map, impassable or occupied.
    CannotBuildThere,
    /// The player has too few resources.
    CannotAfford,
    /// The building is unfinished, does not train that type, or its queue is full.
    CannotTrain,
    /// The unit cannot attack, or the target is no enemy.
    CannotAttack(UnitId),
    /// The building does not research that tech, its requirements are missing,
    /// or it is researched or queued already.
    CannotResearch,
    /// The unit type requires a tech not researched yet.
    NotResearched,
    /// The player's civilization cannot have that unit type.
    NotAvailable,
    /// The unit is not an own, finished, emptied supplier such as a farm.
    CannotReseed,
    /// The building cannot hold that unit, or holds nothing.
    CannotGarrison(UnitId),
    /// The unit cannot convert, is not ready, or the target cannot be
    /// converted by the player now.
    CannotConvert(UnitId),
    /// The unit cannot heal, or the target is not a wounded unit of the player's.
    CannotHeal(UnitId),
    /// The unit cannot build, or the target is not a finished, damaged building of the player's.
    CannotRepair(UnitId),
    /// The player has no Market, or the resource is not traded there.
    CannotTradeGoods,
    /// The tribute is to no one, to oneself, or empty.
    CannotTribute,
    /// The unit cannot trade with that building, or has no other to trade with.
    CannotTrade(UnitId),
    /// The unit cannot carry that, or the target is no relic or Monastery.
    CannotCarry(UnitId),
    /// A building cannot finish a unit: the population has no room, and
    /// there is room to build (`U-POP-1`).
    NeedHouses,
    /// The same at the population limit of 200.
    PopulationLimit,
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Rejection::UnknownUnit(_) => write!(f, "that unit no longer exists"),
            Rejection::NotOwner(_) => write!(f, "that unit is not yours"),
            Rejection::CannotGather(_) => write!(f, "cannot gather that"),
            Rejection::CannotBuild(_) => write!(f, "cannot build that"),
            Rejection::CannotBuildThere => write!(f, "cannot build there"),
            Rejection::CannotAfford => write!(f, "not enough resources"),
            Rejection::CannotTrain => write!(f, "cannot train that now"),
            Rejection::CannotAttack(_) => write!(f, "cannot attack that"),
            Rejection::CannotResearch => write!(f, "cannot research that now"),
            Rejection::NotResearched => write!(f, "requires research first"),
            Rejection::NotAvailable => write!(f, "not available to your civilization"),
            Rejection::CannotReseed => write!(f, "cannot reseed that"),
            Rejection::CannotGarrison(_) => write!(f, "that cannot go in there"),
            Rejection::CannotConvert(_) => write!(f, "cannot convert that now"),
            Rejection::CannotHeal(_) => write!(f, "cannot heal that"),
            Rejection::CannotRepair(_) => write!(f, "cannot repair that"),
            Rejection::CannotTradeGoods => write!(f, "needs a Market"),
            Rejection::CannotTribute => write!(f, "cannot send tribute"),
            Rejection::CannotTrade(_) => write!(f, "cannot trade there"),
            Rejection::CannotCarry(_) => write!(f, "cannot carry that"),
            // The Age of Kings' strings 3075 and 3046.
            Rejection::NeedHouses => write!(f, "You need more houses to continue unit production."),
            Rejection::PopulationLimit => write!(f, "You have reached your population limit."),
        }
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandError::WrongTick { expected, got } => {
                write!(f, "command for tick {got} given at tick {expected}")
            }
            CommandError::UnknownPlayer(p) => write!(f, "command for unknown player {}", p.0),
        }
    }
}

impl std::error::Error for CommandError {}
