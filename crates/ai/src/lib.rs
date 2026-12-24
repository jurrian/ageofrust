//! A skirmish AI: a pure function from the simulation to one player's
//! commands, the same wherever it runs. It plays at the difficulty the
//! simulation holds for the player ([`oar_sim::Sim::difficulty`]).

#![deny(clippy::float_arithmetic)]

mod economy;
mod level;
mod military;
#[cfg(test)]
mod tests;

use oar_core::{Phys2, Tile};
use oar_data::UnitTypeId;
use oar_sim::{CommandPayload, PlayerId, Sim, Task, Unit, UnitId};

use level::{AGES, CASTLE, IMPERIAL, Level, level};

/// How many ticks pass between two calls of [`think`] in a game.
pub const THINK_EVERY: u64 = 10;

/// Whether `player` thinks at `tick`: every [`THINK_EVERY`] ticks, each
/// player on its own tick, so no frame carries every player's thinking.
pub fn thinks_at(player: PlayerId, tick: u64) -> bool {
    (tick + u64::from(player.0)).is_multiple_of(THINK_EVERY)
}

/// Villagers at which the food for the next age is put by, by the age now.
const SAVE_FOR_AGE_AT: [usize; 3] = [22, 28, 40];

/// Squared distance between two positions, in 1/256 tiles squared.
fn distance2(a: Phys2, b: Phys2) -> i64 {
    let d = |x: oar_core::Fixed, y: oar_core::Fixed| (x - y).raw() >> 8;
    d(a.ne, b.ne).pow(2) + d(a.se, b.se).pow(2)
}

const fn tiles2(tiles: i64) -> i64 {
    (tiles * 256) * (tiles * 256)
}

struct Mind<'a> {
    sim: &'a Sim,
    player: PlayerId,
    level: Level,
    commands: Vec<CommandPayload>,
    /// This player's units and buildings.
    own: Vec<&'a Unit>,
    villagers: Vec<&'a Unit>,
    /// The enemies' units and buildings.
    enemies: Vec<&'a Unit>,
    /// Villagers given an order in this call.
    busy: Vec<UnitId>,
    /// The stockpile, less what this call's orders cost.
    budget: [u32; 4],
    /// What is put by for the next age.
    saving: [u32; 4],
    /// The population room left, less what this call queues.
    room: u32,
    /// Where each resource can be gathered.
    sites: [std::cell::OnceCell<Vec<economy::Site<'a>>>; 4],
    /// The age reached: 0 is the Dark Age.
    age: u8,
}

impl<'a> Mind<'a> {
    fn new(sim: &'a Sim, player: PlayerId) -> Mind<'a> {
        let villager = sim.data().unit_type_id("villager");
        let mut own = Vec::new();
        let mut enemies = Vec::new();
        for u in sim.units() {
            match u.owner {
                Some(o) if o == player => own.push(u),
                Some(o) if !sim.is_defeated(o) => enemies.push(u),
                _ => {}
            }
        }
        let villagers = own
            .iter()
            .copied()
            .filter(|u| Some(u.unit_type) == villager)
            .collect();
        Mind {
            sim,
            player,
            level: level(sim.difficulty(player)),
            commands: Vec::new(),
            own,
            villagers,
            enemies,
            busy: Vec::new(),
            budget: sim.stockpile(player),
            saving: [0; 4],
            room: {
                // What waits in the queues will want its room too.
                let queued: u32 = sim
                    .units()
                    .iter()
                    .filter(|u| u.owner == Some(player))
                    .flat_map(|u| u.queue())
                    .filter_map(|p| match p {
                        oar_sim::Production::Unit(t) => {
                            Some(u32::from(sim.unit_type(Some(player), *t).pop_cost))
                        }
                        oar_sim::Production::Tech(_) => None,
                    })
                    .sum();
                let (used, space) = sim.population(player);
                space.saturating_sub(used + queued)
            },
            sites: Default::default(),
            age: age_of(sim, player),
        }
    }

    fn id(&self, name: &str) -> Option<UnitTypeId> {
        self.sim.data().unit_type_id(name)
    }

    /// The player's units of the type named, in any of its upgraded forms.
    fn mine(&self, name: &str) -> Vec<&'a Unit> {
        let Some(id) = self.id(name) else {
            return Vec::new();
        };
        let form = self.sim.current_form(self.player, id);
        self.own
            .iter()
            .copied()
            .filter(|u| u.unit_type == id || u.unit_type == form)
            .collect()
    }

    fn can_make(&self, unit_type: UnitTypeId) -> bool {
        self.sim.is_available(self.player, unit_type)
            && self.sim.meets_requirements(self.player, unit_type)
    }

    /// Takes `cost` out of the budget, leaving `keep` in it; false, and
    /// nothing taken, if the budget does not reach.
    fn spend(&mut self, cost: [u32; 4], keep: [u32; 4]) -> bool {
        let reaches = (0..4).all(|k| cost[k] == 0 || self.budget[k] >= cost[k] + keep[k]);
        if reaches {
            for (have, need) in self.budget.iter_mut().zip(cost) {
                *have = have.saturating_sub(need);
            }
        }
        reaches
    }

    /// Queues `unit_type` at `building` if there is room for it and the
    /// budget reaches, leaving `keep`.
    fn train(&mut self, building: UnitId, unit_type: UnitTypeId, keep: [u32; 4]) -> bool {
        let form = self.sim.current_form(self.player, unit_type);
        let pop = u32::from(self.sim.unit_type(Some(self.player), form).pop_cost);
        if pop > self.room || !self.spend(self.price(unit_type), keep) {
            return false;
        }
        self.room -= pop;
        self.commands.push(CommandPayload::Train {
            building,
            unit_type,
        });
        true
    }

    fn price(&self, unit_type: UnitTypeId) -> [u32; 4] {
        let form = self.sim.current_form(self.player, unit_type);
        self.sim.unit_type(Some(self.player), form).cost.as_array()
    }

    /// Whether every human still playing has reached `age`, which Easy and
    /// Easiest wait for (`players-current-age every-human`).
    fn humans_reached(&self, age: u8) -> bool {
        (0..self.sim.player_count())
            .map(PlayerId)
            .filter(|&p| p != self.player)
            .filter(|&p| !self.sim.is_computer(p) && !self.sim.is_defeated(p))
            .all(|p| age_of(self.sim, p) >= age)
    }

    /// Whether this level goes on to `age`.
    fn may_advance_to(&self, age: u8) -> bool {
        use oar_sim::Difficulty::{Easiest, Easy};
        match self.sim.difficulty(self.player) {
            Easiest => age < IMPERIAL && self.humans_reached(age),
            Easy => self.humans_reached(age),
            _ => true,
        }
    }

    /// Puts by the price of the next age and researches it once it is there.
    fn advance(&mut self) {
        let now = usize::from(self.age);
        let Some(tech) = AGES.get(now).and_then(|n| self.sim.data().tech_id(n)) else {
            return;
        };
        if self.villagers.len() < SAVE_FOR_AGE_AT[now] || !self.may_advance_to(self.age + 1) {
            return;
        }
        let queued = self
            .own
            .iter()
            .any(|u| u.queue().contains(&oar_sim::Production::Tech(tech)));
        if queued || !self.sim.requirements_met(self.player, tech) {
            return;
        }
        let cost = self.sim.tech_price(self.player, tech);
        let building = self
            .own
            .iter()
            .find(|b| self.sim.can_research(self.player, b.id, tech))
            .map(|b| (b.id, b.queue().is_empty()));
        match building {
            Some((building, true)) if self.spend(cost, [0; 4]) => {
                self.commands
                    .push(CommandPayload::Research { building, tech });
            }
            _ => self.saving = cost,
        }
    }

    /// A villager to send to `at`: an idle one first, never one that already
    /// builds or has an order from this call.
    fn builder(&mut self, at: Phys2) -> Option<UnitId> {
        let free =
            |v: &&&Unit| !self.busy.contains(&v.id) && !matches!(v.task(), Task::Build { .. });
        let id = self
            .villagers
            .iter()
            .filter(free)
            .min_by_key(|v| (v.task() != Task::Idle, distance2(v.pos, at), v.id))
            .map(|v| v.id)?;
        self.busy.push(id);
        Some(id)
    }

    /// A tile near `centre`, at least `from` tiles away, where `unit_type`
    /// can be placed, preferably with room to walk around it.
    fn place_near(
        &self,
        unit_type: UnitTypeId,
        centre: Tile,
        (from, to): (i32, i32),
    ) -> Option<Tile> {
        let size = i32::from(self.sim.unit_type(None, unit_type).footprint?);
        let buildings: Vec<(Tile, i32)> = self
            .own
            .iter()
            .filter_map(|u| Some((u.pos.tile(), i32::from(self.sim.type_of(u).footprint?))))
            .collect();
        let roomy = |t: Tile| {
            let middle = Tile::new(t.ne + size / 2, t.se + size / 2);
            buildings.iter().all(|&(b, other)| {
                (b.ne - middle.ne).abs().max((b.se - middle.se).abs()) > (size + other) / 2
            })
        };
        let search = |clear: bool| {
            (from..=to).find_map(|r: i32| {
                let ring = (-r..=r).flat_map(move |d| [(d, -r), (d, r), (-r, d), (r, d)]);
                ring.map(|(dn, ds)| Tile::new(centre.ne + dn, centre.se + ds))
                    .find(|&t| (!clear || roomy(t)) && self.sim.can_place(unit_type, t))
            })
        };
        search(true).or_else(|| search(false))
    }

    /// Pays for and places a building named `name` near `at`.
    fn build_at(&mut self, name: &str, at: Phys2, within: (i32, i32)) -> bool {
        let Some(unit_type) = self.id(name) else {
            return false;
        };
        if !self.can_make(unit_type) {
            return false;
        }
        let cost = self.price(unit_type);
        let keep = self.saving;
        if (0..4).any(|k| cost[k] > 0 && self.budget[k] < cost[k] + keep[k]) {
            return false;
        }
        let Some(tile) = self.place_near(unit_type, at.tile(), within) else {
            return false;
        };
        let Some(builder) = self.builder(tile.center()) else {
            return false;
        };
        self.spend(cost, keep);
        self.commands.push(CommandPayload::Build {
            units: vec![builder],
            unit_type,
            at: tile,
        });
        true
    }

    /// Where home is: the town centre, else any building, else any unit.
    fn home(&self) -> Option<&'a Unit> {
        let centre = self.id("town_center");
        self.own
            .iter()
            .copied()
            .find(|u| Some(u.unit_type) == centre && u.is_complete())
            .or_else(|| {
                self.own
                    .iter()
                    .copied()
                    .find(|u| self.sim.type_of(u).footprint.is_some())
            })
            .or_else(|| self.own.first().copied())
    }
}

/// The age `player` has reached, 0 for the Dark Age.
fn age_of(sim: &Sim, player: PlayerId) -> u8 {
    let reached = AGES
        .iter()
        .take_while(|n| {
            sim.data()
                .tech_id(n)
                .is_some_and(|t| sim.has_researched(player, t))
        })
        .count();
    u8::try_from(reached).unwrap_or(CASTLE)
}

/// The commands `player`'s AI gives now. Call it every [`THINK_EVERY`]
/// ticks; it keeps no state, so its commands depend only on the simulation.
pub fn think(sim: &Sim, player: PlayerId) -> Vec<CommandPayload> {
    if sim.is_defeated(player) {
        return Vec::new();
    }
    let mut mind = Mind::new(sim, player);
    if mind.is_beaten() {
        return vec![CommandPayload::Resign];
    }
    let Some(home) = mind.home() else {
        return Vec::new();
    };
    mind.advance();
    mind.train_villagers();
    mind.houses(home);
    mind.finish_foundations();
    mind.town_centre(home);
    mind.military_buildings(home);
    mind.drop_sites(home);
    mind.farms(home);
    mind.research();
    mind.train_soldiers();
    mind.gather(home);
    mind.fight(home);
    mind.town_bell();
    mind.commands
}
