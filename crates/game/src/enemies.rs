//! `--enemy NAME[:COUNT]`: enemy units next to the local player's town
//! centre from the start, to watch a fight at once.

use oar_core::Tile;
use oar_data::GameData;
use oar_sim::grid::footprint_tiles;
use oar_sim::{GameSetup, PlayerId, StartUnit};

/// Reads `militia` or `militia:3` as a unit type name and a count.
pub fn parse_enemy(spec: &str) -> Result<(String, usize), String> {
    let (name, count) = spec.split_once(':').unwrap_or((spec, "1"));
    let count: usize = count
        .parse()
        .ok()
        .filter(|n| (1..=50).contains(n))
        .ok_or_else(|| format!("bad enemy count in {spec:?}: use 1 to 50"))?;
    if name.is_empty() {
        return Err("--enemy needs a unit name".into());
    }
    Ok((name.to_lowercase(), count))
}

/// Adds `count` units of the type `name` for `enemy`, on free tiles near
/// the town centre of `player`.
pub fn add_enemies(
    setup: &mut GameSetup,
    data: &GameData,
    name: &str,
    count: usize,
    player: PlayerId,
    enemy: PlayerId,
) -> Result<(), String> {
    let Some(unit_type) = data.unit_type_id(name) else {
        return Err(format!("unknown unit {name:?} for --enemy"));
    };
    let size_of = |id| i32::from(data.unit_type(id).footprint.unwrap_or(1));
    // The player's town centre, else their largest building.
    let Some(centre) = setup
        .units
        .iter()
        .filter(|u| u.owner == Some(player))
        .max_by_key(|u| {
            let is_centre = data.unit_type(u.unit_type).name == "town_center";
            (is_centre, size_of(u.unit_type))
        })
    else {
        return Err("the player has nothing to put enemies next to".into());
    };
    let size = size_of(centre.unit_type);
    let anchor = centre.pos.tile();
    // A few tiles beyond the building's far corner, where it is easy to see.
    let target = Tile::new(anchor.ne + size + 2, anchor.se + size + 2);
    let taken: std::collections::BTreeSet<(i32, i32)> = setup
        .units
        .iter()
        .flat_map(|u| {
            footprint_tiles(
                u.pos.tile(),
                u8::try_from(size_of(u.unit_type)).unwrap_or(1),
            )
            .map(|t| (t.ne, t.se))
            .collect::<Vec<_>>()
        })
        .collect();
    let mut free: Vec<Tile> = (-8..=8)
        .flat_map(|dn| (-8..=8).map(move |ds| Tile::new(target.ne + dn, target.se + ds)))
        .filter(|&t| setup.map.get(t).is_some() && !taken.contains(&(t.ne, t.se)))
        .collect();
    free.sort_by_key(|t| {
        (
            (t.ne - target.ne).pow(2) + (t.se - target.se).pow(2),
            t.ne,
            t.se,
        )
    });
    if free.len() < count {
        return Err(format!(
            "no room for {count} enemies next to the town centre"
        ));
    }
    setup
        .units
        .extend(free.into_iter().take(count).map(|t| StartUnit {
            owner: Some(enemy),
            unit_type,
            pos: t.center(),
        }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use oar_data::GameData;
    use oar_sim::PlayerId;

    use super::{add_enemies, parse_enemy};
    use crate::sandbox;

    #[test]
    fn an_enemy_is_a_name_with_an_optional_count() {
        assert_eq!(parse_enemy("militia"), Ok(("militia".into(), 1)));
        assert_eq!(parse_enemy("Archer:3"), Ok(("archer".into(), 3)));
        assert!(parse_enemy("militia:0").is_err());
        assert!(parse_enemy("militia:x").is_err());
        assert!(parse_enemy("militia:500").is_err());
        assert!(parse_enemy(":2").is_err());
    }

    #[test]
    fn enemies_stand_on_free_tiles_next_to_the_town_centre() {
        let data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let mut setup = sandbox::setup(&data);
        let before = setup.units.len();
        let centre = setup
            .units
            .iter()
            .find(|u| {
                u.owner == Some(sandbox::LOCAL_PLAYER)
                    && data.unit_type(u.unit_type).name == "town_center"
            })
            .map(|u| u.pos.tile())
            .unwrap();
        add_enemies(
            &mut setup,
            &data,
            "militia",
            3,
            sandbox::LOCAL_PLAYER,
            PlayerId(1),
        )
        .unwrap();
        let added = &setup.units[before..];
        assert_eq!(added.len(), 3);
        let militia = data.unit_type_id("militia").unwrap();
        let mut tiles = BTreeSet::new();
        for u in added {
            assert_eq!((u.owner, u.unit_type), (Some(PlayerId(1)), militia));
            let t = u.pos.tile();
            assert!(
                (t.ne - centre.ne).abs() <= 8 && (t.se - centre.se).abs() <= 8,
                "{t:?} is far from the town centre at {centre:?}"
            );
            assert!(tiles.insert((t.ne, t.se)), "two enemies on one tile");
            // Not on any other start unit's tile or footprint.
            for other in &setup.units[..before] {
                let size = data.unit_type(other.unit_type).footprint.unwrap_or(1);
                assert!(
                    !oar_sim::grid::footprint_tiles(other.pos.tile(), size).any(|f| f == t),
                    "{t:?} is taken by a {}",
                    data.unit_type(other.unit_type).name
                );
            }
        }
    }

    #[test]
    fn an_unknown_unit_is_refused_and_nothing_is_added() {
        let data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let mut setup = sandbox::setup(&data);
        let before = setup.units.len();
        let error = add_enemies(
            &mut setup,
            &data,
            "martian",
            2,
            sandbox::LOCAL_PLAYER,
            PlayerId(1),
        )
        .unwrap_err();
        assert!(error.contains("martian"), "{error}");
        assert_eq!(setup.units.len(), before);
    }
}
