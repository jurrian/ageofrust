//! Technologies and the tech tree.

use crate::reader::{Field, Reader, Result};
use crate::record;

record! {
    /// One resource of a technology's cost.
    pub struct TechResourceCost {
        pub kind: i16,
        pub amount: i16,
        pub enabled: i8,
    }
}

record! {
    /// The fixed start of a technology.
    pub struct TechHead {
        pub required_techs: [i16; 6],
        pub research_costs: [TechResourceCost; 3],
        pub required_tech_count: i16,
        pub civilization_id: i16,
        pub full_tech_mode: i16,
        pub language_dll_name: u32,
        pub language_dll_description: u32,
        pub tech_effect_id: i16,
        pub tech_type: i16,
        pub icon_id: i16,
        pub language_dll_help: i32,
        pub language_dll_techtree: i32,
    }
}

record! {
    /// Where a technology is researched, and how.
    pub struct ResearchLocation {
        pub research_location_id: i16,
        pub research_time: i16,
        pub button_id: i8,
        pub hotkey: i32,
    }
}

/// A technology.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tech {
    pub head: TechHead,
    pub name: String,
    pub repeatable: i8,
    /// The first place it is researched.
    pub location: ResearchLocation,
    /// Further places, in DE2.
    pub extra_locations: Vec<ResearchLocation>,
}

/// The technologies.
pub fn read_techs(r: &mut Reader<'_>) -> Result<Vec<Tech>> {
    let n = r.u16("research_count")?;
    r.array(usize::from(n), |r| {
        let head = TechHead::read(r, "TechHead")?;
        let name = r.string("Tech.name")?;
        let repeatable = r.i8("Tech.repeatable")?;
        let location_count = r.i16("Tech.research_location_count")?;
        let location = ResearchLocation::read(r, "ResearchLocation")?;
        let extra = usize::try_from(location_count.saturating_sub(1)).unwrap_or(0);
        let extra_locations = r.array(extra, |r| ResearchLocation::read(r, "ResearchLocation"))?;
        Ok(Tech {
            head,
            name,
            repeatable,
            location,
            extra_locations,
        })
    })
}

record! {
    /// How a tech tree entry links to others.
    pub struct Slots {
        pub connected_slots_used: i32,
        pub other_connected_ids: [i32; 10],
        pub other_connections: [i32; 10],
    }
}

fn ids(r: &mut Reader<'_>, field: &str) -> Result<Vec<i32>> {
    let n = r.u8(field)?;
    r.array(usize::from(n), |r| r.i32(field))
}

/// An age in the tech tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgeNode {
    pub id: i32,
    pub status: i8,
    pub buildings: Vec<i32>,
    pub units: Vec<i32>,
    pub researches: Vec<i32>,
    pub slots: Slots,
    pub building_level_count: i8,
    pub buildings_per_zone: [i8; 10],
    pub group_length_per_zone: [i8; 10],
    pub max_age_length: i8,
    pub line_mode: i32,
}

/// A building in the tech tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildingNode {
    pub id: i32,
    pub status: i8,
    pub buildings: Vec<i32>,
    pub units: Vec<i32>,
    pub researches: Vec<i32>,
    pub slots: Slots,
    pub location_in_age: i8,
    pub unit_techs_total: [i8; 5],
    pub unit_techs_first: [i8; 5],
    pub line_mode: i32,
    pub enabling_research: i32,
}

/// A unit in the tech tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnitNode {
    pub id: i32,
    pub status: i8,
    pub upper_building: i32,
    pub slots: Slots,
    pub vertical_line: i32,
    pub units: Vec<i32>,
    pub location_in_age: i32,
    pub required_research: i32,
    pub line_mode: i32,
    pub enabling_research: i32,
}

/// A technology in the tech tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResearchNode {
    pub id: i32,
    pub status: i8,
    pub upper_building: i32,
    pub buildings: Vec<i32>,
    pub units: Vec<i32>,
    pub researches: Vec<i32>,
    pub slots: Slots,
    pub vertical_line: i32,
    pub location_in_age: i32,
    pub line_mode: i32,
}

/// The tech tree as the game's tech tree screen shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TechTree {
    pub total_unit_tech_groups: i32,
    pub ages: Vec<AgeNode>,
    pub buildings: Vec<BuildingNode>,
    pub units: Vec<UnitNode>,
    pub researches: Vec<ResearchNode>,
}

/// The tech tree, after the technologies.
pub fn read_tech_tree(r: &mut Reader<'_>) -> Result<TechTree> {
    read_tree(r, true)
}

/// Reads the tech tree. DE counts its unit connections in two bytes, older
/// files (The Age of Kings) in one.
pub(crate) fn read_tree(r: &mut Reader<'_>, wide_unit_count: bool) -> Result<TechTree> {
    r.skip(7 * 4, "time slice and kill rates")?;
    let ages = r.u8("age_connection_count")?;
    let buildings = r.u8("building_connection_count")?;
    let units = if wide_unit_count {
        r.u16("unit_connection_count")?
    } else {
        u16::from(r.u8("unit_connection_count")?)
    };
    let researches = r.u8("tech_connection_count")?;
    let total_unit_tech_groups = r.i32("total_unit_tech_groups")?;
    let ages = r.array(usize::from(ages), |r| {
        Ok(AgeNode {
            id: r.i32("AgeNode.id")?,
            status: r.i8("AgeNode.status")?,
            buildings: ids(r, "AgeNode.buildings")?,
            units: ids(r, "AgeNode.units")?,
            researches: ids(r, "AgeNode.researches")?,
            slots: Slots::read(r, "AgeNode.slots")?,
            building_level_count: r.i8("AgeNode.building_level_count")?,
            buildings_per_zone: Field::read(r, "AgeNode.buildings_per_zone")?,
            group_length_per_zone: Field::read(r, "AgeNode.group_length_per_zone")?,
            max_age_length: r.i8("AgeNode.max_age_length")?,
            line_mode: r.i32("AgeNode.line_mode")?,
        })
    })?;
    let buildings = r.array(usize::from(buildings), |r| {
        Ok(BuildingNode {
            id: r.i32("BuildingNode.id")?,
            status: r.i8("BuildingNode.status")?,
            buildings: ids(r, "BuildingNode.buildings")?,
            units: ids(r, "BuildingNode.units")?,
            researches: ids(r, "BuildingNode.researches")?,
            slots: Slots::read(r, "BuildingNode.slots")?,
            location_in_age: r.i8("BuildingNode.location_in_age")?,
            unit_techs_total: Field::read(r, "BuildingNode.unit_techs_total")?,
            unit_techs_first: Field::read(r, "BuildingNode.unit_techs_first")?,
            line_mode: r.i32("BuildingNode.line_mode")?,
            enabling_research: r.i32("BuildingNode.enabling_research")?,
        })
    })?;
    let units = r.array(usize::from(units), |r| {
        Ok(UnitNode {
            id: r.i32("UnitNode.id")?,
            status: r.i8("UnitNode.status")?,
            upper_building: r.i32("UnitNode.upper_building")?,
            slots: Slots::read(r, "UnitNode.slots")?,
            vertical_line: r.i32("UnitNode.vertical_line")?,
            units: ids(r, "UnitNode.units")?,
            location_in_age: r.i32("UnitNode.location_in_age")?,
            required_research: r.i32("UnitNode.required_research")?,
            line_mode: r.i32("UnitNode.line_mode")?,
            enabling_research: r.i32("UnitNode.enabling_research")?,
        })
    })?;
    let researches = r.array(usize::from(researches), |r| {
        Ok(ResearchNode {
            id: r.i32("ResearchNode.id")?,
            status: r.i8("ResearchNode.status")?,
            upper_building: r.i32("ResearchNode.upper_building")?,
            buildings: ids(r, "ResearchNode.buildings")?,
            units: ids(r, "ResearchNode.units")?,
            researches: ids(r, "ResearchNode.researches")?,
            slots: Slots::read(r, "ResearchNode.slots")?,
            vertical_line: r.i32("ResearchNode.vertical_line")?,
            location_in_age: r.i32("ResearchNode.location_in_age")?,
            line_mode: r.i32("ResearchNode.line_mode")?,
        })
    })?;
    Ok(TechTree {
        total_unit_tech_groups,
        ages,
        buildings,
        units,
        researches,
    })
}

#[cfg(test)]
mod tests {
    use super::{read_tech_tree, read_techs};
    use crate::dat::bytes::Bytes;
    use crate::reader::Reader;

    fn tech(name: &str, locations: i16) -> Bytes {
        let mut b = Bytes::default()
            .zeros(12) // required techs
            .i16(1)
            .i16(50)
            .i8(1) // 50 gold
            .zeros(10)
            .i16(0) // required count
            .i16(-1)
            .i16(0)
            .zeros(8)
            .i16(22) // effect
            .zeros(4)
            .zeros(8)
            .string(name)
            .i8(0)
            .i16(locations)
            .i16(109)
            .i16(25)
            .i8(1)
            .i32(0);
        for _ in 1..locations {
            b = b.i16(82).i16(30).i8(2).i32(0);
        }
        b
    }

    #[test]
    fn technologies_have_costs_and_extra_locations() {
        let mut b = Bytes::default().i16(2);
        b.0.extend(tech("Loom", 1).0);
        b.0.extend(tech("Arson", 3).0);
        let mut r = Reader::new(&b.0);
        let techs = read_techs(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(
            (
                techs[0].name.as_str(),
                techs[0].head.research_costs[0].amount
            ),
            ("Loom", 50)
        );
        assert_eq!(techs[0].head.tech_effect_id, 22);
        assert_eq!(techs[0].extra_locations.len(), 0);
        assert_eq!(techs[1].extra_locations.len(), 2);
        assert_eq!(techs[1].extra_locations[0].research_location_id, 82);
    }

    #[test]
    fn negative_location_counts_read_no_extras() {
        let mut b = Bytes::default().i16(1);
        b.0.extend(tech("Odd", i16::MIN).0);
        let techs = read_techs(&mut Reader::new(&b.0)).unwrap();
        assert!(techs[0].extra_locations.is_empty());
    }

    #[test]
    fn the_tech_tree_has_ages_buildings_units_and_researches() {
        let slots = |b: Bytes| b.i32(0).zeros(80);
        let lists = |b: Bytes| b.i8(1).i32(12).i8(2).i32(4).i32(83).i8(0);
        let mut b = Bytes::default().zeros(28).i8(1).i8(1).i16(1).i8(1).i32(0);
        b = slots(lists(b.i32(1).i8(2))).zeros(1 + 10 + 10 + 1 + 4); // age
        b = slots(lists(b.i32(12).i8(2))).zeros(1 + 5 + 5 + 4 + 4); // building
        b = slots(b.i32(83).i8(2).i32(109))
            .i32(0)
            .i8(1)
            .i32(83)
            .zeros(16); // unit
        b = slots(lists(b.i32(22).i8(2).i32(109))).zeros(12); // research
        let mut r = Reader::new(&b.0);
        let tree = read_tech_tree(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(tree.ages[0].units, vec![4, 83]);
        assert_eq!(tree.buildings[0].id, 12);
        assert_eq!((tree.units[0].id, tree.units[0].upper_building), (83, 109));
        assert_eq!(tree.researches[0].buildings, vec![12]);
    }
}
