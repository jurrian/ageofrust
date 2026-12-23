//! A skirmish AI: a pure function from the simulation to one player's
//! commands, the same wherever it runs.

#![deny(clippy::float_arithmetic)]

use oar_core::{Phys2, Tile};
use oar_data::{ResourceKind, UnitTypeId};
use oar_sim::{CommandPayload, PlayerId, Sim, Task, Unit, UnitId};

/// How many ticks pass between two calls of [`think`] in a game.
pub const THINK_EVERY: u64 = 10;

/// Whether `player` thinks at `tick`: every [`THINK_EVERY`] ticks, each
/// player on its own tick, so no frame carries every player's thinking.
pub fn thinks_at(player: PlayerId, tick: u64) -> bool {
    (tick + u64::from(player.0)).is_multiple_of(THINK_EVERY)
}

/// The share of villagers each resource should have early on, in percent:
/// food for more villagers, wood for houses.
const OPENING: [(ResourceKind, i64); 4] = [
    (ResourceKind::Food, 60),
    (ResourceKind::Wood, 40),
    (ResourceKind::Gold, 0),
    (ResourceKind::Stone, 0),
];

/// The opening lasts until this many villagers.
const OPENING_UNTIL: usize = 10;

/// The share of villagers each resource should have later, in percent.
const TARGETS: [(ResourceKind, i64); 4] = [
    (ResourceKind::Food, 45),
    (ResourceKind::Wood, 35),
    (ResourceKind::Gold, 15),
    (ResourceKind::Stone, 5),
];

const MAX_VILLAGERS: usize = 30;
/// Wild food this close to the town centre, in tiles, keeps the AI from farming.
const WILD_FOOD_RADIUS: i64 = 12;
/// A stock this large needs no more gatherers for now.
const PLENTY: u32 = 400;
const BARRACKS_AT: usize = 10;
const RANGE_AT: usize = 16;
const FEUDAL_AT: usize = 20;
const ATTACK_WITH: usize = 6;
/// Enemies this close to the town centre, in tiles, are attacked by every soldier.
const DEFEND_RADIUS: i64 = 10;
/// Food kept for villagers while training soldiers, until this many villagers.
const FOOD_RESERVE: u32 = 50;
const RESERVE_UNTIL: usize = 15;

/// Squared distance between two positions, in 1/256 tiles squared.
fn distance2(a: Phys2, b: Phys2) -> i64 {
    let d = |x: oar_core::Fixed, y: oar_core::Fixed| (x - y).raw() >> 8;
    d(a.ne, b.ne).pow(2) + d(a.se, b.se).pow(2)
}

fn tiles2(tiles: i64) -> i64 {
    (tiles * 256).pow(2)
}

struct Mind<'a> {
    sim: &'a Sim,
    player: PlayerId,
    commands: Vec<CommandPayload>,
}

impl<'a> Mind<'a> {
    fn id(&self, name: &str) -> Option<UnitTypeId> {
        self.sim.data().unit_type_id(name)
    }

    fn own(&self, name: &str) -> Vec<&'a Unit> {
        let Some(id) = self.id(name) else {
            return Vec::new();
        };
        self.sim
            .units()
            .iter()
            .filter(|u| u.owner == Some(self.player) && u.unit_type == id)
            .collect()
    }

    fn affordable(&self, unit_type: UnitTypeId, keep_food: u32) -> bool {
        let cost = self
            .sim
            .unit_type(Some(self.player), unit_type)
            .cost
            .as_array();
        let have = self.sim.stockpile(self.player);
        let mut need = cost;
        need[0] += keep_food;
        have.iter().zip(need).all(|(&h, n)| h >= n)
    }

    fn can_make(&self, unit_type: UnitTypeId) -> bool {
        self.sim.is_available(self.player, unit_type)
            && self.sim.meets_requirements(self.player, unit_type)
    }

    /// Whether this player's villagers may gather `u`: Gaia's resources and
    /// its own finished farms that nobody works.
    fn gatherable(&self, u: &Unit) -> bool {
        u.supply_left.is_some_and(|n| n > 0)
            && (u.owner.is_none() || (u.owner == Some(self.player) && u.is_complete()))
            && !self.sim.is_worked_farm(u.id)
    }

    /// Whether `u` is live prey that flees: food a villager can hunt without a
    /// fight. Boars and elk fight back, so the AI leaves them alone.
    fn prey(&self, u: &Unit) -> bool {
        u.owner.is_none() && u.hp > 0 && self.sim.type_of(u).animal == Some(oar_data::Animal::Flees)
    }

    /// Whether the villager can hunt.
    fn hunts(&self, villager: &Unit) -> bool {
        self.sim
            .type_of(villager)
            .gatherer
            .as_ref()
            .is_some_and(|g| g.hunt.is_some())
    }

    /// Reseeds its farms that ran dry, as far as the stockpile pays; true
    /// if it did.
    fn reseed_farms(&mut self) -> bool {
        let mut budget = self.sim.stockpile(self.player);
        let mut any = false;
        for farm in self.own("farm") {
            if !farm.is_complete() || farm.supply_left != Some(0) {
                continue;
            }
            let cost = self.sim.type_of(farm).cost.as_array();
            if budget.iter().zip(cost).any(|(&have, need)| have < need) {
                continue;
            }
            for (have, need) in budget.iter_mut().zip(cost) {
                *have -= need;
            }
            self.commands.push(CommandPayload::Reseed { farm: farm.id });
            any = true;
        }
        any
    }

    /// Reseeds emptied farms, else builds a farm when no wild food is left
    /// near the town centre and fewer farms stand than half the villagers.
    fn farm(&mut self, villagers: &[&Unit], centre: Option<&Unit>) {
        let (Some(_), Some(centre)) = (self.id("farm"), centre) else {
            return;
        };
        if self.reseed_farms() {
            return;
        }
        let wild_food = self.sim.units().iter().any(|u| {
            u.owner.is_none()
                && (u.supply_left.is_some_and(|n| n > 0)
                    && self
                        .sim
                        .type_of(u)
                        .supply
                        .is_some_and(|s| s.kind == ResourceKind::Food)
                    || self.prey(u))
                && distance2(u.pos, centre.pos) <= tiles2(WILD_FOOD_RADIUS)
        });
        let farms = self.own("farm");
        if wild_food
            || farms.len() * 2 >= villagers.len().max(2)
            || farms.iter().any(|f| !f.is_complete())
        {
            return;
        }
        self.build("farm", villagers, Some(centre));
    }

    /// What a villager gathers now, if anything.
    fn gathering(&self, unit: &Unit) -> Option<ResourceKind> {
        match unit.task() {
            Task::Gather { site } => self
                .sim
                .unit(site)
                .and_then(|s| self.sim.type_of(s).supply)
                .map(|s| s.kind),
            Task::Deliver { .. } => unit.carrying.map(|(kind, _)| kind),
            // Hunting prey is food work.
            Task::Attack { target } => self
                .sim
                .unit(target)
                .filter(|t| self.prey(t))
                .map(|_| ResourceKind::Food),
            _ => None,
        }
    }

    fn gather(&mut self, villagers: &[&Unit]) {
        let mut counts = [0i64; 4];
        for v in villagers {
            if let Some(kind) = self.gathering(v) {
                counts[kind.index()] += 1;
            }
        }
        let total = villagers.len() as i64;
        // Each kind's sites, listed the first time a villager needs one.
        let mut sites: [Option<Vec<&Unit>>; 4] = Default::default();
        for v in villagers
            .iter()
            .filter(|v| v.task() == Task::Idle && !v.is_moving())
        {
            // Resources furthest below their share first.
            let stock = self.sim.stockpile(self.player);
            let shares = if villagers.len() < OPENING_UNTIL {
                OPENING
            } else {
                TARGETS
            };
            let mut order = shares.map(|(kind, share)| {
                (
                    kind,
                    if stock[kind.index()] > PLENTY {
                        0
                    } else {
                        share
                    },
                )
            });
            order.sort_by_key(|&(kind, share)| -(share * total - counts[kind.index()] * 100));
            let site = order.iter().find_map(|&(kind, _)| {
                sites[kind.index()]
                    .get_or_insert_with(|| {
                        self.sim
                            .units()
                            .iter()
                            .filter(|u| {
                                self.gatherable(u)
                                    && self
                                        .sim
                                        .type_of(u)
                                        .supply
                                        .is_some_and(|s| s.kind == kind)
                                    // Prey is food for villagers that hunt.
                                    || kind == ResourceKind::Food
                                        && self.prey(u)
                                        && self.hunts(v)
                            })
                            .collect()
                    })
                    .iter()
                    .min_by_key(|u| (distance2(u.pos, v.pos), u.id))
                    .map(|u| (kind, u.id))
            });
            if let Some((kind, site)) = site {
                counts[kind.index()] += 1;
                self.commands.push(CommandPayload::Gather {
                    units: vec![v.id],
                    target: site,
                });
            }
        }
    }

    /// A tile near `centre` where `unit_type` can be placed.
    fn place_near(&self, unit_type: UnitTypeId, centre: Tile) -> Option<Tile> {
        (4..=15).find_map(|r: i32| {
            let ring = (-r..=r).flat_map(move |d| [(d, -r), (d, r), (-r, d), (r, d)]);
            ring.map(|(dn, ds)| Tile::new(centre.ne + dn, centre.se + ds))
                .find(|&t| self.sim.can_place(unit_type, t))
        })
    }

    fn build(&mut self, name: &str, villagers: &[&Unit], centre: Option<&Unit>) {
        let (Some(unit_type), Some(centre)) = (self.id(name), centre) else {
            return;
        };
        if !self.can_make(unit_type) || !self.affordable(unit_type, 0) {
            return;
        }
        let Some(at) = self.place_near(unit_type, centre.pos.tile()) else {
            return;
        };
        let builder = villagers
            .iter()
            .min_by_key(|v| (distance2(v.pos, centre.pos), v.id));
        if let Some(builder) = builder {
            self.commands.push(CommandPayload::Build {
                units: vec![builder.id],
                unit_type,
                at,
            });
        }
    }

    /// Builds a drop site for `kind` next to the nearest such resource when
    /// at least `at` villagers gather it and there is no drop site for it
    /// within 8 tiles of that resource.
    fn drop_site(
        &mut self,
        name: &str,
        kinds: &[ResourceKind],
        villagers: &[&Unit],
        at: usize,
        centre: Option<&Unit>,
    ) {
        let Some(unit_type) = self.id(name) else {
            return;
        };
        let gatherers: Vec<&&Unit> = villagers
            .iter()
            .filter(|v| self.gathering(v).is_some_and(|k| kinds.contains(&k)))
            .collect();
        if gatherers.len() < at || !self.can_make(unit_type) || !self.affordable(unit_type, 0) {
            return;
        }
        let Some(centre) = centre else { return };
        let resource = self
            .sim
            .units()
            .iter()
            .filter(|u| u.owner.is_none() && u.supply_left.is_some_and(|n| n > 0))
            .filter(|u| {
                self.sim
                    .type_of(u)
                    .supply
                    .is_some_and(|s| kinds.contains(&s.kind))
            })
            .min_by_key(|u| (distance2(u.pos, centre.pos), u.id));
        let Some(resource) = resource else { return };
        let served = self.sim.units().iter().any(|u| {
            u.owner == Some(self.player)
                && kinds
                    .iter()
                    .all(|k| self.sim.type_of(u).dropsite.contains(k))
                && distance2(u.pos, resource.pos) <= tiles2(8)
        });
        if served || self.own(name).iter().any(|u| !u.is_complete()) {
            return;
        }
        let near = resource.pos.tile();
        let at_tile = (2..=6).find_map(|r: i32| {
            let ring = (-r..=r).flat_map(move |d| [(d, -r), (d, r), (-r, d), (r, d)]);
            ring.map(|(dn, ds)| Tile::new(near.ne + dn, near.se + ds))
                .find(|&t| self.sim.can_place(unit_type, t))
        });
        let builder = gatherers
            .iter()
            .min_by_key(|v| (distance2(v.pos, resource.pos), v.id));
        if let (Some(at), Some(builder)) = (at_tile, builder) {
            self.commands.push(CommandPayload::Build {
                units: vec![builder.id],
                unit_type,
                at,
            });
        }
    }

    fn train(&mut self, building: &Unit, unit_type: UnitTypeId, keep_food: u32) {
        let (used, space) = self.sim.population(self.player);
        if building.is_complete()
            && building.queue().is_empty()
            && used < space
            && self.can_make(unit_type)
            && self.affordable(unit_type, keep_food)
        {
            self.commands.push(CommandPayload::Train {
                building: building.id,
                unit_type,
            });
        }
    }

    fn fight(&mut self, soldiers: &[&Unit], centre: Option<&Unit>) {
        let enemy = |u: &&Unit| u.owner.is_some_and(|o| o != self.player);
        let enemies: Vec<&Unit> = self.sim.units().iter().filter(enemy).collect();
        // Defend: enemies near the town centre draw every soldier.
        if let Some(centre) = centre {
            let threat = enemies
                .iter()
                .filter(|e| distance2(e.pos, centre.pos) <= tiles2(DEFEND_RADIUS))
                .min_by_key(|e| (distance2(e.pos, centre.pos), e.id));
            if let Some(threat) = threat {
                let units: Vec<UnitId> = soldiers
                    .iter()
                    .filter(|s| s.task() != (Task::Attack { target: threat.id }))
                    .map(|s| s.id)
                    .collect();
                if !units.is_empty() {
                    self.commands.push(CommandPayload::Attack {
                        units,
                        target: threat.id,
                    });
                }
                return;
            }
        }
        if soldiers.len() < ATTACK_WITH {
            return;
        }
        for s in soldiers
            .iter()
            .filter(|s| s.task() == Task::Idle && !s.is_moving())
        {
            let building = enemies
                .iter()
                .filter(|e| self.sim.type_of(e).footprint.is_some())
                .min_by_key(|e| (distance2(e.pos, s.pos), e.id));
            let target = building.or_else(|| {
                enemies
                    .iter()
                    .min_by_key(|e| (distance2(e.pos, s.pos), e.id))
            });
            if let Some(target) = target {
                self.commands.push(CommandPayload::Attack {
                    units: vec![s.id],
                    target: target.id,
                });
            }
        }
    }
}

/// The commands `player`'s AI gives now. Call it every [`THINK_EVERY`]
/// ticks; it keeps no state, so its commands depend only on the simulation.
pub fn think(sim: &Sim, player: PlayerId) -> Vec<CommandPayload> {
    if sim.is_defeated(player) {
        return Vec::new();
    }
    let mut mind = Mind {
        sim,
        player,
        commands: Vec::new(),
    };
    let villagers = mind.own("villager");
    let centres = mind.own("town_center");
    let centre = centres.iter().copied().find(|c| c.is_complete());
    mind.gather(&villagers);

    // Once the Feudal Age is within reach, the food for it is not spent on
    // units.
    let saving = sim
        .data()
        .tech_id("feudal_age")
        .filter(|&t| {
            villagers.len() >= FEUDAL_AT
                && !sim.has_researched(player, t)
                && sim.requirements_met(player, t)
        })
        .map_or(0, |t| sim.data().tech(t).cost.food);
    if let (Some(centre), Some(villager)) = (centre, mind.id("villager"))
        && villagers.len() < MAX_VILLAGERS
    {
        mind.train(centre, villager, saving);
    }
    let (used, space) = sim.population(player);
    let building = |list: &[&Unit]| list.iter().any(|u| !u.is_complete());
    if space.saturating_sub(used) <= 2 && space < 200 && !building(&mind.own("house")) {
        mind.build("house", &villagers, centre);
    }
    mind.farm(&villagers, centre);
    mind.drop_site("mill", &[ResourceKind::Food], &villagers, 3, centre);
    mind.drop_site("lumber_camp", &[ResourceKind::Wood], &villagers, 3, centre);
    mind.drop_site(
        "mining_camp",
        &[ResourceKind::Gold, ResourceKind::Stone],
        &villagers,
        2,
        centre,
    );
    let barracks = mind.own("barracks");
    if villagers.len() >= BARRACKS_AT && barracks.is_empty() {
        mind.build("barracks", &villagers, centre);
    }
    let ranges = mind.own("archery_range");
    if villagers.len() >= RANGE_AT && ranges.is_empty() && barracks.iter().any(|b| b.is_complete())
    {
        mind.build("archery_range", &villagers, centre);
    }
    if let (Some(centre), Some(feudal)) = (centre, sim.data().tech_id("feudal_age"))
        && villagers.len() >= FEUDAL_AT
        && centre.queue().is_empty()
        && sim.can_research(player, centre.id, feudal)
    {
        mind.commands.push(CommandPayload::Research {
            building: centre.id,
            tech: feudal,
        });
    }
    let reserve = if villagers.len() < RESERVE_UNTIL {
        FOOD_RESERVE
    } else {
        0
    }
    .max(saving);
    for (list, name) in [(&barracks, "militia"), (&ranges, "archer")] {
        if let Some(unit_type) = mind.id(name) {
            for b in list.iter() {
                mind.train(b, unit_type, reserve);
            }
        }
    }
    let villager = mind.id("villager");
    let soldiers: Vec<&Unit> = sim
        .units()
        .iter()
        .filter(|u| u.owner == Some(player) && Some(u.unit_type) != villager)
        .filter(|u| sim.type_of(u).attack.is_some() && sim.type_of(u).speed.is_some())
        .collect();
    mind.fight(&soldiers, centre);
    mind.commands
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData};
    use oar_sim::{Command, CommandPayload, GameSetup, Map, PlayerId, Sim, StartUnit};

    use super::{THINK_EVERY, think, thinks_at};

    #[test]
    fn players_think_on_their_own_ticks() {
        use oar_sim::PlayerId;

        for p in 0..8 {
            let ticks: Vec<u64> = (0..30).filter(|&t| thinks_at(PlayerId(p), t)).collect();
            assert_eq!(ticks.len(), 3, "once every {THINK_EVERY} ticks");
            assert!(ticks.windows(2).all(|w| w[1] - w[0] == THINK_EVERY));
        }
        for t in 0..THINK_EVERY {
            let thinking = (0..8).filter(|&p| thinks_at(PlayerId(p), t)).count();
            assert!(thinking <= 1, "tick {t}: {thinking} players think at once");
        }
    }

    fn data() -> GameData {
        GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap()
    }

    /// Two players in opposite corners of a 48-tile map, each with a town
    /// centre, three villagers and resources; `extra` adds units.
    fn sim_with(data: GameData, extra: &[(Option<u8>, &str, i32, i32)]) -> Sim {
        let data = Arc::new(data);
        let unit = |n: &str| data.unit_type_id(n).unwrap_or_else(|| panic!("no {n}"));
        let mut units = Vec::new();
        let mut put = |owner: Option<u8>, name: &str, ne: i32, se: i32| {
            units.push(StartUnit {
                owner: owner.map(PlayerId),
                unit_type: unit(name),
                pos: Tile::new(ne, se).center(),
            });
        };
        for (p, base) in [(0u8, 4), (1u8, 36)] {
            put(Some(p), "town_center", base, base);
            for i in 0..3 {
                put(Some(p), "villager", base + i, base + 5);
            }
            for i in 0..6 {
                put(None, "tree", base + 8 + i % 3, base - 2 + i / 3);
            }
            put(None, "gold_mine", base - 3, base + 8);
            put(None, "stone_mine", base + 8, base + 8);
            for i in 0..3 {
                put(None, "berry_bush", base - 3 + i, base + 2);
            }
        }
        for &(owner, name, ne, se) in extra {
            put(owner, name, ne, se);
        }
        let grass = data.terrain_id("grass").unwrap();
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [200, 200, 100, 100],
            civs: vec![CivId(0), CivId(0)],
            map: Map::new(48, 48, grass),
            units,
        };
        Sim::new(data, &setup).unwrap()
    }

    fn sim() -> Sim {
        sim_with(data(), &[])
    }

    fn mine(sim: &Sim, player: u8, name: &str) -> Vec<oar_sim::UnitId> {
        let id = sim.data().unit_type_id(name).unwrap();
        sim.units()
            .iter()
            .filter(|u| u.owner == Some(PlayerId(player)) && u.unit_type == id)
            .map(|u| u.id)
            .collect()
    }

    #[test]
    fn idle_villagers_gather_and_the_town_centre_trains() {
        let sim = sim();
        let commands = think(&sim, PlayerId(1));
        let gathering: Vec<_> = commands
            .iter()
            .flat_map(|c| match c {
                CommandPayload::Gather { units, .. } => units.clone(),
                _ => Vec::new(),
            })
            .collect();
        let mut villagers = mine(&sim, 1, "villager");
        let mut gathering = gathering;
        villagers.sort();
        gathering.sort();
        assert_eq!(gathering, villagers, "every idle villager gathers");
        let villager = sim.data().unit_type_id("villager").unwrap();
        assert!(
            commands.iter().any(
                |c| matches!(c, CommandPayload::Train { unit_type, .. } if *unit_type == villager)
            ),
            "{commands:?}"
        );
    }

    #[test]
    fn houses_are_built_when_room_runs_low() {
        let sim = sim();
        // 3 villagers in 5 room: 2 left.
        let house = sim.data().unit_type_id("house").unwrap();
        let commands = think(&sim, PlayerId(0));
        let build = commands.iter().find_map(|c| match c {
            CommandPayload::Build {
                unit_type,
                at,
                units,
            } if *unit_type == house => Some((*at, units.clone())),
            _ => None,
        });
        let (at, builders) = build.expect("a house");
        assert!(sim.can_place(house, at));
        assert_eq!(builders.len(), 1);
    }

    #[test]
    fn soldiers_attack_once_there_are_enough() {
        let extra: Vec<(Option<u8>, &str, i32, i32)> = (0..8)
            .map(|i| (Some(1), "militia", 30 + i % 4, 30 + i / 4))
            .collect();
        let sim = sim_with(data(), &extra);
        let commands = think(&sim, PlayerId(1));
        let attackers: usize = commands
            .iter()
            .map(|c| match c {
                CommandPayload::Attack { units, target } => {
                    assert_eq!(
                        sim.unit(*target).unwrap().owner,
                        Some(PlayerId(0)),
                        "attacks the enemy"
                    );
                    units.len()
                }
                _ => 0,
            })
            .sum();
        assert_eq!(attackers, 8);
    }

    #[test]
    fn the_ai_is_deterministic_and_commands_only_its_own() {
        let sim = sim();
        let a = think(&sim, PlayerId(1));
        assert_eq!(a, think(&sim, PlayerId(1)));
        let own = |id: &oar_sim::UnitId| sim.unit(*id).unwrap().owner == Some(PlayerId(1));
        for c in &a {
            match c {
                CommandPayload::Gather { units, .. }
                | CommandPayload::Build { units, .. }
                | CommandPayload::Attack { units, .. }
                | CommandPayload::Convert { units, .. }
                | CommandPayload::Heal { units, .. }
                | CommandPayload::Repair { units, .. }
                | CommandPayload::PickUp { units, .. }
                | CommandPayload::Deposit { units, .. }
                | CommandPayload::Delete { units }
                | CommandPayload::Move { units, .. } => {
                    assert!(units.iter().all(own), "{c:?}")
                }
                CommandPayload::Train { building, .. }
                | CommandPayload::CancelProduction { building, .. }
                | CommandPayload::Research { building, .. } => assert!(own(building)),
                CommandPayload::Reseed { farm } => assert!(own(farm)),
                CommandPayload::Garrison { units, .. } => assert!(units.iter().all(own)),
                CommandPayload::Ungarrison { building }
                | CommandPayload::TownBell { building, .. }
                | CommandPayload::BackToWork { building } => assert!(own(building)),
                CommandPayload::SetGatherPoint { buildings, .. } => {
                    assert!(buildings.iter().all(own))
                }
                CommandPayload::Buy { .. }
                | CommandPayload::Sell { .. }
                | CommandPayload::Tribute { .. } => {}
                CommandPayload::Trade { units, .. } => assert!(units.iter().all(own)),
                CommandPayload::SetStance { units, .. } => assert!(units.iter().all(own)),
                CommandPayload::Resign
                | CommandPayload::Cheat(_)
                | CommandPayload::BuildLine { .. } => {
                    panic!("the AI never resigns or lays walls")
                }
            }
        }
    }

    /// The sandbox data with a farm: a villager-built 3-tile field of 175 food.
    fn with_farm() -> GameData {
        with_farm_of(175)
    }

    /// The sandbox data with a farm holding `food`.
    fn with_farm_of(food: u32) -> GameData {
        let mut data = data();
        let mut farm = data
            .unit_types
            .iter()
            .find(|t| t.name == "house")
            .unwrap()
            .clone();
        farm.name = "farm".into();
        farm.pop_space = 0;
        farm.footprint = Some(3);
        farm.supply = Some(oar_data::Supply {
            kind: oar_data::ResourceKind::Food,
            amount: food,
        });
        data.unit_types.push(farm);
        for t in data.unit_types.iter_mut().filter(|t| t.name == "villager") {
            t.builds.push("farm".into());
        }
        // Through RON so that names resolve to ids again.
        GameData::from_ron(&ron::ser::to_string(&data).unwrap()).unwrap()
    }

    /// One player with a town centre, three villagers and no wild food.
    fn sim_without_food(data: GameData) -> Sim {
        let data = Arc::new(data);
        let unit = |n: &str| data.unit_type_id(n).unwrap();
        let mut units = vec![StartUnit {
            owner: Some(PlayerId(0)),
            unit_type: unit("town_center"),
            pos: Tile::new(10, 10).center(),
        }];
        for i in 0..3 {
            units.push(StartUnit {
                owner: Some(PlayerId(0)),
                unit_type: unit("villager"),
                pos: Tile::new(10 + i, 16).center(),
            });
        }
        let setup = GameSetup {
            seed: 1,
            players: 1,
            resources: [200, 300, 0, 0],
            civs: vec![CivId(0)],
            map: Map::new(32, 32, data.terrain_id("grass").unwrap()),
            units,
        };
        Sim::new(data, &setup).unwrap()
    }

    /// The sandbox data with a deer that flees, a boar that fights back, a
    /// carcass, and villagers that hunt.
    fn with_hunting() -> GameData {
        let mut data = with_farm();
        let villager = data
            .unit_types
            .iter()
            .position(|t| t.name == "villager")
            .unwrap();
        let mut hunt = data.unit_types[villager].attack.clone().unwrap();
        hunt.ranged = true;
        hunt.range = oar_core::Fixed::from_int(3);
        data.unit_types[villager].gatherer.as_mut().unwrap().hunt = Some(hunt);
        let tree = data
            .unit_types
            .iter()
            .find(|t| t.name == "tree")
            .unwrap()
            .clone();
        let animal = |name: &str, kind: oar_data::Animal| oar_data::UnitType {
            name: name.into(),
            supply: None,
            footprint: None,
            speed: Some(oar_core::Fixed::from_ratio(3, 4)),
            animal: Some(kind),
            leaves: Some("carcass".into()),
            ..tree.clone()
        };
        data.unit_types
            .push(animal("deer", oar_data::Animal::Flees));
        data.unit_types
            .push(animal("boar", oar_data::Animal::FightsBack));
        data.unit_types.push(oar_data::UnitType {
            name: "carcass".into(),
            footprint: None,
            lifetime: Some(oar_core::Fixed::from_int(300)),
            ..tree
        });
        GameData::from_ron(&ron::ser::to_string(&data).unwrap()).unwrap()
    }

    #[test]
    fn villagers_hunt_prey_that_flees_and_leave_boars_alone() {
        let data = Arc::new(with_hunting());
        let unit = |n: &str| data.unit_type_id(n).unwrap();
        let mut units = vec![StartUnit {
            owner: Some(PlayerId(0)),
            unit_type: unit("town_center"),
            pos: Tile::new(10, 10).center(),
        }];
        for i in 0..3 {
            units.push(StartUnit {
                owner: Some(PlayerId(0)),
                unit_type: unit("villager"),
                pos: Tile::new(10 + i, 16).center(),
            });
        }
        for (name, ne, se) in [("deer", 20, 14), ("boar", 12, 18)] {
            units.push(StartUnit {
                owner: None,
                unit_type: unit(name),
                pos: Tile::new(ne, se).center(),
            });
        }
        let setup = GameSetup {
            seed: 1,
            players: 1,
            resources: [200, 300, 0, 0],
            civs: vec![CivId(0)],
            map: Map::new(32, 32, data.terrain_id("grass").unwrap()),
            units,
        };
        let sim = Sim::new(data.clone(), &setup).unwrap();
        let (deer, boar) = (sim.units()[4].id, sim.units()[5].id);
        let commands = think(&sim, PlayerId(0));
        let targets: Vec<_> = commands
            .iter()
            .filter_map(|c| match c {
                CommandPayload::Gather { target, .. } => Some(*target),
                _ => None,
            })
            .collect();
        assert!(
            !targets.is_empty(),
            "the idle villagers go to work: {commands:?}"
        );
        assert!(
            targets.iter().all(|&t| t == deer),
            "only the deer: {targets:?}"
        );
        assert!(!targets.contains(&boar));
        let farm = sim.data().unit_type_id("farm").unwrap();
        assert!(
            !commands.iter().any(
                |c| matches!(c, CommandPayload::Build { unit_type, .. } if *unit_type == farm)
            ),
            "no farm while there is prey"
        );
    }

    #[test]
    fn farms_are_built_when_wild_food_runs_out_and_worked() {
        let mut sim = sim_without_food(with_farm());
        let farm = sim.data().unit_type_id("farm").unwrap();
        let commands = think(&sim, PlayerId(0));
        assert!(
            commands.iter().any(
                |c| matches!(c, CommandPayload::Build { unit_type, .. } if *unit_type == farm)
            ),
            "{commands:?}"
        );
        // Once the farm stands, idle villagers work it.
        for tick in 0..2000u64 {
            let commands: Vec<Command> = if tick % THINK_EVERY == 0 {
                think(&sim, PlayerId(0))
                    .into_iter()
                    .map(|payload| Command {
                        tick,
                        player: PlayerId(0),
                        payload,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            sim.step(&commands).unwrap();
        }
        let farms: Vec<oar_sim::UnitId> = mine(&sim, 0, "farm");
        assert!(!farms.is_empty(), "a farm stands");
        let working = sim
            .units()
            .iter()
            .filter(|u| matches!(u.task(), oar_sim::Task::Gather { site } if farms.contains(&site)))
            .count();
        assert!(working >= 1, "villagers work the farms");
        assert!(
            sim.stockpile(PlayerId(0))[0] > 0 || mine(&sim, 0, "villager").len() > 3,
            "food comes in"
        );
    }

    #[test]
    fn a_farm_that_runs_dry_is_reseeded() {
        let mut sim = sim_without_food(with_farm_of(20));
        let mut reseeded = 0;
        for tick in 0..6000u64 {
            let commands: Vec<Command> = if tick % THINK_EVERY == 0 {
                think(&sim, PlayerId(0))
                    .into_iter()
                    .map(|payload| Command {
                        tick,
                        player: PlayerId(0),
                        payload,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            reseeded += commands
                .iter()
                .filter(|c| matches!(c.payload, CommandPayload::Reseed { .. }))
                .count();
            sim.step(&commands).unwrap();
        }
        assert!(reseeded > 0, "an emptied farm is paid for and filled again");
        // Reseeding is cheaper than a new farm each time and keeps the food coming.
        assert!(sim.stockpile(PlayerId(0))[0] > 0 || mine(&sim, 0, "villager").len() > 3);
    }

    #[test]
    fn missing_names_and_defeat_do_not_break_it() {
        let mut data = data();
        data.unit_types
            .retain(|t| t.name != "barracks" && t.name != "house");
        for t in &mut data.unit_types {
            t.builds.retain(|b| b != "barracks" && b != "house");
        }
        let _ = think(&sim_with(data, &[]), PlayerId(0));
        let mut sim = sim();
        sim.step(&[Command {
            tick: 0,
            player: PlayerId(1),
            payload: CommandPayload::Resign,
        }])
        .unwrap();
        assert!(
            think(&sim, PlayerId(1)).is_empty(),
            "a defeated AI is quiet"
        );
    }

    #[test]
    fn two_ais_grow_their_economies() {
        let mut sim = sim();
        for tick in 0..3000u64 {
            let mut commands = Vec::new();
            if tick % 10 == 0 {
                for p in [PlayerId(0), PlayerId(1)] {
                    commands.extend(think(&sim, p).into_iter().map(|payload| Command {
                        tick,
                        player: p,
                        payload,
                    }));
                }
            }
            sim.step(&commands).unwrap();
        }
        for p in 0..2 {
            let villagers = mine(&sim, p, "villager").len();
            assert!(
                villagers >= 8,
                "player {p} has {villagers} villagers after 150 s"
            );
            assert!(
                !mine(&sim, p, "house").is_empty(),
                "player {p} built a house"
            );
        }
    }

    /// A long AI-against-AI game; run with `--ignored --nocapture` in release.
    #[test]
    #[ignore = "slow: twenty minutes of game time"]
    fn two_ais_fight_it_out() {
        // Each base gets a forest, more berries and more gold.
        let mut extra: Vec<(Option<u8>, &str, i32, i32)> = Vec::new();
        for (base, side) in [(4, 1), (36, -1)] {
            for i in 0..60 {
                extra.push((
                    None,
                    "tree",
                    base + side * (14 + i % 6),
                    base + side * (i / 6) - side * 4,
                ));
            }
            for i in 0..24 {
                extra.push((
                    None,
                    "berry_bush",
                    base + side * (i % 6),
                    base + side * (10 + i / 6),
                ));
                if i < 8 {
                    extra.push((None, "gold_mine", base + side * 12, base + side * (i % 4)));
                }
            }
        }
        let mut sim = sim_with(data(), &extra);
        for tick in 0..24_000u64 {
            let mut commands = Vec::new();
            if tick % THINK_EVERY == 0 {
                for p in [PlayerId(0), PlayerId(1)] {
                    commands.extend(think(&sim, p).into_iter().map(|payload| Command {
                        tick,
                        player: p,
                        payload,
                    }));
                }
            }
            sim.step(&commands).unwrap();
            if tick % 2000 == 0 || sim.is_defeated(PlayerId(0)) || sim.is_defeated(PlayerId(1)) {
                let line: Vec<String> = (0..2u8)
                    .map(|p| {
                        let army = sim
                            .units()
                            .iter()
                            .filter(|u| {
                                u.owner == Some(PlayerId(p))
                                    && sim.type_of(u).attack.is_some()
                                    && sim.type_of(u).name != "villager"
                            })
                            .count();
                        format!(
                            "p{p}: {} villagers, {} soldiers, {} barracks, {:?} stock, defeated {}",
                            mine(&sim, p, "villager").len(),
                            army,
                            mine(&sim, p, "barracks").len(),
                            sim.stockpile(PlayerId(p)),
                            sim.is_defeated(PlayerId(p))
                        )
                    })
                    .collect();
                eprintln!("tick {tick}: {}", line.join(" | "));
                if sim.is_defeated(PlayerId(0)) || sim.is_defeated(PlayerId(1)) {
                    return;
                }
            }
        }
        // Without farms the food runs out before anyone wins on this map;
        // the economies and armies must still have grown.
        for p in 0..2u8 {
            let army = sim
                .units()
                .iter()
                .filter(|u| {
                    u.owner == Some(PlayerId(p))
                        && sim.type_of(u).attack.is_some()
                        && sim.type_of(u).name != "villager"
                })
                .count();
            assert!(
                mine(&sim, p, "villager").len() >= 20 && army >= 3,
                "player {p}"
            );
        }
    }
}
