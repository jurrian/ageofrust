//! Game content: the schema of terrains and unit types, loaded from RON files.
//!
//! Files refer to things by name; loading assigns dense numeric IDs so the
//! simulation looks them up by array index.

#![deny(clippy::float_arithmetic)]

use std::fmt;

use oar_core::{Checksum, Fixed, Hasher, StateHash};
use serde::{Deserialize, Serialize};

/// Index of a terrain in [`GameData::terrains`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct TerrainId(pub u16);

/// Index of a unit type in [`GameData::unit_types`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct UnitTypeId(pub u16);

/// A kind of ground.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Terrain {
    /// Unique name, used by other data to refer to it.
    pub name: String,
    /// Movement cost per tile, 1..=254; `None` is impassable.
    pub cost: Option<u8>,
    /// Placeholder colour, for presentation only.
    pub color: [u8; 3],
}

/// A kind of unit.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct UnitType {
    /// Unique name, used by other data to refer to it.
    pub name: String,
    /// Hit points.
    pub hp: u32,
    /// Movement speed in tiles per second.
    pub speed: Fixed,
    /// Radius of the unit's footprint in tiles.
    pub radius: Fixed,
}

/// All game content of a game session.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct GameData {
    /// Terrains, indexed by [`TerrainId`].
    pub terrains: Vec<Terrain>,
    /// Unit types, indexed by [`UnitTypeId`].
    pub unit_types: Vec<UnitType>,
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
        let data: GameData = ron::from_str(text).map_err(|e| DataError::Parse(e.to_string()))?;
        data.validate()?;
        Ok(data)
    }

    fn validate(&self) -> Result<(), DataError> {
        unique_names("terrain", self.terrains.iter().map(|t| t.name.as_str()))?;
        unique_names("unit type", self.unit_types.iter().map(|u| u.name.as_str()))?;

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
            if u.speed <= Fixed::ZERO {
                return Err(invalid(&u.name, "speed must be positive"));
            }
            if u.radius <= Fixed::ZERO {
                return Err(invalid(&u.name, "radius must be positive"));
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

    /// Looks up a unit type by name.
    pub fn unit_type_id(&self, name: &str) -> Option<UnitTypeId> {
        let i = self.unit_types.iter().position(|u| u.name == name)?;
        Some(UnitTypeId(u16::try_from(i).ok()?))
    }

    /// Checksum of everything that affects the simulation (not presentation colours).
    pub fn checksum(&self) -> Checksum {
        let mut h = Hasher::new();
        (self.terrains.len() as u64).hash_state(&mut h);
        for t in &self.terrains {
            hash_str(&t.name, &mut h);
            t.cost.hash_state(&mut h);
        }
        (self.unit_types.len() as u64).hash_state(&mut h);
        for u in &self.unit_types {
            hash_str(&u.name, &mut h);
            u.hp.hash_state(&mut h);
            u.speed.hash_state(&mut h);
            u.radius.hash_state(&mut h);
        }
        h.finish()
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

fn hash_str(s: &str, h: &mut Hasher) {
    (s.len() as u64).hash_state(h);
    h.write_bytes(s.as_bytes());
}

impl StateHash for TerrainId {
    fn hash_state(&self, h: &mut Hasher) {
        self.0.hash_state(h);
    }
}

impl StateHash for UnitTypeId {
    fn hash_state(&self, h: &mut Hasher) {
        self.0.hash_state(h);
    }
}

#[cfg(test)]
mod tests {
    use super::{DataError, GameData, TerrainId, UnitTypeId};
    use oar_core::Fixed;

    const SANDBOX: &str = include_str!("../../../assets/sandbox.ron");

    fn sandbox() -> GameData {
        GameData::from_ron(SANDBOX).unwrap()
    }

    #[test]
    fn sandbox_loads_and_resolves_names() {
        let data = sandbox();
        assert_eq!(data.terrain_id("forest"), Some(TerrainId(2)));
        assert_eq!(data.terrain(TerrainId(2)).cost, None);
        let villager = data.unit_type_id("villager").unwrap();
        assert_eq!(villager, UnitTypeId(0));
        assert_eq!(data.unit_type(villager).speed.raw(), 52428);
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
        faster.unit_types[0].speed = Fixed::ONE;
        assert_ne!(faster.checksum(), base.checksum());
    }
}
