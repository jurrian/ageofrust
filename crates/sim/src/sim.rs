//! The simulation state and its tick loop.

use std::fmt;
use std::sync::Arc;

use oar_core::{Checksum, Fixed, Hasher, Phys2, Rng, StateHash, Tile};
use oar_data::{CivId, GameData, TechId, UnitType, UnitTypeId};
use serde::{Deserialize, Serialize};

use crate::command::{
    Command, CommandError, CommandPayload, PlayerId, Rejected, Rejection, TICKS_PER_SECOND, Tick,
};
use crate::grid::{Grid, footprint_tiles};
use crate::map::Map;
use crate::unit::{Task, Unit, UnitId};

/// Everything needed to start a game; with the commands it fully determines the game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSetup {
    /// Seed of the game's random number generator.
    pub seed: u64,
    /// Number of players.
    pub players: u8,
    /// Resources every player starts with, indexed by [`ResourceKind::index`].
    pub resources: [u32; 4],
    /// Each player's civilization, indexed by player.
    pub civs: Vec<CivId>,
    /// The terrain.
    pub map: Map,
    /// Units present at the start; they get IDs in this order, from 0.
    pub units: Vec<StartUnit>,
}

/// A unit present at the start of a game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartUnit {
    /// The player controlling it; `None` for gaia (nature).
    pub owner: Option<PlayerId>,
    /// What kind of unit it is.
    pub unit_type: UnitTypeId,
    /// Where it starts.
    pub pos: Phys2,
}

/// What a player has made of the game data.
#[derive(Clone, Debug)]
pub(crate) struct PlayerState {
    /// Unit types with the player's research applied, indexed by [`UnitTypeId`].
    pub(crate) types: Vec<UnitType>,
    /// Which techs are researched, indexed by [`TechId`].
    pub(crate) researched: Vec<bool>,
    /// The techs in the order they were researched.
    pub(crate) research_order: Vec<TechId>,
    /// The player's civilization.
    pub(crate) civ: CivId,
    /// The player slots the rules read, by slot number (see [`oar_data::slot`]).
    pub(crate) slots: std::collections::BTreeMap<u16, Fixed>,
    /// The prices of the Market and what has been traded.
    pub(crate) market: crate::market::Market,
    /// Set for a player the computer plays.
    pub(crate) computer: Option<crate::computer::Computer>,
}

impl PlayerState {
    /// A player of `civ` at the start: its bonuses applied, nothing researched.
    pub(crate) fn new(data: &GameData, civ: CivId) -> PlayerState {
        let mut types = data.unit_types.clone();
        for effect in &data.civ(civ).bonuses {
            for &id in &effect.unit_ids {
                effect.apply(&mut types[usize::from(id.0)]);
            }
        }
        let mut researched = vec![false; data.techs.len()];
        // Effects of these are among the bonuses already.
        for t in &data.civ(civ).starting_tech_ids {
            researched[usize::from(t.0)] = true;
        }
        let mut slots = data.civ(civ).slots.clone();
        for effect in &data.civ(civ).slot_effects {
            let v = slots.entry(effect.slot).or_insert(Fixed::ZERO);
            *v = effect.apply(*v);
        }
        PlayerState {
            types,
            researched,
            research_order: Vec::new(),
            civ,
            slots,
            market: crate::market::Market::new(),
            computer: None,
        }
    }

    /// Marks a tech researched and applies its effects to the unit types.
    /// Returns the hp each effect added to a unit type, non-zero only; units
    /// already in play gain it, see `Sim::complete_research`.
    pub(crate) fn apply_tech(&mut self, data: &GameData, tech: TechId) -> Vec<(UnitTypeId, u32)> {
        self.researched[usize::from(tech.0)] = true;
        self.research_order.push(tech);
        for effect in &data.tech(tech).slot_effects {
            let v = self.slots.entry(effect.slot).or_insert(Fixed::ZERO);
            *v = effect.apply(*v);
        }
        let mut gains = Vec::new();
        for effect in &data.tech(tech).effects {
            for &id in &effect.unit_ids {
                let t = &mut self.types[usize::from(id.0)];
                let before = t.hp;
                effect.apply(t);
                let gained = t.hp.saturating_sub(before);
                if gained > 0 {
                    gains.push((id, gained));
                }
            }
        }
        gains
    }
}

/// Why a game setup cannot start; `index` is the position in [`GameSetup::units`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupError {
    /// A start unit belongs to a player not in the game.
    UnknownOwner {
        /// Index of the start unit.
        index: usize,
    },
    /// A start unit has a type not in the game data.
    UnknownUnitType {
        /// Index of the start unit.
        index: usize,
    },
    /// A start unit is outside the map.
    OffMap {
        /// Index of the start unit.
        index: usize,
    },
    /// A map tile has a terrain not in the game data.
    UnknownTerrain,
    /// The civilizations do not match the players, or one is unknown.
    Civs,
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SetupError::UnknownOwner { index } => {
                write!(f, "start unit {index} has an unknown owner")
            }
            SetupError::UnknownUnitType { index } => {
                write!(f, "start unit {index} has an unknown type")
            }
            SetupError::OffMap { index } => write!(f, "start unit {index} is outside the map"),
            SetupError::UnknownTerrain => f.write_str("the map uses an unknown terrain"),
            SetupError::Civs => f.write_str("every player needs one known civilization"),
        }
    }
}

impl std::error::Error for SetupError {}

/// A running game simulation.
#[derive(Clone, Debug)]
pub struct Sim {
    pub(crate) data: Arc<GameData>,
    pub(crate) tick: Tick,
    pub(crate) rng: Rng,
    pub(crate) defeated: Vec<bool>,
    /// Resources per player, indexed by [`ResourceKind::index`].
    pub(crate) stockpiles: Vec<[u32; 4]>,
    /// What each player has made of the game data.
    pub(crate) players: Vec<PlayerState>,
    /// Commands of the last step that the game state did not allow; not part of the checksum.
    pub(crate) rejections: Vec<Rejected>,
    pub(crate) map: Map,
    pub(crate) units: Vec<Unit>,
    /// ID of the next unit to appear; IDs are never reused.
    pub(crate) next_id: u32,
    /// Tiles covered by unit footprints, row-major as [`Map::index`].
    pub(crate) blocked: Vec<bool>,
    /// Path fields shared within a tick; not part of the game state.
    pub(crate) fields: crate::pathfinding::FieldCache,
    /// The same for ships.
    pub(crate) sea_fields: crate::pathfinding::FieldCache,
    /// For each player, the same for the player's units that walk through its
    /// own gates; and which tiles hold whose gate.
    pub(crate) gate_fields: Vec<crate::pathfinding::FieldCache>,
    pub(crate) gate_tiles: Vec<u8>,
    /// What wall pieces stand on each tile, to join their graphics: 0 for
    /// none, a gate is [`crate::build::GATE_LINK`], else a wall's unit type
    /// id + 1. Derived, not part of the game state.
    pub(crate) wall_tiles: Vec<u16>,
    /// Units by area during a tick; not part of the game state.
    pub(crate) buckets: crate::buckets::Buckets,
    /// Units that arrived at a building to go in this tick, and the building;
    /// empty between ticks.
    pub(crate) entering: Vec<(UnitId, UnitId)>,
    /// Monks and the relics they lift this tick, moved once the loop is over.
    pub(crate) lifting: Vec<(UnitId, UnitId)>,
    /// Shots waiting to leave or in the air.
    pub(crate) shots: Vec<crate::shots::Shot>,
}

impl Sim {
    /// Starts a game at tick 0.
    pub fn new(data: Arc<GameData>, setup: &GameSetup) -> Result<Sim, SetupError> {
        let map = &setup.map;
        for se in 0..i32::from(map.height()) {
            for ne in 0..i32::from(map.width()) {
                let terrain = map.get(Tile::new(ne, se)).expect("tile on map");
                if usize::from(terrain.0) >= data.terrains.len() {
                    return Err(SetupError::UnknownTerrain);
                }
            }
        }

        if setup.civs.len() != usize::from(setup.players)
            || setup
                .civs
                .iter()
                .any(|c| usize::from(c.0) >= data.civs.len())
        {
            return Err(SetupError::Civs);
        }
        let players: Vec<PlayerState> = setup
            .civs
            .iter()
            .map(|&civ| PlayerState::new(&data, civ))
            .collect();

        let mut units = Vec::with_capacity(setup.units.len());
        for (index, start) in setup.units.iter().enumerate() {
            if start.owner.is_some_and(|p| p.0 >= setup.players) {
                return Err(SetupError::UnknownOwner { index });
            }
            if usize::from(start.unit_type.0) >= data.unit_types.len() {
                return Err(SetupError::UnknownUnitType { index });
            }
            if map.get(start.pos.tile()).is_none() {
                return Err(SetupError::OffMap { index });
            }
            let id = UnitId(u32::try_from(index).expect("fewer than 2^32 start units"));
            let t = match start.owner {
                Some(p) => &players[usize::from(p.0)].types[usize::from(start.unit_type.0)],
                None => data.unit_type(start.unit_type),
            };
            units.push(Unit::new(id, start.owner, start.unit_type, start.pos, t));
        }

        let mut sim = Sim {
            data: data.clone(),
            tick: 0,
            rng: Rng::new(setup.seed),
            defeated: vec![false; usize::from(setup.players)],
            stockpiles: vec![setup.resources; usize::from(setup.players)],
            players,
            rejections: Vec::new(),
            map: setup.map.clone(),
            next_id: u32::try_from(units.len()).expect("fewer than 2^32 start units"),
            units,
            blocked: Vec::new(),
            fields: crate::pathfinding::FieldCache::default(),
            sea_fields: crate::pathfinding::FieldCache::default(),
            gate_fields: (0..setup.players)
                .map(|_| crate::pathfinding::FieldCache::default())
                .collect(),
            gate_tiles: Vec::new(),
            wall_tiles: Vec::new(),
            buckets: crate::buckets::Buckets::default(),
            entering: Vec::new(),
            lifting: Vec::new(),
            shots: Vec::new(),
        };
        sim.rebuild_blocked();
        // Buildings that stand at the start count as built.
        let built: Vec<(PlayerId, UnitTypeId)> = sim
            .units
            .iter()
            .filter_map(|u| Some((u.owner?, u.unit_type)))
            .collect();
        for (player, unit_type) in built {
            sim.building_finished(player, unit_type);
        }
        for p in 0..setup.players {
            sim.settle(PlayerId(p));
        }
        Ok(sim)
    }

    /// Recomputes which tiles unit footprints cover.
    pub(crate) fn rebuild_blocked(&mut self) {
        let map = &self.map;
        let tiles = usize::from(map.width()) * usize::from(map.height());
        let mut blocked = vec![false; tiles];
        let mut gates = vec![0u8; tiles];
        let mut walls = vec![0u16; tiles];
        for unit in &self.units {
            let t = self.type_of(unit);
            let link = if t.gate {
                crate::build::GATE_LINK
            } else if t.class == crate::build::WALL_CLASS {
                unit.unit_type.0 + 1
            } else {
                0
            };
            if let Some(size) = t.footprint.filter(|_| !t.passable && !self.felled(unit)) {
                let gate_of = t
                    .gate
                    .then(|| unit.owner.filter(|_| unit.is_complete()))
                    .flatten();
                for tile in footprint_tiles(unit.pos.tile(), size) {
                    if let Some(i) = map.index(tile) {
                        blocked[i] = true;
                        walls[i] = link;
                        if let Some(p) = gate_of {
                            gates[i] = p.0 + 1;
                        }
                    }
                }
            }
        }
        self.blocked = blocked;
        self.gate_tiles = gates;
        self.wall_tiles = walls;
        self.fields.clear();
        self.sea_fields.clear();
        for f in &self.gate_fields {
            f.clear();
        }
    }

    /// Walkable tiles, with unit footprints blocked.
    pub fn grid(&self) -> Grid<'_> {
        Grid::new(&self.map, &self.data, &self.blocked).with_fields(&self.fields)
    }

    /// The tiles ships or land units can use, with unit footprints blocked.
    pub fn grid_for(&self, naval: bool) -> Grid<'_> {
        let fields = if naval {
            &self.sea_fields
        } else {
            &self.fields
        };
        Grid::new(&self.map, &self.data, &self.blocked)
            .with_fields(fields)
            .for_ships(naval)
    }

    /// The grid unit `i` moves on: its owner's units walk through its own gates.
    pub(crate) fn grid_of(&self, i: usize) -> Grid<'_> {
        let naval = self.type_of(&self.units[i]).naval;
        match self.units[i].owner {
            Some(p) if !naval && self.gate_tiles.iter().any(|&g| g == p.0 + 1) => self
                .grid_for(false)
                .with_fields(&self.gate_fields[usize::from(p.0)])
                .through_gates_of(&self.gate_tiles, p.0),
            _ => self.grid_for(naval),
        }
    }

    /// How many players are in the game.
    pub fn player_count(&self) -> u8 {
        u8::try_from(self.players.len()).expect("fewer than 256 players")
    }

    /// The tick that the next `step` simulates.
    pub fn tick(&self) -> Tick {
        self.tick
    }

    /// The game's content.
    pub fn data(&self) -> &GameData {
        &self.data
    }

    /// The terrain.
    pub fn map(&self) -> &Map {
        &self.map
    }

    /// All units, ordered by ID.
    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// The unit with this ID, if it exists.
    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.index_of(id).map(|i| &self.units[i])
    }

    /// Commands of the last step that the game state did not allow.
    pub fn rejections(&self) -> &[Rejected] {
        &self.rejections
    }

    /// A player's resources, indexed by [`ResourceKind::index`].
    ///
    /// # Panics
    /// If the player is not in the game.
    pub fn stockpile(&self, player: PlayerId) -> [u32; 4] {
        self.stockpiles[usize::from(player.0)]
    }

    /// Adds a complete, idle unit with the next ID; returns its index in [`Sim::units`].
    pub(crate) fn spawn(
        &mut self,
        owner: Option<PlayerId>,
        unit_type: UnitTypeId,
        pos: Phys2,
    ) -> usize {
        let id = UnitId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("fewer than 2^32 units per game");
        let unit = Unit::new(id, owner, unit_type, pos, self.unit_type(owner, unit_type));
        self.units.push(unit);
        self.units.len() - 1
    }

    /// Notes that a command of `player` was not allowed.
    pub(crate) fn reject(&mut self, player: PlayerId, reason: Rejection) {
        self.rejections.push(Rejected { player, reason });
    }

    /// Takes `cost` from a player's stockpile if it suffices.
    pub(crate) fn pay(&mut self, player: PlayerId, cost: [u32; 4]) -> bool {
        let stock = &mut self.stockpiles[usize::from(player.0)];
        if stock.iter().zip(cost).any(|(&have, need)| have < need) {
            return false;
        }
        for (have, need) in stock.iter_mut().zip(cost) {
            *have -= need;
        }
        true
    }

    /// A unit type as it is for `owner`, with the owner's research applied;
    /// gaia gets the base data.
    pub fn unit_type(&self, owner: Option<PlayerId>, t: UnitTypeId) -> &UnitType {
        match owner {
            Some(p) => &self.players[usize::from(p.0)].types[usize::from(t.0)],
            None => self.data.unit_type(t),
        }
    }

    /// The type of a unit, as it is for the unit's owner.
    pub fn type_of(&self, unit: &Unit) -> &UnitType {
        self.unit_type(unit.owner, unit.unit_type)
    }

    /// Position of a unit in [`Sim::units`].
    pub(crate) fn index_of(&self, id: UnitId) -> Option<usize> {
        self.units.binary_search_by_key(&id, |u| u.id).ok()
    }

    /// Whether a player has been defeated.
    ///
    /// # Panics
    /// If the player is not in the game.
    pub fn is_defeated(&self, player: PlayerId) -> bool {
        self.defeated[usize::from(player.0)]
    }

    /// Whether the match is decided, as The Age of Kings' victory check
    /// (`005e68e0`) has it: someone is beaten and at most one player is left.
    /// There are no teams. The game stops stepping the simulation then;
    /// [`Sim::step`] itself still runs.
    pub fn is_over(&self) -> bool {
        let left = self.defeated.iter().filter(|&&d| !d).count();
        left <= 1 && left < self.defeated.len()
    }

    /// Applies the commands for the current tick, advances one tick and returns the new checksum.
    ///
    /// Commands apply ordered by player, then in the given order. If any command
    /// is invalid, none is applied and the tick does not advance.
    pub fn step(&mut self, commands: &[Command]) -> Result<Checksum, CommandError> {
        for c in commands {
            self.validate(c)?;
        }
        self.rejections.clear();
        self.fields.new_tick();
        self.sea_fields.new_tick();

        let mut ordered: Vec<&Command> = commands.iter().collect();
        ordered.sort_by_key(|c| c.player);
        for c in ordered {
            self.apply(c);
        }

        // Stands in for the systems that will consume randomness every tick,
        // so checksums already cover the generator's state.
        self.rng.next_u64();
        self.update_units();
        self.stack_buildings();
        self.timed_gifts();
        self.tick += 1;
        Ok(self.checksum())
    }

    /// Checksum of the complete simulation state.
    pub fn checksum(&self) -> Checksum {
        let mut h = Hasher::new();
        self.tick.hash_state(&mut h);
        self.rng.hash_state(&mut h);
        self.defeated.hash_state(&mut h);
        self.stockpiles
            .iter()
            .flatten()
            .copied()
            .collect::<Vec<u32>>()
            .hash_state(&mut h);
        self.units.hash_state(&mut h);
        self.next_id.hash_state(&mut h);
        // Nothing is added without shots, so older states hash as before.
        if !self.shots.is_empty() {
            (0x5407u16, self.shots.len() as u64).hash_state(&mut h);
            for shot in &self.shots {
                shot.shooter.0.hash_state(&mut h);
                shot.target.0.hash_state(&mut h);
                shot.owner.map(|p| p.0).hash_state(&mut h);
                shot.unit_type.0.hash_state(&mut h);
                shot.hunting.hash_state(&mut h);
                if shot.missed {
                    0x3155u16.hash_state(&mut h);
                }
                match shot.phase {
                    crate::shots::ShotPhase::Waiting { launch_at } => {
                        (0u8, launch_at).hash_state(&mut h);
                    }
                    crate::shots::ShotPhase::Flying {
                        from,
                        aim,
                        launched,
                        arrives,
                    } => {
                        1u8.hash_state(&mut h);
                        from.hash_state(&mut h);
                        aim.hash_state(&mut h);
                        launched.hash_state(&mut h);
                        arrives.hash_state(&mut h);
                    }
                }
            }
        }
        // The per-player unit types follow from the researched techs.
        for p in &self.players {
            p.civ.0.hash_state(&mut h);
            p.researched.hash_state(&mut h);
            // Only where trade has moved a price, so other games hash as before.
            if p.market.moved() {
                p.market.prices.hash_state(&mut h);
                p.market.net.hash_state(&mut h);
            }
        }
        self.hash_computers(&mut h);
        h.finish()
    }

    fn validate(&self, c: &Command) -> Result<(), CommandError> {
        if c.tick != self.tick {
            return Err(CommandError::WrongTick {
                expected: self.tick,
                got: c.tick,
            });
        }
        if usize::from(c.player.0) >= self.defeated.len() {
            return Err(CommandError::UnknownPlayer(c.player));
        }
        Ok(())
    }

    /// The unit with this ID if `player` owns it; records a rejection otherwise.
    pub(crate) fn owned(&mut self, player: PlayerId, id: UnitId) -> Option<usize> {
        let reason = match self.index_of(id) {
            Some(i) if self.units[i].owner == Some(player) => return Some(i),
            Some(_) => Rejection::NotOwner(id),
            None => Rejection::UnknownUnit(id),
        };
        self.rejections.push(Rejected { player, reason });
        None
    }

    fn cheat(&mut self, player: PlayerId, cheat: crate::command::Cheat) {
        use crate::command::Cheat;
        match cheat {
            Cheat::Give(kind) => {
                let stock = &mut self.stockpiles[usize::from(player.0)][kind.index()];
                *stock = stock.saturating_add(1000);
            }
            Cheat::Win => {
                for (p, defeated) in self.defeated.iter_mut().enumerate() {
                    *defeated |= p != usize::from(player.0);
                }
            }
            Cheat::BlackDeath => {
                for u in &mut self.units {
                    if u.owner.is_some_and(|o| o != player) {
                        u.hp = 0;
                    }
                }
            }
        }
    }

    fn apply(&mut self, c: &Command) {
        let player = c.player;
        // An order from the player ends a fight the unit picked itself.
        if let Some(units) = c.payload.units() {
            for &id in units {
                if let Some(i) = self
                    .index_of(id)
                    .filter(|&i| self.units[i].owner == Some(player))
                {
                    self.units[i].auto_target = false;
                    self.units[i].home = None;
                    // Another errand than going inside: the work it left is
                    // forgotten (`00537880`).
                    if !matches!(c.payload, CommandPayload::Garrison { .. }) {
                        self.units[i].work = None;
                    }
                }
            }
        }
        match &c.payload {
            CommandPayload::SetStance { units, stance } => {
                for &id in units {
                    if let Some(i) = self.owned(player, id) {
                        self.units[i].stance = (*stance).min(3);
                    }
                }
            }
            CommandPayload::Resign => self.defeated[usize::from(player.0)] = true,
            CommandPayload::Cheat(cheat) => self.cheat(player, *cheat),
            CommandPayload::SetComputer { difficulty } => self.set_computer(player, *difficulty),
            CommandPayload::Move { units, target } => {
                let units: Vec<usize> = units
                    .iter()
                    .filter_map(|&id| self.owned(player, id))
                    .collect();
                self.order_move(&units, *target);
            }
            CommandPayload::Attack { units, target } => self.order_attack(player, units, *target),
            CommandPayload::Convert { units, target } => self.order_convert(player, units, *target),
            CommandPayload::Heal { units, target } => self.order_heal(player, units, *target),
            CommandPayload::Repair { units, target } => self.order_repair(player, units, *target),
            CommandPayload::Buy { resource } => self.order_trade_goods(player, *resource, true),
            CommandPayload::Sell { resource } => self.order_trade_goods(player, *resource, false),
            CommandPayload::Tribute {
                to,
                resource,
                amount,
            } => self.order_tribute(player, *to, *resource, *amount),
            CommandPayload::Trade { units, market } => self.order_trade(player, units, *market),
            CommandPayload::PickUp { units, relic } => self.order_pickup(player, units, *relic),
            CommandPayload::SetGatherPoint { buildings, at } => {
                for &b in buildings {
                    if let Some(i) = self.owned(player, b)
                        && !self.type_of(&self.units[i]).train_ids.is_empty()
                    {
                        self.units[i].gather_point = Some(*at);
                    }
                }
            }
            CommandPayload::Deposit { units, building } => {
                self.order_deposit(player, units, *building)
            }
            CommandPayload::Research { building, tech } => {
                self.order_research(player, *building, *tech)
            }
            CommandPayload::CancelProduction { building, index } => {
                self.cancel_production(player, *building, usize::from(*index))
            }
            CommandPayload::Train {
                building,
                unit_type,
            } => self.enqueue(player, *building, *unit_type),
            CommandPayload::Build {
                units,
                unit_type,
                at,
            } => self.place(player, units, *unit_type, *at),
            CommandPayload::BuildLine {
                units,
                unit_type,
                from,
                to,
            } => self.place_line(player, units, *unit_type, *from, *to),
            CommandPayload::Reseed { farm } => self.reseed(player, *farm),
            CommandPayload::Garrison { units, building } => {
                self.order_garrison(player, units, *building)
            }
            CommandPayload::Delete { units } => {
                for &id in units {
                    // Dying units and other players' units are ignored; the
                    // tick's death clean-up does the rest.
                    if let Some(i) = self.owned(player, id) {
                        self.units[i].hp = 0;
                    }
                }
            }
            CommandPayload::Ungarrison { building } => self.order_ungarrison(player, *building),
            CommandPayload::TownBell { building, ring } => {
                self.order_bell(player, *building, *ring)
            }
            CommandPayload::BackToWork { building } => self.order_back_to_work(player, *building),
            CommandPayload::Gather { units, target } => {
                let Some(site) = self.unit(*target) else {
                    let reason = Rejection::UnknownUnit(*target);
                    self.rejections.push(Rejected { player, reason });
                    return;
                };
                // Only Gaia's units and one's own finished ones, such as farms.
                let allowed = site.owner.is_none_or(|o| o == player) && site.is_complete();
                let kind = self
                    .type_of(site)
                    .supply
                    .map(|s| s.kind)
                    .filter(|_| allowed);
                let live_animal = allowed
                    && self
                        .type_of(self.unit(*target).expect("checked above"))
                        .animal
                        .is_some();
                for &id in units {
                    let Some(i) = self.owned(player, id) else {
                        continue;
                    };
                    let gatherer = self.type_of(&self.units[i]).gatherer.as_ref();
                    // Hunting: the hunter attacks the animal, then gathers its carcass.
                    if live_animal && gatherer.is_some_and(|g| g.hunt.is_some()) {
                        self.units[i].task = Task::Attack { target: *target };
                        self.units[i].path.clear();
                        continue;
                    }
                    if kind.and_then(|k| gatherer?.rate(k)).is_none() {
                        self.rejections.push(Rejected {
                            player,
                            reason: Rejection::CannotGather(id),
                        });
                        continue;
                    }
                    self.start_gather(i, *target);
                }
            }
        }
    }

    /// Advances every unit by one tick, in ID order, then removes exhausted sites.
    /// Puts every unit in its bucket, for the tick's looks around.
    pub(crate) fn index_units(&mut self) {
        let extent = self
            .data
            .unit_types
            .iter()
            .map(|t| i32::from(t.footprint.unwrap_or(0)).max(crate::buckets::tiles_up(t.radius)))
            .max()
            .unwrap_or(0);
        self.buckets = crate::buckets::Buckets::new(
            self.map.width(),
            self.map.height(),
            extent,
            self.units.iter().map(|u| u.pos.tile()),
        );
    }

    fn update_units(&mut self) {
        // Units neither appear nor leave until the first loop ends, so
        // their indices hold.
        self.index_units();
        for i in 0..self.units.len() {
            self.units[i].cooldown = self.units[i].cooldown.saturating_sub(1);
            if !matches!(self.units[i].task, Task::Attack { .. }) {
                self.units[i].swing = 0;
                self.units[i].stroke = 0;
            }
            self.seek_enemy(i);
            self.seek_wounded(i);
            self.recharge_faith(i);
            let unit = &self.units[i];
            match unit.task {
                Task::Attack { target } => self.fight(i, target),
                Task::Convert { .. } => self.convert_tick(i),
                Task::Heal { target } => self.heal_tick(i, target),
                Task::Repair { target } => self.repair_tick(i, target),
                Task::Trade { target } => self.trade_tick(i, target),
                Task::PickUp { relic } => self.pickup_tick(i, relic),
                Task::Deposit { building } => self.deposit_tick(i, building),
                _ if unit.path.is_empty() => self.act(i),
                _ => self.walk(i),
            }
        }
        self.separate();
        for i in 0..self.units.len() {
            if !self.units[i].queue.is_empty() {
                self.produce(i);
            }
        }
        self.enter_buildings();
        self.lift_relics();
        self.step_shots();
        self.relic_income();
        self.convert_livestock();
        self.rot_carcasses();
        self.remove_exhausted_sites();
        self.decay_units();
        self.remove_dead();
    }

    /// Acts on unit `i`'s task once it has arrived where the task needs it.
    fn act(&mut self, i: usize) {
        match self.units[i].task {
            Task::Idle => {}
            Task::Move => {
                self.units[i].task = Task::Idle;
                self.take_up_work(i);
            }
            Task::Gather { site } => match self.index_of(site) {
                Some(j) => self.gather_from(i, j),
                None => self.units[i].task = Task::Idle,
            },
            Task::Deliver { site, dropsite } => {
                if self.index_of(dropsite).is_some() {
                    self.deposit(i, site);
                } else {
                    let (kind, _) = self.units[i]
                        .carrying
                        .expect("delivering units carry resources");
                    self.go_deliver(i, site, kind);
                }
            }
            Task::Build { site } => self.construct(i, site),
            Task::Garrison { building } => {
                // Going in waits until the loop over units has ended.
                let id = self.units[i].id;
                self.entering.push((id, building));
                self.units[i].task = Task::Idle;
            }
            Task::Attack { .. }
            | Task::Convert { .. }
            | Task::Heal { .. }
            | Task::Repair { .. }
            | Task::Trade { .. }
            | Task::PickUp { .. }
            | Task::Deposit { .. } => {
                unreachable!("fighters, converters and healers act in their own ticks")
            }
        }
    }

    /// Moves a unit one tick along its path.
    pub(crate) fn walk(&mut self, i: usize) {
        let ticks = Fixed::from_int(i32::try_from(TICKS_PER_SECOND).expect("small constant"));
        let speed = self.type_of(&self.units[i]).speed;
        // A siege weapon that has unpacked packs up before it moves, and
        // needs its unpack time again once it stops: the same time each way
        // (AoK's pack and unpack actions, `00548490` and `0054c3d0`).
        let unpack = self
            .type_of(&self.units[i])
            .attack
            .as_ref()
            .map_or(0, |a| crate::combat::ticks(a.unpack));
        let unit = &mut self.units[i];
        if unpack > 0 && unit.unpacked {
            if unit.packing == 0 {
                unit.packing = unpack;
            }
            unit.packing -= 1;
            if unit.packing > 0 {
                return;
            }
            unit.unpacked = false;
        }
        unit.cooldown = unit.cooldown.max(unpack);
        if let (Some(&next), Some(speed)) = (unit.path.first(), speed) {
            let step = speed / ticks;
            let delta = next - unit.pos;
            let distance = delta.length();
            if distance <= step {
                unit.pos = next;
                unit.path.remove(0);
            } else {
                unit.pos = unit.pos + delta.scale(step / distance);
            }
        }
        let tile = self.units[i].pos.tile();
        self.buckets.moved(i, tile);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;

    use oar_core::{Fixed, Phys2, Tile};
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};

    use super::{GameSetup, SetupError, Sim, StartUnit};
    use crate::command::{
        Command, CommandError, CommandPayload, PlayerId, Rejected, Rejection, TICKS_PER_SECOND,
    };
    use crate::map::Map;
    use crate::unit::{Task, UnitId};

    pub(crate) fn data() -> Arc<GameData> {
        Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap())
    }

    fn c(ne: i32, se: i32) -> Phys2 {
        Tile::new(ne, se).center()
    }

    /// Two players on a 10×10 grass map, with a water tile at (8, 8);
    /// unit 0 (villager) belongs to player 0, unit 1 (militia) to player 1,
    /// unit 2 is a tree at (4, 4).
    fn setup(seed: u64) -> GameSetup {
        let mut map = Map::new(10, 10, TerrainId(0));
        map.set(Tile::new(8, 8), TerrainId(4));
        GameSetup {
            seed,
            players: 2,
            resources: [0; 4],
            civs: vec![CivId(0); 2],
            map,
            units: vec![
                StartUnit {
                    owner: Some(PlayerId(0)),
                    unit_type: UnitTypeId(0),
                    pos: c(1, 1),
                },
                StartUnit {
                    owner: Some(PlayerId(1)),
                    unit_type: UnitTypeId(1),
                    pos: c(1, 5),
                },
                StartUnit {
                    owner: Some(PlayerId(0)),
                    unit_type: UnitTypeId(3),
                    pos: c(4, 4),
                },
            ],
        }
    }

    fn sim(seed: u64) -> Sim {
        Sim::new(data(), &setup(seed)).unwrap()
    }

    fn resign(tick: u64, player: u8) -> Command {
        Command {
            tick,
            player: PlayerId(player),
            payload: CommandPayload::Resign,
        }
    }

    fn mv(tick: u64, player: u8, unit: u32, target: Phys2) -> Command {
        Command {
            tick,
            player: PlayerId(player),
            payload: CommandPayload::Move {
                units: vec![UnitId(unit)],
                target,
            },
        }
    }

    #[test]
    fn same_setup_same_checksums() {
        let mut a = sim(1);
        let mut b = sim(1);
        for _ in 0..100 {
            assert_eq!(a.step(&[]).unwrap(), b.step(&[]).unwrap());
        }
        assert_eq!(a.tick(), 100);
    }

    #[test]
    fn different_seeds_diverge() {
        assert_ne!(sim(1).step(&[]).unwrap(), sim(2).step(&[]).unwrap());
    }

    #[test]
    fn units_get_ids_in_setup_order() {
        let s = sim(1);
        assert_eq!(s.units().len(), 3);
        assert_eq!(s.unit(UnitId(1)).unwrap().owner, Some(PlayerId(1)));
        assert_eq!(s.unit(UnitId(1)).unwrap().pos, c(1, 5));
        assert!(s.unit(UnitId(3)).is_none());
    }

    #[test]
    fn invalid_setups_are_rejected() {
        let mut bad = setup(1);
        bad.units[1].owner = Some(PlayerId(2));
        assert_eq!(
            Sim::new(data(), &bad).unwrap_err(),
            SetupError::UnknownOwner { index: 1 }
        );
        let mut bad = setup(1);
        bad.units[0].unit_type = UnitTypeId(99);
        assert_eq!(
            Sim::new(data(), &bad).unwrap_err(),
            SetupError::UnknownUnitType { index: 0 }
        );
        let mut bad = setup(1);
        bad.units[0].pos = c(10, 0);
        assert_eq!(
            Sim::new(data(), &bad).unwrap_err(),
            SetupError::OffMap { index: 0 }
        );
        let mut bad = setup(1);
        bad.map.set(Tile::new(0, 0), TerrainId(99));
        assert_eq!(
            Sim::new(data(), &bad).unwrap_err(),
            SetupError::UnknownTerrain
        );
    }

    #[test]
    fn the_match_is_over_when_one_player_is_left() {
        let mut s = Sim::new(
            data(),
            &GameSetup {
                players: 3,
                civs: vec![CivId(0); 3],
                ..setup(1)
            },
        )
        .unwrap();
        assert!(!s.is_over());
        s.step(&[resign(0, 1)]).unwrap();
        assert!(!s.is_over(), "the other two play on");
        s.step(&[resign(1, 2)]).unwrap();
        assert!(s.is_over());
    }

    #[test]
    fn resign_defeats_player_and_changes_checksum() {
        let mut a = sim(1);
        let mut b = sim(1);
        let with = a.step(&[resign(0, 1)]).unwrap();
        let without = b.step(&[]).unwrap();
        assert!(a.is_defeated(PlayerId(1)));
        assert!(!a.is_defeated(PlayerId(0)));
        assert_ne!(with, without);
    }

    #[test]
    fn cheats_give_resources_and_win() {
        use crate::Cheat;
        let cheat = |tick, cheat| Command {
            tick,
            player: PlayerId(0),
            payload: CommandPayload::Cheat(cheat),
        };
        let mut s = sim(1);
        let stone = oar_data::ResourceKind::Stone.index();
        let before = s.stockpile(PlayerId(0))[stone];
        s.step(&[cheat(0, Cheat::Give(oar_data::ResourceKind::Stone))])
            .unwrap();
        assert_eq!(s.stockpile(PlayerId(0))[stone], before + 1000);
        s.step(&[cheat(1, Cheat::Win)]).unwrap();
        assert!(s.is_defeated(PlayerId(1)));
        assert!(!s.is_defeated(PlayerId(0)));
    }

    #[test]
    fn command_for_wrong_tick_is_rejected() {
        let mut s = sim(1);
        let before = s.checksum();
        assert_eq!(
            s.step(&[resign(5, 1)]),
            Err(CommandError::WrongTick {
                expected: 0,
                got: 5
            })
        );
        assert_eq!(s.tick(), 0);
        assert_eq!(s.checksum(), before);
    }

    #[test]
    fn command_for_unknown_player_is_rejected_and_nothing_applies() {
        let mut s = sim(1);
        assert_eq!(
            s.step(&[resign(0, 0), resign(0, 9)]),
            Err(CommandError::UnknownPlayer(PlayerId(9)))
        );
        assert!(!s.is_defeated(PlayerId(0)));
        assert_eq!(s.tick(), 0);
    }

    #[test]
    fn command_order_within_a_tick_does_not_matter() {
        let (mut a, mut b) = (sim(1), sim(1));
        assert_eq!(
            a.step(&[resign(0, 0), mv(0, 1, 1, c(5, 5))]).unwrap(),
            b.step(&[mv(0, 1, 1, c(5, 5)), resign(0, 0)]).unwrap()
        );
    }

    #[test]
    fn moving_another_players_or_unknown_unit_is_skipped_and_reported() {
        let mut s = sim(1);
        s.step(&[mv(0, 0, 1, c(5, 5)), mv(0, 0, 0, c(5, 5))])
            .unwrap();
        assert_eq!(
            s.rejections(),
            [Rejected {
                player: PlayerId(0),
                reason: Rejection::NotOwner(UnitId(1))
            }]
        );
        assert!(
            s.unit(UnitId(0)).unwrap().is_moving(),
            "the valid command still applies"
        );
        s.step(&[mv(1, 0, 7, c(5, 5))]).unwrap();
        assert_eq!(
            s.rejections(),
            [Rejected {
                player: PlayerId(0),
                reason: Rejection::UnknownUnit(UnitId(7))
            }]
        );
        assert_ne!(
            s.unit(UnitId(1)).unwrap().task(),
            Task::Move,
            "player 0's order did not apply"
        );
        s.step(&[]).unwrap();
        assert!(
            s.rejections().is_empty(),
            "rejections cover the last step only"
        );
    }

    #[test]
    fn players_start_with_the_setup_resources() {
        let mut setup = setup(1);
        setup.resources = [200, 150, 100, 50];
        let s = Sim::new(data(), &setup).unwrap();
        assert_eq!(s.stockpile(PlayerId(0)), [200, 150, 100, 50]);
        assert_eq!(s.stockpile(PlayerId(1)), [200, 150, 100, 50]);
        let other = Sim::new(data(), &self::setup(1)).unwrap();
        assert_ne!(s.checksum(), other.checksum());
    }

    #[test]
    fn unit_walks_to_target_at_its_speed() {
        let mut s = sim(1);
        let target = c(6, 1);
        s.step(&[mv(0, 0, 0, target)]).unwrap();
        // Villager speed 0.8 tiles/s; 5 tiles take 6.25 s, i.e. about 125 ticks.
        let step = s.data().unit_types[0].speed.unwrap() / Fixed::from_int(TICKS_PER_SECOND as i32);
        let distance = Fixed::from_int(5);
        let ticks = (distance / step)
            .raw()
            .unsigned_abs()
            .div_ceil(Fixed::ONE.raw().unsigned_abs());
        let mut arrived_at = None;
        for t in 1u64..200 {
            if !s.unit(UnitId(0)).unwrap().is_moving() {
                arrived_at = Some(t);
                break;
            }
            s.step(&[]).unwrap();
        }
        assert_eq!(s.unit(UnitId(0)).unwrap().pos, target);
        let arrived_at = arrived_at.unwrap();
        assert!(
            (ticks..=ticks + 1).contains(&arrived_at),
            "arrived after {arrived_at} ticks, expected {ticks}"
        );
    }

    #[test]
    fn unit_moves_to_exact_point_within_its_tile() {
        let mut s = sim(1);
        let target = Phys2::new(Fixed::from_ratio(5, 4), Fixed::from_ratio(7, 4));
        s.step(&[mv(0, 0, 0, target)]).unwrap();
        for _ in 0..100 {
            s.step(&[]).unwrap();
        }
        assert_eq!(s.unit(UnitId(0)).unwrap().pos, target);
        assert!(!s.unit(UnitId(0)).unwrap().is_moving());
    }

    #[test]
    fn move_to_water_is_ignored() {
        let mut s = sim(1);
        s.step(&[mv(0, 0, 0, c(8, 8))]).unwrap();
        assert!(!s.unit(UnitId(0)).unwrap().is_moving());
        assert_eq!(s.unit(UnitId(0)).unwrap().pos, c(1, 1));
    }

    #[test]
    fn move_into_a_tree_is_ignored() {
        let mut s = sim(1);
        s.step(&[mv(0, 0, 0, c(4, 4))]).unwrap();
        assert!(!s.unit(UnitId(0)).unwrap().is_moving());
    }

    #[test]
    fn paths_avoid_trees() {
        let mut s = sim(1);
        s.step(&[mv(0, 0, 0, c(7, 7))]).unwrap();
        for _ in 0..400 {
            s.step(&[]).unwrap();
            assert_ne!(s.unit(UnitId(0)).unwrap().pos.tile(), Tile::new(4, 4));
        }
        assert_eq!(s.unit(UnitId(0)).unwrap().pos, c(7, 7));
    }

    #[test]
    fn movement_changes_checksum() {
        let (mut a, mut b) = (sim(1), sim(1));
        assert_ne!(
            a.step(&[mv(0, 0, 0, c(5, 5))]).unwrap(),
            b.step(&[]).unwrap()
        );
    }
}
