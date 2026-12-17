//! Technologies: researched once per player, they change that player's unit types.

use oar_core::Fixed;
use serde::{Deserialize, Serialize};

use crate::{Cost, ResourceKind, UnitType, UnitTypeId};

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
    /// What it changes once researched.
    #[serde(default)]
    pub effects: Vec<Effect>,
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
    /// [`Effect::units`] resolved on load.
    #[serde(skip)]
    pub unit_ids: Vec<UnitTypeId>,
}

/// A unit type attribute that effects can change.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Attribute {
    /// Maximum hit points.
    Hp,
    /// Movement speed.
    Speed,
    /// Attack damage.
    Damage,
    /// Attack range.
    Range,
    /// Armor against melee.
    MeleeArmor,
    /// Armor against pierce.
    PierceArmor,
    /// Line of sight.
    LineOfSight,
    /// Gatherer capacity.
    Capacity,
    /// Gather rate of one resource kind.
    GatherRate(ResourceKind),
}

/// How an effect's value combines with the current value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Op {
    /// `current + value`.
    Add,
    /// `current × value`.
    Multiply,
}

impl Op {
    fn on(self, current: Fixed, value: Fixed) -> Fixed {
        match self {
            Op::Add => current + value,
            Op::Multiply => current * value,
        }
    }

    /// Applies to an integer attribute, rounding to the nearest whole number
    /// (halves up) and stopping at 0. Nearest, not down, because decimal
    /// factors such as 1.2 are not exact in fixed point: 45 × 1.2 must be 54.
    fn on_int(self, current: u32, value: Fixed) -> u32 {
        let current = Fixed::from_int(i32::try_from(current).expect("attribute fits i32"));
        let half = 1 << (Fixed::FRAC_BITS - 1);
        let result = (self.on(current, value).raw() + half) >> Fixed::FRAC_BITS;
        u32::try_from(result.max(0)).expect("attribute fits u32")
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
            Attribute::Damage => {
                if let Some(a) = &mut t.attack {
                    a.damage = op.on_int(a.damage, v);
                }
            }
            Attribute::Range => {
                if let Some(a) = &mut t.attack {
                    a.range = op.on(a.range, v);
                }
            }
            Attribute::MeleeArmor => t.armor.melee = op.on_int(t.armor.melee, v),
            Attribute::PierceArmor => t.armor.pierce = op.on_int(t.armor.pierce, v),
            Attribute::LineOfSight => t.line_of_sight = op.on(t.line_of_sight, v),
            Attribute::Capacity => {
                if let Some(g) = &mut t.gatherer {
                    g.capacity = op.on_int(g.capacity, v);
                }
            }
            Attribute::GatherRate(kind) => {
                if let Some(g) = &mut t.gatherer {
                    for r in g.rates.iter_mut().filter(|r| r.kind == kind) {
                        r.rate = op.on(r.rate, v);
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
            unit_ids: Vec::new(),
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
        effect(Attribute::PierceArmor, Op::Add, Fixed::from_int(2)).apply(&mut villager);
        assert_eq!(villager.armor.pierce, 2);
    }

    #[test]
    fn integer_attributes_round_to_nearest() {
        let data = sandbox();
        let mut militia = of(&data, "militia");
        effect(Attribute::Hp, Op::Multiply, Fixed::from_ratio(3, 2)).apply(&mut militia);
        assert_eq!(militia.hp, 60);
        effect(Attribute::Damage, Op::Multiply, Fixed::from_ratio(13, 10)).apply(&mut militia);
        assert_eq!(militia.attack.unwrap().damage, 5, "4 × 1.3 = 5.2");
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
            Attribute::Damage,
            Attribute::Range,
            Attribute::Speed,
            Attribute::Capacity,
        ] {
            effect(attribute, Op::Add, Fixed::from_int(1)).apply(&mut house);
        }
        assert_eq!(house, before);
    }
}
