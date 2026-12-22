//! Tests of hunting: prey that flees, a boar that fights back, carcasses that
//! hold the food and decay, and the hunter's meat rate.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, Rejection};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Task, UnitId};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const P0: PlayerId = PlayerId(0);

    /// The sandbox with a deer, a boar and their carcasses (appended, so the
    /// ids of the others stay), and a villager that hunts and carries 100.
    fn data(carcass_lifetime: &str) -> Arc<GameData> {
        let animals = format!(
            "        (name: \"deer\", default_armor: 0, hp: 5, speed: 0.737, radius: 0.3, line_of_sight: 2,
            armor: [(class: \"melee\", amount: 0), (class: \"pierce\", amount: 0)],
            animal: Flees, carcass_food: 100, leaves: \"deer_carcass\"),
        (name: \"boar\", default_armor: 0, hp: 75, speed: 0.8, radius: 0.5, line_of_sight: 4,
            armor: [(class: \"melee\", amount: 0), (class: \"pierce\", amount: 0)],
            attack: (hits: [(class: \"melee\", amount: 7)], range: 0, reload: 2),
            animal: FightsBack, leaves: \"boar_carcass\"),
        (name: \"sheep\", default_armor: 0, hp: 7, speed: 0.7, radius: 0.3,
            armor: [(class: \"melee\", amount: 0), (class: \"pierce\", amount: 0)],
            animal: Stands, carcass_food: 100, leaves: \"deer_carcass\"),
        (name: \"deer_carcass\", default_armor: 0, hp: 1, radius: 0.3,
            supply: (kind: Food, amount: 140), lifetime: {carcass_lifetime}),
        (name: \"boar_carcass\", default_armor: 0, hp: 1, radius: 0.5,
            supply: (kind: Food, amount: 340), lifetime: {carcass_lifetime}),
    ],\n    techs: ["
        );
        let text = include_str!("../../../assets/sandbox.ron")
            .replacen("    ],\n    techs: [", &animals, 1)
            .replacen(
                "capacity: 10,",
                "capacity: 100, hunt: (hits: [(class: \"melee\", amount: 3)], ranged: true, range: 3, reload: 2), hunt_rate: 0.41,",
                1,
            );
        Arc::new(GameData::from_ron(&text).unwrap())
    }

    fn id(data: &GameData, name: &str) -> UnitTypeId {
        data.unit_type_id(name).unwrap()
    }

    fn sim_of(data: &Arc<GameData>, units: &[(Option<PlayerId>, UnitTypeId, i32, i32)]) -> Sim {
        let setup = GameSetup {
            seed: 5,
            players: 1,
            resources: [0; 4],
            civs: vec![CivId(0)],
            map: Map::new(30, 30, TerrainId(0)),
            units: units
                .iter()
                .map(|&(owner, unit_type, ne, se)| StartUnit {
                    owner,
                    unit_type,
                    pos: Tile::new(ne, se).center(),
                })
                .collect(),
        };
        Sim::new(data.clone(), &setup).unwrap()
    }

    fn gather(units: &[u32], target: u32) -> Vec<Command> {
        vec![Command {
            tick: 0,
            player: P0,
            payload: CommandPayload::Gather {
                units: units.iter().map(|&u| UnitId(u)).collect(),
                target: UnitId(target),
            },
        }]
    }

    fn of_type<'a>(sim: &'a Sim, name: &str) -> Vec<&'a crate::unit::Unit> {
        let t = id(sim.data(), name);
        sim.units().iter().filter(|u| u.unit_type == t).collect()
    }

    fn run(sim: &mut Sim, ticks: u32) {
        for _ in 0..ticks {
            sim.step(&[]).unwrap();
        }
    }

    #[test]
    fn a_hunter_shoots_a_deer_from_range_the_deer_runs_and_a_carcass_is_left() {
        let data = data("300");
        let deer = id(&data, "deer");
        let mut sim = sim_of(&data, &[(Some(P0), VILLAGER, 5, 5), (None, deer, 10, 5)]);
        sim.step(&gather(&[0], 1)).unwrap();
        let (mut hit_at, mut moved_after_hit) = (None, false);
        for _ in 0..600 {
            sim.step(&[]).unwrap();
            let Some(d) = sim.unit(UnitId(1)) else { break };
            if hit_at.is_none() && d.hp < 5 {
                hit_at = Some(sim.unit(UnitId(0)).unwrap().pos);
                let gap = (d.pos - hit_at.unwrap()).length();
                assert!(
                    gap > oar_core::Fixed::from_int(2),
                    "shot from range: {gap:?}"
                );
                assert_eq!(d.hp, 2, "3 damage against no armour");
            }
            if hit_at.is_some() && matches!(d.task, Task::Move) {
                moved_after_hit = true;
            }
        }
        assert!(hit_at.is_some(), "the deer was hit");
        assert!(moved_after_hit, "the hit deer ran");
        assert!(sim.unit(UnitId(1)).is_none(), "the deer is dead");
        let carcasses = of_type(&sim, "deer_carcass");
        assert_eq!(carcasses.len(), 1);
        assert_eq!(
            carcasses[0].supply_left,
            Some(100),
            "the deer's own food, not the carcass type's 140"
        );
        assert_eq!(carcasses[0].owner, None);
        let villager = sim.unit(UnitId(0)).unwrap();
        assert_eq!(
            villager.task,
            Task::Gather {
                site: carcasses[0].id
            },
            "the hunter goes on to the meat"
        );
    }

    #[test]
    fn meat_comes_at_the_hunters_rate_and_the_carcass_holds_the_food() {
        let data = data("300");
        let carcass = id(&data, "deer_carcass");
        let mut sim = sim_of(&data, &[(Some(P0), VILLAGER, 5, 5), (None, carcass, 6, 5)]);
        assert_eq!(sim.unit(UnitId(1)).unwrap().supply_left, Some(140));
        sim.step(&gather(&[0], 1)).unwrap();
        run(&mut sim, 60); // arrives
        let carried = |sim: &Sim| {
            sim.unit(UnitId(0))
                .unwrap()
                .carrying
                .map_or(0, |c| c.1.raw())
        };
        let before = carried(&sim);
        run(&mut sim, 100); // 5 seconds
        let gained = carried(&sim) - before;
        // 0.41 a second for 5 seconds; the forager's 0.31 would give 1.55.
        let expected = oar_core::Fixed::from_ratio(205, 100).raw();
        assert!(
            (gained - expected).abs() < 3000,
            "gained {gained}, expected {expected}"
        );
    }

    #[test]
    fn a_sheep_stands_still_while_it_is_shot_and_leaves_its_meat() {
        let data = data("300");
        let sheep = id(&data, "sheep");
        let mut sim = sim_of(&data, &[(Some(P0), VILLAGER, 5, 5), (None, sheep, 9, 5)]);
        let spot = sim.unit(UnitId(1)).unwrap().pos;
        sim.step(&gather(&[0], 1)).unwrap();
        for _ in 0..400 {
            sim.step(&[]).unwrap();
            if let Some(s) = sim.unit(UnitId(1)) {
                assert_eq!(s.pos, spot, "it does not run");
                assert!(!matches!(s.task, Task::Move | Task::Attack { .. }));
            }
        }
        assert!(sim.unit(UnitId(1)).is_none(), "7 hp: three shots");
        let carcasses = of_type(&sim, "deer_carcass");
        assert_eq!(carcasses.len(), 1);
        assert_eq!(carcasses[0].pos, spot);
        assert_eq!(carcasses[0].supply_left.map(|n| n <= 100), Some(true));
    }

    #[test]
    fn a_villager_slaughters_its_own_sheep_and_gathers_the_meat() {
        // A player's start sheep belong to the player, not to gaia.
        let data = data("300");
        let sheep = id(&data, "sheep");
        let mut sim = sim_of(
            &data,
            &[(Some(P0), VILLAGER, 5, 5), (Some(P0), sheep, 9, 5)],
        );
        sim.step(&gather(&[0], 1)).unwrap();
        assert!(sim.rejections().is_empty(), "{:?}", sim.rejections());
        run(&mut sim, 400);
        assert!(sim.unit(UnitId(1)).is_none(), "the sheep is dead");
        let carried = sim
            .unit(UnitId(0))
            .unwrap()
            .carrying
            .map_or(0, |c| c.1.raw());
        assert!(carried > 0, "the villager gathered from the carcass");
    }

    #[test]
    fn a_boar_fights_back_against_its_hunter() {
        let data = data("300");
        let boar = id(&data, "boar");
        let mut sim = sim_of(&data, &[(Some(P0), VILLAGER, 5, 5), (None, boar, 9, 5)]);
        sim.step(&gather(&[0], 1)).unwrap();
        for _ in 0..400 {
            sim.step(&[]).unwrap();
            if sim.unit(UnitId(1)).is_some_and(|b| b.hp < 75) {
                break;
            }
        }
        let b = sim.unit(UnitId(1)).unwrap();
        assert_eq!(b.task, Task::Attack { target: UnitId(0) });
        run(&mut sim, 400);
        assert!(
            sim.unit(UnitId(0)).is_none_or(|v| v.hp < 25),
            "the boar hurt the villager"
        );
    }

    #[test]
    fn soldiers_kill_prey_but_do_not_gather_it_and_others_cannot_hunt() {
        let data = data("300");
        let deer = id(&data, "deer");
        let mut sim = sim_of(
            &data,
            &[
                (Some(P0), MILITIA, 5, 5),
                (None, deer, 6, 5),
                (Some(P0), VILLAGER, 20, 20),
            ],
        );
        // A militia cannot be sent to gather from a live deer: it has no hunt.
        sim.step(&gather(&[0], 1)).unwrap();
        assert!(
            sim.rejections()
                .iter()
                .any(|r| r.reason == Rejection::CannotGather(UnitId(0)))
        );
        // It can attack it, and then does not gather what it killed.
        let attack = vec![Command {
            tick: sim.tick(),
            player: P0,
            payload: CommandPayload::Attack {
                units: vec![UnitId(0)],
                target: UnitId(1),
            },
        }];
        sim.step(&attack).unwrap();
        run(&mut sim, 400);
        assert!(sim.unit(UnitId(1)).is_none(), "the deer is dead");
        assert_eq!(of_type(&sim, "deer_carcass").len(), 1);
        assert_eq!(sim.unit(UnitId(0)).unwrap().task, Task::Idle);
    }

    #[test]
    fn a_carcass_nobody_eats_rots_away() {
        let data = data("2");
        let carcass = id(&data, "deer_carcass");
        let mut sim = sim_of(
            &data,
            &[(Some(P0), VILLAGER, 5, 5), (None, carcass, 12, 12)],
        );
        run(&mut sim, 39);
        assert_eq!(of_type(&sim, "deer_carcass").len(), 1);
        run(&mut sim, 3);
        assert!(
            of_type(&sim, "deer_carcass").is_empty(),
            "rotted after 2 seconds"
        );
    }

    #[test]
    fn a_hunt_in_progress_survives_a_save() {
        let data = data("300");
        let deer = id(&data, "deer");
        let mut sim = sim_of(&data, &[(Some(P0), VILLAGER, 5, 5), (None, deer, 10, 5)]);
        sim.step(&gather(&[0], 1)).unwrap();
        // Until the deer has been hit and runs.
        while sim.unit(UnitId(1)).is_none_or(|d| d.hp == 5) {
            sim.step(&[]).unwrap();
        }
        run(&mut sim, 5);
        let mut restored = Sim::from_save(data, &sim.to_save()).unwrap();
        assert_eq!(restored.checksum(), sim.checksum());
        for _ in 0..300 {
            sim.step(&[]).unwrap();
            restored.step(&[]).unwrap();
            assert_eq!(restored.checksum(), sim.checksum());
        }
    }

    /// The sandbox with AoK's carcasses: game that rots 1 food a second and
    /// livestock that rots too, a hunter that carries 35 and a shepherd's
    /// rate of 0.33.
    fn rotting_data() -> Arc<GameData> {
        let carcasses = "        (name: \"game\", default_armor: 0, hp: 1, radius: 0.3,
            supply: (kind: Food, amount: 140), carcass: (rot: 1)),
        (name: \"mutton\", default_armor: 0, hp: 1, radius: 0.3,
            supply: (kind: Food, amount: 100), carcass: (rot: 0.25, herded: true)),
    ],\n    techs: [";
        let text = include_str!("../../../assets/sandbox.ron")
            .replacen("    ],\n    techs: [", carcasses, 1)
            .replacen(
                "capacity: 10,",
                "capacity: 10, hunt_capacity: 35, hunt_rate: 0.41, herd_rate: 0.33,",
                1,
            );
        Arc::new(GameData::from_ron(&text).unwrap())
    }

    #[test]
    fn a_gatherer_whose_carcass_is_gone_goes_on_to_the_next_animal_nearby() {
        let data = data("300");
        let (sheep, carcass) = (id(&data, "sheep"), id(&data, "deer_carcass"));
        let mut sim = sim_of(
            &data,
            &[
                (Some(P0), VILLAGER, 5, 5),
                (Some(P0), sheep, 8, 5),
                (None, carcass, 6, 5),
                (None, sheep, 20, 20),
            ],
        );
        sim.units[2].supply_left = Some(1);
        sim.step(&gather(&[0], 2)).unwrap();
        run(&mut sim, 600);
        assert!(sim.unit(UnitId(1)).is_none(), "the sheep nearby was killed");
        assert!(sim.unit(UnitId(3)).is_some(), "the one far away was left");
        let carried = sim
            .unit(UnitId(0))
            .unwrap()
            .carrying
            .map_or(0, |c| c.1.raw());
        assert!(carried > 1 << 16, "it gathered on from the second carcass");
    }

    #[test]
    fn a_carcass_rots_while_it_lies_and_goes_when_its_food_is_gone() {
        let data = rotting_data();
        let game = id(&data, "game");
        let mut sim = sim_of(&data, &[(Some(P0), VILLAGER, 5, 5), (None, game, 12, 12)]);
        run(&mut sim, 200);
        assert_eq!(sim.unit(UnitId(1)).unwrap().supply_left, Some(130));
        run(&mut sim, 130 * 20);
        assert!(of_type(&sim, "game").is_empty(), "rotted away");
    }

    #[test]
    fn a_hunter_carries_its_own_load_and_a_shepherd_herds_at_its_rate() {
        let data = rotting_data();
        let (game, mutton) = (id(&data, "game"), id(&data, "mutton"));
        let mut sim = sim_of(
            &data,
            &[
                (Some(P0), VILLAGER, 5, 5),
                (None, game, 6, 5),
                (Some(P0), VILLAGER, 5, 8),
                (None, mutton, 6, 8),
            ],
        );
        sim.step(&gather(&[0], 1)).unwrap();
        let tick = sim.tick();
        sim.step(&[Command {
            tick,
            ..gather(&[2], 3).remove(0)
        }])
        .unwrap();
        let carried = |sim: &Sim, v: u32| sim.unit(UnitId(v)).unwrap().carrying.map(|c| c.1);
        run(&mut sim, 40); // both arrive
        let before = carried(&sim, 2).unwrap_or_default();
        run(&mut sim, 200); // 10 seconds
        let herded = carried(&sim, 2).unwrap_or_default() - before;
        let expected = oar_core::Fixed::from_ratio(33, 10);
        assert!((herded - expected).raw().abs() < 1000, "{herded:?}");
        run(&mut sim, 1000); // the hunter fills up past 10
        assert!(carried(&sim, 0).is_some_and(|c| c > oar_core::Fixed::from_int(10)));
    }
}
