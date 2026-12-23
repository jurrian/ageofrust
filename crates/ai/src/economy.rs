//! Villagers: what they gather and where, houses, drop sites and farms.

use oar_data::{Animal, ResourceKind};
use oar_sim::{CommandPayload, Task, Unit, UnitId};

use crate::level::FEUDAL;
use crate::{Mind, SAVE_FOR_AGE_AT, distance2, tiles2};

/// Villagers trained up to, by age: the scripts' `civ-dark`, `civ-feudal` and
/// `civ-castle` at the 200 population limit.
const VILLAGERS: [usize; 4] = [25, 30, 60, 60];
/// The share of villagers on food, wood, gold and stone, in percent, by age.
const SHARES: [[i64; 4]; 4] = [
    [60, 40, 0, 0],
    [48, 36, 16, 0],
    [42, 32, 21, 5],
    [42, 30, 23, 5],
];
/// A stock this large needs no more gatherers for now.
const PLENTY: u32 = 700;
/// Resources farther than this from a drop site are a last resort
/// (`sn-maximum-wood-drop-distance` and its like).
const FAR: i64 = 20;
/// A drop site this close to a resource serves it (`dropsite-min-distance`).
const SERVED: i64 = 6;
/// Resources this close to an enemy building are left alone.
const UNSAFE: i64 = 10;

/// A place to gather at, and its squared distance from the nearest drop site.
pub(crate) struct Site<'a> {
    unit: &'a Unit,
    drop: i64,
}

fn tiles(distance2: i64) -> i64 {
    distance2.isqrt() / 256
}

impl<'a> Mind<'a> {
    pub(crate) fn train_villagers(&mut self) {
        let Some(villager) = self.id("villager") else {
            return;
        };
        let target = VILLAGERS[usize::from(self.age)];
        let (used, space) = self.sim.population(self.player);
        if self.villagers.len() >= target || used >= space || !self.can_make(villager) {
            return;
        }
        // Below the number that puts food by for the next age, villagers
        // come before the age.
        let keep = match SAVE_FOR_AGE_AT.get(usize::from(self.age)) {
            Some(&at) if self.villagers.len() >= at => self.saving,
            _ => [0; 4],
        };
        for centre in self.mine("town_center") {
            if centre.is_complete() && centre.queue().is_empty() {
                self.train(centre.id, villager, keep);
            }
        }
    }

    pub(crate) fn houses(&mut self, home: &Unit) {
        let (used, space) = self.sim.population(self.player);
        // Room for what will be trained while the house goes up.
        let spare = 3 + used / 25;
        let building = self
            .mine("house")
            .iter()
            .filter(|h| !h.is_complete())
            .count();
        if space < oar_sim::train::MAX_POPULATION
            && space.saturating_sub(used) <= spare
            && building <= usize::from(used > 60)
            && self.soldiers().len() < self.level.houses_below
        {
            self.build_at("house", home.pos, (4, 24));
        }
    }

    /// Sends a villager to every foundation nobody works on.
    pub(crate) fn finish_foundations(&mut self) {
        let sites: Vec<&Unit> = self
            .own
            .iter()
            .copied()
            .filter(|u| !u.is_complete())
            .collect();
        for site in sites {
            let worked = self
                .villagers
                .iter()
                .any(|v| v.task() == Task::Build { site: site.id });
            if !worked && let Some(builder) = self.builder(site.pos) {
                self.commands.push(CommandPayload::Repair {
                    units: vec![builder],
                    target: site.id,
                });
            }
        }
    }

    /// Builds a new town centre when none is left.
    pub(crate) fn town_centre(&mut self, home: &Unit) {
        if self.mine("town_center").is_empty() {
            self.build_at("town_center", home.pos, (3, 24));
        }
    }

    /// Whether `u` is live prey that flees: food a villager can hunt without a
    /// fight. Boars and elk fight back, so the AI leaves them alone.
    fn prey(&self, u: &Unit) -> bool {
        u.owner.is_none() && u.hp > 0 && self.sim.type_of(u).animal == Some(Animal::Flees)
    }

    /// Whether the villager can hunt.
    fn hunts(&self, villager: &Unit) -> bool {
        self.sim
            .type_of(villager)
            .gatherer
            .as_ref()
            .is_some_and(|g| g.hunt.is_some())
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

    /// The farms a villager works.
    fn worked_farms(&self) -> Vec<UnitId> {
        self.villagers
            .iter()
            .filter_map(|v| match v.task() {
                Task::Gather { site } | Task::Deliver { site, .. } => Some(site),
                _ => None,
            })
            .collect()
    }

    /// Where `kind` can be gathered: Gaia's resources away from the enemy, the
    /// player's own finished farms nobody works and, for food, prey.
    /// Found once a call, when first asked for.
    fn sites(&self, kind: ResourceKind) -> &[Site<'a>] {
        self.sites[kind.index()].get_or_init(|| self.find_sites(kind))
    }

    fn find_sites(&self, kind: ResourceKind) -> Vec<Site<'a>> {
        let drops: Vec<_> = self
            .own
            .iter()
            .filter(|u| u.is_complete() && self.sim.type_of(u).dropsite.contains(&kind))
            .map(|u| u.pos)
            .collect();
        let centre = self.id("town_center");
        let forts: Vec<_> = self
            .enemies
            .iter()
            .filter(|u| {
                let t = self.sim.type_of(u);
                t.footprint.is_some() && (t.attack.is_some() || Some(u.unit_type) == centre)
            })
            .map(|u| u.pos)
            .collect();
        let worked = self.worked_farms();
        self.sim
            .units()
            .iter()
            .filter(|u| {
                let supplies = u.supply_left.is_some_and(|n| n > 0)
                    && (u.owner.is_none() || (u.owner == Some(self.player) && u.is_complete()))
                    && self.sim.type_of(u).supply.is_some_and(|s| s.kind == kind)
                    && !worked.contains(&u.id);
                supplies || kind == ResourceKind::Food && self.prey(u)
            })
            .filter(|u| {
                u.owner.is_some() || forts.iter().all(|&f| distance2(u.pos, f) > tiles2(UNSAFE))
            })
            .map(|unit| Site {
                unit,
                drop: drops
                    .iter()
                    .map(|&d| distance2(d, unit.pos))
                    .min()
                    .unwrap_or(i64::MAX / 4),
            })
            .collect()
    }

    /// The share of villagers each resource should have now.
    fn shares(&self) -> [i64; 4] {
        let base = SHARES[usize::from(self.age)];
        let mut shares = base;
        for (k, share) in shares.iter_mut().enumerate() {
            // What has run short gets more hands.
            if *share > 0 && self.budget[k] < 100 {
                *share += 12;
            }
            if self.budget[k] > PLENTY.max(self.saving[k] + 200) {
                *share /= 4;
            }
        }
        if shares.iter().all(|&s| s == 0) {
            base
        } else {
            shares
        }
    }

    /// Sends idle villagers to work, and moves one from a resource that has
    /// too many to one that has too few.
    pub(crate) fn gather(&mut self, home: &Unit) {
        let total = self.villagers.len() as i64;
        let shares = self.shares();
        let sum: i64 = shares.iter().sum();
        let mut counts = [0i64; 4];
        for v in &self.villagers {
            if let Some(kind) = self.gathering(v) {
                counts[kind.index()] += 1;
            }
        }
        // Positive where villagers are missing.
        let short = |counts: &[i64; 4], k: usize| shares[k] * total - counts[k] * sum;
        let mut workers: Vec<&Unit> = self
            .villagers
            .iter()
            .copied()
            .filter(|v| v.task() == Task::Idle && !v.is_moving() && !self.busy.contains(&v.id))
            .collect();
        // One villager at most changes work in a call, so the shares settle.
        let surplus = ResourceKind::ALL
            .into_iter()
            .find(|k| short(&counts, k.index()) <= -3 * sum && self.budget[k.index()] > 300);
        let wanted = ResourceKind::ALL
            .into_iter()
            .any(|k| short(&counts, k.index()) >= 2 * sum);
        if workers.is_empty()
            && wanted
            && let Some(surplus) = surplus
            && let Some(mover) = self
                .villagers
                .iter()
                .copied()
                .find(|v| self.gathering(v) == Some(surplus) && !self.busy.contains(&v.id))
        {
            counts[surplus.index()] -= 1;
            workers.push(mover);
        }
        let mut claimed: Vec<UnitId> = Vec::new();
        for v in workers {
            let mut order = ResourceKind::ALL;
            order.sort_by_key(|k| (-short(&counts, k.index()), k.index()));
            let found = order.into_iter().find_map(|kind| {
                let farm = self.id("farm");
                self.sites(kind)
                    .iter()
                    .filter(|s| !claimed.contains(&s.unit.id))
                    .filter(|s| !self.prey(s.unit) || self.hunts(v))
                    .min_by_key(|s| {
                        let far = tiles(s.drop) > FAR;
                        let walk = 2 * tiles(s.drop) + tiles(distance2(s.unit.pos, v.pos));
                        (far, walk, distance2(s.unit.pos, home.pos), s.unit.id)
                    })
                    .map(|s| (kind, s.unit.id, Some(s.unit.unit_type) == farm))
            });
            if let Some((kind, site, is_farm)) = found {
                counts[kind.index()] += 1;
                if is_farm {
                    claimed.push(site);
                }
                self.commands.push(CommandPayload::Gather {
                    units: vec![v.id],
                    target: site,
                });
            }
        }
    }

    /// Builds a drop site next to the resource gathered when none is close to
    /// any of it.
    pub(crate) fn drop_sites(&mut self, home: &Unit) {
        for (name, kind, at) in [
            ("lumber_camp", ResourceKind::Wood, 2),
            ("mill", ResourceKind::Food, 2),
            ("mining_camp", ResourceKind::Gold, 2),
            ("mining_camp", ResourceKind::Stone, 2),
        ] {
            let gatherers = self
                .villagers
                .iter()
                .filter(|v| self.gathering(v) == Some(kind))
                .count();
            if gatherers < at || self.mine(name).iter().any(|u| !u.is_complete()) {
                continue;
            }
            // Farms and prey need no drop site of their own.
            let standing = || {
                self.sites(kind)
                    .iter()
                    .filter(|s| s.unit.owner.is_none() && !self.prey(s.unit))
            };
            if standing().any(|s| s.drop <= tiles2(SERVED)) {
                continue;
            }
            let nearest = standing()
                .map(|s| s.unit)
                .min_by_key(|u| (distance2(u.pos, home.pos), u.id));
            if let Some(site) = nearest
                && tiles(distance2(site.pos, home.pos)) <= 2 * FAR
            {
                // Beside it, or not at all: one farther off would not
                // serve it, and another would follow.
                self.build_at(name, site.pos, (2, SERVED as i32 - 1));
            }
        }
    }

    /// Reseeds emptied farms, else builds farms for the villagers that food
    /// in the wild has no room for.
    pub(crate) fn farms(&mut self, home: &Unit) {
        let Some(farm) = self.id("farm") else {
            return;
        };
        let farms = self.mine("farm");
        for f in &farms {
            if f.is_complete() && f.supply_left == Some(0) {
                let cost = self.sim.type_of(f).cost.as_array();
                if self.spend(cost, self.saving) {
                    self.commands.push(CommandPayload::Reseed { farm: f.id });
                }
            }
        }
        let wild = self
            .sites(ResourceKind::Food)
            .iter()
            .filter(|s| s.unit.owner.is_none() && tiles(s.drop) <= FAR)
            .count();
        let shares = self.shares();
        let sum: i64 = shares.iter().sum();
        let want = (shares[0] * self.villagers.len() as i64 + sum - 1) / sum.max(1);
        let unbuilt = farms.iter().filter(|f| !f.is_complete()).count();
        // Two villagers share a bush or an animal.
        let room = 2 * wild as i64 + farms.len() as i64;
        let most = if self.age >= FEUDAL { 2 } else { 1 };
        if room < want && unbuilt < most && self.can_make(farm) {
            let at = self
                .mine("mill")
                .iter()
                .find(|m| m.is_complete() && farms.len() >= 8)
                .map_or(home.pos, |m| m.pos);
            self.build_at("farm", at, (3, 24));
        }
    }
}
