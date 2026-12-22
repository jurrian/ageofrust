//! Technologies: researched once per player, they change that player's unit types.

use oar_core::Fixed;
use serde::{Deserialize, Serialize};

use crate::{ArmorClassId, Cost, ResourceKind, UnitType, UnitTypeId};

/// Index of a technology in [`crate::GameData::techs`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct TechId(pub u16);

/// A technology (ages included).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Tech {
    /// Unique name, used by other data to refer to it.
    pub name: String,
    /// Price, paid when queued.
    #[serde(default)]
    pub cost: Cost,
    /// Seconds to research.
    pub research_time: Fixed,
    /// Names of the building types that research it.
    pub researched_at: Vec<String>,
    /// Names of the techs researched before it.
    #[serde(default)]
    pub requires: Vec<String>,
    /// How many of [`Tech::requires`] are needed; all of them when absent.
    /// DE's ages need, for example, any two of a list of building techs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_count: Option<u8>,
    /// A tech that is not researched anywhere: the player has it as soon as
    /// its requirements are met. DE uses these as steps in the requirements
    /// of the ages ("any two of these buildings are built").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub automatic: bool,
    /// Its button's place in the research building's panel (the data's
    /// button number): the buttons are in this order.
    #[serde(default)]
    pub research_button: u8,
    /// What it changes once researched.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// What it changes in the player's slots once researched.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slot_effects: Vec<SlotEffect>,
    /// The unit types it turns into others once researched (militia into
    /// men-at-arms): the units in play change, and buildings make the new type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upgrades: Vec<Upgrade>,
    /// Some of its effects in the original game are not carried out by this
    /// one yet; the interface says so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unimplemented: bool,
    /// [`Tech::researched_at`] resolved on load.
    #[serde(skip)]
    pub researched_at_ids: Vec<UnitTypeId>,
    /// [`Tech::requires`] resolved on load.
    #[serde(skip)]
    pub requires_ids: Vec<TechId>,
}

/// A change to an attribute of some unit types.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Effect {
    /// Names of the unit types changed.
    pub units: Vec<String>,
    /// What is changed.
    pub attribute: Attribute,
    /// How `value` combines with the current value.
    pub op: Op,
    /// The operand.
    pub value: Fixed,
    /// Name of the armor class changed; required for [`Attribute::Attack`],
    /// [`Attribute::SecondaryAttack`] and [`Attribute::Armor`], forbidden for
    /// the others.
    #[serde(default)]
    pub class: Option<String>,
    /// [`Effect::units`] resolved on load.
    #[serde(skip)]
    pub unit_ids: Vec<UnitTypeId>,
    /// [`Effect::class`] resolved on load.
    #[serde(skip)]
    pub class_id: Option<ArmorClassId>,
}

/// One unit type becoming another for a player (The Age of Kings' effect type 3).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Upgrade {
    /// Name of the unit type that is replaced.
    pub from: String,
    /// Name of the unit type it becomes.
    pub to: String,
    /// [`Upgrade::from`] resolved on load.
    #[serde(skip)]
    pub from_id: Option<UnitTypeId>,
    /// [`Upgrade::to`] resolved on load.
    #[serde(skip)]
    pub to_id: Option<UnitTypeId>,
}

/// A change to one of the player's slots (see [`crate::slot`]).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct SlotEffect {
    /// The slot's number.
    pub slot: u16,
    /// How `value` combines with the slot.
    pub op: Op,
    /// The operand.
    pub value: Fixed,
}

impl SlotEffect {
    /// The slot's value after the change.
    pub fn apply(&self, current: Fixed) -> Fixed {
        self.op.on(current, self.value)
    }
}

/// A unit type attribute that effects can change.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Attribute {
    /// Maximum hit points.
    Hp,
    /// Movement speed.
    Speed,
    /// Attack damage of one armor class ([`Effect::class`]).
    Attack,
    /// Attack range.
    Range,
    /// How fast a building produces and a builder works (see `UnitType::work_rate`).
    WorkRate,
    /// Food a farmer gets from a farm.
    FarmRate,
    /// How far the unit looks for work or an enemy by itself.
    SearchRadius,
    /// Food a hunter gets from a carcass.
    HuntRate,
    /// Food a shepherd gets from the carcass of livestock.
    HerdRate,
    /// Every gather rate of the unit, such as a fishing ship's.
    AllGatherRates,
    /// What a new supplier holds (farm food: Horse Collar, Heavy Plow).
    SupplyAmount,
    /// Minimum attack range (Murder Holes lowers it).
    MinRange,
    /// Whether shots are aimed ahead of moving targets; 1 turns it on (Ballistics).
    SmartProjectile,
    /// Armor against one armor class ([`Effect::class`]).
    Armor,
    /// Share of the damage above the first hit that is resisted.
    BonusDamageResistance,
    /// Line of sight.
    LineOfSight,
    /// Gatherer capacity.
    Capacity,
    /// What a farmer carries at once (Heavy Plow), when it differs from
    /// [`Attribute::Capacity`].
    FarmCapacity,
    /// Population space a building provides (the Chinese town centre).
    PopSpace,
    /// Most units a building or ship holds (Careening, Dry Dock).
    GarrisonCapacity,
    /// Most projectiles a building shoots at once with the units inside.
    MaxVolley,
    /// Attack of a volley's extra projectiles against one armor class
    /// ([`Effect::class`]): the keep's arrows, the Chu Ko Nu's bolts.
    SecondaryAttack,
    /// Gather rate of one resource kind.
    GatherRate(ResourceKind),
    /// Seconds between attacks.
    ReloadTime,
    /// Seconds to train or build one, at every building.
    TrainTime,
    /// The price: of one resource kind, or of every kind (`None`), which is
    /// what a percentage of "the cost" means.
    Cost(Option<ResourceKind>),
}

/// How an effect's value combines with the current value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Op {
    /// `current + value`.
    Add,
    /// `current × value`.
    Multiply,
    /// `value`.
    Set,
}

impl Op {
    fn on(self, current: Fixed, value: Fixed) -> Fixed {
        match self {
            Op::Add => current + value,
            Op::Multiply => current * value,
            Op::Set => value,
        }
    }

    /// Applies to an integer attribute, rounding to the nearest whole number
    /// (halves up) and stopping at 0. Nearest, not down, because decimal
    /// factors such as 1.2 are not exact in fixed point: 45 × 1.2 must be 54.
    fn on_int(self, current: u32, value: Fixed) -> u32 {
        let current = i32::try_from(current).expect("attribute fits i32");
        u32::try_from(self.on_i32(current, value).max(0)).expect("attribute fits u32")
    }

    /// Like [`Op::on_int`] for a signed attribute such as armor, which can
    /// go below 0.
    fn on_i32(self, current: i32, value: Fixed) -> i32 {
        let half = 1 << (Fixed::FRAC_BITS - 1);
        let result = (self.on(Fixed::from_int(current), value).raw() + half) >> Fixed::FRAC_BITS;
        i32::try_from(result).expect("attribute fits i32")
    }
}

impl Effect {
    /// Changes one unit type; attributes the type lacks (an attack, a gatherer)
    /// are left alone. Does not check [`Effect::unit_ids`].
    pub fn apply(&self, t: &mut UnitType) {
        let (op, v) = (self.op, self.value);
        match self.attribute {
            Attribute::Hp => t.hp = op.on_int(t.hp, v),
            Attribute::Speed => t.speed = t.speed.map(|s| op.on(s, v)),
            Attribute::Attack => {
                if let (Some(a), Some(class)) = (&mut t.attack, self.class_id)
                    && let Some(h) = a.hits.iter_mut().find(|h| h.class_id == class)
                {
                    h.amount = op.on_i32(h.amount, v);
                }
            }
            Attribute::Range => {
                if let Some(a) = &mut t.attack {
                    a.range = op.on(a.range, v);
                }
            }
            Attribute::WorkRate => t.work_rate = op.on(t.work_rate, v),
            Attribute::SearchRadius => t.search_radius = op.on(t.search_radius, v).max(Fixed::ZERO),
            Attribute::FarmRate => {
                if let Some(g) = &mut t.gatherer {
                    let base = g
                        .farm_rate
                        .or_else(|| g.rate(ResourceKind::Food))
                        .unwrap_or(Fixed::ZERO);
                    g.farm_rate = Some(op.on(base, v));
                }
            }
            Attribute::HuntRate => {
                if let Some(g) = &mut t.gatherer
                    && let Some(r) = g.hunt_rate
                {
                    g.hunt_rate = Some(op.on(r, v));
                }
            }
            Attribute::HerdRate => {
                if let Some(g) = &mut t.gatherer
                    && let Some(r) = g.herd_rate
                {
                    g.herd_rate = Some(op.on(r, v));
                }
            }
            Attribute::AllGatherRates => {
                if let Some(g) = &mut t.gatherer {
                    for r in &mut g.rates {
                        r.rate = op.on(r.rate, v);
                    }
                    for (_, rate) in &mut g.class_rates {
                        *rate = op.on(*rate, v);
                    }
                }
            }
            Attribute::SupplyAmount => {
                if let Some(s) = &mut t.supply {
                    s.amount = op.on_i32(i32::try_from(s.amount).unwrap_or(0), v).max(0) as u32;
                }
            }
            Attribute::MinRange => {
                if let Some(a) = &mut t.attack {
                    a.min_range = op.on(a.min_range, v).max(Fixed::ZERO);
                }
            }
            Attribute::SmartProjectile => {
                if let Some(a) = &mut t.attack {
                    a.smart = op.on(Fixed::from_int(i32::from(a.smart)), v) > Fixed::ZERO;
                }
            }
            Attribute::Armor => {
                if let Some(class) = self.class_id
                    && let Some(h) = t.armor.iter_mut().find(|h| h.class_id == class)
                {
                    h.amount = op.on_i32(h.amount, v);
                }
            }
            Attribute::BonusDamageResistance => {
                t.bonus_damage_resistance = op.on(t.bonus_damage_resistance, v);
            }
            Attribute::LineOfSight => t.line_of_sight = op.on(t.line_of_sight, v),
            Attribute::Capacity => {
                // The farmer is a villager too: its own capacity changes alike.
                if let Some(g) = &mut t.gatherer {
                    g.capacity = op.on_int(g.capacity, v);
                    g.hunt_capacity = g.hunt_capacity.map(|c| op.on_int(c, v));
                    g.farm_capacity = g.farm_capacity.map(|c| op.on_int(c, v));
                }
            }
            Attribute::PopSpace => {
                t.pop_space = u8::try_from(op.on_int(u32::from(t.pop_space), v)).unwrap_or(u8::MAX);
            }
            Attribute::GarrisonCapacity => {
                if let Some(g) = &mut t.garrison {
                    g.capacity =
                        u8::try_from(op.on_int(u32::from(g.capacity), v)).unwrap_or(u8::MAX);
                }
            }
            Attribute::MaxVolley => {
                if let Some(a) = &mut t.attack {
                    a.max_volley =
                        u8::try_from(op.on_int(u32::from(a.max_volley), v)).unwrap_or(u8::MAX);
                }
            }
            Attribute::FarmCapacity => {
                if let Some(g) = &mut t.gatherer {
                    g.farm_capacity = Some(op.on_int(g.farm_capacity.unwrap_or(g.capacity), v));
                }
            }
            Attribute::SecondaryAttack => {
                if let (Some(hits), Some(class)) = (
                    t.attack.as_mut().and_then(|a| a.secondary.as_mut()),
                    self.class_id,
                ) && let Some(h) = hits.iter_mut().find(|h| h.class_id == class)
                {
                    h.amount = op.on_i32(h.amount, v);
                }
            }
            Attribute::GatherRate(kind) => {
                if let Some(g) = &mut t.gatherer {
                    for r in g.rates.iter_mut().filter(|r| r.kind == kind) {
                        r.rate = op.on(r.rate, v);
                    }
                }
            }
            Attribute::ReloadTime => {
                if let Some(a) = &mut t.attack {
                    a.reload = op.on(a.reload, v);
                }
            }
            Attribute::TrainTime => {
                t.create_time = t.create_time.map(|c| op.on(c, v));
                for place in &mut t.train_times {
                    place.time = op.on(place.time, v);
                }
            }
            Attribute::Cost(kind) => {
                let c = &mut t.cost;
                let slots = [
                    (ResourceKind::Food, &mut c.food),
                    (ResourceKind::Wood, &mut c.wood),
                    (ResourceKind::Gold, &mut c.gold),
                    (ResourceKind::Stone, &mut c.stone),
                ];
                for (k, amount) in slots {
                    if kind.is_none_or(|only| only == k) {
                        *amount = op.on_int(*amount, v);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use oar_core::Fixed;

    use super::{Attribute, Effect, Op};
    use crate::{GameData, ResourceKind, UnitType};

    #[test]
    #[ignore = "unconfirmed in DE: measure whether an effect on a class the unit lacks adds it (e.g. camel +archer attack bonus on a unit without that class)"]
    fn an_effect_on_an_unlisted_class() {}

    const MELEE: &str = "melee";
    const PIERCE: &str = "pierce";

    const SANDBOX: &str = include_str!("../../../assets/sandbox.ron");

    fn sandbox() -> GameData {
        GameData::from_ron(SANDBOX).unwrap()
    }

    fn of(data: &GameData, name: &str) -> UnitType {
        data.unit_type(data.unit_type_id(name).unwrap()).clone()
    }

    fn effect(attribute: Attribute, op: Op, value: Fixed) -> Effect {
        Effect {
            units: Vec::new(),
            attribute,
            op,
            value,
            class: None,
            unit_ids: Vec::new(),
            class_id: None,
        }
    }

    /// An effect on one armor class, resolved against `data`.
    fn class_effect(
        data: &GameData,
        attribute: Attribute,
        class: &str,
        op: Op,
        value: Fixed,
    ) -> Effect {
        Effect {
            class: Some(class.to_owned()),
            class_id: Some(data.armor_class_id(class).unwrap()),
            ..effect(attribute, op, value)
        }
    }

    #[test]
    fn techs_resolve() {
        let data = sandbox();
        let tc = data.unit_type_id("town_center").unwrap();
        let feudal = data.tech_id("feudal_age").unwrap();
        let wheelbarrow = data.tech(data.tech_id("wheelbarrow").unwrap());
        assert_eq!(wheelbarrow.researched_at_ids, vec![tc]);
        assert_eq!(wheelbarrow.requires_ids, vec![feudal]);
        assert_eq!(
            wheelbarrow.effects[0].unit_ids,
            vec![data.unit_type_id("villager").unwrap()]
        );
        assert_eq!(of(&data, "archery_range").requires_ids, vec![feudal]);
        assert!(of(&data, "villager").requires_ids.is_empty());
    }

    #[test]
    fn effects_add_and_multiply() {
        let data = sandbox();
        let mut villager = of(&data, "villager");
        effect(Attribute::Hp, Op::Add, Fixed::from_int(15)).apply(&mut villager);
        assert_eq!(villager.hp, 40);
        effect(Attribute::Speed, Op::Multiply, Fixed::from_ratio(11, 10)).apply(&mut villager);
        assert_eq!(
            villager.speed,
            Some(of(&data, "villager").speed.unwrap() * Fixed::from_ratio(11, 10))
        );
        effect(Attribute::Capacity, Op::Add, Fixed::from_int(3)).apply(&mut villager);
        assert_eq!(villager.gatherer.as_ref().unwrap().capacity, 13);
        let pierce = data.armor_class_id(PIERCE).unwrap();
        class_effect(&data, Attribute::Armor, PIERCE, Op::Add, Fixed::from_int(2))
            .apply(&mut villager);
        assert_eq!(villager.armor_against(pierce), 2);
    }

    #[test]
    fn reload_train_time_and_cost_change() {
        let data = sandbox();
        let base = of(&data, "archer");
        let mut archer = base.clone();
        effect(
            Attribute::ReloadTime,
            Op::Multiply,
            Fixed::from_ratio(9, 10),
        )
        .apply(&mut archer);
        assert_eq!(
            archer.attack.as_ref().unwrap().reload,
            base.attack.as_ref().unwrap().reload * Fixed::from_ratio(9, 10)
        );
        effect(Attribute::TrainTime, Op::Multiply, Fixed::from_ratio(1, 2)).apply(&mut archer);
        assert_eq!(
            archer.create_time,
            base.create_time.map(|t| t * Fixed::from_ratio(1, 2))
        );
        // Every resource of the price, or one of them.
        let mut all = base.clone();
        effect(Attribute::Cost(None), Op::Multiply, Fixed::from_ratio(1, 2)).apply(&mut all);
        let half = |n: u32| (n + n % 2) / 2;
        assert_eq!(
            all.cost.as_array(),
            base.cost.as_array().map(half),
            "halved, rounding halves up"
        );
        let mut wood = base.clone();
        effect(
            Attribute::Cost(Some(ResourceKind::Wood)),
            Op::Add,
            Fixed::from_int(-10),
        )
        .apply(&mut wood);
        assert_eq!(wood.cost.wood, base.cost.wood.saturating_sub(10));
        assert_eq!(
            (wood.cost.food, wood.cost.gold, wood.cost.stone),
            (base.cost.food, base.cost.gold, base.cost.stone),
            "the other resources are left alone"
        );
        // A unit that cannot attack or be made has no reload and no time.
        let mut tree = of(&data, "tree");
        effect(Attribute::ReloadTime, Op::Multiply, Fixed::from_int(2)).apply(&mut tree);
        effect(Attribute::TrainTime, Op::Multiply, Fixed::from_int(2)).apply(&mut tree);
        assert_eq!(tree, of(&data, "tree"));
    }

    #[test]
    fn integer_attributes_round_to_nearest() {
        let data = sandbox();
        let mut militia = of(&data, "militia");
        effect(Attribute::Hp, Op::Multiply, Fixed::from_ratio(3, 2)).apply(&mut militia);
        assert_eq!(militia.hp, 60);
        class_effect(
            &data,
            Attribute::Attack,
            MELEE,
            Op::Multiply,
            Fixed::from_ratio(13, 10),
        )
        .apply(&mut militia);
        let melee = data.armor_class_id(MELEE).unwrap();
        assert_eq!(
            militia.attack.unwrap().amount(melee),
            Some(5),
            "4 × 1.3 = 5.2"
        );
        let mut scout = of(&data, "scout");
        effect(
            Attribute::Hp,
            Op::Multiply,
            Fixed::from_f64_bits(1.2f64.to_bits()),
        )
        .apply(&mut scout);
        assert_eq!(scout.hp, 54, "45 × 1.2 with 1.2 read from data");
    }

    #[test]
    fn gather_rate_effects_touch_one_kind() {
        let data = sandbox();
        let mut villager = of(&data, "villager");
        let before = villager.gatherer.clone().unwrap();
        effect(
            Attribute::GatherRate(ResourceKind::Wood),
            Op::Multiply,
            Fixed::from_int(2),
        )
        .apply(&mut villager);
        let after = villager.gatherer.unwrap();
        assert_eq!(
            after.rate(ResourceKind::Wood),
            Some(before.rate(ResourceKind::Wood).unwrap() * Fixed::from_int(2))
        );
        assert_eq!(
            after.rate(ResourceKind::Gold),
            before.rate(ResourceKind::Gold)
        );
    }

    #[test]
    fn effects_skip_missing_parts() {
        let data = sandbox();
        let mut house = of(&data, "house");
        let before = house.clone();
        for attribute in [
            Attribute::Attack,
            Attribute::Range,
            Attribute::Speed,
            Attribute::Capacity,
        ] {
            effect(attribute, Op::Add, Fixed::from_int(1)).apply(&mut house);
        }
        assert_eq!(house, before);
    }

    #[test]
    fn class_effects_add_multiply_and_set() {
        let data = sandbox();
        let pierce = data.armor_class_id(PIERCE).unwrap();
        let amount = |a: &UnitType| a.attack.as_ref().unwrap().amount(pierce);
        let mut archer = of(&data, "archer");
        assert_eq!(amount(&archer), Some(4));
        let on_pierce = |op, v| class_effect(&data, Attribute::Attack, PIERCE, op, v);
        on_pierce(Op::Add, Fixed::ONE).apply(&mut archer);
        assert_eq!(amount(&archer), Some(5));
        on_pierce(Op::Multiply, Fixed::from_ratio(5, 4)).apply(&mut archer);
        assert_eq!(amount(&archer), Some(6), "5 × 1.25 = 6.25");
        on_pierce(Op::Set, Fixed::from_int(3)).apply(&mut archer);
        assert_eq!(amount(&archer), Some(3));

        let mut militia = of(&data, "militia");
        let melee = data.armor_class_id(MELEE).unwrap();
        class_effect(&data, Attribute::Armor, MELEE, Op::Add, Fixed::ONE).apply(&mut militia);
        assert_eq!(militia.armor_against(melee), 1);
        class_effect(&data, Attribute::Armor, MELEE, Op::Add, Fixed::from_int(-3))
            .apply(&mut militia);
        assert_eq!(militia.armor_against(melee), -2, "armor can go negative");

        effect(
            Attribute::BonusDamageResistance,
            Op::Set,
            Fixed::from_ratio(1, 4),
        )
        .apply(&mut archer);
        assert_eq!(archer.bonus_damage_resistance, Fixed::from_ratio(1, 4));
        effect(Attribute::Hp, Op::Set, Fixed::from_int(50)).apply(&mut archer);
        assert_eq!(archer.hp, 50);
    }

    #[test]
    fn class_effects_leave_unlisted_classes_alone() {
        let data = sandbox();
        let cavalry = data.armor_class_id("cavalry").unwrap();
        let mut archer = of(&data, "archer");
        let before = archer.clone();
        class_effect(
            &data,
            Attribute::Attack,
            "cavalry",
            Op::Add,
            Fixed::from_int(3),
        )
        .apply(&mut archer);
        class_effect(&data, Attribute::Armor, "cavalry", Op::Add, Fixed::ONE).apply(&mut archer);
        assert_eq!(archer, before);
        assert_eq!(archer.armor_against(cavalry), 10000);
    }
}
