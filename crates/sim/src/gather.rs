//! Gathering: villagers collect resources from sites and deliver them to dropsites.
//!
//! The cycle, as in AoE2: walk next to the site, gather until full or the site
//! is empty, walk next to the nearest own dropsite accepting the resource,
//! deposit, walk back. Exhausted sites are removed and their gatherers move on
//! to the nearest site of the same kind within [`RETARGET_RANGE`] tiles.

use oar_core::{Fixed, Phys2};
use oar_data::ResourceKind;

use crate::command::{PlayerId, Rejection, TICKS_PER_SECOND};
use crate::pathfinding::{find_path, find_path_next_to};
use crate::sim::Sim;
use crate::unit::{Task, UnitId};

/// How far, in tiles, gatherers look for a new site when theirs is exhausted.
/// Stand-in, see U-ECO-4 in `docs/de-unknowns.md`.
const RETARGET_RANGE: i32 = 10;

/// A site that is gone, as far as its gatherers need to know.
pub(crate) struct Lost {
    id: UnitId,
    unit_type: oar_data::UnitTypeId,
    pos: Phys2,
    kind: ResourceKind,
    group: Option<u8>,
    /// Whether it was a carcass, and if so, of livestock.
    herded: Option<bool>,
    /// Whether it was meat, a carcass or what lies for a time.
    meat: bool,
    farm: bool,
}

/// What a gatherer goes on to.
enum Like {
    Site(UnitId, Vec<Phys2>),
    Prey(UnitId),
}

/// AoK's class of farms and fish traps: one gatherer works each.
pub(crate) const FARM_CLASS: i16 = 49;

/// AoK's classes of fish (deep, shore and others) that a villager gathers
/// as a fisherman.
const FISH_CLASSES: [i16; 3] = [5, 31, 33];

impl Sim {
    /// Sends unit `i` to gather from `site`; idles it if the site cannot be
    /// reached, or if it is a farm someone else works: AoK's gather action
    /// fails on a farm that has a worker (`00403fc0`), and a farm's worker
    /// keeps it while taking the food away. That the failed villager then
    /// idles is a stand-in, `U-ECO-5`.
    pub(crate) fn start_gather(&mut self, i: usize, site: UnitId) {
        if self.worked_by_another(site, i) {
            self.units[i].task = Task::Idle;
            self.units[i].path.clear();
            return;
        }
        match self.path_to_site(self.units[i].pos, site, i) {
            Some(path) => {
                self.units[i].task = Task::Gather { site };
                self.units[i].path = path;
            }
            None => {
                self.units[i].task = Task::Idle;
                self.units[i].path.clear();
            }
        }
    }

    /// Fills the emptied supplier `farm` again for `player`, who pays its price.
    pub(crate) fn reseed(&mut self, player: PlayerId, farm: UnitId) {
        let Some(i) = self.index_of(farm) else {
            self.reject(player, Rejection::UnknownUnit(farm));
            return;
        };
        let unit = &self.units[i];
        if unit.owner != Some(player) {
            self.reject(player, Rejection::NotOwner(farm));
            return;
        }
        let supply = self.type_of(unit).supply;
        if !unit.is_complete() || unit.supply_left != Some(0) || supply.is_none() {
            self.reject(player, Rejection::CannotReseed);
            return;
        }
        let cost = self.unit_type(Some(player), unit.unit_type).cost.as_array();
        if !self.pay(player, cost) {
            self.reject(player, Rejection::CannotAfford);
            return;
        }
        self.units[i].supply_left = supply.map(|s| s.amount);
    }

    /// Whether `site` is a farm that someone works, which nobody else may.
    pub fn is_worked_farm(&self, site: UnitId) -> bool {
        self.worked_by_another(site, usize::MAX)
    }

    /// Whether `site` is a farm that a unit other than `i` works or carries
    /// food from.
    pub(crate) fn worked_by_another(&self, site: UnitId, i: usize) -> bool {
        let farm = self
            .unit(site)
            .is_some_and(|s| self.type_of(s).class == FARM_CLASS);
        farm && self.units.iter().enumerate().any(|(k, u)| {
            k != i
                && matches!(u.task, Task::Gather { site: s } | Task::Deliver { site: s, .. } if s == site)
        })
    }

    /// Path to where unit `i` gathers from `site`: onto a site units walk
    /// across, such as a farm, whose worker stands on it; next to any other.
    fn path_to_site(&self, from: Phys2, site: UnitId, i: usize) -> Option<Vec<Phys2>> {
        let s = self.unit(site)?;
        let t = self.type_of(s);
        match t.footprint.filter(|_| t.passable) {
            Some(size) => {
                let anchor = s.pos.tile();
                let half = i32::from(size) / 2;
                let middle = oar_core::Tile::new(anchor.ne + half, anchor.se + half).center();
                find_path(&self.grid_of(i), from, middle)
            }
            None => self.path_next_to_unit(from, site, i),
        }
    }

    /// Takes the food a carcass loses each second while it lies, gathered
    /// or not, in whole units as the rot reaches them (AoK takes it off in
    /// the dead states of `00529640`).
    pub(crate) fn rot_carcasses(&mut self) {
        let tick = i64::try_from(self.tick).expect("tick fits i64");
        let ticks = i64::from(TICKS_PER_SECOND);
        for k in 0..self.units.len() {
            let Some(rot) = self.type_of(&self.units[k]).carcass.map(|c| c.rot) else {
                continue;
            };
            let whole = |t: i64| {
                (i128::from(rot.raw()) * i128::from(t) / i128::from(ticks)) >> Fixed::FRAC_BITS
            };
            let lost = whole(tick) - whole(tick - 1);
            if let Some(left) = &mut self.units[k].supply_left
                && lost > 0
            {
                *left = left.saturating_sub(u32::try_from(lost).unwrap_or(u32::MAX));
            }
        }
    }

    /// Removes the sites of gaia without resources left, and moves their
    /// gatherers on. A player's emptied site that leaves something, such as
    /// AoK's farm its dead farm, is replaced by it; one that does not stays,
    /// so that it can be reseeded. Their gatherers move on too.
    pub(crate) fn remove_exhausted_sites(&mut self) {
        self.renew_empty_farms();
        let exhausted: Vec<Lost> = self
            .units
            .iter()
            .filter(|u| u.supply_left == Some(0))
            .map(|u| self.lost(u))
            .collect();
        if exhausted.is_empty() {
            return;
        }
        // What a used-up site leaves behind, such as a tree's stump or a
        // dead farm, which stays its owner's.
        let goes = |u: &crate::unit::Unit| {
            u.supply_left == Some(0) && (u.owner.is_none() || self.type_of(u).leaves_id.is_some())
        };
        let leftovers: Vec<_> = self
            .units
            .iter()
            .filter(|u| goes(u))
            .filter_map(|u| Some((u.owner, self.type_of(u).leaves_id?, u.pos)))
            .collect();
        let gone: Vec<UnitId> = self
            .units
            .iter()
            .filter(|u| goes(u))
            .map(|u| u.id)
            .collect();
        self.units.retain(|u| !gone.contains(&u.id));
        for (owner, unit_type, pos) in leftovers {
            self.spawn(owner, unit_type, pos);
        }
        if !gone.is_empty() {
            self.rebuild_blocked();
        }
        self.move_on(&exhausted);
    }

    /// Renews each emptied farm of a player who can pay for a new one, in
    /// place and with its farmers still on it (a departure from AoK, which
    /// leaves a dead farm: `docs/aok-vs-de.md`, `U-FARM-RENEW-1`).
    fn renew_empty_farms(&mut self) {
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let (Some(owner), Some(supply)) = (u.owner, self.type_of(u).supply) else {
                continue;
            };
            if u.supply_left != Some(0) || !u.is_complete() || self.type_of(u).class != FARM_CLASS {
                continue;
            }
            let form = self.current_form(owner, u.unit_type);
            let cost = self.unit_type(Some(owner), form).cost.as_array();
            if self.pay(owner, cost) {
                self.units[i].supply_left = Some(supply.amount);
            }
        }
    }

    /// The amount a unit's supply held at the start; 0 without one.
    fn supply_of(&self, u: &crate::unit::Unit) -> u32 {
        self.type_of(u).supply.map_or(0, |s| s.amount)
    }

    /// Whether `u` is a tree that has been cut down but still holds wood: AoK
    /// shows it lying, and units walk across it (`U-FELLED-TREE-1`).
    pub fn felled(&self, u: &crate::unit::Unit) -> bool {
        u.owner.is_none()
            && self.type_of(u).supply.is_some_and(|s| {
                s.kind == oar_data::ResourceKind::Wood
                    && u.supply_left.is_some_and(|n| n < s.amount)
            })
    }

    /// What a site was, kept for finding its like once it is gone.
    fn lost(&self, u: &crate::unit::Unit) -> Lost {
        let t = self.type_of(u);
        Lost {
            id: u.id,
            unit_type: u.unit_type,
            pos: u.pos,
            kind: t.supply.expect("site has supply").kind,
            group: t.gather_group,
            herded: t.carcass.map(|c| c.herded),
            meat: t.carcass.is_some() || t.lifetime.is_some(),
            farm: t.class == FARM_CLASS,
        }
    }

    /// Moves the gatherers of the sites in `lost` on, as AoK's unit AI does
    /// when an action ends (`00417a40`): to the nearest object of the same
    /// type as the target within the unit's search radius of where it
    /// worked (`00414f00`; the villager's is 4 tiles, as the data says),
    /// ties to the lower ID. "Of the same type" here is a site of the same
    /// resource and gather group, and of the same sort: a farm, a hunted or
    /// a herded carcass, or neither. A hunter or shepherd of a carcass that
    /// is gone goes after the nearest live animal of the same type, its own
    /// or gaia's, and kills it. A gatherer that is carrying its load to a
    /// dropsite takes it there first and returns to the new site. Without
    /// one nearby, it delivers what it carries and idles.
    ///
    /// Trees are the exception, at the user's wish (`docs/aok-compat.md`):
    /// the next one is the closest to the drop site (`wood_drop`), and any
    /// tree closer to it than the last one counts, however far off.
    pub(crate) fn move_on(&mut self, lost: &[Lost]) {
        if lost.is_empty() {
            return;
        }
        // The units moved, and some went: the buckets are made again.
        self.index_units();
        for i in 0..self.units.len() {
            let (site, delivering) = match self.units[i].task {
                Task::Gather { site } => (site, false),
                Task::Deliver { site, .. } => (site, true),
                _ => continue,
            };
            let Some(gone) = lost.iter().find(|l| l.id == site) else {
                continue;
            };
            match self.find_like(i, gone, !delivering) {
                Some(Like::Site(new, _)) if delivering => {
                    if let Task::Deliver { dropsite, .. } = self.units[i].task {
                        self.units[i].task = Task::Deliver {
                            site: new,
                            dropsite,
                        };
                    }
                }
                Some(Like::Site(new, path)) => {
                    self.units[i].task = Task::Gather { site: new };
                    self.units[i].path = path;
                }
                Some(Like::Prey(target)) => {
                    self.units[i].task = Task::Attack { target };
                    self.units[i].path.clear();
                }
                None if delivering => {}
                None => match self.units[i].carrying {
                    // What it carries goes to a dropsite, or it idles.
                    Some((kind, _)) => self.go_deliver(i, site, kind),
                    None => {
                        self.units[i].task = Task::Idle;
                        self.units[i].path.clear();
                    }
                },
            }
        }
    }

    /// The nearest like of `lost` for unit `i`, around where `lost` was.
    fn find_like(&self, i: usize, lost: &Lost, prey: bool) -> Option<Like> {
        let me = &self.units[i];
        let owner = me.owner;
        let gatherer = self.type_of(me).gatherer.as_ref()?;
        let hunts = prey && lost.meat && gatherer.hunt.is_some();
        let reach = self.type_of(me).search_radius;
        let reach = if reach > Fixed::ZERO {
            reach
        } else {
            Fixed::from_int(RETARGET_RANGE)
        };
        let range = reach * reach;
        let camp = (lost.kind == ResourceKind::Wood)
            .then(|| self.wood_drop(i))
            .flatten();
        let to_camp = |pos: Phys2| {
            camp.map_or(Fixed::ZERO, |(at, half)| {
                distance_to_footprint(pos, at, half)
            })
        };
        // A tree this close to the camp counts however far it is from the last.
        let nearer = camp.map(|_| to_camp(lost.pos));
        let near = |j: usize| {
            let u = &self.units[j];
            let t = self.type_of(u);
            let theirs = u.owner.is_none() || u.owner == owner;
            if u.supply_left.is_some_and(|n| n > 0) {
                let like = t.supply.is_some_and(|s| s.kind == lost.kind)
                    && t.gather_group == lost.group
                    && t.carcass.map(|c| c.herded) == lost.herded
                    && (t.class == FARM_CLASS) == lost.farm
                    && (u.owner.is_none() || (u.owner == owner && u.is_complete()))
                    && !self.worked_by_another(u.id, i);
                return like.then_some((u.id, false));
            }
            // A live animal of the type that leaves the lost carcass.
            let prey = hunts && u.hp > 0 && theirs && t.leaves_id == Some(lost.unit_type);
            prey.then_some((u.id, true))
        };
        let ranked = |j: usize| {
            let (id, prey) = near(j)?;
            let pos = self.units[j].pos;
            let from_lost = distance_squared(lost.pos, pos);
            let from_camp = to_camp(pos);
            (from_lost <= range || nearer.is_some_and(|d| from_camp <= d))
                .then_some((from_camp, from_lost, id, prey))
        };
        let mut found: Vec<_> = if camp.is_none() && self.buckets.hold(self.units.len()) {
            let tiles = crate::buckets::tiles_up(reach) + self.buckets.extent + 1;
            self.buckets
                .near(lost.pos.tile(), tiles)
                .filter_map(ranked)
                .collect()
        } else {
            (0..self.units.len()).filter_map(ranked).collect()
        };
        found.sort();
        for (_, _, id, is_prey) in found {
            if is_prey {
                return Some(Like::Prey(id));
            }
            if let Some(path) = self.path_to_site(me.pos, id, i) {
                return Some(Like::Site(id, path));
            }
        }
        None
    }

    /// Where unit `i` takes its wood: the drop site it is walking to, or the
    /// nearest one it can reach, as its middle and half its width.
    fn wood_drop(&self, i: usize) -> Option<(Phys2, Fixed)> {
        let me = &self.units[i];
        let shape = |u: &crate::unit::Unit| {
            let size = self.type_of(u).footprint.unwrap_or(1);
            (u.pos, Fixed::from_ratio(i64::from(size), 2))
        };
        if let Task::Deliver { dropsite, .. } = me.task {
            return self.unit(dropsite).map(shape);
        }
        let mut drops: Vec<(Fixed, UnitId, (Phys2, Fixed))> = self
            .units
            .iter()
            .filter(|u| {
                u.owner == me.owner
                    && u.is_complete()
                    && self.type_of(u).dropsite.contains(&ResourceKind::Wood)
            })
            .map(|u| {
                let (at, half) = shape(u);
                (distance_to_footprint(me.pos, at, half), u.id, (at, half))
            })
            .collect();
        drops.sort_by_key(|&(d, id, _)| (d, id));
        drops
            .into_iter()
            .find(|&(_, id, _)| self.path_next_to_unit(me.pos, id, i).is_some())
            .map(|(.., shape)| shape)
    }

    /// Counts down the lifetime of stumps, carcasses and the like, and removes
    /// what has run out.
    pub(crate) fn decay_units(&mut self) {
        let mut gone = false;
        for i in 0..self.units.len() {
            // A type without a lifetime never decays, whatever an older save
            // recorded: felled trees' stumps stay forever.
            if let Some(left) = self.units[i].decay
                && self.type_of(&self.units[i]).lifetime.is_some()
            {
                self.units[i].decay = Some(left.saturating_sub(1));
                gone |= left <= 1;
            }
        }
        if gone {
            // A carcass that lies too long goes with a gatherer on it.
            let lost: Vec<Lost> = self
                .units
                .iter()
                .filter(|u| u.decay == Some(0) && self.type_of(u).supply.is_some())
                .map(|u| self.lost(u))
                .collect();
            self.units.retain(|u| u.decay != Some(0));
            self.rebuild_blocked();
            self.move_on(&lost);
        }
    }

    /// One tick of gathering by unit `i` from site `j`.
    pub(crate) fn gather_from(&mut self, i: usize, j: usize) {
        let site = self.units[j].id;
        let kind = self
            .type_of(&self.units[j])
            .supply
            .expect("site has supply")
            .kind;
        let gatherer = self
            .type_of(&self.units[i])
            .gatherer
            .as_ref()
            .expect("validated gatherer");
        let site_type = self.type_of(&self.units[j]);
        // Meat from a carcass comes at the hunter's rate, and a hunter
        // carries its own load; livestock at the shepherd's, fish at the
        // fisherman's (each a villager variant of its own in AoK).
        let carcass = site_type.carcass.is_some() || site_type.lifetime.is_some();
        let herded = site_type.carcass.is_some_and(|c| c.herded);
        let hunted = carcass && !herded;
        let rate = gatherer
            .class_rates
            .iter()
            .find(|(class, _)| *class == site_type.class)
            .map(|&(_, rate)| rate)
            .or(gatherer.herd_rate.filter(|_| herded))
            .or(gatherer.hunt_rate.filter(|_| carcass))
            .or(gatherer
                .fish_rate
                .filter(|_| FISH_CLASSES.contains(&site_type.class)))
            .or(gatherer.farm_rate.filter(|_| self.units[j].owner.is_some()))
            .or_else(|| gatherer.rate(kind))
            .expect("validated gather rate");
        let farming = self.units[j].owner.is_some() && !carcass;
        let capacity = gatherer
            .hunt_capacity
            .filter(|_| hunted)
            .or(gatherer.farm_capacity.filter(|_| farming))
            .unwrap_or(gatherer.capacity);
        let capacity = Fixed::from_int(i32::try_from(capacity).expect("capacity fits i32"));
        let per_tick =
            rate / Fixed::from_int(i32::try_from(TICKS_PER_SECOND).expect("small constant"));

        let old = match self.units[i].carrying {
            Some((k, amount)) if k == kind => amount,
            _ => Fixed::ZERO,
        };
        let whole = |v: Fixed| v.raw() >> Fixed::FRAC_BITS;
        // A load can be more than this site's gatherer carries (a farmer's
        // turned to another job): it is kept and delivered.
        let mut new = (old + per_tick).min(capacity.max(old));
        let left = self.units[j].supply_left.expect("site has supply");
        // Whole units leave the site as the carried amount crosses them.
        let wanted = whole(new) - whole(old);
        let taken = wanted.min(i64::from(left));
        if taken < wanted {
            new = Fixed::from_raw((whole(old) + taken) << Fixed::FRAC_BITS);
        }
        let taken = u32::try_from(taken).expect("taken is small and non-negative");
        self.units[j].supply_left = Some(left - taken);
        // The first wood off a tree fells it: it no longer blocks the way.
        if taken > 0 && self.felled(&self.units[j]) && left == self.supply_of(&self.units[j]) {
            self.rebuild_blocked();
        }
        self.units[i].carrying = Some((kind, new));

        // A gatherer is full and delivers; at a site it emptied it waits
        // for the site's removal, which moves it on to the like of it, or
        // to deliver what it carries.
        if new >= capacity && whole(new) > 0 {
            self.go_deliver(i, site, kind);
        }
    }

    /// Sends unit `i` to the nearest reachable own dropsite for `kind`; idles it if there is none.
    pub(crate) fn go_deliver(&mut self, i: usize, site: UnitId, kind: ResourceKind) {
        let owner = self.units[i].owner;
        let from = self.units[i].pos;
        // Nearest by the distance to the building's edge, so a big Town Centre
        // is not passed over for a small camp whose middle is a little closer.
        let mut dropsites: Vec<(Fixed, UnitId)> = self
            .units
            .iter()
            .filter(|u| {
                u.owner == owner && u.is_complete() && self.type_of(u).dropsite.contains(&kind)
            })
            .map(|u| {
                let half = Fixed::from_ratio(i64::from(self.type_of(u).footprint.unwrap_or(1)), 2);
                (distance_to_footprint(from, u.pos, half), u.id)
            })
            .collect();
        dropsites.sort();
        for (_, dropsite) in dropsites {
            if let Some(path) = self.path_next_to_unit(from, dropsite, i) {
                self.units[i].task = Task::Deliver { site, dropsite };
                self.units[i].path = path;
                return;
            }
        }
        self.units[i].task = Task::Idle;
    }

    /// Unit `i` has arrived at a dropsite: deposits its load and returns to work.
    /// The fraction of a load is lost: a stand-in, see U-ECO-3 in `docs/de-unknowns.md`.
    pub(crate) fn deposit(&mut self, i: usize, site: UnitId) {
        let unit = &mut self.units[i];
        let (kind, amount) = unit
            .carrying
            .take()
            .expect("delivering units carry resources");
        let owner = unit.owner.expect("gaia does not deliver");
        let whole = u32::try_from(amount.raw() >> Fixed::FRAC_BITS).expect("load fits u32");
        self.stockpiles[usize::from(owner.0)][kind.index()] += whole;

        // Back to the site unless it is gone or has run dry.
        let group = self.unit(site).and_then(|s| self.type_of(s).gather_group);
        if self
            .unit(site)
            .is_some_and(|s| s.supply_left.is_none_or(|n| n > 0))
        {
            self.start_gather(i, site);
        } else {
            self.retarget(i, kind, group);
        }
    }

    /// Sends unit `i` to the nearest reachable site of `kind` within range;
    /// idles it if there is none. With data that marks the sites gatherers
    /// move on to by themselves (AoK's auto-gather), only those count, and
    /// only those of the same gather `group` as the site that ran out: a
    /// forager goes to another bush, not to a farm or a deer.
    pub(crate) fn retarget(&mut self, i: usize, kind: ResourceKind, group: Option<u8>) {
        self.retarget_kinds(i, &[kind], group);
    }

    /// [`Self::retarget`] over several kinds at once: the nearest site of any.
    pub(crate) fn retarget_kinds(&mut self, i: usize, kinds: &[ResourceKind], group: Option<u8>) {
        let grouped = self
            .data
            .unit_types
            .iter()
            .any(|t| t.gather_group.is_some());
        let from = self.units[i].pos;
        let owner = self.units[i].owner;
        // As far as the gatherer's search radius reaches, where the data gives one.
        let reach = self.type_of(&self.units[i]).search_radius;
        let range = if reach > Fixed::ZERO {
            reach * reach
        } else {
            Fixed::from_int(RETARGET_RANGE * RETARGET_RANGE)
        };
        let mut sites: Vec<(Fixed, UnitId)> = self
            .units
            .iter()
            .filter(|u| u.supply_left.is_some_and(|n| n > 0))
            // Only gaia's sites and one's own finished ones, as for a command.
            .filter(|u| u.owner.is_none() || (u.owner == owner && u.is_complete()))
            .filter(|u| !self.worked_by_another(u.id, i))
            .filter(|u| {
                self.type_of(u)
                    .supply
                    .is_some_and(|s| kinds.contains(&s.kind))
            })
            .filter(|u| {
                let g = self.type_of(u).gather_group;
                !grouped || (g.is_some() && (group.is_none() || g == group))
            })
            .map(|u| (distance_squared(from, u.pos), u.id))
            .filter(|&(d, _)| d <= range)
            .collect();
        sites.sort();
        for (_, site) in sites {
            if let Some(path) = self.path_to_site(from, site, i) {
                self.units[i].task = Task::Gather { site };
                self.units[i].path = path;
                return;
            }
        }
        self.units[i].task = Task::Idle;
        self.units[i].path.clear();
    }

    /// Path from `from` to a free tile next to `target`'s footprint.
    pub(crate) fn path_next_to_unit(
        &self,
        from: Phys2,
        target: UnitId,
        i: usize,
    ) -> Option<Vec<Phys2>> {
        let t = self.unit(target)?;
        let size = self.type_of(t).footprint.unwrap_or(1);
        find_path_next_to(&self.grid_of(i), from, (t.pos.tile(), size))
    }
}

/// The squared distance from `from` to the square of half-width `half` around `centre`.
fn distance_to_footprint(from: Phys2, centre: Phys2, half: Fixed) -> Fixed {
    let d = from - centre;
    let out = |v: Fixed| {
        let v = if v < Fixed::from_int(0) { -v } else { v } - half;
        if v < Fixed::from_int(0) {
            Fixed::from_int(0)
        } else {
            v
        }
    };
    let (ne, se) = (out(d.ne), out(d.se));
    ne * ne + se * se
}

fn distance_squared(a: Phys2, b: Phys2) -> Fixed {
    let d = a - b;
    d.ne * d.ne + d.se * d.se
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::{Fixed, Phys2, Tile};
    use oar_data::{CivId, GameData, ResourceKind, TerrainId, UnitTypeId};

    use crate::command::{
        Command, CommandPayload, PlayerId, Rejected, Rejection, TICKS_PER_SECOND,
    };
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Task, UnitId};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const TREE: UnitTypeId = UnitTypeId(3);
    const TOWN_CENTER: UnitTypeId = UnitTypeId(7);
    const P0: PlayerId = PlayerId(0);
    const WOOD: usize = 1;

    fn data(tree_wood: u32) -> Arc<GameData> {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        data.unit_types[usize::from(TREE.0)]
            .supply
            .as_mut()
            .unwrap()
            .amount = tree_wood;
        Arc::new(data)
    }

    fn c(ne: i32, se: i32) -> Phys2 {
        Tile::new(ne, se).center()
    }

    fn unit(owner: Option<PlayerId>, unit_type: UnitTypeId, ne: i32, se: i32) -> StartUnit {
        StartUnit {
            owner,
            unit_type,
            pos: c(ne, se),
        }
    }

    /// Unit 0: villager at (3, 3); 1: tree at (4, 3); 2: town centre at (8, 2);
    /// 3: tree at (4, 6); 4: militia at (1, 1).
    fn units() -> Vec<StartUnit> {
        vec![
            unit(Some(P0), VILLAGER, 3, 3),
            unit(None, TREE, 4, 3),
            unit(Some(P0), TOWN_CENTER, 8, 2),
            unit(None, TREE, 4, 6),
            unit(Some(P0), MILITIA, 1, 1),
        ]
    }

    fn sim_with(tree_wood: u32, units: Vec<StartUnit>) -> Sim {
        let setup = GameSetup {
            seed: 3,
            players: 1,
            resources: [0; 4],
            civs: vec![CivId(0); 1],
            map: Map::new(16, 16, TerrainId(0)),
            units,
        };
        Sim::new(data(tree_wood), &setup).unwrap()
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

    fn run(sim: &mut Sim, ticks: u32) {
        for _ in 0..ticks {
            sim.step(&[]).unwrap();
        }
    }

    fn carried(sim: &Sim, id: u32) -> Fixed {
        sim.unit(UnitId(id))
            .unwrap()
            .carrying
            .map_or(Fixed::ZERO, |(_, a)| a)
    }

    #[test]
    fn a_load_larger_than_the_villager_carries_is_delivered_whole() {
        let mut sim = sim_with(100, units());
        sim.units[0].carrying = Some((ResourceKind::Wood, Fixed::from_int(25)));
        sim.step(&gather(&[0], 1)).unwrap();
        run(&mut sim, 400);
        assert!(sim.stockpile(P0)[WOOD] >= 25);
    }

    #[test]
    fn villager_fills_up_at_the_gather_rate_then_delivers() {
        let mut sim = sim_with(100, units());
        sim.step(&gather(&[0], 1)).unwrap();
        let rate = sim.data().unit_types[0]
            .gatherer
            .as_ref()
            .unwrap()
            .rate(ResourceKind::Wood)
            .unwrap();
        let per_tick = rate.raw() / i64::from(TICKS_PER_SECOND);
        let expected = (10 * Fixed::ONE.raw() + per_tick - 1) / per_tick;
        let mut ticks = 1;
        while carried(&sim, 0) < Fixed::from_int(10) {
            sim.step(&[]).unwrap();
            ticks += 1;
            assert!(ticks < 1000, "never filled up");
        }
        assert!(
            (expected - 1..=expected + 1).contains(&ticks),
            "full after {ticks}, expected {expected}"
        );
        while sim.stockpile(P0)[WOOD] == 0 {
            sim.step(&[]).unwrap();
            ticks += 1;
            assert!(ticks < 2000, "never delivered");
        }
        assert_eq!(sim.stockpile(P0)[WOOD], 10);
        assert_eq!(sim.unit(UnitId(1)).unwrap().supply_left, Some(90));
    }

    #[test]
    fn a_villager_delivers_to_the_nearest_town_centre() {
        // The first town centre is far away; the second stands near the tree.
        let mut start = units();
        start[2] = unit(Some(P0), TOWN_CENTER, 14, 14);
        start.push(unit(Some(P0), TOWN_CENTER, 8, 2));
        let mut sim = sim_with(100, start);
        sim.step(&gather(&[0], 1)).unwrap();
        for _ in 0..2000 {
            sim.step(&[]).unwrap();
            if let Task::Deliver { dropsite, .. } = sim.unit(UnitId(0)).unwrap().task() {
                assert_eq!(dropsite, UnitId(5));
                return;
            }
        }
        panic!("never delivered");
    }

    #[test]
    fn gathering_repeats_and_conserves_resources() {
        let mut sim = sim_with(100, units());
        sim.step(&gather(&[0], 1)).unwrap();
        for _ in 0..4000 {
            sim.step(&[]).unwrap();
            let left = sim.unit(UnitId(1)).map_or(0, |t| t.supply_left.unwrap());
            let carried = carried(&sim, 0).raw() >> Fixed::FRAC_BITS;
            let total = i64::from(sim.stockpile(P0)[WOOD]) + carried + i64::from(left);
            assert_eq!(
                total,
                100,
                "wood appeared or vanished at tick {}",
                sim.tick()
            );
        }
        assert!(sim.stockpile(P0)[WOOD] >= 30);
    }

    #[test]
    fn exhausted_site_is_removed_and_gatherers_move_to_the_nearest_one() {
        let mut more = units();
        more.push(unit(Some(P0), VILLAGER, 5, 4));
        let mut sim = sim_with(5, more);
        sim.step(&gather(&[0, 5], 1)).unwrap();
        for _ in 0..3000 {
            sim.step(&[]).unwrap();
            if sim.unit(UnitId(1)).is_none() {
                break;
            }
        }
        assert!(sim.unit(UnitId(1)).is_none(), "tree 1 was never exhausted");
        assert_eq!(sim.unit(UnitId(2)).unwrap().unit_type, TOWN_CENTER);
        assert!(sim.units().windows(2).all(|w| w[0].id < w[1].id));
        for v in [0, 5] {
            assert!(
                matches!(
                    sim.unit(UnitId(v)).unwrap().task(),
                    Task::Gather { site: UnitId(3) }
                        | Task::Deliver {
                            site: UnitId(3),
                            ..
                        }
                ),
                "villager {v}: {:?}",
                sim.unit(UnitId(v)).unwrap().task()
            );
        }
    }

    #[test]
    fn a_lumberjacks_next_tree_is_the_one_closest_to_its_drop_site() {
        let mut start = units();
        // Unit 5: much closer to the town centre than the felled tree, but
        // beyond the villager's search radius of it.
        start[2] = unit(Some(P0), TOWN_CENTER, 12, 2);
        start.push(unit(None, TREE, 10, 6));
        let mut sim = sim_with(5, start);
        sim.step(&gather(&[0], 1)).unwrap();
        for _ in 0..3000 {
            sim.step(&[]).unwrap();
            if sim.unit(UnitId(1)).is_none() {
                break;
            }
        }
        assert!(matches!(
            sim.unit(UnitId(0)).unwrap().task(),
            Task::Gather { site: UnitId(5) }
                | Task::Deliver {
                    site: UnitId(5),
                    ..
                }
        ));
    }

    #[test]
    fn without_another_site_gatherers_go_idle() {
        let mut lone = units();
        lone.remove(3);
        let mut sim = sim_with(5, lone);
        sim.step(&gather(&[0], 1)).unwrap();
        run(&mut sim, 3000);
        assert!(sim.unit(UnitId(1)).is_none());
        assert_eq!(sim.unit(UnitId(0)).unwrap().task(), Task::Idle);
        assert_eq!(sim.stockpile(P0)[WOOD], 5);
    }

    #[test]
    fn without_a_dropsite_villager_stays_full_and_idle() {
        let mut no_tc = units();
        no_tc.remove(2);
        let mut sim = sim_with(100, no_tc);
        sim.step(&gather(&[0], 1)).unwrap();
        run(&mut sim, 1000);
        assert_eq!(sim.unit(UnitId(0)).unwrap().task(), Task::Idle);
        assert_eq!(carried(&sim, 0), Fixed::from_int(10));
    }

    #[test]
    fn only_gaia_or_own_finished_units_can_be_gathered() {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let house = data.unit_type_id("house").unwrap();
        data.unit_types[usize::from(house.0)].supply = Some(oar_data::Supply {
            kind: ResourceKind::Food,
            amount: 175,
        });
        let p1 = PlayerId(1);
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [0, 500, 0, 0],
            civs: vec![CivId(0); 2],
            map: Map::new(16, 16, TerrainId(0)),
            units: vec![
                unit(Some(P0), VILLAGER, 3, 3),
                unit(Some(P0), house, 5, 3),
                unit(Some(p1), house, 5, 8),
                unit(Some(P0), TOWN_CENTER, 10, 2),
            ],
        };
        let mut sim = Sim::new(Arc::new(data), &setup).unwrap();
        sim.step(&gather(&[0], 2)).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotGather(UnitId(0))
            }],
            "an enemy's"
        );
        let build = Command {
            tick: 1,
            player: P0,
            payload: CommandPayload::Build {
                units: vec![UnitId(0)],
                unit_type: house,
                at: Tile::new(12, 12),
            },
        };
        sim.step(&[build]).unwrap();
        let foundation = sim
            .units()
            .iter()
            .find(|u| !u.is_complete())
            .expect("a foundation")
            .id;
        let mut order = gather(&[0], foundation.0);
        order[0].tick = sim.tick();
        sim.step(&order).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotGather(UnitId(0))
            }],
            "unfinished"
        );
        let mut order = gather(&[0], 1);
        order[0].tick = sim.tick();
        sim.step(&order).unwrap();
        assert!(sim.rejections().is_empty());
        assert_eq!(
            sim.unit(UnitId(0)).unwrap().task(),
            Task::Gather { site: UnitId(1) },
            "one's own"
        );
    }

    #[test]
    fn invalid_gather_orders_are_skipped_and_reported() {
        let mut sim = sim_with(100, units());
        for (units, target, reason) in [
            (vec![4], 1, Rejection::CannotGather(UnitId(4))),
            (vec![0], 2, Rejection::CannotGather(UnitId(0))),
            (vec![0], 9, Rejection::UnknownUnit(UnitId(9))),
            (vec![1], 3, Rejection::NotOwner(UnitId(1))),
        ] {
            let mut order = gather(&units, target);
            order[0].tick = sim.tick();
            sim.step(&order).unwrap();
            assert_eq!(sim.rejections(), [Rejected { player: P0, reason }]);
        }
        assert_eq!(sim.unit(UnitId(0)).unwrap().task(), Task::Idle);
        assert_eq!(sim.unit(UnitId(4)).unwrap().task(), Task::Idle);
        assert_eq!(sim.tick(), 4);
    }

    #[test]
    fn valid_gatherers_of_a_partly_invalid_order_still_gather() {
        let mut sim = sim_with(100, units());
        sim.step(&gather(&[4, 0], 1)).unwrap();
        assert_eq!(
            sim.rejections(),
            [Rejected {
                player: P0,
                reason: Rejection::CannotGather(UnitId(4))
            }]
        );
        assert_eq!(
            sim.unit(UnitId(0)).unwrap().task(),
            Task::Gather { site: UnitId(1) }
        );
    }

    #[test]
    fn move_cancels_gathering_but_keeps_the_load() {
        let mut sim = sim_with(100, units());
        sim.step(&gather(&[0], 1)).unwrap();
        run(&mut sim, 100);
        let load = carried(&sim, 0);
        assert!(load > Fixed::ZERO);
        let mv = Command {
            tick: sim.tick(),
            player: P0,
            payload: CommandPayload::Move {
                units: vec![UnitId(0)],
                target: c(2, 10),
            },
        };
        sim.step(&[mv]).unwrap();
        run(&mut sim, 300);
        let v = sim.unit(UnitId(0)).unwrap();
        assert_eq!(v.task(), Task::Idle);
        assert_eq!(v.pos, c(2, 10));
        assert_eq!(carried(&sim, 0), load);
    }

    #[test]
    fn immobile_units_ignore_move_orders() {
        let mut sim = sim_with(100, units());
        let mv = Command {
            tick: 0,
            player: P0,
            payload: CommandPayload::Move {
                units: vec![UnitId(2)],
                target: c(1, 12),
            },
        };
        sim.step(&[mv]).unwrap();
        let tc = sim.unit(UnitId(2)).unwrap();
        assert!(!tc.is_moving());
        assert_eq!(tc.task(), Task::Idle);
    }

    #[test]
    fn gathering_changes_checksums() {
        let mut a = sim_with(100, units());
        let mut b = sim_with(100, units());
        a.step(&gather(&[0], 1)).unwrap();
        b.step(&[]).unwrap();
        run(&mut a, 5);
        run(&mut b, 5);
        assert_ne!(a.checksum(), b.checksum());
    }

    /// Two players: P0's villager (unit 0) and town centre (unit 1), a tree
    /// of gaia (unit 2) and a farm of each player (units 3 and 4), which are
    /// trees that cost 60 wood.
    fn farm_world(farm_wood: u32, wood: u32) -> Sim {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let tree = &mut data.unit_types[usize::from(TREE.0)];
        tree.supply.as_mut().unwrap().amount = farm_wood;
        tree.cost = oar_data::Cost {
            food: 0,
            wood: 60,
            gold: 0,
            stone: 0,
        };
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [0, wood, 0, 0],
            civs: vec![CivId(0); 2],
            map: Map::new(24, 16, TerrainId(0)),
            units: vec![
                unit(Some(P0), VILLAGER, 3, 3),
                unit(Some(P0), TOWN_CENTER, 8, 2),
                unit(None, TREE, 12, 12),
                unit(Some(P0), TREE, 4, 3),
                unit(Some(PlayerId(1)), TREE, 4, 8),
            ],
        };
        Sim::new(Arc::new(data), &setup).unwrap()
    }

    fn reseed(farm: u32, tick: u64) -> Vec<Command> {
        vec![Command {
            tick,
            player: P0,
            payload: CommandPayload::Reseed { farm: UnitId(farm) },
        }]
    }

    /// Steps until the farm (unit 3) is empty.
    fn empty_the_farm(sim: &mut Sim) {
        let mut order = gather(&[0], 3);
        order[0].tick = sim.tick();
        sim.step(&order).unwrap();
        for _ in 0..2000 {
            if sim.unit(UnitId(3)).and_then(|f| f.supply_left) == Some(0) {
                return;
            }
            sim.step(&[]).unwrap();
        }
        panic!("the farm never ran out");
    }

    #[test]
    fn a_players_emptied_site_stays_where_gaia_s_is_removed() {
        let mut sim = farm_world(3, 0);
        empty_the_farm(&mut sim);
        run(&mut sim, 20);
        let farm = sim.unit(UnitId(3)).expect("an emptied farm stays");
        assert_eq!(farm.supply_left, Some(0));
        // Gaia's tree of the same amount is gone once it is empty.
        let mut sim = farm_world(3, 0);
        sim.step(&gather(&[0], 2)).unwrap();
        for _ in 0..3000 {
            sim.step(&[]).unwrap();
            if sim.unit(UnitId(2)).is_none() {
                return;
            }
        }
        panic!("gaia's tree should be removed when empty");
    }

    #[test]
    fn gatherers_never_move_on_to_a_site_of_the_enemy() {
        let mut sim = farm_world(3, 0);
        // Gaia's tree is far; the enemy's farm (unit 4) is near the villager.
        sim.step(&gather(&[0], 3)).unwrap();
        for _ in 0..3000 {
            sim.step(&[]).unwrap();
            if let Some(Task::Gather { site }) = sim.unit(UnitId(0)).map(|u| u.task()) {
                assert_ne!(site, UnitId(4), "went to the enemy's farm");
            }
        }
    }

    #[test]
    fn reseeding_pays_the_price_and_fills_the_farm_again() {
        let mut sim = farm_world(3, 100);
        empty_the_farm(&mut sim);
        run(&mut sim, 60);
        let wood = sim.stockpile(P0)[WOOD];
        assert!(wood >= 60, "the load is delivered: {wood}");
        sim.step(&reseed(3, sim.tick())).unwrap();
        assert!(sim.rejections().is_empty(), "{:?}", sim.rejections());
        assert_eq!(sim.unit(UnitId(3)).unwrap().supply_left, Some(3));
        assert_eq!(sim.stockpile(P0)[WOOD], wood - 60);
    }

    #[test]
    fn only_an_own_finished_empty_farm_can_be_reseeded_and_paid_for() {
        let mut sim = farm_world(3, 0);
        let refused = |sim: &Sim, reason| {
            assert_eq!(sim.rejections(), [Rejected { player: P0, reason }]);
        };
        sim.step(&reseed(3, sim.tick())).unwrap();
        refused(&sim, Rejection::CannotReseed); // not empty
        sim.step(&reseed(4, sim.tick())).unwrap();
        refused(&sim, Rejection::NotOwner(UnitId(4))); // the enemy's
        sim.step(&reseed(99, sim.tick())).unwrap();
        refused(&sim, Rejection::UnknownUnit(UnitId(99)));
        empty_the_farm(&mut sim);
        run(&mut sim, 60);
        // Nothing to pay with: the villager's load is all the wood there is.
        let wood = sim.stockpile(P0)[WOOD];
        assert!(wood < 60, "too little wood to reseed: {wood}");
        sim.step(&reseed(3, sim.tick())).unwrap();
        refused(&sim, Rejection::CannotAfford);
        assert_eq!(sim.unit(UnitId(3)).unwrap().supply_left, Some(0));
    }

    // --- What a used-up resource leaves behind ---

    const GOLD_MINE: UnitTypeId = UnitTypeId(4);
    const STONE_MINE: UnitTypeId = UnitTypeId(5);
    const BERRY_BUSH: UnitTypeId = UnitTypeId(6);

    /// The sandbox with a stump (the last unit type) that trees leave and
    /// that lasts `lifetime` seconds, and trees holding `tree_wood`.
    fn stump_data(lifetime: &str, tree_wood: u32) -> Arc<GameData> {
        let text = include_str!("../../../assets/sandbox.ron").replacen(
            "    ],\n    techs: [",
            &format!("        (name: \"stump\", default_armor: 0, hp: 1, radius: 0.1, lifetime: {lifetime}),\n    ],\n    techs: ["),
            1,
        );
        let tree = "name: \"tree\", default_armor: 0, hp: 20, radius: 0.5, footprint: 1,";
        let text = text.replace(tree, &format!("{tree} leaves: \"stump\","));
        let mut data = GameData::from_ron(&text).unwrap();
        data.unit_types[usize::from(TREE.0)]
            .supply
            .as_mut()
            .unwrap()
            .amount = tree_wood;
        Arc::new(data)
    }

    fn stump_sim(data: Arc<GameData>, units: Vec<StartUnit>) -> Sim {
        let setup = GameSetup {
            seed: 3,
            players: 1,
            resources: [0; 4],
            civs: vec![CivId(0); 1],
            map: Map::new(16, 16, TerrainId(0)),
            units,
        };
        Sim::new(data, &setup).unwrap()
    }

    fn stumps(sim: &Sim) -> Vec<&crate::unit::Unit> {
        let stump = sim.data().unit_type_id("stump").unwrap();
        sim.units()
            .iter()
            .filter(|u| u.unit_type == stump)
            .collect()
    }

    #[test]
    fn a_tree_lies_passable_from_the_first_wood_taken() {
        let mut sim = stump_sim(stump_data("None", 100), units());
        let tile = Tile::new(4, 3);
        let blocked = |sim: &Sim| sim.grid().cost(tile).is_none();
        assert!(blocked(&sim), "a standing tree blocks");
        sim.step(&gather(&[0], 1)).unwrap();
        for _ in 0..400 {
            sim.step(&[]).unwrap();
            if sim.unit(UnitId(1)).is_some_and(|t| sim.felled(t)) {
                assert!(!blocked(&sim), "a felled tree can be crossed");
                return;
            }
        }
        panic!("the tree was never cut");
    }

    #[test]
    fn a_felled_tree_is_gone_and_leaves_a_stump_that_later_vanishes() {
        // 2 seconds of life: 40 ticks.
        let mut sim = stump_sim(stump_data("2", 10), units());
        sim.step(&gather(&[0], 1)).unwrap();
        let mut seen_at = None;
        for _ in 0..600 {
            sim.step(&[]).unwrap();
            if seen_at.is_none() && !stumps(&sim).is_empty() {
                seen_at = Some(sim.tick());
                assert!(sim.unit(UnitId(1)).is_none(), "the tree is gone at once");
                let stump = stumps(&sim)[0];
                assert_eq!(stump.pos, c(4, 3), "where the tree stood");
                assert_eq!(stump.owner, None);
            }
            if let Some(at) = seen_at
                && stumps(&sim).is_empty()
            {
                let lasted = sim.tick() - at;
                assert!((39..=41).contains(&lasted), "lasted {lasted} ticks");
                return;
            }
        }
        panic!("the stump never appeared or never vanished: {seen_at:?}");
    }

    #[test]
    fn the_tree_next_to_it_is_untouched_and_stays_a_tree() {
        let mut sim = stump_sim(stump_data("2", 10), units());
        sim.step(&gather(&[0], 1)).unwrap();
        for _ in 0..300 {
            sim.step(&[]).unwrap();
        }
        let other = sim.unit(UnitId(3)).unwrap();
        assert_eq!(other.unit_type, TREE);
        assert_eq!(other.supply_left, Some(10));
    }

    #[test]
    fn every_kind_of_resource_is_gone_when_it_runs_out() {
        let mut sim = stump_sim(
            stump_data("180", 100),
            vec![
                unit(Some(P0), TOWN_CENTER, 8, 2),
                unit(None, TREE, 4, 3),
                unit(None, GOLD_MINE, 6, 6),
                unit(None, STONE_MINE, 8, 8),
                unit(None, BERRY_BUSH, 10, 10),
            ],
        );
        for u in &mut sim.units {
            if u.owner.is_none() {
                u.supply_left = Some(0);
            }
        }
        sim.step(&[]).unwrap();
        for id in 1..=4 {
            assert!(sim.unit(UnitId(id)).is_none(), "resource {id} is gone");
        }
        // Only trees leave something: a stump, new and decaying.
        assert_eq!(sim.units().len(), 2, "the town centre and one stump");
        assert_eq!(stumps(&sim).len(), 1);
        assert!(stumps(&sim)[0].decay.is_some());
        // The map is walkable where they stood.
        let width = usize::from(sim.map.width());
        for (ne, se) in [(4, 3), (6, 6), (8, 8), (10, 10)] {
            assert!(!sim.blocked[se * width + ne], "({ne}, {se}) is free again");
        }
    }

    #[test]
    fn a_decaying_stump_survives_a_save_and_vanishes_on_time() {
        let data = stump_data("2", 10);
        let mut sim = stump_sim(data.clone(), units());
        sim.step(&gather(&[0], 1)).unwrap();
        while stumps(&sim).is_empty() {
            sim.step(&[]).unwrap();
        }
        for _ in 0..10 {
            sim.step(&[]).unwrap();
        }
        let save = sim.to_save();
        assert!(save.units.iter().any(|u| u.decay.is_some()));
        let mut restored = Sim::from_save(data, &save).unwrap();
        assert_eq!(restored.checksum(), sim.checksum());
        for _ in 0..60 {
            sim.step(&[]).unwrap();
            restored.step(&[]).unwrap();
            assert_eq!(restored.checksum(), sim.checksum());
        }
        assert!(stumps(&sim).is_empty() && stumps(&restored).is_empty());
    }

    #[test]
    fn a_stump_of_a_type_without_a_lifetime_never_decays() {
        let data = stump_data("None", 10);
        let mut sim = stump_sim(data, units());
        sim.step(&gather(&[0], 1)).unwrap();
        while stumps(&sim).is_empty() {
            sim.step(&[]).unwrap();
        }
        // What an older save may hold: a stump that was counting down.
        let id = stumps(&sim)[0].id;
        let i = sim.index_of(id).unwrap();
        sim.units[i].decay = Some(1);
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(stumps(&sim).len(), 1);
    }

    /// The sandbox with AoK's farm (class 49, walked across, 175 food) that
    /// leaves a dead farm a building may stand on.
    fn farm_data() -> Arc<GameData> {
        let farms = "        (name: \"farm\", hp: 480, default_armor: 0, radius: 1.5, footprint: 3, passable: true,
            class: 49, supply: (kind: Food, amount: 175), cost: (wood: 60), create_time: 15,
            leaves: \"dead_farm\"),
        (name: \"dead_farm\", hp: 1, default_armor: 0, radius: 1.5, footprint: 3, passable: true, built_on: true,
            lifetime: 100),
    ],\n    techs: [";
        let text = include_str!("../../../assets/sandbox.ron")
            .replacen("    ],\n    techs: [", farms, 1)
            .replacen("builds: [\"house\",", "builds: [\"farm\", \"house\",", 1);
        Arc::new(GameData::from_ron(&text).unwrap())
    }

    /// Villagers 0 and 1, a town centre (2), a farm (3) at (8, 8) and the
    /// farm's type.
    fn farm_sim(wood: u32) -> (Sim, UnitTypeId) {
        farm_sim_with(farm_data(), wood)
    }

    fn farm_sim_with(data: Arc<GameData>, wood: u32) -> (Sim, UnitTypeId) {
        let farm = data.unit_type_id("farm").unwrap();
        let setup = GameSetup {
            seed: 3,
            players: 1,
            resources: [0, wood, 0, 0],
            civs: vec![CivId(0)],
            map: Map::new(20, 20, TerrainId(0)),
            units: vec![
                unit(Some(P0), VILLAGER, 4, 9),
                unit(Some(P0), VILLAGER, 4, 10),
                unit(Some(P0), TOWN_CENTER, 12, 12),
                unit(Some(P0), farm, 8, 8),
            ],
        };
        (Sim::new(data, &setup).unwrap(), farm)
    }

    #[test]
    fn one_villager_works_a_farm_standing_on_it() {
        let (mut sim, _) = farm_sim(0);
        sim.step(&gather(&[0, 1], 3)).unwrap();
        run(&mut sim, 200);
        let farmer = sim.unit(UnitId(0)).unwrap();
        assert_eq!(farmer.task(), Task::Gather { site: UnitId(3) });
        assert_eq!(
            farmer.pos.tile(),
            Tile::new(9, 9),
            "in the middle of the field"
        );
        assert_eq!(sim.unit(UnitId(1)).unwrap().task(), Task::Idle);
        // Units walk across a farm.
        assert!(sim.grid().cost(Tile::new(8, 8)).is_some());
    }

    /// A right click on a farm still being built is no gathering order (which
    /// the game would answer with "cannot gather that"): it is left to the
    /// builders.
    #[test]
    fn a_farm_under_construction_is_not_gathered_from() {
        let mut data = (*farm_data()).clone();
        data.unit_types[usize::from(VILLAGER.0)].tasks = vec![oar_data::TaskRule {
            kind: 5,
            class: super::FARM_CLASS,
            unit: None,
            default: false,
            diplomacy: 1,
            carry_check: true,
            combat: false,
            group: false,
        }];
        let (mut sim, _) = farm_sim_with(Arc::new(data), 0);
        let kind = |sim: &Sim| sim.task_for(UnitId(0), UnitId(3)).map(|r| r.kind);
        sim.units[3].construction = Some(Fixed::ZERO);
        assert_eq!(kind(&sim), None);
        sim.units[3].construction = None;
        assert_eq!(kind(&sim), Some(5));
    }

    #[test]
    fn a_builder_left_without_a_field_goes_on_to_the_next_farm() {
        let (mut sim, farm) = farm_sim(60);
        sim.units[3].construction = Some(Fixed::ZERO);
        let tick = sim.tick();
        let build = |units, at| Command {
            tick,
            player: P0,
            payload: CommandPayload::Build {
                units,
                unit_type: farm,
                at,
            },
        };
        // A second foundation beside the first, then both builders on the first.
        sim.step(&[build(vec![UnitId(0)], Tile::new(4, 4))])
            .unwrap();
        let next = sim.units().last().expect("placed").id;
        sim.step(&[Command {
            tick: sim.tick(),
            player: P0,
            payload: CommandPayload::Repair {
                units: vec![UnitId(0), UnitId(1)],
                target: UnitId(3),
            },
        }])
        .unwrap();
        for _ in 0..600 {
            sim.step(&[]).unwrap();
            if sim.unit(UnitId(3)).unwrap().is_complete() {
                break;
            }
        }
        let task = |id| sim.unit(UnitId(id)).unwrap().task();
        assert_eq!(task(0), Task::Gather { site: UnitId(3) });
        assert_eq!(task(1), Task::Build { site: next });
    }

    #[test]
    fn a_gatherer_takes_the_rate_of_the_class_of_its_site() {
        // AoK's fishing ship has its own rate for each kind of site.
        let mut data = (*farm_data()).clone();
        data.unit_types[usize::from(VILLAGER.0)]
            .gatherer
            .as_mut()
            .unwrap()
            .class_rates = vec![(super::FARM_CLASS, Fixed::from_int(10))];
        let (mut sim, _) = farm_sim_with(Arc::new(data), 0);
        sim.step(&gather(&[0], 3)).unwrap();
        while carried(&sim, 0) == Fixed::ZERO {
            run(&mut sim, 1);
            assert!(sim.tick() < 400, "the villager never began to gather");
        }
        run(&mut sim, 10);
        assert!(carried(&sim, 0) >= Fixed::from_int(4));
    }

    #[test]
    fn an_emptied_farm_becomes_a_dead_farm_that_a_new_farm_replaces() {
        let (mut sim, farm) = farm_sim(0);
        sim.stockpiles[0][WOOD] = 0;
        sim.units[3].supply_left = Some(1);
        sim.step(&gather(&[0], 3)).unwrap();
        run(&mut sim, 300);
        sim.stockpiles[0][WOOD] = 60;
        let dead_type = sim.data().unit_type_id("dead_farm").unwrap();
        let dead: Vec<_> = sim
            .units()
            .iter()
            .filter(|u| u.unit_type == dead_type)
            .collect();
        assert_eq!(dead.len(), 1, "the farm left its dead farm");
        assert_eq!((dead[0].owner, dead[0].pos), (Some(P0), c(8, 8)));
        assert!(sim.units().iter().all(|u| u.unit_type != farm));
        let tick = sim.tick();
        sim.step(&[Command {
            tick,
            player: P0,
            payload: CommandPayload::Build {
                units: vec![UnitId(0)],
                unit_type: farm,
                at: Tile::new(8, 8),
            },
        }])
        .unwrap();
        assert!(sim.rejections().is_empty(), "{:?}", sim.rejections());
        assert!(
            sim.units().iter().all(|u| u.unit_type != dead_type),
            "built over"
        );
        assert_eq!(sim.stockpile(P0)[WOOD], 0);
    }

    #[test]
    fn an_emptied_farm_is_renewed_in_place_when_its_owner_has_the_wood() {
        let (mut sim, farm) = farm_sim(60);
        sim.units[3].supply_left = Some(1);
        sim.step(&gather(&[0], 3)).unwrap();
        run(&mut sim, 300);
        let farms: Vec<_> = sim.units().iter().filter(|u| u.unit_type == farm).collect();
        assert_eq!(farms.len(), 1);
        assert_eq!(farms[0].pos, c(8, 8));
        assert!(farms[0].supply_left.unwrap() > 100, "full again");
        assert_eq!(sim.stockpile(P0)[WOOD], 0, "paid for once");
        assert_eq!(
            sim.unit(UnitId(0)).unwrap().task(),
            Task::Gather { site: farms[0].id }
        );
    }
}
