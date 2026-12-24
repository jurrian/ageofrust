//! Units that do not fight walk away when they are hit, as The Age of Kings'
//! unit AI has them do (`00585060` villagers, `00586b30` carts, `00587470`
//! fishing ships, `005870b0` transports, `00417a40` monks, `00416610` the
//! walk itself). Where this goes further than AoK, see U-FLEE-1.

use oar_core::{Fixed, Phys2};
use oar_data::{Animal, UnitType};

use crate::pathfinding::find_path;
use crate::sim::Sim;
use crate::unit::{Task, UnitId};

/// AoK's unit classes, which pick a unit's AI (`00535ee0`).
const TRADE_COG: i16 = 2;
const VILLAGER: i16 = 4;
const MONK: i16 = 18;
const TRADE_CART: i16 = 19;
const TRANSPORT: i16 = 20;
const FISHING_SHIP: i16 = 21;
const MONK_WITH_RELIC: i16 = 43;
const LIVESTOCK: i16 = 58;

/// How a unit that does not fight takes a blow.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Civilian {
    /// It walks away from its work and takes it up again.
    Villager,
    /// The same, without ever fighting: trade carts and cogs, fishing ships.
    Worker,
    /// It walks away only when it has nothing to do: monks and transports.
    Idler,
    /// The same, and it stays for who came to butcher it.
    Livestock,
}

fn civilian(t: &UnitType) -> Option<Civilian> {
    match t.class {
        VILLAGER => Some(Civilian::Villager),
        TRADE_COG | TRADE_CART | FISHING_SHIP => Some(Civilian::Worker),
        MONK | MONK_WITH_RELIC | TRANSPORT => Some(Civilian::Idler),
        LIVESTOCK => Some(Civilian::Livestock),
        // The sandbox's data has no classes.
        class if class < 0 => {
            if !t.builds.is_empty() {
                Some(Civilian::Villager)
            } else if t.trader.is_some() {
                Some(Civilian::Worker)
            } else if t.converter.is_some() {
                Some(Civilian::Idler)
            } else {
                (t.animal == Some(Animal::Stands)).then_some(Civilian::Livestock)
            }
        }
        _ => None,
    }
}

impl Sim {
    /// What unit `i` does on being hit by `attacker`, who was at `origin`, if
    /// it is one that does not fight. An order to walk, to fight or to go
    /// inside holds (`00585060`).
    pub(crate) fn civilian_hit(&mut self, i: usize, attacker: UnitId, origin: Phys2) {
        let me = self.type_of(&self.units[i]);
        let Some(kind) = civilian(me) else {
            return;
        };
        let armed = me.attack.is_some();
        let works = matches!(
            self.units[i].task,
            Task::Gather { .. }
                | Task::Deliver { .. }
                | Task::Build { .. }
                | Task::Repair { .. }
                | Task::Trade { .. }
        );
        let idle = self.units[i].task == Task::Idle;
        let by = self.index_of(attacker);
        match kind {
            Civilian::Villager | Civilian::Worker if !(idle || works) => return,
            Civilian::Idler | Civilian::Livestock if !idle => return,
            Civilian::Livestock
                if by.is_some_and(|a| self.type_of(&self.units[a]).gatherer.is_some()) =>
            {
                return;
            }
            _ => {}
        }
        // A villager fights a wild animal off instead, unless that animal is
        // its work (`00585060`).
        let wild = by.is_some_and(|a| {
            self.units[a].owner.is_none() && self.type_of(&self.units[a]).animal.is_some()
        });
        let at_it = matches!(self.units[i].task, Task::Gather { site } if site == attacker);
        if wild && at_it {
            return;
        }
        // It keeps what it was at, to take up again.
        self.units[i].work = None;
        if works {
            self.remember_work(i);
        }
        self.units[i].auto_target = false;
        self.units[i].home = None;
        if wild && armed && kind == Civilian::Villager {
            self.units[i].task = Task::Attack { target: attacker };
            self.units[i].path.clear();
            return;
        }
        self.walk_away(i, attacker, origin);
    }

    /// Takes up the work unit `i` left to walk away or to fight, if it left
    /// any.
    pub(crate) fn take_up_work(&mut self, i: usize) {
        let unit = &self.units[i];
        if let (Some(owner), Some(_)) = (unit.owner, unit.work) {
            let id = unit.id;
            self.resume_work(owner, id);
        }
    }

    /// Unit `i` walks twice its speed in tiles straight away from those who
    /// attack it (`00416610`).
    fn walk_away(&mut self, i: usize, attacker: UnitId, origin: Phys2) {
        let Some(speed) = self.type_of(&self.units[i]).speed else {
            return;
        };
        let (me, pos) = (self.units[i].id, self.units[i].pos);
        // Towards the one that struck, and everyone else set on this unit.
        let struck_from = self.unit(attacker).map_or(origin, |a| a.pos);
        let towards = self
            .units
            .iter()
            .filter(|u| u.id != attacker && u.task == Task::Attack { target: me })
            .fold(struck_from - pos, |sum, u| sum + (u.pos - pos));
        let towards = if towards.length() > Fixed::ZERO {
            towards
        } else {
            let mut any = || Fixed::from_int(self.rng.below(201) as i32 - 100);
            Phys2::new(any(), any() + Fixed::ONE / Fixed::from_int(2))
        };
        let step = towards.scale((speed + speed) / towards.length());
        let edge = Fixed::ONE / Fixed::from_int(4);
        let clamp = |v: Fixed, size: u16| v.max(edge).min(Fixed::from_int(i32::from(size)) - edge);
        let (width, height) = (self.map.width(), self.map.height());
        let mut to = pos - step;
        // Where it cannot go, it tries up to 3 tiles around, 5 times.
        for _ in 0..6 {
            let there = Phys2::new(clamp(to.ne, width), clamp(to.se, height));
            if let Some(path) = find_path(&self.grid_of(i), pos, there)
                && !path.is_empty()
            {
                self.units[i].task = Task::Move;
                self.units[i].path = path;
                return;
            }
            let mut shift = || Fixed::from_int(self.rng.below(7) as i32 - 3);
            to = to + Phys2::new(shift(), shift());
        }
        // Nowhere to go: it stays at what it was doing.
        self.units[i].work = None;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::{Fixed, Tile};
    use oar_data::{Animal, CivId, GameData, TerrainId, Trader, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Task, UnitId};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const TREE: UnitTypeId = UnitTypeId(3);
    const HOUSE: UnitTypeId = UnitTypeId(6);
    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);

    fn sandbox() -> GameData {
        GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap()
    }

    fn sim(data: GameData, units: &[(Option<PlayerId>, UnitTypeId, i32, i32)]) -> Sim {
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [500; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(40, 40, TerrainId(0)),
            units: units
                .iter()
                .map(|&(owner, unit_type, ne, se)| StartUnit {
                    owner,
                    unit_type,
                    pos: Tile::new(ne, se).center(),
                })
                .collect(),
        };
        Sim::new(Arc::new(data), &setup).unwrap()
    }

    fn order(sim: &mut Sim, player: PlayerId, payload: CommandPayload) {
        let tick = sim.tick();
        sim.step(&[Command {
            tick,
            player,
            payload,
        }])
        .unwrap();
        assert_eq!(sim.rejections(), []);
    }

    fn attack(sim: &mut Sim, unit: u32, target: u32) {
        order(
            sim,
            P1,
            CommandPayload::Attack {
                units: vec![UnitId(unit)],
                target: UnitId(target),
            },
        );
    }

    fn move_to(sim: &mut Sim, player: PlayerId, unit: u32, ne: i32, se: i32) {
        order(
            sim,
            player,
            CommandPayload::Move {
                units: vec![UnitId(unit)],
                target: Tile::new(ne, se).center(),
            },
        );
    }

    /// Steps until `unit` is hit; its place when it was.
    fn until_hit(sim: &mut Sim, unit: u32) {
        let hp = sim.unit(UnitId(unit)).unwrap().hp;
        for _ in 0..600 {
            sim.step(&[]).unwrap();
            if sim.unit(UnitId(unit)).unwrap().hp < hp {
                return;
            }
        }
        panic!("never hit");
    }

    fn task(sim: &Sim, unit: u32) -> Task {
        sim.unit(UnitId(unit)).unwrap().task()
    }

    fn run(sim: &mut Sim, ticks: u32) {
        for _ in 0..ticks {
            sim.step(&[]).unwrap();
        }
    }

    #[test]
    fn a_working_villager_that_is_hit_walks_away_and_goes_back_to_work() {
        let mut sim = sim(
            sandbox(),
            &[
                (Some(P0), VILLAGER, 10, 10),
                (None, TREE, 9, 10),
                (Some(P1), MILITIA, 14, 10),
            ],
        );
        order(
            &mut sim,
            P0,
            CommandPayload::Gather {
                units: vec![UnitId(0)],
                target: UnitId(1),
            },
        );
        run(&mut sim, 40);
        attack(&mut sim, 2, 0);
        until_hit(&mut sim, 0);
        assert_eq!(task(&sim, 0), Task::Move);
        let from = sim.unit(UnitId(0)).unwrap().pos;
        let to = *sim.unit(UnitId(0)).unwrap().path().last().unwrap();
        let militia = sim.unit(UnitId(2)).unwrap().pos;
        // Twice its speed (AoK's `00416610`), away from the attacker.
        let speed = sim.data().unit_type(VILLAGER).speed.unwrap();
        let off = (to - from).length() - speed - speed;
        assert!(off.raw().abs() < Fixed::from_ratio(1, 10).raw(), "{off:?}");
        assert!((to - militia).length() > (from - militia).length());
        move_to(&mut sim, P1, 2, 30, 30);
        run(&mut sim, 200);
        assert_eq!(task(&sim, 0), Task::Gather { site: UnitId(1) });
    }

    #[test]
    fn a_players_order_holds_through_blows_and_replaces_the_walk_away() {
        let mut sim = sim(
            sandbox(),
            &[
                (Some(P0), VILLAGER, 10, 10),
                (Some(P1), MILITIA, 11, 10),
                (None, TREE, 9, 10),
            ],
        );
        // Walking where it was sent.
        move_to(&mut sim, P0, 0, 10, 30);
        attack(&mut sim, 1, 0);
        until_hit(&mut sim, 0);
        let end = *sim.unit(UnitId(0)).unwrap().path().last().unwrap();
        assert_eq!(end, Tile::new(10, 30).center());
        // Fighting back.
        order(
            &mut sim,
            P0,
            CommandPayload::Attack {
                units: vec![UnitId(0)],
                target: UnitId(1),
            },
        );
        until_hit(&mut sim, 0);
        assert_eq!(task(&sim, 0), Task::Attack { target: UnitId(1) });
        // An order while it walks away is the last word.
        order(
            &mut sim,
            P0,
            CommandPayload::Gather {
                units: vec![UnitId(0)],
                target: UnitId(2),
            },
        );
        until_hit(&mut sim, 0);
        assert_eq!(task(&sim, 0), Task::Move);
        // The militia leaves another way, so it does not shoulder the villager.
        move_to(&mut sim, P1, 1, 30, 4);
        move_to(&mut sim, P0, 0, 20, 20);
        run(&mut sim, 600);
        assert_eq!(task(&sim, 0), Task::Idle);
        assert_eq!(sim.unit(UnitId(0)).unwrap().pos, Tile::new(20, 20).center());
    }

    #[test]
    fn carts_monks_and_livestock_walk_away_too() {
        let mut data = sandbox();
        // A cart between a house and another player's, a monk, and a sheep.
        let mut cart = data.unit_types[0].clone();
        cart.name = "cart".into();
        cart.class = 19;
        cart.trader = Some(Trader {
            between: data.unit_types[6].name.clone(),
            rate: Fixed::ONE,
            divisor: Fixed::ONE,
        });
        let mut monk = data.unit_types[0].clone();
        monk.name = "monk".into();
        monk.class = 18;
        let mut sheep = data.unit_types[0].clone();
        sheep.name = "sheep".into();
        sheep.class = 58;
        sheep.animal = Some(Animal::Stands);
        sheep.attack = None;
        sheep.gatherer = None;
        let first = data.unit_types.len() as u16;
        data.unit_types.extend([cart, monk, sheep]);
        let (cart, monk, sheep) = (
            UnitTypeId(first),
            UnitTypeId(first + 1),
            UnitTypeId(first + 2),
        );
        let mut sim = sim(
            data,
            &[
                (Some(P0), cart, 10, 10),
                (Some(P0), HOUSE, 2, 10),
                (Some(P1), HOUSE, 30, 30),
                (Some(P0), monk, 10, 20),
                (Some(P0), sheep, 20, 10),
                (Some(P1), MILITIA, 11, 10),
                (Some(P1), MILITIA, 11, 20),
                (Some(P1), MILITIA, 21, 10),
                (Some(P0), VILLAGER, 20, 12),
            ],
        );
        order(
            &mut sim,
            P0,
            CommandPayload::Trade {
                units: vec![UnitId(0)],
                market: UnitId(2),
            },
        );
        for (militia, target) in [(5, 0), (6, 3), (7, 4)] {
            attack(&mut sim, militia, target);
        }
        until_hit(&mut sim, 0);
        assert_eq!(task(&sim, 0), Task::Move);
        for (k, militia) in [5, 6, 7].into_iter().enumerate() {
            move_to(&mut sim, P1, militia, 39, 2 + k as i32);
        }
        run(&mut sim, 100);
        assert!(matches!(task(&sim, 0), Task::Trade { .. }), "on its round");
        assert!(sim.unit(UnitId(3)).unwrap().pos != Tile::new(10, 20).center());
        assert!(sim.unit(UnitId(4)).unwrap().pos != Tile::new(20, 10).center());

        // A sheep stays for its butcher.
        let stood = sim.unit(UnitId(4)).unwrap().pos;
        sim.strike(4, 1, UnitId(8), Tile::new(20, 12).center());
        assert_eq!(task(&sim, 4), Task::Idle);
        assert_eq!(sim.unit(UnitId(4)).unwrap().pos, stood);
    }

    #[test]
    fn a_villager_fights_a_wild_animal_off_and_then_works_on() {
        let mut data = sandbox();
        let mut wolf = data.unit_types[1].clone();
        wolf.name = "wolf".into();
        wolf.hp = 8;
        wolf.animal = Some(Animal::FightsBack);
        let id = UnitTypeId(data.unit_types.len() as u16);
        data.unit_types.push(wolf);
        let mut sim = sim(
            data,
            &[
                (Some(P0), VILLAGER, 10, 10),
                (None, TREE, 9, 10),
                (None, id, 11, 10),
            ],
        );
        order(
            &mut sim,
            P0,
            CommandPayload::Gather {
                units: vec![UnitId(0)],
                target: UnitId(1),
            },
        );
        run(&mut sim, 40);
        sim.strike(0, 1, UnitId(2), Tile::new(11, 10).center());
        assert_eq!(task(&sim, 0), Task::Attack { target: UnitId(2) });
        // Three blows, one every 2 s.
        run(&mut sim, 130);
        assert!(sim.unit(UnitId(2)).is_none(), "the wolf is dead");
        assert_eq!(task(&sim, 0), Task::Gather { site: UnitId(1) });
    }
}
