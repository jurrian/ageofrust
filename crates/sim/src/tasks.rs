//! What a unit does to a target it is sent to: the first of its tasks that
//! accepts the target, as AoK's task list decides it (`0058a3c0`, with the
//! check `0058a5e0`).
//!
//! The tasks are tried in three passes: first the fighting tasks (for a target
//! that can be fought), then those
//! that name the target's unit type, then those that name its class. A task
//! accepts a target if the target's owner fits the task's diplomacy and, for
//! a carrying task, the target still holds resources. Garrisoning and
//! repairing never come from here; they have their own rules.

use oar_data::TaskRule;

use crate::{PlayerId, Sim, UnitId};

/// Task kinds the list never picks: garrison and repair.
const NOT_PICKED: [u16; 2] = [3, 106];

impl Sim {
    /// The task unit `actor` carries out when sent to `target`, if any.
    pub fn task_for(&self, actor: UnitId, target: UnitId) -> Option<&TaskRule> {
        let a = self.unit(actor)?;
        let t = self.unit(target).filter(|t| t.hp > 0)?;
        if actor == target {
            return None;
        }
        let tasks = &self.type_of(a).tasks;
        let target_type = self.type_of(t);
        let fits = |rule: &&TaskRule| {
            if NOT_PICKED.contains(&rule.kind) {
                return false;
            }
            // A live animal carries the food its carcass will give, as The
            // Age of Kings' animals hold their food while alive; a player's
            // own sheep has no supply until it is killed.
            // A farm still being built holds nothing yet: it is built.
            let carries = t.is_complete() && t.supply_left.is_some_and(|left| left > 0)
                || (t.supply_left.is_none() && target_type.carcass_food.is_some_and(|f| f > 0));
            if rule.carry_check && !carries {
                return false;
            }
            diplomacy_fits(rule.diplomacy, a.owner, t.owner)
        };
        let pick = |own: bool| {
            let list = || tasks.iter().filter(move |r| r.group != own);
            // A fighting task acts on anything that can be fought.
            list()
                .filter(|r| r.combat && target_type.combat_level > 0)
                .find(fits)
                .or_else(|| {
                    list()
                        .filter(|r| r.unit.as_deref() == Some(target_type.name.as_str()))
                        .find(fits)
                })
                .or_else(|| {
                    list()
                        .filter(|r| r.class >= 0 && r.class == target_type.class)
                        .find(fits)
                })
        };
        // The unit's own tasks first; if they give nothing or only a fight,
        // the swap group's other work wins (`00408370`): a villager hunts a
        // deer rather than fighting it.
        let own = pick(true);
        if own.is_none_or(|r| r.kind == 7)
            && let Some(other) = pick(false).filter(|r| own.is_none_or(|o| o.kind != r.kind))
        {
            return Some(other);
        }
        own
    }
}

/// Whether a target owned by `target` fits diplomacy `mode` for an actor
/// owned by `actor`. Every other player is an enemy: the game has no alliances.
fn diplomacy_fits(mode: u8, actor: Option<PlayerId>, target: Option<PlayerId>) -> bool {
    let own = target == actor;
    let gaia = target.is_none();
    let enemy = !own && !gaia;
    match mode {
        1 => own,
        2 => enemy,
        3 => gaia,
        4 => own || gaia,
        5 => enemy || gaia,
        6 => !own,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, TerrainId};

    use crate::command::PlayerId;
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::UnitId;

    /// On the converted Age of Kings data, `OAR_AOK_DATA=<folder> cargo test
    /// -p oar-sim -- --ignored real_aok_tasks`.
    #[test]
    #[ignore = "needs the converted Age of Kings data in OAR_AOK_DATA"]
    fn real_aok_tasks_pick_what_the_original_does() {
        let dir = std::env::var("OAR_AOK_DATA").expect("OAR_AOK_DATA");
        let data = Arc::new(
            GameData::from_ron(&std::fs::read_to_string(format!("{dir}/data.ron")).unwrap())
                .unwrap(),
        );
        let id = |n: &str| data.unit_type_id(n).unwrap_or_else(|| panic!("no {n}"));
        let at = |owner: Option<u8>, n: &str, ne| StartUnit {
            owner: owner.map(PlayerId),
            unit_type: id(n),
            pos: Tile::new(ne, 5).center(),
        };
        let sim = Sim::new(
            data.clone(),
            &GameSetup {
                seed: 1,
                players: 2,
                resources: [0; 4],
                civs: vec![CivId(0); 2],
                map: Map::new(40, 40, TerrainId(0)),
                units: vec![
                    at(Some(0), "villager", 2),
                    at(None, "tree_a", 6),
                    at(None, "forage_bush", 10),
                    at(Some(1), "militia", 14),
                    at(Some(0), "militia", 18),
                    at(Some(0), "monk", 22),
                    at(None, "sheep", 26),
                    at(None, "deer", 30),
                    at(None, "wild_boar", 34),
                ],
            },
        )
        .unwrap();
        let kind = |a: u32, t: u32| sim.task_for(UnitId(a), UnitId(t)).map(|r| r.kind);
        eprintln!(
            "villager→tree {:?} bush {:?} enemy {:?}; militia→enemy {:?}; monk→enemy {:?}",
            kind(0, 1),
            kind(0, 2),
            kind(0, 3),
            kind(4, 3),
            kind(5, 3)
        );
        assert!(
            matches!(kind(0, 1), Some(5 | 110)),
            "a villager gathers wood"
        );
        assert!(matches!(kind(0, 2), Some(5 | 110)), "and berries");
        assert_eq!(kind(4, 3), Some(7), "militia attack an enemy");
        assert_eq!(kind(5, 3), Some(104), "a monk converts it");
        assert_eq!(kind(4, 0), None, "nobody attacks their own villager");
        for (target, animal) in [(6, "sheep"), (7, "deer"), (8, "wild boar")] {
            assert_eq!(kind(0, target), Some(110), "a villager hunts a {animal}");
        }
        // The order a right-click gives makes the villager kill and eat
        // each: the player's own sheep (AoK's scripts give each player
        // theirs), a wild one, a deer and a boar.
        for (owner, animal) in [
            (Some(0), "sheep"),
            (None, "sheep"),
            (None, "deer"),
            (None, "wild_boar"),
        ] {
            let mut sim = Sim::new(
                data.clone(),
                &GameSetup {
                    seed: 1,
                    players: 2,
                    resources: [0; 4],
                    civs: vec![CivId(0); 2],
                    map: Map::new(40, 40, TerrainId(0)),
                    units: vec![at(Some(0), "villager", 2), at(owner, animal, 5)],
                },
            )
            .unwrap();
            let kind = sim.task_for(UnitId(0), UnitId(1)).map(|r| r.kind);
            assert_eq!(kind, Some(110), "{animal} of {owner:?} is hunted");
            let order = crate::command::Command {
                tick: sim.tick(),
                player: PlayerId(0),
                payload: crate::command::CommandPayload::Gather {
                    units: vec![UnitId(0)],
                    target: UnitId(1),
                },
            };
            sim.step(&[order]).unwrap();
            for _ in 0..600 {
                sim.step(&[]).unwrap();
            }
            let carried = sim.unit(UnitId(0)).and_then(|v| v.carrying);
            // A lone villager may lose to a boar; it still hunted it.
            let boar_hurt = animal == "wild_boar"
                && sim
                    .unit(UnitId(1))
                    .is_some_and(|a| a.hp < sim.type_of(a).hp);
            assert!(
                boar_hurt || (sim.unit(UnitId(1)).is_none_or(|a| a.hp == 0) && carried.is_some()),
                "{animal} of {owner:?}: killed and carried, got {carried:?}, task {:?}",
                sim.unit(UnitId(0)).map(|v| &v.task)
            );
        }
        // An idle militia with an enemy monk close and an enemy archer
        // further takes the archer, which can hit back.
        let sim2 = Sim::new(
            data.clone(),
            &GameSetup {
                seed: 1,
                players: 2,
                resources: [0; 4],
                civs: vec![CivId(0); 2],
                map: Map::new(40, 40, TerrainId(0)),
                units: vec![
                    at(Some(0), "militia", 10),
                    at(Some(1), "monk", 11),
                    at(Some(1), "archer", 13),
                ],
            },
        )
        .unwrap();
        let i = sim2.index_of(UnitId(0)).unwrap();
        assert_eq!(
            sim2.nearest_enemy(i),
            Some(UnitId(2)),
            "the archer, which fights back"
        );
    }
}
