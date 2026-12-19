//! DE's pairs of units trained in two buildings, from `sharedbuildings.json`.
//!
//! The `.dat` lists every building a unit trains in. For a pair, DE has a
//! second unit id for the second building (the Goths' Barracks Huskarl, the
//! Sicilians' Donjon Serjeant), and each unit of the pair also names the other
//! one's building. This file says which unit belongs where, so each building
//! gets one of them.

use serde::Deserialize;

/// Where DE keeps the pairs, relative to the game folder.
pub const PATH: &str = "resources/_common/dat/sharedbuildings.json";

/// One pair: `first` trains in `first_building`, `second` in `second_building`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub struct Pair {
    #[serde(rename = "FirstUnitID")]
    pub first: i16,
    #[serde(rename = "FirstBuildingID")]
    pub first_building: i16,
    #[serde(rename = "SecondUnitID")]
    pub second: i16,
    #[serde(rename = "SecondBuildingID")]
    pub second_building: i16,
}

/// All pairs.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SharedBuildings(pub Vec<Pair>);

#[derive(Deserialize)]
struct File {
    #[serde(rename = "Data")]
    data: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "Units")]
    units: Vec<Pair>,
}

impl SharedBuildings {
    /// Reads the file's text.
    pub fn parse(json: &str) -> Result<SharedBuildings, String> {
        let file: File =
            serde_json::from_str(json).map_err(|e| format!("sharedbuildings.json: {e}"))?;
        Ok(SharedBuildings(
            file.data.into_iter().flat_map(|e| e.units).collect(),
        ))
    }

    /// Whether `building` belongs to the other unit of a pair that `unit` is
    /// in, so `unit` does not train there.
    pub fn belongs_to_other(&self, unit: usize, building: usize) -> bool {
        let is = |id: i16, want: usize| usize::try_from(id).is_ok_and(|id| id == want);
        self.0.iter().any(|p| {
            (is(p.first, unit) && is(p.second_building, building))
                || (is(p.second, unit) && is(p.first_building, building))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::SharedBuildings;

    const JSON: &str = r#"{ "Data": [ { "Name": "Huskarl", "Units": [
        { "FirstUnitID": 41, "FirstBuildingID": 82, "SecondUnitID": 759, "SecondBuildingID": 12 } ] } ] }"#;

    #[test]
    fn each_unit_of_a_pair_keeps_to_its_own_building() {
        let shared = SharedBuildings::parse(JSON).unwrap();
        assert!(
            shared.belongs_to_other(41, 12),
            "the castle huskarl is not the barracks'"
        );
        assert!(
            shared.belongs_to_other(759, 82),
            "the barracks huskarl is not the castle's"
        );
        assert!(!shared.belongs_to_other(41, 82));
        assert!(!shared.belongs_to_other(759, 12));
        assert!(
            !shared.belongs_to_other(93, 12),
            "other units are not affected"
        );
    }
}
