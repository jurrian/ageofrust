//! Game content: the schema of terrains and unit types, loaded from RON files.
//!
//! Files refer to things by name; loading assigns dense numeric IDs so the
//! simulation looks them up by array index.

#![deny(clippy::float_arithmetic)]

pub mod hotkeys;

use std::fmt;

mod civ;
pub mod ruleset;
mod sounds;
mod sprites;
mod tech;

pub use civ::{Civ, CivId, TechCostChange};
pub use ruleset::Ruleset;
pub use sounds::{GraphicSound, SoundManifest, SoundSet, UnitSounds};
pub use sprites::missile_name;
pub use sprites::{
    JobGraphics, SpriteDelta, SpriteFrame, SpriteGraphic, SpriteManifest, UnitGraphics,
};
pub use tech::{Attribute, Effect, Op, SlotEffect, Tech, TechId, Upgrade};

use oar_core::{Checksum, Fixed, Hasher, StateHash};
use serde::{Deserialize, Serialize};

/// Index of a terrain in [`GameData::terrains`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct TerrainId(pub u16);

/// Index of a unit type in [`GameData::unit_types`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct UnitTypeId(pub u16);

/// Index of an armor class in [`GameData::armor_classes`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
pub struct ArmorClassId(pub u16);

/// DE's number of the melee armor class.
pub const MELEE: u16 = 4;
/// DE's number of the pierce armor class.
pub const PIERCE: u16 = 3;

/// A kind of damage and the armor against it, as AoE2 DE's armor classes.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ArmorClass {
    /// Unique name, used by other data to refer to it.
    pub name: String,
    /// DE's class number.
    pub number: u16,
}

/// An amount of damage dealt, or of armor held, against one armor class.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Hit {
    /// Name of the armor class.
    pub class: String,
    /// Damage, or armor.
    pub amount: i32,
    /// [`Hit::class`] resolved on load.
    #[serde(skip)]
    pub class_id: ArmorClassId,
}

/// A kind of ground.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Terrain {
    /// Unique name, used by other data to refer to it.
    pub name: String,
    /// Movement cost per tile, 1..=254; `None` is impassable.
    pub cost: Option<u8>,
    /// Movement cost per tile for ships; `None` where ships cannot go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sea: Option<u8>,
    /// Placeholder colour, for presentation only.
    pub color: [u8; 3],
    /// Name of the texture `terrain/<texture>.png` beside converted data,
    /// for presentation only.
    #[serde(default)]
    pub texture: Option<String>,
}

/// A kind of unit.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct UnitType {
    /// Unique name, used by other data to refer to it.
    pub name: String,
    /// Hit points.
    pub hp: u32,
    /// Movement speed in tiles per second; `None` for immobile units.
    #[serde(default)]
    pub speed: Option<Fixed>,
    /// Radius for selection and drawing, in tiles.
    pub radius: Fixed,
    /// Side length in tiles of the square the unit blocks, anchored at its tile.
    #[serde(default)]
    pub footprint: Option<u8>,
    /// The terrain drawn under a building's tiles, by name: AoK draws a farm
    /// only as this (Farm1), and a Town Centre stands on dirt. Only drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foundation: Option<String>,
    /// Resource that can be gathered from this unit.
    #[serde(default)]
    pub supply: Option<Supply>,
    /// Ability to gather resources.
    #[serde(default)]
    pub gatherer: Option<Gatherer>,
    /// Resource kinds that can be deposited here.
    #[serde(default)]
    pub dropsite: Vec<ResourceKind>,
    /// Price to train or build one.
    #[serde(default)]
    pub cost: Cost,
    /// Seconds to train or build one; required if any type trains or builds it.
    #[serde(default)]
    pub create_time: Option<Fixed>,
    /// Buildings that train it in a time other than `create_time` (DE gives
    /// each train location its own time).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub train_times: Vec<TrainTime>,
    /// The place of its train button in its building's panel (the data's
    /// button id; 0 when unknown), which orders the buttons.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub train_button: u8,
    /// Population taken.
    #[serde(default)]
    pub pop_cost: u8,
    /// Population space provided once complete.
    #[serde(default)]
    pub pop_space: u8,
    /// Names of the unit types this one trains.
    #[serde(default)]
    pub trains: Vec<String>,
    /// Names of the unit types this one builds.
    #[serde(default)]
    pub builds: Vec<String>,
    /// How it fights; `None` for units that cannot attack.
    #[serde(default)]
    pub attack: Option<Attack>,
    /// Armor against each class listed, sorted by class on load.
    #[serde(default)]
    pub armor: Vec<Hit>,
    /// Armor against every class not listed.
    #[serde(default = "default_armor")]
    pub default_armor: i32,
    /// Share of the damage above the first hit that is resisted.
    #[serde(default)]
    pub bonus_damage_resistance: Fixed,
    /// How far, in tiles, it notices enemies.
    #[serde(default)]
    pub line_of_sight: Fixed,
    /// Names of the techs researched before it can be trained or built.
    #[serde(default)]
    pub requires: Vec<String>,
    /// [`UnitType::requires`] resolved on load.
    #[serde(skip)]
    pub requires_ids: Vec<TechId>,
    /// The name of the tech a player gets when a building of this type is
    /// finished (DE's `research_id` of a building).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completes: Option<String>,
    /// [`UnitType::completes`] resolved on load.
    #[serde(skip)]
    pub completes_id: Option<TechId>,
    /// The type a building of this one is once it stands (the `.dat`'s stack
    /// unit): the Town Center a villager places becomes `town_center`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub becomes: Option<String>,
    /// [`UnitType::becomes`] resolved on load.
    #[serde(skip)]
    pub becomes_id: Option<UnitTypeId>,
    /// [`UnitType::trains`] resolved on load.
    #[serde(skip)]
    pub train_ids: Vec<UnitTypeId>,
    /// [`UnitType::builds`] resolved on load.
    #[serde(skip)]
    pub build_ids: Vec<UnitTypeId>,
    /// Units it can hold inside; `None` for most types.
    #[serde(default)]
    pub garrison: Option<Garrison>,
    /// Name of the unit type that takes its place where it stands when it is
    /// used up, such as the stump of a felled tree.
    #[serde(default)]
    pub leaves: Option<String>,
    /// [`UnitType::leaves`] resolved on load.
    #[serde(skip)]
    pub leaves_id: Option<UnitTypeId>,
    /// How a huntable animal reacts when it is hit; `None` for everything else.
    /// A killed animal leaves its carcass ([`UnitType::leaves`]), which holds
    /// the food.
    #[serde(default)]
    pub animal: Option<Animal>,
    /// Food its carcass holds; animals that share a carcass type differ in it.
    #[serde(default)]
    pub carcass_food: Option<u32>,
    /// Seconds it lasts before it vanishes by itself, such as a stump or a
    /// carcass; `None` for units that stay.
    #[serde(default)]
    pub lifetime: Option<Fixed>,
    /// For a carcass: how its food rots and who gathers it. `None` for
    /// everything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carcass: Option<Carcass>,
    /// Whether units walk across its tiles though it has a footprint (AoK's
    /// obstruction type 0: farms, fish traps and dead farms).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub passable: bool,
    /// Whether a building may be placed over it, which removes it (AoK's
    /// `can_be_built_on`: a dead farm, a stump).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub built_on: bool,
    /// Ability to convert enemy units, as a monk does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converter: Option<Converter>,
    /// Ability to heal friendly units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub healer: Option<Healer>,
    /// What this unit is when an enemy tries to convert it.
    #[serde(default, skip_serializing_if = "ConvertTarget::is_unit")]
    pub convert_target: ConvertTarget,
    /// Added to the owner's conversion resistance when this unit is converted:
    /// a target that is harder to convert has the roll multiplied by it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub conversion_resistance: Fixed,
    /// How fast the unit works: a building trains and researches this many
    /// times as fast, a builder constructs and repairs this many times as fast.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub work_rate: Fixed,
    /// Hit points a builder repairs in a second.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub repair_rate: Fixed,
    /// How well the unit is protected from blasts: units 3, buildings 2,
    /// resources and scenery 0.
    #[serde(default = "three")]
    pub blast_defense: u8,
    /// Whether the player's resources can be bought and sold here (the Market).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub market: bool,
    /// Whether a wild unit of this type joins the first player that comes near
    /// (sheep).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_convert: bool,
    /// The data's unit class, which tasks name to say what they act on; -1 if unknown.
    #[serde(default = "no_class", skip_serializing_if = "is_no_class")]
    pub class: i16,
    /// Tiles around it in which the unit looks for new work or an enemy by
    /// itself (the data's search radius); 0 where the data gives none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub search_radius: Fixed,
    /// Seconds between those searches (the data's search wait, 3 for most
    /// units); 0 searches every tick.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub search_wait: Fixed,
    /// For a resource a gatherer moves on to by itself when its site runs
    /// out: the group of sites it moves among (trees 0, berries 1, fish 2,
    /// stone 3, gold 4). `None`: gatherers do not move on to it by themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gather_group: Option<u8>,
    /// Which of AoK's twelve target categories the unit falls in (`00411c30`):
    /// 0 buildings, 1 melee, 3 and 4 archers, 5 rams, 6 other siege,
    /// 7 villagers and trade, 8 monks, 9 warships, 10 transports, 11 other
    /// ships; -1 for none.
    #[serde(default = "no_category", skip_serializing_if = "is_no_category")]
    pub target_category: i8,
    /// The data's combat level: units that can be fought have one (trees and
    /// mines do not). A task with the combat flag only picks such targets.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub combat_level: u8,
    /// What the unit does to a target it is sent to, in the data's order
    /// (AoK's task list; see `Sim::task_for`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tasks: Vec<TaskRule>,
    /// Whether this is a gate: the owner's units walk through it, others do not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gate: bool,
    /// Whether this is a relic: it can be carried to a Monastery.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub relic: bool,
    /// What a monk that can pick up relics turns into when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifts: Option<RelicHandling>,
    /// Where a monk carrying a relic leaves it, and what it turns back into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deposits: Option<RelicHandling>,
    /// Whether the unit sails: it moves on the terrain with a `sea` cost, not on land.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub naval: bool,
    /// Whether the building stands on the shore, partly on water (Docks).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shore: bool,
    /// How it trades between buildings; `None` for units that do not trade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trader: Option<Trader>,
}

/// One of a unit's tasks: what it does (the data's task kind) to which targets.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TaskRule {
    /// The data's task kind: 5 gather, 7 attack, 101 build, 104 convert ...
    pub kind: u16,
    /// The unit class it acts on, or -1.
    #[serde(default = "no_class")]
    pub class: i16,
    /// The unit type it acts on, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// The task the unit picks first for a target it acts on (`is_default`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
    /// Whose targets: 0 any, 1 own, 2 enemy, 3 gaia, 4 own, ally or gaia,
    /// 5 enemy or gaia, 6 anyone else's.
    #[serde(default)]
    pub diplomacy: u8,
    /// Whether the target must still hold resources.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub carry_check: bool,
    /// Whether this is a fighting task (`combat_level_flag`): it acts on any
    /// target that can be fought, whatever its type or class.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub combat: bool,
    /// Whether the task is one of the unit's swap group (the villager's
    /// lumberjack, hunter...) and not the unit's own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub group: bool,
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

fn no_category() -> i8 {
    -1
}

fn is_no_category(c: &i8) -> bool {
    *c == -1
}

fn no_class() -> i16 {
    -1
}

fn is_no_class(c: &i16) -> bool {
    *c == -1
}

/// One step of carrying a relic: the unit type involved, by name.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct RelicHandling {
    /// For picking up: the relic type to pick up. For depositing: the
    /// building type that takes it.
    pub target: String,
    /// The unit type the monk becomes.
    pub becomes: String,
}

/// A trade cart or cog: it shuttles between two buildings of its kind and
/// is paid by how far apart they are.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Trader {
    /// The unit type it trades between: the Market for carts, the Dock for cogs.
    pub between: String,
    /// The unit's work rate in the data, a factor of the profit.
    pub rate: Fixed,
    /// A second factor the executable divides the profit by.
    pub divisor: Fixed,
}

fn is_one(v: &Fixed) -> bool {
    *v == Fixed::ONE
}

fn is_zero(v: &Fixed) -> bool {
    *v == Fixed::ZERO
}

/// What a unit type is as the target of a conversion. Which player rule lets
/// an enemy convert it depends on this (`slot::CONVERT_PRIEST`,
/// `slot::CONVERT_BUILDING`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum ConvertTarget {
    /// An ordinary unit: it can be converted once the enemy has a monastery.
    #[default]
    Unit,
    /// A monk: it can be converted only by a player who has researched the
    /// technology that allows it.
    Priest,
    /// A building or tower: likewise, with another technology, and with the
    /// chants and the chance the player has for buildings.
    Building,
    /// A siege weapon: converted with that same technology, but by the
    /// monk's own chants and chance, as a unit is.
    Siege,
    /// It can never be converted.
    Never,
}

impl ConvertTarget {
    fn is_unit(&self) -> bool {
        *self == ConvertTarget::Unit
    }
}

/// How a unit converts others (a monk). It must have been ready for a whole
/// `faith` first (the owner's `slot::FAITH_RECHARGE` fills it).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Converter {
    /// Seconds of chanting before a conversion can succeed.
    pub min_time: Fixed,
    /// Seconds of chanting after which it always succeeds.
    pub max_time: Fixed,
    /// Percent chance of success at each roll in between.
    pub chance: u8,
    /// Seconds between rolls.
    pub interval: Fixed,
    /// How far, in tiles, it converts from.
    pub range: Fixed,
}

/// How a unit heals the friendly units around it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Healer {
    /// Hit points healed per second.
    pub rate: Fixed,
    /// How far, in tiles, it heals from.
    pub range: Fixed,
}

/// The player slots (numbered as in the game's data) that rules read.
pub mod slot {
    /// Above 0 once monks may convert monks.
    pub const CONVERT_PRIEST: u16 = 27;
    /// Above 0 once monks may convert buildings and siege.
    pub const CONVERT_BUILDING: u16 = 28;
    /// Faith gained per second.
    pub const FAITH_RECHARGE: u16 = 35;
    /// Above 0 once the player may convert at all (a monastery stands).
    pub const CAN_CONVERT: u16 = 67;
    /// Multiplies the conversion roll against the player's units.
    pub const CONVERSION_RESISTANCE: u16 = 77;
    /// Multiplies the hit points the player's monks heal; 0 means no change.
    pub const HEAL_RATE_MODIFIER: u16 = 89;
    /// Added to the shortest and longest chant of the player's monks.
    pub const CONVERT_MIN_ADJUST: u16 = 176;
    /// See [`CONVERT_MIN_ADJUST`].
    pub const CONVERT_MAX_ADJUST: u16 = 177;
    /// Added to the shortest and longest chant against the player's units.
    pub const CONVERT_RESIST_MIN_ADJUST: u16 = 178;
    /// See [`CONVERT_RESIST_MIN_ADJUST`].
    pub const CONVERT_RESIST_MAX_ADJUST: u16 = 179;
    /// The shortest and longest chant against buildings, in seconds.
    pub const CONVERT_BUILDING_MIN: u16 = 180;
    /// See [`CONVERT_BUILDING_MIN`].
    pub const CONVERT_BUILDING_MAX: u16 = 181;
}

/// How a huntable animal reacts when it is hit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Animal {
    /// It runs away, like deer.
    Flees,
    /// It fights back, like a boar.
    FightsBack,
    /// It neither runs nor fights, like a sheep or a goose.
    Stands,
}

/// A carcass: the body of a killed animal, which holds its food.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Carcass {
    /// Food it loses each second while it lies, gathered or not (the
    /// animal's `resource_decay` in AoK, taken off in its dead states by
    /// `00529640`).
    pub rot: Fixed,
    /// Whether it was livestock, which a villager gathers as a shepherd, not
    /// as a hunter.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub herded: bool,
}

/// What a building can hold: how many units, and which types.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Garrison {
    /// Most units inside at once.
    pub capacity: u8,
    /// Names of the unit types that may enter.
    pub accepts: Vec<String>,
    /// DE's heal rate for units inside (its unit is not checked against DE;
    /// nothing uses it yet).
    #[serde(default)]
    pub heal: Fixed,
    /// [`Garrison::accepts`] resolved on load.
    #[serde(skip)]
    pub accepts_ids: Vec<UnitTypeId>,
}

impl Garrison {
    /// Whether units of `unit_type` may enter.
    pub fn takes(&self, unit_type: UnitTypeId) -> bool {
        self.accepts_ids.contains(&unit_type)
    }
}

fn default_armor() -> i32 {
    10000
}

/// A train time that holds at one building only.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TrainTime {
    /// Name of the building.
    pub building: String,
    /// Seconds to train one there.
    pub time: Fixed,
}

impl UnitType {
    /// Seconds to train one at the building named `building`: its own time
    /// there if it has one, else `create_time`.
    pub fn create_time_at(&self, building: &str) -> Option<Fixed> {
        self.train_times
            .iter()
            .find(|t| t.building == building)
            .map(|t| t.time)
            .or(self.create_time)
    }

    /// The armor against a class: the listed amount, else [`UnitType::default_armor`].
    pub fn armor_against(&self, class: ArmorClassId) -> i32 {
        self.armor
            .iter()
            .find(|h| h.class_id == class)
            .map_or(self.default_armor, |h| h.amount)
    }
}

/// How a unit fights.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Attack {
    /// Damage per hit against each class listed, before armor; sorted by class
    /// on load.
    pub hits: Vec<Hit>,
    /// Whether it shoots; ranged hits can be dodged by a projectile's flight.
    #[serde(default)]
    pub ranged: bool,
    /// Reach in tiles beyond touching; 0 for melee.
    pub range: Fixed,
    /// Seconds between hits.
    pub reload: Fixed,
    /// Seconds the attack animation takes, from the `.dat`'s attack graphic.
    /// For a shooter it is never more than `reload`, and it finishes the
    /// animation before it chases a target that moved out of reach; 0 means
    /// it does not wait. For an attack without a projectile it is one whole
    /// loop, with the graphic's pause before it starts again.
    #[serde(default)]
    pub swing: Fixed,
    /// Percent chance that a shot is aimed true, 0 to 100. Only shots with a
    /// [`Attack::projectile`] use it.
    #[serde(default = "full_accuracy")]
    pub accuracy: Fixed,
    /// How far, in tiles, a shot that was not aimed true may land from its aim.
    #[serde(default)]
    pub dispersion: Fixed,
    /// Seconds from the start of an attack to the moment the projectile leaves
    /// (the `.dat`'s `frame_delay` frames of the attack animation). Without a
    /// projectile, the time into the swing when the blow lands (its middle
    /// frame); 0 lands it at once.
    #[serde(default)]
    pub launch: Fixed,
    /// The projectile it shoots; without one, a hit lands at once.
    #[serde(default)]
    pub projectile: Option<Projectile>,
    /// Targets closer than this many tiles cannot be hit (mangonels, trebuchets).
    #[serde(default)]
    pub min_range: Fixed,
    /// Whether the shot is aimed ahead of a moving target (Ballistics).
    #[serde(default)]
    pub smart: bool,
    /// Seconds a siege weapon needs to unpack after it stops before it can shoot.
    #[serde(default)]
    pub unpack: Fixed,
    /// Tiles around where the hit lands in which other units are hurt too
    /// (mangonels, trebuchets, bombard cannons); 0 hurts the target only.
    #[serde(default)]
    pub blast: Fixed,
    /// The least blast defense level a unit needs to be hurt by the blast.
    #[serde(default = "three")]
    pub blast_level: u8,
    /// Projectiles shot at once (Chu Ko Nu: 3); each is aimed on its own.
    #[serde(default = "one_shot")]
    pub volley: u8,
    /// For a building, the most projectiles it shoots at once with the units
    /// it holds adding theirs (Castle 21); 0 when units inside add none.
    #[serde(default)]
    pub max_volley: u8,
    /// What the extra projectiles of a volley hit with, when they are another
    /// projectile than the first (the Chu Ko Nu's weaker bolts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary: Option<Vec<Hit>>,
}

fn one_shot() -> u8 {
    1
}

fn three() -> u8 {
    3
}

/// What a shot flies like.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Projectile {
    /// Tiles per second.
    pub speed: Fixed,
    /// The `.dat`'s arc of the flight; only for drawing.
    #[serde(default)]
    pub arc: Fixed,
    /// Whether a shot that misses hurts a unit it lands on (`hit_mode` 1,
    /// tower and castle arrows).
    #[serde(default)]
    pub hits_any: bool,
    /// Whether the shot passes through and hurts every unit on its line
    /// (`vanish_mode` 1, scorpion bolts).
    #[serde(default)]
    pub pierces: bool,
    /// The source unit whose graphic the shot is drawn with (the arrow, the
    /// stone); its sprites are in the manifest as
    /// `missile_name`. Only for drawing.
    #[serde(default)]
    pub sprite: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trail: Option<Trail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debris: Option<Debris>,
    /// Where the shooter lets its projectiles go.
    #[serde(default, skip_serializing_if = "Muzzle::is_zero")]
    pub muzzle: Muzzle,
}

/// The puffs a flying missile leaves behind it. Only for drawing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Trail {
    /// The source unit a puff is drawn with.
    pub sprite: u16,
    /// Tiles between puffs.
    pub spacing: Fixed,
}

/// The harmless stones a siege weapon throws around the one that hurts: the
/// `.dat`'s further projectiles, whose unit has no attack. Only for drawing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Debris {
    pub count: u8,
    /// The source unit a stone is drawn with.
    pub sprite: u16,
    #[serde(default)]
    pub trail: Option<Trail>,
}

/// Where a shooter's projectiles start and how a volley spreads, from the
/// `.dat`'s weapon offset and projectile spawning area (`00534c10`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Muzzle {
    /// Tiles to the side of the shooter, as it faces its target.
    #[serde(default)]
    pub side: Fixed,
    /// Tiles toward the target.
    #[serde(default)]
    pub forward: Fixed,
    /// Height above the ground, in tiles of height; only for drawing.
    #[serde(default)]
    pub height: Fixed,
    /// The width of the area a volley's extra projectiles spread over.
    #[serde(default)]
    pub spread_width: Fixed,
    /// Its length, toward the target.
    #[serde(default)]
    pub spread_length: Fixed,
    /// The launch spot spreads by the area divided by this; 0 does not.
    #[serde(default)]
    pub spread_divisor: Fixed,
    /// Whether the first projectile spreads too: the shooter has no first
    /// projectile of its own, only extra ones (the Town Center).
    #[serde(default)]
    pub spread_first: bool,
}

impl Muzzle {
    fn is_zero(&self) -> bool {
        *self == Muzzle::default()
    }
}

fn full_accuracy() -> Fixed {
    Fixed::from_int(100)
}

impl Attack {
    /// Adds what the shot needs to a hash; nothing without a projectile, so
    /// older data hashes as before.
    fn hash_shot(&self, h: &mut Hasher) {
        if let Some(p) = &self.projectile {
            self.accuracy.hash_state(h);
            self.dispersion.hash_state(h);
            self.launch.hash_state(h);
            p.speed.hash_state(h);
            p.arc.hash_state(h);
            let m = &p.muzzle;
            if !m.is_zero() {
                0x3022u16.hash_state(h);
                for v in [
                    m.side,
                    m.forward,
                    m.height,
                    m.spread_width,
                    m.spread_length,
                    m.spread_divisor,
                ] {
                    v.hash_state(h);
                }
                u16::from(m.spread_first).hash_state(h);
            }
            if p.hits_any || p.pierces {
                (0x0B17u16, u16::from(p.hits_any) | u16::from(p.pierces) << 1).hash_state(h);
            }
        }
        // Only where set, so that data without them hashes as before.
        if self.projectile.is_none() && self.launch != Fixed::ZERO {
            (0x57A1u16, self.launch).hash_state(h);
        }
        if let Some(hits) = &self.secondary {
            0x5EC0u16.hash_state(h);
            for hit in hits {
                (hit.class_id.0, hit.amount as u16).hash_state(h);
            }
        }
        if self.volley != 1 || self.max_volley != 0 {
            (0xB1A4u16, self.volley).hash_state(h);
            u16::from(self.max_volley).hash_state(h);
        }
        if self.blast != Fixed::ZERO {
            (0xB1A5u16, self.blast).hash_state(h);
            self.blast_level.hash_state(h);
        }
        if self.min_range != Fixed::ZERO || self.smart || self.unpack != Fixed::ZERO {
            self.min_range.hash_state(h);
            self.smart.hash_state(h);
            self.unpack.hash_state(h);
        }
    }

    /// The damage against a class; `None` if it does not hit it.
    pub fn amount(&self, class: ArmorClassId) -> Option<i32> {
        self.hits
            .iter()
            .find(|h| h.class_id == class)
            .map(|h| h.amount)
    }
}

/// An amount of each resource.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Cost {
    /// Food.
    pub food: u32,
    /// Wood.
    pub wood: u32,
    /// Gold.
    pub gold: u32,
    /// Stone.
    pub stone: u32,
}

impl Cost {
    /// The amounts indexed by [`ResourceKind::index`].
    pub fn as_array(&self) -> [u32; 4] {
        [self.food, self.wood, self.gold, self.stone]
    }
}

/// The four resources of AoE2.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum ResourceKind {
    /// Food.
    Food,
    /// Wood.
    Wood,
    /// Gold.
    Gold,
    /// Stone.
    Stone,
}

impl ResourceKind {
    /// All kinds, in index order.
    pub const ALL: [ResourceKind; 4] = [
        ResourceKind::Food,
        ResourceKind::Wood,
        ResourceKind::Gold,
        ResourceKind::Stone,
    ];

    /// Position in [`ResourceKind::ALL`], for per-kind arrays.
    pub fn index(self) -> usize {
        self as usize
    }
}

/// A resource a unit holds for gathering.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Supply {
    /// Which resource.
    pub kind: ResourceKind,
    /// How much at the start.
    pub amount: u32,
}

/// The ability to gather resources.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Gatherer {
    /// Most resource carried at once.
    pub capacity: u32,
    /// Gather rates; kinds without a rate cannot be gathered.
    pub rates: Vec<GatherRate>,
    /// How it hunts: the attack of DE's hunter villager. Without it, it cannot
    /// hunt.
    #[serde(default)]
    pub hunt: Option<Attack>,
    /// Food per second from a carcass; for other food, the rate of
    /// [`Gatherer::rates`] applies.
    #[serde(default)]
    pub hunt_rate: Option<Fixed>,
    /// Food per second from a farm or other supplier a player owns; without
    /// it the food rate applies.
    #[serde(default)]
    pub farm_rate: Option<Fixed>,
    /// Most food carried from a carcass of hunted game (AoK's hunter carries
    /// 35); without it [`Gatherer::capacity`] applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hunt_capacity: Option<u32>,
    /// Food per second from the carcass of livestock (AoK's shepherd);
    /// without it the hunting rate applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub herd_rate: Option<Fixed>,
    /// Food per second from fish (AoK's fisherman); without it the food
    /// rate applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fish_rate: Option<Fixed>,
    /// Most food carried from a farm, when it differs from
    /// [`Gatherer::capacity`] (Heavy Plow).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub farm_capacity: Option<u32>,
    /// Food per second from a site of one unit class, where the gatherer's
    /// tasks give each its own rate (AoK's fishing ship: deep fish, shore
    /// fish and the fish trap); a class not listed takes the food rate.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub class_rates: Vec<(i16, Fixed)>,
}

impl Gatherer {
    /// Gather rate for a kind, in resource per second.
    pub fn rate(&self, kind: ResourceKind) -> Option<Fixed> {
        self.rates.iter().find(|r| r.kind == kind).map(|r| r.rate)
    }
}

/// How fast a resource kind is gathered.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct GatherRate {
    /// Which resource.
    pub kind: ResourceKind,
    /// Resource per second.
    pub rate: Fixed,
}

/// All game content of a game session.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct GameData {
    /// Armor classes, indexed by [`ArmorClassId`].
    #[serde(default)]
    pub armor_classes: Vec<ArmorClass>,
    /// Terrains, indexed by [`TerrainId`].
    pub terrains: Vec<Terrain>,
    /// Unit types, indexed by [`UnitTypeId`].
    pub unit_types: Vec<UnitType>,
    /// Technologies, indexed by [`TechId`].
    #[serde(default)]
    pub techs: Vec<Tech>,
    /// Civilizations, indexed by [`CivId`]; at least one.
    pub civs: Vec<Civ>,
    /// The rules the data holds. Data from before there were rulesets is DE's.
    #[serde(default = "ruleset::before_rulesets")]
    pub ruleset: Ruleset,
    /// Game seconds that pass in one real second: the data's times (training,
    /// building, gathering, reload, walking) are in game seconds. 1 when the
    /// data does not say.
    #[serde(default = "one")]
    pub game_speed: Fixed,
}

fn one() -> Fixed {
    Fixed::ONE
}

/// Why game data failed to load.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DataError {
    /// The text is not valid RON for the schema.
    Parse(String),
    /// Two entries of the same kind share a name.
    Duplicate {
        /// Kind of entry, e.g. `"terrain"`.
        kind: &'static str,
        /// The repeated name.
        name: String,
    },
    /// An entry has a value outside its allowed range.
    Invalid {
        /// Name of the entry.
        name: String,
        /// What is wrong.
        reason: String,
    },
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DataError::Parse(e) => write!(f, "cannot parse game data: {e}"),
            DataError::Duplicate { kind, name } => write!(f, "duplicate {kind} name {name:?}"),
            DataError::Invalid { name, reason } => write!(f, "invalid {name:?}: {reason}"),
        }
    }
}

impl std::error::Error for DataError {}

impl GameData {
    /// Parses and validates game data.
    pub fn from_ron(text: &str) -> Result<GameData, DataError> {
        let mut data: GameData =
            ron::from_str(text).map_err(|e| DataError::Parse(e.to_string()))?;
        data.validate()?;
        data.resolve()?;
        Ok(data)
    }

    /// Resolves the names in `trains` and `builds` and checks what they refer to.
    fn resolve(&mut self) -> Result<(), DataError> {
        let invalid = |name: &str, reason: String| DataError::Invalid {
            name: name.to_owned(),
            reason,
        };
        self.resolve_classes()?;
        let ids = |names: &[String], owner: &str| -> Result<Vec<UnitTypeId>, DataError> {
            names
                .iter()
                .map(|n| {
                    self.unit_type_id(n)
                        .ok_or_else(|| invalid(owner, format!("unknown unit type {n:?}")))
                })
                .collect()
        };
        let mut resolved = Vec::with_capacity(self.unit_types.len());
        for u in &self.unit_types {
            let trains = ids(&u.trains, &u.name)?;
            let builds = ids(&u.builds, &u.name)?;
            for &id in trains.iter().chain(&builds) {
                let t = self.unit_type(id);
                if !t.create_time.is_some_and(|c| c > Fixed::ZERO) {
                    return Err(invalid(
                        &u.name,
                        format!("{:?} needs a positive create_time", t.name),
                    ));
                }
            }
            for &id in &builds {
                let t = self.unit_type(id);
                if t.footprint.is_none() {
                    return Err(invalid(
                        &u.name,
                        format!("{:?} is built but has no footprint", t.name),
                    ));
                }
            }
            let accepts = match &u.garrison {
                Some(g) => ids(&g.accepts, &u.name)?,
                None => Vec::new(),
            };
            let leaves = match &u.leaves {
                Some(name) => Some(
                    self.unit_type_id(name)
                        .ok_or_else(|| invalid(&u.name, format!("unknown unit type {name:?}")))?,
                ),
                None => None,
            };
            if let Some(c) = &u.converter
                && (c.chance > 100
                    || c.min_time < Fixed::ZERO
                    || c.max_time < c.min_time
                    || c.interval <= Fixed::ZERO)
            {
                return Err(invalid(
                    &u.name,
                    "a converter needs a chance of at most 100, chants from 0 up, and a positive interval"
                        .to_string(),
                ));
            }
            if u.healer.as_ref().is_some_and(|h| h.rate <= Fixed::ZERO) {
                return Err(invalid(
                    &u.name,
                    "a healer needs a positive rate".to_string(),
                ));
            }
            if u.lifetime.is_some_and(|l| l <= Fixed::ZERO) {
                return Err(invalid(&u.name, "lifetime must be positive".to_string()));
            }
            for t in &u.train_times {
                let trains_it = self
                    .unit_type_id(&t.building)
                    .is_some_and(|b| self.unit_type(b).trains.contains(&u.name));
                if !trains_it {
                    return Err(invalid(
                        &u.name,
                        format!("train time at {:?}, which does not train it", t.building),
                    ));
                }
                if t.time <= Fixed::ZERO {
                    return Err(invalid(&u.name, "train times must be positive".to_string()));
                }
            }
            resolved.push((trains, builds, accepts, leaves));
        }
        let techs_of = |names: &[String], owner: &str| -> Result<Vec<TechId>, DataError> {
            names
                .iter()
                .map(|n| {
                    self.tech_id(n)
                        .ok_or_else(|| invalid(owner, format!("unknown tech {n:?}")))
                })
                .collect()
        };
        let unit_requires = self
            .unit_types
            .iter()
            .map(|u| techs_of(&u.requires, &u.name))
            .collect::<Result<Vec<_>, _>>()?;
        let mut tech_ids = Vec::with_capacity(self.techs.len());
        for t in &self.techs {
            let at = ids(&t.researched_at, &t.name)?;
            let requires = techs_of(&t.requires, &t.name)?;
            if requires.iter().any(|&r| self.tech(r).name == t.name) {
                return Err(invalid(&t.name, "requires itself".to_owned()));
            }
            let effects = t
                .effects
                .iter()
                .map(|e| ids(&e.units, &t.name))
                .collect::<Result<Vec<_>, _>>()?;
            let upgrades = t
                .upgrades
                .iter()
                .map(|u| {
                    let id = |n: &str| {
                        self.unit_type_id(n)
                            .ok_or_else(|| invalid(&t.name, format!("unknown unit type {n:?}")))
                    };
                    Ok((id(&u.from)?, id(&u.to)?))
                })
                .collect::<Result<Vec<_>, DataError>>()?;
            if let Some(n) = t.requires_count
                && (n == 0 || usize::from(n) > requires.len())
            {
                return Err(invalid(
                    &t.name,
                    format!("needs {n} of {} requirements", requires.len()),
                ));
            }
            if t.automatic && (requires.is_empty() || !at.is_empty()) {
                return Err(invalid(
                    &t.name,
                    "an automatic tech has requirements and no building".to_owned(),
                ));
            }
            tech_ids.push((at, requires, effects, upgrades));
        }

        let mut civ_ids = Vec::with_capacity(self.civs.len());
        for c in &self.civs {
            if let Some(scout) = &c.starting_scout
                && self.unit_type_id(scout).is_none()
            {
                return Err(invalid(
                    &c.name,
                    format!("unknown starting scout {scout:?}"),
                ));
            }
            let bonuses = c
                .bonuses
                .iter()
                .map(|e| ids(&e.units, &c.name))
                .collect::<Result<Vec<_>, _>>()?;
            let (mut techs, mut units) = (Vec::new(), Vec::new());
            for n in &c.disabled {
                match (self.tech_id(n), self.unit_type_id(n)) {
                    (Some(t), None) => techs.push(t),
                    (None, Some(u)) => units.push(u),
                    (Some(_), Some(_)) => {
                        return Err(invalid(
                            &c.name,
                            format!("{n:?} is both a tech and a unit type"),
                        ));
                    }
                    (None, None) => {
                        return Err(invalid(&c.name, format!("unknown tech or unit type {n:?}")));
                    }
                }
            }
            let starting = techs_of(&c.starting_techs, &c.name)?;
            civ_ids.push((bonuses, techs, units, starting));
        }
        let completes = self
            .unit_types
            .iter()
            .map(|u| {
                u.completes
                    .as_ref()
                    .map(|n| {
                        self.tech_id(n)
                            .ok_or_else(|| invalid(&u.name, format!("unknown tech {n:?}")))
                    })
                    .transpose()
            })
            .collect::<Result<Vec<_>, _>>()?;
        for (u, c) in self.unit_types.iter_mut().zip(completes) {
            u.completes_id = c;
        }
        let becomes = self
            .unit_types
            .iter()
            .map(|u| {
                u.becomes
                    .as_ref()
                    .map(|n| {
                        self.unit_type_id(n)
                            .ok_or_else(|| invalid(&u.name, format!("unknown unit {n:?}")))
                    })
                    .transpose()
            })
            .collect::<Result<Vec<_>, _>>()?;
        for (u, b) in self.unit_types.iter_mut().zip(becomes) {
            u.becomes_id = b;
        }
        for ((u, (trains, builds, accepts, leaves)), requires) in
            self.unit_types.iter_mut().zip(resolved).zip(unit_requires)
        {
            u.train_ids = trains;
            u.build_ids = builds;
            u.leaves_id = leaves;
            if let Some(g) = &mut u.garrison {
                g.accepts_ids = accepts;
            }
            u.requires_ids = requires;
        }
        for (c, (bonuses, techs, units, starting)) in self.civs.iter_mut().zip(civ_ids) {
            c.starting_tech_ids = starting;
            for (e, ids) in c.bonuses.iter_mut().zip(bonuses) {
                e.unit_ids = ids;
            }
            c.disabled_techs = techs;
            c.disabled_units = units;
        }
        for (t, (at, requires, effects, upgrades)) in self.techs.iter_mut().zip(tech_ids) {
            for (u, (from, to)) in t.upgrades.iter_mut().zip(upgrades) {
                u.from_id = Some(from);
                u.to_id = Some(to);
            }
            t.researched_at_ids = at;
            t.requires_ids = requires;
            for (e, units) in t.effects.iter_mut().zip(effects) {
                e.unit_ids = units;
            }
        }
        Ok(())
    }

    /// Resolves the armor class names of hits and effects, and sorts the hits.
    fn resolve_classes(&mut self) -> Result<(), DataError> {
        let invalid = |name: &str, reason: String| DataError::Invalid {
            name: name.to_owned(),
            reason,
        };
        let classes = self.armor_classes.clone();
        let id_of = |name: &str, owner: &str| {
            classes
                .iter()
                .position(|c| c.name == name)
                .and_then(|i| u16::try_from(i).ok())
                .map(ArmorClassId)
                .ok_or_else(|| invalid(owner, format!("unknown armor class {name:?}")))
        };
        let resolve_hits = |hits: &mut Vec<Hit>, owner: &str| -> Result<(), DataError> {
            for h in hits.iter_mut() {
                h.class_id = id_of(&h.class, owner)?;
            }
            hits.sort_by_key(|h| h.class_id);
            if hits.windows(2).any(|w| w[0].class_id == w[1].class_id) {
                return Err(invalid(owner, "lists an armor class twice".to_owned()));
            }
            Ok(())
        };
        let melee = self.armor_class_by_number(MELEE);
        let pierce = self.armor_class_by_number(PIERCE);
        for u in &mut self.unit_types {
            if let Some(a) = &mut u.attack {
                resolve_hits(&mut a.hits, &u.name)?;
                if let Some(hits) = &mut a.secondary {
                    resolve_hits(hits, &u.name)?;
                }
            }
            if let Some(a) = u.gatherer.as_mut().and_then(|g| g.hunt.as_mut()) {
                resolve_hits(&mut a.hits, &u.name)?;
            }
            resolve_hits(&mut u.armor, &u.name)?;
            let lists = |c: Option<ArmorClassId>| {
                c.is_some_and(|c| u.armor.iter().any(|h| h.class_id == c))
            };
            // A relic is carried, not fought: AoK gives it no armour list at all.
            if u.default_armor > 0 && !u.relic && !lists(melee) && !lists(pierce) {
                return Err(invalid(
                    &u.name,
                    "lists neither melee nor pierce armor".to_owned(),
                ));
            }
        }
        let effects = self
            .techs
            .iter_mut()
            .flat_map(|t| t.effects.iter_mut().map(|e| (e, t.name.as_str())))
            .chain(
                self.civs
                    .iter_mut()
                    .flat_map(|c| c.bonuses.iter_mut().map(|e| (e, c.name.as_str()))),
            );
        for (e, owner) in effects {
            let takes_class = matches!(
                e.attribute,
                Attribute::Attack | Attribute::Armor | Attribute::SecondaryAttack
            );
            e.class_id = match (&e.class, takes_class) {
                (Some(name), true) => Some(id_of(name, owner)?),
                (None, false) => None,
                (None, true) => {
                    return Err(invalid(
                        owner,
                        "an attack or armor effect needs a class".to_owned(),
                    ));
                }
                (Some(_), false) => {
                    return Err(invalid(
                        owner,
                        "only attack and armor effects take a class".to_owned(),
                    ));
                }
            };
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), DataError> {
        if self.game_speed <= Fixed::ZERO || self.game_speed > Fixed::from_int(16) {
            return Err(DataError::Invalid {
                name: "game_speed".to_owned(),
                reason: "must be above 0 and at most 16".to_owned(),
            });
        }
        unique_names("terrain", self.terrains.iter().map(|t| t.name.as_str()))?;
        unique_names("unit type", self.unit_types.iter().map(|u| u.name.as_str()))?;
        unique_names("tech", self.techs.iter().map(|t| t.name.as_str()))?;
        unique_names("civ", self.civs.iter().map(|c| c.name.as_str()))?;
        unique_names(
            "armor class",
            self.armor_classes.iter().map(|c| c.name.as_str()),
        )?;
        if !unique(self.armor_classes.iter().map(|c| c.number)) {
            return Err(DataError::Invalid {
                name: "armor_classes".to_owned(),
                reason: "two classes share a number".to_owned(),
            });
        }

        let invalid = |name: &str, reason: &str| DataError::Invalid {
            name: name.to_owned(),
            reason: reason.to_owned(),
        };
        for t in &self.terrains {
            if matches!(t.cost, Some(0 | 255)) {
                return Err(invalid(&t.name, "cost must be 1..=254 or None"));
            }
        }
        for u in &self.unit_types {
            if u.hp == 0 {
                return Err(invalid(&u.name, "hp must be positive"));
            }
            if u.speed.is_some_and(|s| s <= Fixed::ZERO) {
                return Err(invalid(&u.name, "speed must be positive"));
            }
            if u.footprint == Some(0) {
                return Err(invalid(&u.name, "footprint must be at least 1"));
            }
            if u.supply.is_some_and(|s| s.amount == 0) {
                return Err(invalid(&u.name, "supply amount must be positive"));
            }
            if let Some(g) = &u.gatherer {
                if g.capacity == 0 {
                    return Err(invalid(&u.name, "gather capacity must be positive"));
                }
                if g.rates.iter().any(|r| r.rate <= Fixed::ZERO) {
                    return Err(invalid(&u.name, "gather rates must be positive"));
                }
                if !unique(g.rates.iter().map(|r| r.kind)) {
                    return Err(invalid(&u.name, "gather rates repeat a resource kind"));
                }
            }
            if !unique(u.dropsite.iter().copied()) {
                return Err(invalid(&u.name, "dropsite repeats a resource kind"));
            }
            for a in u
                .attack
                .iter()
                .chain(u.gatherer.as_ref().and_then(|g| g.hunt.as_ref()))
            {
                if !a.hits.iter().any(|h| h.amount > 0) {
                    return Err(invalid(&u.name, "attack needs a positive amount"));
                }
                if a.reload <= Fixed::ZERO {
                    return Err(invalid(&u.name, "attack reload must be positive"));
                }
                if a.range < Fixed::ZERO {
                    return Err(invalid(&u.name, "attack range must not be negative"));
                }
                if a.accuracy < Fixed::ZERO || a.accuracy > Fixed::from_int(100) {
                    return Err(invalid(&u.name, "attack accuracy must be 0 to 100"));
                }
                if a.dispersion < Fixed::ZERO || a.launch < Fixed::ZERO {
                    return Err(invalid(
                        &u.name,
                        "attack dispersion and launch must not be negative",
                    ));
                }
                if a.projectile.is_some_and(|p| p.speed <= Fixed::ZERO) {
                    return Err(invalid(&u.name, "projectile speed must be positive"));
                }
            }
            if u.line_of_sight < Fixed::ZERO {
                return Err(invalid(&u.name, "line of sight must not be negative"));
            }
            if u.radius <= Fixed::ZERO {
                return Err(invalid(&u.name, "radius must be positive"));
            }
        }
        if self.civs.is_empty() {
            return Err(invalid("civs", "at least one civilization is needed"));
        }
        for t in &self.techs {
            if t.research_time <= Fixed::ZERO {
                return Err(invalid(&t.name, "research time must be positive"));
            }
            // A tech no building researches must come some other way.
            let given = t.automatic
                || self
                    .unit_types
                    .iter()
                    .any(|u| u.completes.as_deref() == Some(t.name.as_str()))
                || self.civs.iter().any(|c| c.starting_techs.contains(&t.name));
            if t.researched_at.is_empty() && !given {
                return Err(invalid(
                    &t.name,
                    "needs a building to research it, or a building or civilization that gives it",
                ));
            }
        }
        Ok(())
    }

    /// The terrain with this ID.
    pub fn terrain(&self, id: TerrainId) -> &Terrain {
        &self.terrains[usize::from(id.0)]
    }

    /// The unit type with this ID.
    pub fn unit_type(&self, id: UnitTypeId) -> &UnitType {
        &self.unit_types[usize::from(id.0)]
    }

    /// Looks up a terrain by name.
    pub fn terrain_id(&self, name: &str) -> Option<TerrainId> {
        let i = self.terrains.iter().position(|t| t.name == name)?;
        Some(TerrainId(u16::try_from(i).ok()?))
    }

    /// The civilization with this ID.
    pub fn civ(&self, id: CivId) -> &Civ {
        &self.civs[usize::from(id.0)]
    }

    /// The armor class with this ID.
    pub fn armor_class(&self, id: ArmorClassId) -> &ArmorClass {
        &self.armor_classes[usize::from(id.0)]
    }

    /// Looks up an armor class by name.
    pub fn armor_class_id(&self, name: &str) -> Option<ArmorClassId> {
        let i = self.armor_classes.iter().position(|c| c.name == name)?;
        Some(ArmorClassId(u16::try_from(i).ok()?))
    }

    /// Looks up an armor class by DE's class number.
    pub fn armor_class_by_number(&self, number: u16) -> Option<ArmorClassId> {
        let i = self.armor_classes.iter().position(|c| c.number == number)?;
        Some(ArmorClassId(u16::try_from(i).ok()?))
    }

    /// Looks up a civilization by name.
    pub fn civ_id(&self, name: &str) -> Option<CivId> {
        let i = self.civs.iter().position(|c| c.name == name)?;
        Some(CivId(u16::try_from(i).ok()?))
    }

    /// The tech with this ID.
    pub fn tech(&self, id: TechId) -> &Tech {
        &self.techs[usize::from(id.0)]
    }

    /// Looks up a tech by name.
    pub fn tech_id(&self, name: &str) -> Option<TechId> {
        let i = self.techs.iter().position(|t| t.name == name)?;
        Some(TechId(u16::try_from(i).ok()?))
    }

    /// Looks up a unit type by name.
    pub fn unit_type_id(&self, name: &str) -> Option<UnitTypeId> {
        let i = self.unit_types.iter().position(|u| u.name == name)?;
        Some(UnitTypeId(u16::try_from(i).ok()?))
    }

    /// Checksum of everything that affects the simulation (not presentation colours).
    pub fn checksum(&self) -> Checksum {
        let mut h = Hasher::new();
        // Only the other rulesets are hashed, so DE data keeps the checksum it
        // had before rulesets existed (replays record it).
        if self.ruleset != Ruleset::De {
            hash_str(self.ruleset.id(), &mut h);
        }
        // Likewise the speed, which only the newer data has.
        if self.game_speed != Fixed::ONE {
            self.game_speed.hash_state(&mut h);
        }
        (self.armor_classes.len() as u64).hash_state(&mut h);
        for c in &self.armor_classes {
            hash_str(&c.name, &mut h);
            c.number.hash_state(&mut h);
        }
        (self.terrains.len() as u64).hash_state(&mut h);
        for t in &self.terrains {
            hash_str(&t.name, &mut h);
            t.cost.hash_state(&mut h);
            // Only where ships can sail, so other data hashes as before.
            if t.sea.is_some() {
                (0x5EA0u16, t.sea).hash_state(&mut h);
            }
        }
        (self.unit_types.len() as u64).hash_state(&mut h);
        for u in &self.unit_types {
            hash_str(&u.name, &mut h);
            u.hp.hash_state(&mut h);
            u.speed.hash_state(&mut h);
            u.radius.hash_state(&mut h);
            u.footprint.hash_state(&mut h);
            u.supply
                .map(|s| (s.kind.index() as u8, s.amount))
                .hash_state(&mut h);
            match &u.gatherer {
                None => 0u8.hash_state(&mut h),
                Some(g) => {
                    1u8.hash_state(&mut h);
                    g.capacity.hash_state(&mut h);
                    (g.rates.len() as u64).hash_state(&mut h);
                    for r in &g.rates {
                        (r.kind.index() as u8).hash_state(&mut h);
                        r.rate.hash_state(&mut h);
                    }
                    // Nothing is added without hunting, so older data hashes as before.
                    if g.hunt.is_some() || g.hunt_rate.is_some() {
                        match &g.hunt {
                            None => 0u8.hash_state(&mut h),
                            Some(a) => {
                                1u8.hash_state(&mut h);
                                hash_hits(&a.hits, &mut h);
                                a.ranged.hash_state(&mut h);
                                a.range.hash_state(&mut h);
                                a.reload.hash_state(&mut h);
                                a.swing.hash_state(&mut h);
                                a.hash_shot(&mut h);
                            }
                        }
                        g.hunt_rate.hash_state(&mut h);
                    }
                }
            }
            let dropsite: Vec<u8> = u.dropsite.iter().map(|k| k.index() as u8).collect();
            dropsite.hash_state(&mut h);
            u.cost.as_array().hash_state(&mut h);
            match &u.attack {
                None => 0u8.hash_state(&mut h),
                Some(a) => {
                    1u8.hash_state(&mut h);
                    hash_hits(&a.hits, &mut h);
                    a.ranged.hash_state(&mut h);
                    a.range.hash_state(&mut h);
                    a.reload.hash_state(&mut h);
                    if a.swing != Fixed::ZERO {
                        a.swing.hash_state(&mut h);
                    }
                    a.hash_shot(&mut h);
                }
            }
            hash_hits(&u.armor, &mut h);
            u.default_armor.hash_state(&mut h);
            u.bonus_damage_resistance.hash_state(&mut h);
            u.line_of_sight.hash_state(&mut h);
            u.create_time.hash_state(&mut h);
            u.train_button.hash_state(&mut h);
            for t in &u.train_times {
                self.unit_type_id(&t.building)
                    .map(|b| b.0)
                    .hash_state(&mut h);
                t.time.hash_state(&mut h);
            }
            (u.pop_cost, u.pop_space).hash_state(&mut h);
            let ids = |v: &[UnitTypeId]| v.iter().map(|i| i.0).collect::<Vec<u16>>();
            ids(&u.train_ids).hash_state(&mut h);
            ids(&u.build_ids).hash_state(&mut h);
            if let Some(g) = &u.garrison {
                (g.capacity, g.heal).hash_state(&mut h);
                ids(&g.accepts_ids).hash_state(&mut h);
            }
            u.requires_ids
                .iter()
                .map(|t| t.0)
                .collect::<Vec<u16>>()
                .hash_state(&mut h);
            // Nothing is added for the usual unit, so older data hashes as before.
            if let Some(t) = u.completes_id {
                (0xC0E7u16, t.0).hash_state(&mut h);
            }
            if let Some(t) = u.becomes_id {
                (0xBEC0u16, t.0).hash_state(&mut h);
            }
            // Conversion and healing: hashed only where a unit has them, so
            // data without them keeps the checksum it had.
            if u.converter.is_some()
                || u.healer.is_some()
                || u.convert_target != ConvertTarget::Unit
                || u.conversion_resistance != Fixed::ZERO
            {
                if let Some(c) = &u.converter {
                    1u8.hash_state(&mut h);
                    c.min_time.hash_state(&mut h);
                    c.max_time.hash_state(&mut h);
                    c.chance.hash_state(&mut h);
                    c.interval.hash_state(&mut h);
                    c.range.hash_state(&mut h);
                }
                if let Some(c) = &u.healer {
                    2u8.hash_state(&mut h);
                    c.rate.hash_state(&mut h);
                    c.range.hash_state(&mut h);
                }
                3u8.hash_state(&mut h);
                (u.convert_target as u8).hash_state(&mut h);
                u.conversion_resistance.hash_state(&mut h);
            }
            if u.work_rate != Fixed::ONE {
                (0x30E0u16, u.work_rate).hash_state(&mut h);
            }
            if u.blast_defense != 3 {
                (0xB1A6u16, u.blast_defense).hash_state(&mut h);
            }
            if u.repair_rate != Fixed::ONE {
                (0x30E1u16, u.repair_rate).hash_state(&mut h);
            }
            if let Some(f) = u.gatherer.as_ref().and_then(|g| g.farm_rate) {
                (0x30E2u16, f).hash_state(&mut h);
            }
            if let Some(g) = u.gatherer.as_ref().filter(|g| {
                g.hunt_capacity.is_some() || g.herd_rate.is_some() || g.fish_rate.is_some()
            }) {
                (0x30E3u16, (g.hunt_capacity, (g.herd_rate, g.fish_rate))).hash_state(&mut h);
            }
            if let Some(g) = u.gatherer.as_ref().filter(|g| !g.class_rates.is_empty()) {
                0x30E4u16.hash_state(&mut h);
                for (class, rate) in &g.class_rates {
                    (i32::from(*class), *rate).hash_state(&mut h);
                }
            }
            if let Some(c) = u.carcass {
                (0xCA2Cu16, (c.rot, c.herded)).hash_state(&mut h);
            }
            if u.passable || u.built_on {
                (0x0B57u16, (u.passable, u.built_on)).hash_state(&mut h);
            }
            if let Some(c) = u.gatherer.as_ref().and_then(|g| g.farm_capacity) {
                (0x30E4u16, c).hash_state(&mut h);
            }
            if u.class != -1 || !u.tasks.is_empty() {
                (0x7A5Cu16, u.class as u16).hash_state(&mut h);
                u16::from(u.combat_level).hash_state(&mut h);
                (u.target_category as u16).hash_state(&mut h);
                u.search_radius.hash_state(&mut h);
                u.search_wait.hash_state(&mut h);
                u.gather_group.map(u16::from).hash_state(&mut h);
                for t in &u.tasks {
                    (t.kind, t.class as u16).hash_state(&mut h);
                    t.unit
                        .as_deref()
                        .unwrap_or("")
                        .as_bytes()
                        .to_vec()
                        .hash_state(&mut h);
                    (
                        u16::from(t.default) | u16::from(t.combat) << 1 | u16::from(t.group) << 2,
                        u16::from(t.diplomacy) << 1 | u16::from(t.carry_check),
                    )
                        .hash_state(&mut h);
                }
            }
            if u.gate {
                0x6A7Eu16.hash_state(&mut h);
            }
            if u.auto_convert {
                0xA070u16.hash_state(&mut h);
            }
            if u.relic || u.lifts.is_some() || u.deposits.is_some() {
                (0x4E11u16, u.relic).hash_state(&mut h);
                for r in [&u.lifts, &u.deposits].into_iter().flatten() {
                    r.target.as_bytes().to_vec().hash_state(&mut h);
                    r.becomes.as_bytes().to_vec().hash_state(&mut h);
                }
            }
            if u.naval || u.shore {
                (0x5A11u16, u8::from(u.naval) | (u8::from(u.shore) << 1)).hash_state(&mut h);
            }
            if u.market || u.trader.is_some() {
                (0x3A2Eu16, u.market).hash_state(&mut h);
                if let Some(t) = &u.trader {
                    t.between.as_bytes().to_vec().hash_state(&mut h);
                    (t.rate, t.divisor).hash_state(&mut h);
                }
            }
            if u.leaves_id.is_some() || u.lifetime.is_some() {
                (u.leaves_id.map(|t| t.0), u.lifetime).hash_state(&mut h);
            }
            if let Some(a) = u.animal {
                (0xA41Eu16, a as u8).hash_state(&mut h);
                u.carcass_food.hash_state(&mut h);
            }
        }
        (self.civs.len() as u64).hash_state(&mut h);
        for c in &self.civs {
            hash_str(&c.name, &mut h);
            hash_effects(&c.bonuses, &mut h);
            c.disabled_techs
                .iter()
                .map(|t| t.0)
                .collect::<Vec<u16>>()
                .hash_state(&mut h);
            c.disabled_units
                .iter()
                .map(|u| u.0)
                .collect::<Vec<u16>>()
                .hash_state(&mut h);
            // Only when present, so data without them keeps its checksum.
            for (name, value) in &c.resources {
                hash_str(name, &mut h);
                value.hash_state(&mut h);
            }
            if let Some(scout) = &c.starting_scout {
                hash_str(scout, &mut h);
            }
            for t in &c.starting_tech_ids {
                (0x57A7u16, t.0).hash_state(&mut h);
            }
        }
        (self.techs.len() as u64).hash_state(&mut h);
        for t in &self.techs {
            hash_str(&t.name, &mut h);
            t.cost.as_array().hash_state(&mut h);
            t.research_time.hash_state(&mut h);
            t.researched_at_ids
                .iter()
                .map(|u| u.0)
                .collect::<Vec<u16>>()
                .hash_state(&mut h);
            t.requires_ids
                .iter()
                .map(|r| r.0)
                .collect::<Vec<u16>>()
                .hash_state(&mut h);
            hash_effects(&t.effects, &mut h);
            // Only when present, so data without them keeps its checksum.
            for u in &t.upgrades {
                (
                    0xA7C1u16,
                    (
                        u.from_id.map_or(u16::MAX, |i| i.0),
                        u.to_id.map_or(u16::MAX, |i| i.0),
                    ),
                )
                    .hash_state(&mut h);
            }
            // Only when present, so data without them keeps its checksum.
            if t.requires_count.is_some() || t.automatic {
                (
                    0xA7C0u16,
                    u16::from(t.requires_count.unwrap_or(0)) | u16::from(t.automatic) << 8,
                )
                    .hash_state(&mut h);
            }
        }
        h.finish()
    }
}

fn hash_hits(hits: &[Hit], h: &mut Hasher) {
    (hits.len() as u64).hash_state(h);
    for hit in hits {
        hit.class_id.hash_state(h);
        hit.amount.hash_state(h);
    }
}

fn hash_effects(effects: &[Effect], h: &mut Hasher) {
    (effects.len() as u64).hash_state(h);
    for e in effects {
        e.unit_ids
            .iter()
            .map(|u| u.0)
            .collect::<Vec<u16>>()
            .hash_state(h);
        let (attribute, kind) = match e.attribute {
            Attribute::Hp => (0u8, 0u8),
            Attribute::Speed => (1, 0),
            Attribute::Attack => (2, 0),
            Attribute::Range => (3, 0),
            Attribute::Armor => (4, 0),
            Attribute::BonusDamageResistance => (5, 0),
            Attribute::LineOfSight => (6, 0),
            Attribute::Capacity => (7, 0),
            Attribute::GatherRate(k) => (8, k.index() as u8),
            Attribute::ReloadTime => (9, 0),
            Attribute::TrainTime => (10, 0),
            Attribute::Cost(None) => (11, 0),
            Attribute::Cost(Some(k)) => (12, k.index() as u8),
            Attribute::MinRange => (13, 0),
            Attribute::SmartProjectile => (14, 0),
            Attribute::SupplyAmount => (15, 0),
            Attribute::WorkRate => (16, 0),
            Attribute::FarmRate => (18, 0),
            Attribute::SearchRadius => (20, 0),
            Attribute::HuntRate => (19, 0),
            Attribute::HerdRate => (21, 0),
            Attribute::AllGatherRates => (17, 0),
            Attribute::FarmCapacity => (21, 0),
            Attribute::SecondaryAttack => (22, 0),
            Attribute::PopSpace => (23, 0),
            Attribute::GarrisonCapacity => (24, 0),
            Attribute::MaxVolley => (25, 0),
        };
        (attribute, kind).hash_state(h);
        e.class_id.map(|c| c.0).hash_state(h);
        (e.op as u8).hash_state(h);
        e.value.hash_state(h);
    }
}

fn unique_names<'a>(
    kind: &'static str,
    names: impl Iterator<Item = &'a str>,
) -> Result<(), DataError> {
    let mut seen = std::collections::BTreeSet::new();
    let mut count = 0usize;
    for name in names {
        if !seen.insert(name) {
            return Err(DataError::Duplicate {
                kind,
                name: name.to_owned(),
            });
        }
        count += 1;
    }
    if count > usize::from(u16::MAX) + 1 {
        return Err(DataError::Invalid {
            name: kind.to_owned(),
            reason: format!("{count} entries exceed the ID range"),
        });
    }
    Ok(())
}

fn unique<T: Ord>(items: impl Iterator<Item = T>) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    items.into_iter().all(|i| seen.insert(i))
}

fn hash_str(s: &str, h: &mut Hasher) {
    (s.len() as u64).hash_state(h);
    h.write_bytes(s.as_bytes());
}

impl StateHash for TerrainId {
    fn hash_state(&self, h: &mut Hasher) {
        self.0.hash_state(h);
    }
}

impl StateHash for ArmorClassId {
    fn hash_state(&self, h: &mut Hasher) {
        self.0.hash_state(h);
    }
}

impl StateHash for UnitTypeId {
    fn hash_state(&self, h: &mut Hasher) {
        self.0.hash_state(h);
    }
}

/// The number of the converted data's format. The converter writes it to
/// `format.txt` next to `data.ron`, and the game refuses data with another
/// number. Raise it whenever a change makes old converted data wrong, even if
/// it still parses.
pub const DATA_FORMAT: u32 = 64;

/// The text of `format.txt` for the current format.
pub fn format_text() -> String {
    format!("{DATA_FORMAT}\n")
}

/// The format number in the text of a `format.txt`, `None` if it is not one.
pub fn parse_format(text: &str) -> Option<u32> {
    text.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{DATA_FORMAT, Ruleset, format_text, parse_format};

    #[test]
    fn the_format_number_survives_its_file() {
        assert_eq!(parse_format(&format_text()), Some(DATA_FORMAT));
        assert_eq!(parse_format(" 7 \n"), Some(7));
        assert_eq!(parse_format("seven"), None);
        assert_eq!(parse_format(""), None);
        assert_eq!(parse_format("-1"), None);
    }

    use super::{CivId, DataError, GameData, ResourceKind, Supply, TerrainId, UnitTypeId};
    use oar_core::Fixed;

    const SANDBOX: &str = include_str!("../../../assets/sandbox.ron");

    fn sandbox() -> GameData {
        GameData::from_ron(SANDBOX).unwrap()
    }

    fn t<'a>(data: &'a GameData, name: &str) -> &'a super::UnitType {
        data.unit_type(data.unit_type_id(name).unwrap())
    }

    #[test]
    fn sandbox_loads_and_resolves_names() {
        let data = sandbox();
        assert_eq!(data.terrain_id("forest"), Some(TerrainId(2)));
        assert_eq!(data.terrain(TerrainId(2)).cost, None);
        let villager = data.unit_type_id("villager").unwrap();
        assert_eq!(villager, UnitTypeId(0));
        assert_eq!(data.unit_type(villager).speed.unwrap().raw(), 52428);
        assert_eq!(data.unit_type_id("dragon"), None);
    }

    #[test]
    fn duplicate_name_is_rejected() {
        let text = SANDBOX.replace("\"dirt\"", "\"grass\"");
        assert_eq!(
            GameData::from_ron(&text),
            Err(DataError::Duplicate {
                kind: "terrain",
                name: "grass".into()
            })
        );
        let text = SANDBOX.replace("\"scout\"", "\"militia\"");
        assert_eq!(
            GameData::from_ron(&text),
            Err(DataError::Duplicate {
                kind: "unit type",
                name: "militia".into()
            })
        );
    }

    #[test]
    fn out_of_range_values_are_rejected() {
        for (from, to, name) in [
            ("cost: Some(3)", "cost: Some(0)", "shallows"),
            ("cost: Some(3)", "cost: Some(255)", "shallows"),
            ("speed: 1.2", "speed: 0", "scout"),
            ("radius: 0.3", "radius: -0.3", "scout"),
            ("hp: 45", "hp: 0", "scout"),
        ] {
            let text = SANDBOX.replace(from, to);
            assert!(
                matches!(GameData::from_ron(&text), Err(DataError::Invalid { name: n, .. }) if n == name),
                "{to}"
            );
        }
    }

    #[test]
    fn unit_type_parts_load() {
        let data = sandbox();
        let tree = data.unit_type(data.unit_type_id("tree").unwrap());
        assert_eq!(tree.speed, None);
        assert_eq!(tree.footprint, Some(1));
        assert_eq!(
            tree.supply,
            Some(Supply {
                kind: ResourceKind::Wood,
                amount: 100
            })
        );
        let villager = data.unit_type(data.unit_type_id("villager").unwrap());
        let gatherer = villager.gatherer.as_ref().unwrap();
        assert_eq!(gatherer.capacity, 10);
        assert_eq!(
            gatherer.rate(ResourceKind::Wood),
            Some(Fixed::from_raw(25559))
        );
        let tc = data.unit_type(data.unit_type_id("town_center").unwrap());
        assert_eq!(tc.dropsite, ResourceKind::ALL.to_vec());
        assert!(
            data.unit_type(data.unit_type_id("militia").unwrap())
                .gatherer
                .is_none()
        );
    }

    #[test]
    fn invalid_parts_are_rejected() {
        for (from, to, name) in [
            (
                "(kind: Stone, rate: 0.36)",
                "(kind: Wood, rate: 0.36)",
                "villager",
            ),
            (
                "(kind: Stone, rate: 0.36)",
                "(kind: Stone, rate: 0)",
                "villager",
            ),
            ("capacity: 10", "capacity: 0", "villager"),
            (
                "footprint: 1, supply: (kind: Wood",
                "footprint: 0, supply: (kind: Wood",
                "tree",
            ),
            ("amount: 100", "amount: 0", "tree"),
            (
                "dropsite: [Food, Wood",
                "dropsite: [Food, Food",
                "town_center",
            ),
        ] {
            let text = SANDBOX.replace(from, to);
            assert_ne!(text, SANDBOX, "{from}");
            assert!(
                matches!(GameData::from_ron(&text), Err(DataError::Invalid { name: n, .. }) if n == name),
                "{to}: {:?}",
                GameData::from_ron(&text)
            );
        }
    }

    #[test]
    fn the_game_speed_defaults_to_one_is_checked_and_is_in_the_checksum() {
        let base = sandbox();
        assert_eq!(base.game_speed, Fixed::ONE, "data without one runs at 1");
        let mut fast = base.clone();
        fast.game_speed = Fixed::from_ratio(3, 2);
        assert_ne!(fast.checksum(), base.checksum());
        let text = ron::ser::to_string(&fast).unwrap();
        assert_eq!(
            GameData::from_ron(&text).unwrap().game_speed,
            Fixed::from_ratio(3, 2)
        );
        for bad in [Fixed::ZERO, Fixed::from_int(-1), Fixed::from_int(17)] {
            let mut data = base.clone();
            data.game_speed = bad;
            let text = ron::ser::to_string(&data).unwrap();
            assert!(GameData::from_ron(&text).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn data_without_a_ruleset_is_de_and_the_ruleset_is_in_the_checksum() {
        let base = sandbox();
        assert_eq!(base.ruleset, Ruleset::De, "data from before rulesets");
        let mut aok = base.clone();
        aok.ruleset = Ruleset::Aok;
        assert_ne!(aok.checksum(), base.checksum());
        let text = ron::ser::to_string(&aok).unwrap();
        assert_eq!(GameData::from_ron(&text).unwrap().ruleset, Ruleset::Aok);
    }

    #[test]
    fn checksum_covers_supply() {
        let base = sandbox();
        let mut more = base.clone();
        more.unit_types[3].supply.as_mut().unwrap().amount += 1;
        assert_ne!(more.checksum(), base.checksum());
    }

    #[test]
    fn build_and_train_lists_resolve_to_ids() {
        let data = sandbox();
        let id = |n: &str| data.unit_type_id(n).unwrap();
        let villager = data.unit_type(id("villager"));
        assert_eq!(
            villager.build_ids,
            vec![
                id("house"),
                id("barracks"),
                id("town_center"),
                id("archery_range"),
                id("blacksmith")
            ]
        );
        assert_eq!(villager.cost.as_array(), [50, 0, 0, 0]);
        assert_eq!(villager.pop_cost, 1);
        let tc = data.unit_type(id("town_center"));
        assert_eq!(tc.train_ids, vec![id("villager")]);
        assert_eq!(tc.pop_space, 5);
        assert_eq!(tc.create_time, Some(Fixed::from_int(150)));
        assert!(data.unit_type(id("tree")).train_ids.is_empty());
    }

    #[test]
    fn invalid_build_and_train_lists_are_rejected() {
        for (from, to, name) in [
            (
                "trains: [\"militia\", \"spearman\"]",
                "trains: [\"dragon\"]",
                "barracks",
            ),
            ("builds: [\"house\"", "builds: [\"tree\"", "villager"),
            (
                "cost: (food: 60, gold: 20), create_time: 21,",
                "cost: (food: 60, gold: 20),",
                "barracks",
            ),
            ("radius: 1.0, footprint: 2,", "radius: 1.0,", "villager"),
        ] {
            let text = SANDBOX.replace(from, to);
            assert_ne!(text, SANDBOX, "{from}");
            assert!(
                matches!(GameData::from_ron(&text), Err(DataError::Invalid { name: n, .. }) if n == name),
                "{to}: {:?}",
                GameData::from_ron(&text)
            );
        }
    }

    #[test]
    fn a_train_time_holds_at_its_own_building_only() {
        let at = |building: &str, time: &str| {
            let text = SANDBOX.replace(
                "cost: (food: 60, gold: 20), create_time: 21,",
                &format!(
                    "cost: (food: 60, gold: 20), create_time: 21, train_times: [(building: {building:?}, time: {time})],"
                ),
            );
            assert_ne!(text, SANDBOX, "the militia line is as expected");
            GameData::from_ron(&text)
        };
        let data = at("barracks", "30.0").unwrap();
        let militia = data.unit_type(data.unit_type_id("militia").unwrap());
        assert_eq!(
            militia.create_time_at("barracks"),
            Some(Fixed::from_int(30))
        );
        assert_eq!(militia.create_time_at("castle"), Some(Fixed::from_int(21)));
        assert!(
            matches!(at("town_center", "30.0"), Err(DataError::Invalid { name, .. }) if name == "militia"),
            "a building that does not train it"
        );
        assert!(
            matches!(at("barracks", "0.0"), Err(DataError::Invalid { name, .. }) if name == "militia"),
            "a time that is not positive"
        );
    }

    #[test]
    fn a_civ_carries_its_resource_slots_and_a_known_starting_scout() {
        let with = |extra: &str| {
            let text = SANDBOX.replace(
                "(name: \"generic\"),",
                &format!("(name: \"generic\", {extra}),"),
            );
            assert_ne!(text, SANDBOX, "the generic civ line is as expected");
            GameData::from_ron(&text)
        };
        let data = with("resources: {\"trade_vig_rate\": 0.5}, starting_scout: \"scout\"").unwrap();
        let generic = &data.civs[0];
        assert_eq!(
            generic.resource("trade_vig_rate"),
            Some(Fixed::from_ratio(1, 2))
        );
        assert_eq!(generic.resource("tribute_inefficiency"), None);
        assert_eq!(generic.starting_scout.as_deref(), Some("scout"));
        assert_ne!(
            data.checksum(),
            sandbox().checksum(),
            "the slots are part of the data"
        );
        assert!(
            matches!(with("starting_scout: \"dragon\""), Err(DataError::Invalid { name, .. }) if name == "generic"),
            "an unknown starting scout"
        );
    }

    /// The sandbox with a garrison for its town centre, as DE's data would give.
    fn with_garrison(accepts: &str) -> String {
        let text = SANDBOX.replace(
            "cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8,",
            &format!("cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8, garrison: (capacity: 5, accepts: [{accepts}]),"),
        );
        assert_ne!(text, SANDBOX, "the town centre line is as expected");
        text
    }

    #[test]
    fn a_garrison_resolves_its_names_and_is_checked() {
        let data =
            GameData::from_ron(&with_garrison("\"villager\", \"militia\", \"archer\"")).unwrap();
        let id = |n: &str| data.unit_type_id(n).unwrap();
        let tc = data.unit_type(id("town_center"));
        let garrison = tc
            .garrison
            .as_ref()
            .expect("the sandbox town centre holds units");
        assert_eq!(garrison.capacity, 5);
        assert!(garrison.takes(id("villager")) && garrison.takes(id("militia")));
        assert!(!garrison.takes(id("town_center")), "not a building");
        assert!(data.unit_type(id("villager")).garrison.is_none());
        // An unknown name is an error, like in the other lists.
        assert_eq!(invalid_name(&with_garrison("\"dragon\"")), "town_center");
    }

    #[test]
    fn checksum_covers_the_garrison() {
        let base = GameData::from_ron(&with_garrison("\"villager\", \"militia\"")).unwrap();
        let tc = base.unit_type_id("town_center").unwrap().0 as usize;
        let mut roomier = base.clone();
        roomier.unit_types[tc].garrison.as_mut().unwrap().capacity += 1;
        assert_ne!(roomier.checksum(), base.checksum());
        let mut narrower = base.clone();
        narrower.unit_types[tc]
            .garrison
            .as_mut()
            .unwrap()
            .accepts_ids
            .pop();
        assert_ne!(narrower.checksum(), base.checksum());
    }

    #[test]
    fn checksum_covers_costs_and_lists() {
        let base = sandbox();
        let mut dearer = base.clone();
        dearer.unit_types[0].cost.food += 1;
        assert_ne!(dearer.checksum(), base.checksum());
        let mut fewer = base.clone();
        fewer.unit_types[0].build_ids.pop();
        assert_ne!(fewer.checksum(), base.checksum());
    }

    #[test]
    fn combat_values_load() {
        let data = sandbox();
        let t = |n: &str| data.unit_type(data.unit_type_id(n).unwrap());
        let class = |n: &str| data.armor_class_id(n).unwrap();
        let archer = t("archer").attack.as_ref().unwrap();
        assert_eq!(
            (archer.amount(class("pierce")), archer.ranged, archer.range),
            (Some(4), true, Fixed::from_int(4))
        );
        assert_eq!(archer.reload, Fixed::from_int(2));
        assert_eq!(t("archer").line_of_sight, Fixed::from_int(6));
        assert_eq!(t("militia").armor_against(class("pierce")), 1);
        assert_eq!(t("militia").armor_against(class("melee")), 0);
        assert_eq!(t("town_center").armor_against(class("melee")), 3);
        assert_eq!(t("town_center").armor_against(class("pierce")), 5);
        assert!(t("tree").attack.is_none());
        let range = data.unit_type_id("archery_range").unwrap();
        assert!(t("villager").build_ids.contains(&range));
        assert_eq!(
            t("archery_range").train_ids,
            vec![data.unit_type_id("archer").unwrap()]
        );
    }

    #[test]
    fn armor_classes_resolve_and_sort() {
        let data = sandbox();
        let spear = t(&data, "spearman");
        let cavalry = data.armor_class_id("cavalry").unwrap();
        assert_eq!(data.armor_class(cavalry).number, 8);
        assert_eq!(data.armor_class_by_number(8), Some(cavalry));
        let hits = &spear.attack.as_ref().unwrap().hits;
        assert!(
            hits.windows(2).all(|w| w[0].class_id < w[1].class_id),
            "sorted by class"
        );
        assert_eq!(spear.attack.as_ref().unwrap().amount(cavalry), Some(15));
        assert_eq!(
            spear.armor_against(cavalry),
            10000,
            "unlisted class uses the default"
        );
    }

    fn invalid_name(text: &str) -> String {
        match GameData::from_ron(text) {
            Err(DataError::Invalid { name, .. }) => name,
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    /// The sandbox with a stump that lasts `lifetime` seconds, left by trees.
    fn with_stump(lifetime: &str, leaves: &str) -> String {
        let text = SANDBOX.replacen(
            "    ],\n    techs: [",
            &format!(
                "        (name: \"stump\", default_armor: 0, hp: 1, radius: 0.1, lifetime: {lifetime}),\n    ],\n    techs: ["
            ),
            1,
        );
        let tree = "name: \"tree\", default_armor: 0, hp: 20, radius: 0.5, footprint: 1,";
        assert!(text.contains(tree));
        text.replace(tree, &format!("{tree} leaves: \"{leaves}\","))
    }

    #[test]
    fn what_a_unit_leaves_resolves_and_is_checked() {
        let data = GameData::from_ron(&with_stump("180", "stump")).unwrap();
        let stump = data.unit_type_id("stump").unwrap();
        let tree = data.unit_type(data.unit_type_id("tree").unwrap());
        assert_eq!(tree.leaves_id, Some(stump));
        assert_eq!(data.unit_type(stump).lifetime, Some(Fixed::from_int(180)));
        assert_eq!(invalid_name(&with_stump("180", "dragon")), "tree");
        assert_eq!(invalid_name(&with_stump("0", "stump")), "stump");
        let plain = GameData::from_ron(SANDBOX).unwrap();
        assert_ne!(data.checksum(), plain.checksum(), "covered by the checksum");
        let mut longer = data.clone();
        let i = usize::from(stump.0);
        longer.unit_types[i].lifetime = Some(Fixed::from_int(181));
        assert_ne!(data.checksum(), longer.checksum());
    }

    #[test]
    fn unknown_or_missing_classes_are_errors() {
        let replaced = |from: &str, to: &str| {
            let text = SANDBOX.replace(from, to);
            assert_ne!(text, SANDBOX, "{from}");
            text
        };
        let hit =
            "attack: (hits: [(class: \"pierce\", amount: 4), (class: \"spearman\", amount: 3)]";
        assert_eq!(
            invalid_name(&replaced(
                hit,
                "attack: (hits: [(class: \"dragon\", amount: 4)]"
            )),
            "archer"
        );
        assert_eq!(
            invalid_name(&replaced(
                hit,
                "attack: (hits: [(class: \"pierce\", amount: 0)]"
            )),
            "archer"
        );
        assert_eq!(
            invalid_name(&replaced(
                hit,
                "attack: (hits: [(class: \"pierce\", amount: 4), (class: \"pierce\", amount: 3)]"
            )),
            "archer"
        );
        assert_eq!(
            invalid_name(&replaced(
                "attribute: Attack, class: \"melee\"",
                "attribute: Attack"
            )),
            "forging"
        );
        assert_eq!(
            invalid_name(&replaced(
                "attribute: Hp, op: Add, value: 15",
                "attribute: Hp, class: \"melee\", op: Add, value: 15"
            )),
            "loom"
        );
        let barracks_armor = "trains: [\"militia\", \"spearman\"],\n            armor: [(class: \"melee\", amount: 0), (class: \"pierce\", amount: 7), (class: \"building\", amount: 0)]";
        assert_eq!(
            invalid_name(&replaced(
                barracks_armor,
                "trains: [\"militia\", \"spearman\"],\n            armor: []"
            )),
            "barracks",
            "lists neither melee nor pierce armor"
        );
        // A relic needs no listed armor, as in AoK's data (its default armor is 232).
        let relic = replaced(
            "(name: \"tree\", default_armor: 0, hp: 20",
            "(name: \"tree\", default_armor: 232, relic: true, hp: 20",
        );
        assert!(GameData::from_ron(&relic).is_ok());
        // Ruling R1: a unit without default armor needs no listed armor.
        let none = replaced(
            "(name: \"tree\", default_armor: 0, hp: 20",
            "(name: \"tree\", default_armor: 0, armor: [], hp: 20",
        );
        assert!(GameData::from_ron(&none).is_ok());
    }

    #[test]
    fn invalid_attacks_are_rejected() {
        let hits = "hits: [(class: \"pierce\", amount: 4), (class: \"spearman\", amount: 3)], ranged: true, range: 4, reload: 2";
        for to in [
            "hits: [(class: \"pierce\", amount: 4)], range: 4, reload: 0",
            "hits: [(class: \"pierce\", amount: 4)], range: -1, reload: 2",
        ] {
            let text = SANDBOX.replace(hits, to);
            assert_ne!(text, SANDBOX);
            assert_eq!(invalid_name(&text), "archer", "{to}");
        }
    }

    /// The sandbox with the archer's attack extended by `extra`.
    fn with_shot(extra: &str) -> String {
        let from = "ranged: true, range: 4, reload: 2";
        let text = SANDBOX.replace(from, &format!("{from}, {extra}"));
        assert_ne!(text, SANDBOX);
        text
    }

    const SHOT: &str =
        "accuracy: 80, dispersion: 0.33, launch: 0.75, projectile: (speed: 7, arc: -0.06)";

    #[test]
    fn a_shot_loads_with_its_accuracy_and_projectile() {
        let data = GameData::from_ron(&with_shot(SHOT)).unwrap();
        let archer = data.unit_type(data.unit_type_id("archer").unwrap());
        let a = archer.attack.as_ref().unwrap();
        assert_eq!(a.accuracy, Fixed::from_int(80));
        assert!(a.dispersion > Fixed::ZERO && a.launch > Fixed::ZERO);
        assert_eq!(a.projectile.unwrap().speed, Fixed::from_int(7));
        // Without them an attack is as before: sure, instant.
        let plain = sandbox();
        let a = plain
            .unit_type(plain.unit_type_id("archer").unwrap())
            .attack
            .as_ref()
            .unwrap();
        assert_eq!(a.accuracy, Fixed::from_int(100));
        assert!(a.projectile.is_none() && a.launch == Fixed::ZERO);
    }

    #[test]
    fn a_bad_shot_is_rejected() {
        for extra in [
            "accuracy: 101",
            "accuracy: -1",
            "dispersion: -0.1",
            "launch: -1",
            "projectile: (speed: 0)",
            "projectile: (speed: -3)",
        ] {
            assert_eq!(invalid_name(&with_shot(extra)), "archer", "{extra}");
        }
    }

    #[test]
    fn the_checksum_covers_the_shot_only_when_there_is_one() {
        let plain = sandbox();
        let shot = GameData::from_ron(&with_shot(SHOT)).unwrap();
        assert_ne!(plain.checksum(), shot.checksum());
        let mut surer = shot.clone();
        let i = surer.unit_type_id("archer").unwrap().0 as usize;
        surer.unit_types[i].attack.as_mut().unwrap().accuracy = Fixed::from_int(81);
        assert_ne!(surer.checksum(), shot.checksum());
        // An attack without a projectile ignores accuracy: it hits at once.
        let mut loose = plain.clone();
        loose.unit_types[i].attack.as_mut().unwrap().accuracy = Fixed::from_int(10);
        assert_eq!(loose.checksum(), plain.checksum());
    }

    #[test]
    fn checksum_covers_combat() {
        let base = sandbox();
        let mut stronger = base.clone();
        stronger.unit_types[1].attack.as_mut().unwrap().hits[0].amount += 1;
        assert_ne!(stronger.checksum(), base.checksum());
        let mut armored = base.clone();
        armored.unit_types[1].armor[0].amount += 1;
        assert_ne!(armored.checksum(), base.checksum());
        let mut sighted = base.clone();
        sighted.unit_types[1].line_of_sight = Fixed::from_int(9);
        assert_ne!(sighted.checksum(), base.checksum());
    }

    #[test]
    fn checksum_covers_classes() {
        let base = sandbox();
        let mut changed = base.clone();
        changed.unit_types[10].attack.as_mut().unwrap().hits[1].amount += 1;
        assert_ne!(changed.checksum(), base.checksum());
        let mut changed = base.clone();
        changed.unit_types[1].default_armor -= 1;
        assert_ne!(changed.checksum(), base.checksum());
        let mut changed = base.clone();
        changed.unit_types[1].bonus_damage_resistance = Fixed::from_ratio(1, 4);
        assert_ne!(changed.checksum(), base.checksum());
        let mut changed = base.clone();
        changed.armor_classes[3].number += 1;
        assert_ne!(changed.checksum(), base.checksum());
        let mut changed = base.clone();
        changed.unit_types[10].attack.as_mut().unwrap().ranged = false;
        assert_ne!(changed.checksum(), base.checksum());
    }

    #[test]
    fn invalid_techs_are_rejected() {
        for (from, to, name) in [
            (
                "requires: [\"feudal_age\"],\n            effects: [\n                (units: [\"villager\"], attribute: Speed",
                "requires: [\"bronze_age\"],\n            effects: [\n                (units: [\"villager\"], attribute: Speed",
                "wheelbarrow",
            ),
            (
                "research_time: 25, researched_at: [\"town_center\"],\n            effects",
                "research_time: 0, researched_at: [\"town_center\"],\n            effects",
                "loom",
            ),
            (
                "(name: \"feudal_age\", cost: (food: 500), research_time: 130, researched_at: [\"town_center\"])",
                "(name: \"feudal_age\", cost: (food: 500), research_time: 130, researched_at: [\"town_center\"], requires: [\"feudal_age\"])",
                "feudal_age",
            ),
            (
                "researched_at: [\"blacksmith\"],\n            requires: [\"feudal_age\"],\n            effects: [(units: [\"militia\", \"scout\"]",
                "researched_at: [\"smithy\"],\n            requires: [\"feudal_age\"],\n            effects: [(units: [\"militia\", \"scout\"]",
                "forging",
            ),
            (
                "trains: [\"archer\"], armor: [(class: \"melee\", amount: 0), (class: \"pierce\", amount: 7), (class: \"building\", amount: 0)], requires: [\"feudal_age\"]",
                "trains: [\"archer\"], armor: [(class: \"melee\", amount: 0), (class: \"pierce\", amount: 7), (class: \"building\", amount: 0)], requires: [\"iron_age\"]",
                "archery_range",
            ),
        ] {
            let text = SANDBOX.replace(from, to);
            assert_ne!(text, SANDBOX, "{from}");
            assert!(
                matches!(GameData::from_ron(&text), Err(DataError::Invalid { name: n, .. }) if n == name),
                "{to}: {:?}",
                GameData::from_ron(&text)
            );
        }
    }

    #[test]
    fn checksum_covers_techs() {
        let base = sandbox();
        let mut dearer = base.clone();
        dearer.techs[0].cost.gold += 1;
        assert_ne!(dearer.checksum(), base.checksum());
        let mut stronger = base.clone();
        stronger.techs[0].effects[0].value = Fixed::from_int(16);
        assert_ne!(stronger.checksum(), base.checksum());
        let mut free = base.clone();
        free.unit_types[11].requires_ids.clear();
        assert_ne!(free.checksum(), base.checksum());
    }

    #[test]
    fn civs_resolve() {
        let data = sandbox();
        let franks = data.civ(data.civ_id("franks").unwrap());
        assert_eq!(
            franks.disabled_techs,
            vec![data.tech_id("fletching").unwrap()]
        );
        assert!(franks.disabled_units.is_empty());
        let britons = data.civ(data.civ_id("britons").unwrap());
        assert_eq!(
            britons.bonuses[0].unit_ids,
            vec![data.unit_type_id("archer").unwrap()]
        );
        assert_eq!(data.civ_id("generic"), Some(CivId(0)));
    }

    #[test]
    fn invalid_civs_are_rejected() {
        for (from, to, name) in [
            (
                "disabled: [\"fletching\"]",
                "disabled: [\"gunpowder\"]",
                "franks",
            ),
            (
                "bonuses: [(units: [\"archer\"]",
                "bonuses: [(units: [\"longbowman\"]",
                "britons",
            ),
        ] {
            let text = SANDBOX.replace(from, to);
            assert_ne!(text, SANDBOX, "{from}");
            assert!(
                matches!(GameData::from_ron(&text), Err(DataError::Invalid { name: n, .. }) if n == name),
                "{to}: {:?}",
                GameData::from_ron(&text)
            );
        }
        let start = SANDBOX.find("    civs: [").unwrap();
        let none = format!("{}    civs: [],\n)\n", &SANDBOX[..start]);
        assert!(
            matches!(GameData::from_ron(&none), Err(DataError::Invalid { .. })),
            "{:?}",
            GameData::from_ron(&none)
        );
    }

    #[test]
    fn checksum_covers_civs() {
        let base = sandbox();
        let mut changed = base.clone();
        changed.civs[2].disabled_techs.clear();
        assert_ne!(changed.checksum(), base.checksum());
        let mut stronger = base.clone();
        stronger.civs[1].bonuses[0].value = Fixed::from_int(2);
        assert_ne!(stronger.checksum(), base.checksum());
    }

    #[test]
    fn resource_kind_indices() {
        let indices: Vec<usize> = ResourceKind::ALL.iter().map(|k| k.index()).collect();
        assert_eq!(indices, vec![0, 1, 2, 3]);
    }

    #[test]
    fn malformed_text_is_a_parse_error() {
        assert!(matches!(
            GameData::from_ron("(terrains: ["),
            Err(DataError::Parse(_))
        ));
    }

    #[test]
    fn checksum_ignores_colours_but_not_rules() {
        let base = sandbox();
        let mut recoloured = base.clone();
        recoloured.terrains[0].color = [0, 0, 0];
        assert_eq!(recoloured.checksum(), base.checksum());
        let mut faster = base.clone();
        faster.unit_types[0].speed = Some(Fixed::ONE);
        assert_ne!(faster.checksum(), base.checksum());
    }
}
