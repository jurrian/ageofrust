//! Combat: units attack, take damage and die; players without units are defeated.
//!
//! An attacker walks toward its target until the gap between them is within
//! its range. A shooter shoots whenever its reload has passed. A melee
//! attacker swings without pause, as AoK's attack action does (`00401930`,
//! `004015f0`): once its reload has passed, the reload starts again and the
//! blow lands when the looping swing next reaches its middle frame. Hits deal the sum over the attack's armour classes of `max(0, attack - armor)`
//! (see [`damage`]), at least 1. Units at 0 hp are removed at the end of the
//! tick; a player left without units is defeated.

use oar_core::{Fixed, Phys2, Tile};
use oar_data::{Animal, Attack, GameData, MELEE, PIERCE, UnitType};

use crate::command::{PlayerId, Rejected, Rejection, TICKS_PER_SECOND};
use crate::grid::Grid;
use crate::pathfinding::{connects, find_path, tiles_next_to};
use crate::sim::Sim;
use crate::unit::{STROKE_ARMED, STROKE_RECOVERING, Task, UnitId};

/// How far, in tiles, a hit animal runs (a stand-in: see [`Sim::react`]).
/// Stand-in, see U-ECO-6 in `docs/de-unknowns.md`.
const FLEE_TILES: i32 = 8;

/// Whole ticks in `seconds`, rounded up.
pub(crate) fn ticks(seconds: Fixed) -> u32 {
    let ticks = seconds * Fixed::from_int(i32::try_from(TICKS_PER_SECOND).expect("small constant"));
    let whole = (ticks.raw() + (1 << Fixed::FRAC_BITS) - 1) >> Fixed::FRAC_BITS;
    u32::try_from(whole).expect("fits u32 ticks")
}

/// Where a unit's attack animation is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttackAnimation {
    /// The unit attacks nothing: no rule ties its animation.
    Free,
    /// It stands: it has not swung yet, or waits for its reload.
    Stand,
    /// A melee attacker, this many ticks into the current loop of its swing.
    Swinging(u32),
    /// A shooter, this many ticks after it began to shoot: its animation
    /// plays once, then it stands.
    Shooting(u32),
}

/// The ticks of a swing and, within it, of its strike, for an attack whose
/// blow follows its animation: one without a projectile and with an
/// animation in the data.
pub fn melee_swing(attack: &Attack) -> Option<(u32, u32)> {
    if attack.projectile.is_some() || attack.launch <= Fixed::ZERO {
        return None;
    }
    // A frame time is stored to 1/65536 s, so a length of whole ticks can
    // come out a hair above them.
    let slack = Fixed::from_ratio(1, 200);
    let (cycle, strike) = (ticks(attack.swing - slack), ticks(attack.launch - slack));
    (strike < cycle).then_some((cycle, strike))
}

/// The damage `attack` deals to `target`: for each class the attack lists,
/// `max(0, attack - armor)`, with the parts of classes other than melee and
/// pierce scaled by `1 - bonus_damage_resistance`; summed, rounded, at least 1.
pub fn damage(data: &GameData, attack: &Attack, target: &UnitType) -> u32 {
    let mut sum = Fixed::ZERO;
    for hit in &attack.hits {
        let part = Fixed::from_int(
            hit.amount
                .saturating_sub(target.armor_against(hit.class_id))
                .max(0),
        );
        let number = data.armor_class(hit.class_id).number;
        sum += if number == MELEE || number == PIERCE {
            part
        } else {
            part * (Fixed::ONE - target.bonus_damage_resistance)
        };
    }
    // Stand-in rounding, see U-COMBAT-1 in `docs/de-unknowns.md`.
    // Temporary until hp is fixed point (milestone 4c): round to nearest,
    // halves up, then at least 1.
    let rounded = (sum.raw() + (1 << (Fixed::FRAC_BITS - 1))) >> Fixed::FRAC_BITS;
    u32::try_from(rounded).unwrap_or(0).max(1)
}

/// A unit's strength in a building's arrows (`005371a0`): 2.5 for a
/// villager; for a unit that shoots, its melee and pierce attack per second,
/// or the pierce attack of its secondary projectile where it has one (the
/// Town Center's, the Chu Ko Nu's).
fn strength(data: &GameData, t: &oar_data::UnitType) -> Fixed {
    if t.class == 4 {
        return Fixed::from_ratio(5, 2);
    }
    let Some(a) = &t.attack else {
        return Fixed::ZERO;
    };
    if a.reload <= Fixed::ZERO || a.range <= Fixed::ONE {
        return Fixed::ZERO;
    }
    let (hits, melee) = match &a.secondary {
        Some(hits) if !hits.is_empty() => (hits, false),
        _ => (&a.hits, true),
    };
    let sum: i32 = hits
        .iter()
        .filter(|h| {
            let class = data.armor_class(h.class_id).number;
            class == PIERCE || (melee && class == MELEE)
        })
        .map(|h| h.amount)
        .sum();
    Fixed::from_int(sum) / a.reload
}

/// Slack added to every range, in tiles, so attackers standing on a tile next
/// to their target (diagonally too) are in reach.
/// Stand-in, see U-COMBAT-5 in `docs/de-unknowns.md`.
pub(crate) fn contact() -> Fixed {
    Fixed::from_ratio(3, 4)
}

impl Sim {
    /// Applies an attack command.
    pub(crate) fn order_attack(&mut self, player: PlayerId, units: &[UnitId], target: UnitId) {
        let Some(t) = self.unit(target) else {
            self.rejections.push(Rejected {
                player,
                reason: Rejection::UnknownUnit(target),
            });
            return;
        };
        // Gaia's animals can be attacked; nothing else of gaia's, nor one's own.
        let fair = match t.owner {
            None => self.type_of(t).animal.is_some(),
            Some(o) => o != player,
        };
        if !fair {
            self.rejections.push(Rejected {
                player,
                reason: Rejection::CannotAttack(target),
            });
            return;
        }
        for &id in units {
            let Some(i) = self.owned(player, id) else {
                continue;
            };
            if self.type_of(&self.units[i]).attack.is_none() {
                self.rejections.push(Rejected {
                    player,
                    reason: Rejection::CannotAttack(id),
                });
                continue;
            }
            // A blow aimed at another target is dropped.
            if self.units[i].task != (Task::Attack { target }) {
                self.units[i].stroke = 0;
            }
            self.units[i].task = Task::Attack { target };
            self.units[i].path.clear();
        }
    }

    /// One tick of unit `i` chasing or hitting `target`.
    pub(crate) fn fight(&mut self, i: usize, target: UnitId) {
        let Some(j) = self.index_of(target).filter(|&j| self.units[j].hp > 0) else {
            self.idle(i);
            self.take_up_work(i);
            return;
        };
        // A target that changed sides (converted by a monk) is a friend now.
        if self.units[i].owner.is_some()
            && self.units[i].owner == self.units[j].owner
            && self.type_of(&self.units[j]).animal.is_none()
        {
            self.idle(i);
            return;
        }
        let (attack, _) = self.attack_against(i, j);
        let (range, reload, swing) = (attack.range, ticks(attack.reload), ticks(attack.swing));
        let min_range = attack.min_range;
        let melee = melee_swing(attack);
        // A target it picked itself: a defensive unit gives up past 5 tiles
        // from where it stood, a standing one past half a tile, and walks
        // back (`00418930`); a standing unit does not chase at all.
        if self.units[i].auto_target
            && let Some(home) = self.units[i].home
        {
            let stance = self.units[i].stance;
            let limit = match stance {
                1 => Some(Fixed::from_int(5)),
                2 => Some(Fixed::from_ratio(1, 2)),
                _ => None,
            };
            let out_of_reach = self.gap(i, j) > range + contact();
            let strayed = limit.is_some_and(|l| (self.units[i].pos - home).length() > l);
            if strayed || (stance == 2 && out_of_reach) {
                self.units[i].auto_target = false;
                match find_path(&self.grid_of(i), self.units[i].pos, home) {
                    Some(path) if !path.is_empty() => {
                        self.units[i].path = path;
                        self.units[i].task = Task::Move;
                    }
                    _ => self.idle(i),
                }
                return;
            }
        }
        if self.gap(i, j) <= range + contact() {
            self.units[i].path.clear();
            // Too close to shoot at: stand-in, see U-COMBAT-12 in `docs/de-unknowns.md`.
            let too_close = self.gap(i, j) < min_range;
            let ready = !too_close && self.units[i].is_complete();
            if let Some(swing) = melee {
                self.swing_at(i, j, swing, ready.then_some(reload));
            } else if ready && self.units[i].cooldown == 0 {
                self.hit(i, j);
            }
            return;
        }
        // A unit that cannot walk lets go of a target out of its range.
        if self.type_of(&self.units[i]).speed.is_none() {
            self.idle(i);
            return;
        }

        // Still playing the animation of the last hit: it finishes before the
        // attacker chases a target that moved out of reach. A melee blow that
        // is on its way still lands.
        if let Some(timing) = melee {
            let u = &self.units[i];
            if u.stroke == STROKE_ARMED || (u.stroke == STROKE_RECOVERING && u.cooldown > 0) {
                self.units[i].path.clear();
                self.swing_at(i, j, timing, None);
                return;
            }
        } else if self.units[i].cooldown + swing > reload {
            self.units[i].path.clear();
            return;
        }

        self.units[i].swing = 0;
        self.units[i].stroke = 0;
        self.approach(i, j);
    }

    /// One tick of melee unit `i`'s swing at unit `j`: the loop of `cycle`
    /// ticks moves on, an armed blow lands as it reaches `strike`, and, with
    /// `reload` given (the target is in reach), a unit whose reload has
    /// passed arms the next blow.
    fn swing_at(&mut self, i: usize, j: usize, (cycle, strike): (u32, u32), reload: Option<u32>) {
        let elapsed = self.units[i].swing % cycle;
        self.units[i].swing = elapsed + 1;
        if self.units[i].stroke == STROKE_ARMED && elapsed == strike {
            // The reload has run since the blow was armed.
            let cooldown = self.units[i].cooldown;
            self.hit(i, j);
            self.units[i].cooldown = cooldown;
            self.units[i].stroke = STROKE_RECOVERING;
        } else if self.units[i].stroke == STROKE_RECOVERING && elapsed == 0 {
            self.units[i].stroke = 0;
        }
        if let Some(reload) = reload
            && self.units[i].stroke != STROKE_ARMED
            && self.units[i].cooldown == 0
        {
            self.units[i].cooldown = reload;
            self.units[i].stroke = STROKE_ARMED;
        }
    }

    /// One step of unit `i` towards unit `j`: a new path when it has none or
    /// the target has moved on, then a step along it. The unit goes idle if
    /// there is no way there.
    pub(crate) fn approach(&mut self, i: usize, j: usize) {
        let target = self.units[j].id;
        let target_pos = self.units[j].pos;
        let building = self.type_of(&self.units[j]).footprint.is_some();
        // Buildings stay put; units are re-pathed once they move a tile from the path's end.
        let stale = match self.units[i].path.last() {
            None => true,
            Some(&end) => !building && (end - target_pos).length() > Fixed::from_int(1),
        };
        if stale {
            let from = self.units[i].pos;
            let path = if building {
                self.path_next_to_unit(from, target, i)
            } else {
                find_path(&self.grid_of(i), from, target_pos)
            };
            match path {
                Some(path) if !path.is_empty() => self.units[i].path = path,
                _ => match self
                    .path_into_range(i, j)
                    .filter(|_| matches!(self.units[i].task, Task::Attack { .. }))
                {
                    Some(path) => self.units[i].path = path,
                    None => {
                        self.idle(i);
                        return;
                    }
                },
            }
        }
        self.walk(i);
    }

    /// Whether `unit`, ordered to attack `target`, has it in range or a way
    /// into range; an order that fails this only leaves it standing. For the
    /// computer player, which has to choose another target.
    pub fn can_reach(&self, unit: UnitId, target: UnitId) -> bool {
        let (Some(i), Some(j)) = (self.index_of(unit), self.index_of(target)) else {
            return false;
        };
        if self.type_of(&self.units[i]).attack.is_none() {
            return false;
        }
        if self.gap(i, j) <= self.attack_against(i, j).0.range + contact() {
            return true;
        }
        let grid = self.grid_of(i);
        let at = self.units[j].pos.tile();
        let goals = match self.type_of(&self.units[j]).footprint {
            Some(size) => tiles_next_to(&grid, (at, size)),
            None => vec![at],
        };
        connects(&grid, self.units[i].pos, &goals)
            || connects(
                &grid,
                self.units[i].pos,
                &self.tiles_to_shoot_from(i, j, &grid),
            )
    }

    /// The passable tiles unit `i` can shoot unit `j` from; none for melee,
    /// which has to get there itself.
    fn tiles_to_shoot_from(&self, i: usize, j: usize, grid: &Grid) -> Vec<Tile> {
        let attack = self.attack_against(i, j).0;
        if attack.range <= Fixed::ONE {
            return Vec::new();
        }
        let (range, min_range) = (attack.range, attack.min_range);
        let target = self.units[j].pos.tile();
        let size = i32::from(self.type_of(&self.units[j]).footprint.unwrap_or(1));
        let around = crate::buckets::tiles_up(range) + size;
        (-around..=around)
            .flat_map(|se| (-around..=around).map(move |ne| (ne, se)))
            .map(|(ne, se)| Tile::new(target.ne + ne, target.se + se))
            .filter(|&t| {
                let gap = self.gap_at(i, t.center(), j);
                grid.cost(t).is_some() && gap <= range && gap >= min_range
            })
            .collect()
    }

    /// For a unit that shoots at unit `j` and cannot walk up to it, such as
    /// one across water or among trees: the way to the nearest tile it can
    /// reach and shoot from. The path it already follows is kept while that
    /// still ends in range.
    fn path_into_range(&self, i: usize, j: usize) -> Option<Vec<Phys2>> {
        let attack = self.attack_against(i, j).0;
        let (range, min_range) = (attack.range, attack.min_range);
        let shoots_from = |p: Phys2| {
            let gap = self.gap_at(i, p, j);
            gap <= range && gap >= min_range
        };
        // Melee has to get there itself.
        if range > Fixed::ONE
            && self.units[i]
                .path
                .last()
                .is_some_and(|&end| shoots_from(end))
        {
            return Some(self.units[i].path.clone());
        }
        let grid = self.grid_of(i);
        let from = self.units[i].pos;
        let mut spots: Vec<(Fixed, i32, i32)> = self
            .tiles_to_shoot_from(i, j, &grid)
            .into_iter()
            .map(|t| ((t.center() - from).length(), t.se, t.ne))
            .collect();
        spots.sort();
        spots
            .into_iter()
            .find_map(|(_, se, ne)| find_path(&grid, from, Tile::new(ne, se).center()))
            .filter(|path| !path.is_empty())
    }

    /// Points idle military unit `i` at the nearest enemy in its line of sight
    /// (ties to the lower ID). Villagers and other gatherers do not seek fights.
    /// Stand-in, see U-COMBAT-7 in `docs/de-unknowns.md`.
    pub(crate) fn seek_enemy(&mut self, i: usize) {
        let a = &self.units[i];
        let t = self.type_of(a);
        if a.owner.is_none()
            || a.task != Task::Idle
            || t.attack.is_none()
            || t.gatherer.is_some()
            || !a.is_complete()
        {
            return;
        }
        // It looks once per search wait (3 seconds for most units in AoK's
        // data), each unit at its own moment.
        let wait = u64::from(ticks(t.search_wait));
        if wait > 1 && !(self.tick + u64::from(a.id.0)).is_multiple_of(wait) {
            return;
        }
        // With "no attack" a unit does not look for enemies (`00418880`).
        if self.units[i].stance == 3 {
            return;
        }
        if let Some(target) = self.nearest_enemy(i) {
            let unit = &mut self.units[i];
            if !unit.auto_target || unit.home.is_none() {
                unit.home = Some(unit.pos);
            }
            unit.auto_target = true;
            unit.task = Task::Attack { target };
        }
    }

    /// The nearest living enemy in unit `i`'s line of sight, ties to the
    /// lower ID. Only units in the buckets around it are checked: an
    /// enemy in sight stands within sight, the unit's radius and the
    /// largest footprint or radius of it, along both axes.
    pub(crate) fn nearest_enemy(&self, i: usize) -> Option<UnitId> {
        let a = &self.units[i];
        let owner = a.owner?;
        let t = self.type_of(a);
        // A unit that cannot walk, such as a tower, only picks targets it can
        // already hit; the others pick from all they see.
        // With AoK's data a unit looks as far as its search radius.
        let sight = match (&t.attack, t.speed) {
            _ if t.search_radius > Fixed::ZERO => t.search_radius,
            (Some(attack), None) => (attack.range + contact()).min(t.line_of_sight),
            _ => t.line_of_sight,
        };
        // With AoK's data a unit without a combat level cannot be fought.
        let levels = self.data.unit_types.iter().any(|t| t.combat_level > 0);
        let enemy = |j: usize| {
            self.units[j].owner.is_some_and(|o| o != owner)
                && self.units[j].hp > 0
                && (!levels || self.type_of(&self.units[j]).combat_level > 0)
        };
        let in_sight = |j: usize| (self.gap(i, j), self.units[j].id);
        let candidates: Vec<(Fixed, UnitId)> = if self.buckets.hold(self.units.len()) {
            let reach = crate::buckets::tiles_up(sight + t.radius) + self.buckets.extent + 1;
            self.buckets
                .near(a.pos.tile(), reach)
                .filter(|&j| enemy(j))
                .map(in_sight)
                .filter(|&(gap, _)| gap <= sight)
                .collect()
        } else {
            (0..self.units.len())
                .filter(|&j| enemy(j))
                .map(in_sight)
                .filter(|&(gap, _)| gap <= sight)
                .collect()
        };
        if !levels {
            return candidates.into_iter().min().map(|(_, id)| id);
        }
        self.best_target(i, candidates)
    }

    /// The target AoK's unit AI picks among `candidates` (gap, id) for unit
    /// `i` (`00413810`, `00414310`, `004145d0`): those that can hit back if
    /// there are any (not for rams); then the highest score of 75 for being
    /// near, 10 for being quick to kill, 10 times the weight of its category
    /// (each hit from that category in the last minute adds up to 1, less the
    /// older it is), and 5 for the unit's current target. Ties go to the
    /// nearer, then the lower ID.
    fn best_target(&self, i: usize, mut candidates: Vec<(Fixed, UnitId)>) -> Option<UnitId> {
        let a = &self.units[i];
        let t = self.type_of(a);
        let attack = t.attack.as_ref()?;
        candidates.sort();
        let current = match a.task {
            Task::Attack { target } => Some(target),
            _ => None,
        };
        let minute = 60 * u64::from(crate::TICKS_PER_SECOND);
        let mut weight = [Fixed::ZERO; 12];
        for &(when, c) in &a.attacked {
            let age = self.tick.saturating_sub(when);
            if age < minute && (0..12).contains(&c) {
                weight[c as usize] += Fixed::from_int(i32::try_from(minute - age).unwrap_or(0))
                    / Fixed::from_int(i32::try_from(minute).unwrap_or(1));
            }
        }
        struct Entry {
            id: UnitId,
            gap: Fixed,
            kill: Fixed,
            threat: bool,
            category: i8,
        }
        let entries: Vec<Entry> = candidates
            .iter()
            .filter_map(|&(gap, id)| {
                let u = self.unit(id)?;
                let ut = self.type_of(u);
                let per_hit = damage(self.data(), attack, ut).max(1);
                Some(Entry {
                    id,
                    gap,
                    kill: Fixed::from_int(i32::try_from(u.hp).unwrap_or(i32::MAX))
                        / Fixed::from_int(i32::try_from(per_hit).unwrap_or(1)),
                    threat: ut.attack.is_some(),
                    category: ut.target_category,
                })
            })
            .collect();
        let ram = t.target_category == 5;
        let threats = !ram && entries.iter().any(|e| e.threat);
        let pool: Vec<&Entry> = entries.iter().filter(|e| !threats || e.threat).collect();
        let span = |f: &dyn Fn(&Entry) -> Fixed| {
            let lo = pool.iter().map(|e| f(e)).min().unwrap_or(Fixed::ZERO);
            let hi = pool.iter().map(|e| f(e)).max().unwrap_or(Fixed::ZERO);
            (lo, hi)
        };
        let (glo, ghi) = span(&|e| e.gap);
        let (klo, khi) = span(&|e| e.kill);
        let scale = |v: Fixed, lo: Fixed, hi: Fixed, points: i32| {
            if hi - lo <= Fixed::from_ratio(1, 1000) {
                Fixed::from_int(points)
            } else {
                Fixed::from_int(points) - (v - lo) / (hi - lo) * Fixed::from_int(points)
            }
        };
        pool.iter()
            .map(|e| {
                let mut score = scale(e.gap, glo, ghi, 75) + scale(e.kill, klo, khi, 10);
                if (0..12).contains(&e.category) {
                    score += weight[e.category as usize] * Fixed::from_int(10);
                }
                if current == Some(e.id) {
                    score += Fixed::from_int(5);
                }
                (score, e.gap, e.id)
            })
            .max_by(|x, y| x.0.cmp(&y.0).then(y.1.cmp(&x.1)).then(y.2.cmp(&x.2)))
            .map(|(_, _, id)| id)
    }

    /// The attack unit `i` uses against unit `j`, and whether it is the
    /// hunter's: a hunter's against an animal.
    fn attack_against(&self, i: usize, j: usize) -> (&Attack, bool) {
        let t = self.type_of(&self.units[i]);
        if self.type_of(&self.units[j]).animal.is_some()
            && let Some(hunt) = t.gatherer.as_ref().and_then(|g| g.hunt.as_ref())
        {
            return (hunt, true);
        }
        (t.attack.as_ref().expect("attackers have an attack"), false)
    }

    /// How the attack animation of unit `id` stands, for drawing it in step
    /// with its blows.
    pub fn attack_animation(&self, id: UnitId) -> AttackAnimation {
        let Some(i) = self.index_of(id) else {
            return AttackAnimation::Free;
        };
        let u = &self.units[i];
        let t = self.type_of(u);
        let Task::Attack { target } = u.task else {
            return AttackAnimation::Free;
        };
        let Some(j) = self.index_of(target) else {
            return AttackAnimation::Free;
        };
        if t.attack.is_none() || t.footprint.is_some() {
            return AttackAnimation::Free;
        }
        let (attack, _) = self.attack_against(i, j);
        if melee_swing(attack).is_some() {
            return match u.swing.checked_sub(1) {
                Some(elapsed) => AttackAnimation::Swinging(elapsed),
                None => AttackAnimation::Stand,
            };
        }
        // A shot starts the reload, so the time since it is what has run of
        // the reload. A siege weapon that still unpacks has not shot.
        if u.cooldown == 0 || (attack.unpack > Fixed::ZERO && !u.unpacked) {
            return AttackAnimation::Stand;
        }
        AttackAnimation::Shooting(ticks(attack.reload).saturating_sub(u.cooldown))
    }

    /// Unit `i` attacks unit `j` and starts reloading. A hit lands at once; a
    /// shot with a projectile leaves later (see `shots.rs`).
    fn hit(&mut self, i: usize, j: usize) {
        let (attack, hunting) = self.attack_against(i, j);
        let reload = ticks(attack.reload);
        let attack_unpacks = attack.unpack > Fixed::ZERO;
        if attack.projectile.is_some() {
            let launch_at = self.tick + u64::from(ticks(attack.launch));
            let volley = self.volley_of(i, attack);
            // Several projectiles leave 1 or 2 at a time, a batch each tick
            // (0.05 s), as AoK lets a volley go (`00534940`).
            let mut batches = Vec::with_capacity(usize::from(volley));
            let mut tick = 0u64;
            while batches.len() < usize::from(volley) {
                let n = if volley > 1 { 1 + self.rng.below(2) } else { 1 };
                for _ in 0..n {
                    if batches.len() < usize::from(volley) {
                        batches.push(tick);
                    }
                }
                tick += 1;
            }
            for (k, later) in batches.into_iter().enumerate() {
                let launch_at = launch_at + later;
                let shot = crate::shots::Shot {
                    shooter: self.units[i].id,
                    target: self.units[j].id,
                    owner: self.units[i].owner,
                    unit_type: self.units[i].unit_type,
                    hunting,
                    extra: k > 0,
                    missed: false,
                    phase: crate::shots::ShotPhase::Waiting { launch_at },
                };
                self.shots.push(shot);
            }
        } else {
            let damage = damage(self.data(), attack, self.type_of(&self.units[j]));
            let (attacker, origin) = (self.units[i].id, self.units[i].pos);
            let (target, at) = (self.units[j].id, self.units[j].pos);
            let blast = (attack.blast, attack.blast_level);
            self.strike(j, damage, attacker, origin);
            self.blast_around(i, at, blast, Some(target));
        }
        self.units[i].cooldown = reload;
        if attack_unpacks {
            self.units[i].unpacked = true;
        }
    }

    /// How many projectiles unit `i` shoots with `attack`: its volley, and for
    /// a building the arrows the units inside add, as AoK counts them
    /// (`00537510`, `005371a0`, `00537290`): each archer, villager, cavalry
    /// archer or hand cannoneer adds its strength over the building's, up to
    /// the building's most. A building without a first projectile (the Town
    /// Center) has a volley of 0: it shoots only for what it holds.
    fn volley_of(&self, i: usize, attack: &oar_data::Attack) -> u8 {
        if attack.max_volley == 0 {
            return attack.volley.max(1);
        }
        let own = strength(self.data(), self.type_of(&self.units[i]));
        let mut added = Fixed::ZERO;
        if own > Fixed::ZERO {
            // Summed before the one division, with a hair of slack: AoK's
            // floats make ten archers' 10 x 0.8 a whole 8.
            for g in &self.units[i].garrisoned {
                let t = self.type_of(g);
                if matches!(t.class, 0 | 4 | 36 | 44) {
                    added += strength(self.data(), t);
                }
            }
            added = added / own + Fixed::from_ratio(1, 1000);
        }
        let more = u8::try_from(added.raw() >> Fixed::FRAC_BITS).unwrap_or(u8::MAX);
        attack.volley.saturating_add(more).min(attack.max_volley)
    }

    /// The blast of unit `shooter`'s attack where it lands, at `at`, as AoK's
    /// blast routine (`00536730`) does it. Every unit whose blast defense is
    /// at least the attack's level and whose edge is within the blast width
    /// of `at` may be hit: each with the attack's accuracy as its chance. A
    /// shot's blast weakens with distance, `(width - distance) / width`; a
    /// melee blast (range 1 or less) does not, and spares the attacker's own
    /// units, which a shot's blast hurts. `except` was hit already.
    pub(crate) fn blast_around(
        &mut self,
        shooter: usize,
        at: Phys2,
        (width, level): (Fixed, u8),
        except: Option<UnitId>,
    ) {
        if width <= Fixed::ZERO {
            return;
        }
        let (attacker, origin) = (self.units[shooter].id, self.units[shooter].pos);
        let owner = self.units[shooter].owner;
        let Some(attack) = self.type_of(&self.units[shooter]).attack.clone() else {
            return;
        };
        let melee = attack.range <= Fixed::ONE;
        let shot = attack.projectile.is_some();
        let apart = |a: Fixed, b: Fixed, r: Fixed| {
            let d = if a > b { a - b } else { b - a };
            if d > r { d - r } else { Fixed::ZERO }
        };
        let near: Vec<(usize, Fixed)> = self
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.hp > 0 && Some(u.id) != except && u.id != attacker)
            .filter(|(_, u)| !(melee && u.owner == owner))
            .filter_map(|(k, u)| {
                let t = self.type_of(u);
                let r = match t.footprint {
                    Some(size) => Fixed::from_int(i32::from(size)) / Fixed::from_int(2),
                    None => t.radius,
                };
                let (dx, dy) = (apart(u.pos.ne, at.ne, r), apart(u.pos.se, at.se, r));
                let d2 = dx * dx + dy * dy;
                (t.blast_defense >= level && d2 < width * width).then_some((k, d2))
            })
            .collect();
        let mut hurt = Vec::new();
        for (k, d2) in near {
            let roll = Fixed::from_int(i32::try_from(self.rng.below(100)).unwrap_or(99));
            if roll > attack.accuracy {
                continue;
            }
            let full = damage(self.data(), &attack, self.type_of(&self.units[k]));
            let d = if shot {
                let left = (width - d2.sqrt()).max(Fixed::ZERO) / width;
                let scaled = Fixed::from_int(i32::try_from(full).unwrap_or(i32::MAX)) * left;
                u32::try_from(scaled.raw() >> Fixed::FRAC_BITS)
                    .unwrap_or(0)
                    .max(1)
            } else {
                full
            };
            hurt.push((k, d));
        }
        for (k, d) in hurt {
            self.strike(k, d, attacker, origin);
        }
    }

    /// Unit `j` takes `damage` from `attacker`, who was at `origin`; an
    /// animal or a civilian that survives reacts.
    pub(crate) fn strike(&mut self, j: usize, damage: u32, attacker: UnitId, origin: Phys2) {
        self.units[j].hp = self.units[j].hp.saturating_sub(damage);
        // The target remembers what hit it, for a minute (`00413810`).
        if let Some(a) = self.unit(attacker) {
            let category = self.type_of(a).target_category;
            if category >= 0 {
                let now = self.tick;
                let minute = 60 * u64::from(crate::TICKS_PER_SECOND);
                let memory = &mut self.units[j].attacked;
                memory.retain(|&(t, _)| now.saturating_sub(t) < minute);
                if memory.len() >= 32 {
                    memory.remove(0);
                }
                memory.push((now, category));
            }
        }
        if self.units[j].hp > 0 {
            self.react(attacker, origin, j);
        }
    }

    /// What a unit does when `attacker`, at `origin`, has hit it (civilians:
    /// see `flee.rs`). How far
    /// and how long DE's prey runs, and whether a boar ever gives up, are not
    /// in DE's data and have not been measured on DE: these are stand-ins.
    fn react(&mut self, attacker: UnitId, origin: Phys2, animal: usize) {
        match self.type_of(&self.units[animal]).animal {
            Some(Animal::Flees) => self.flee(animal, origin),
            Some(Animal::FightsBack) if self.index_of(attacker).is_some() => {
                self.units[animal].task = Task::Attack { target: attacker };
                self.units[animal].path.clear();
            }
            Some(Animal::Stands) | None => self.civilian_hit(animal, attacker, origin),
            Some(Animal::FightsBack) => {}
        }
    }

    /// Unit `i` runs from the point `from`: up to [`FLEE_TILES`] tiles straight
    /// away from it, or less where it cannot go that far.
    fn flee(&mut self, i: usize, from: Phys2) {
        let pos = self.units[i].pos;
        let away = pos - from;
        let sign = |v: Fixed| match v.cmp(&Fixed::ZERO) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => 1,
        };
        let (dn, ds) = match (sign(away.ne), sign(away.se)) {
            (0, 0) => (1, 0),
            both => both,
        };
        let (width, height) = (
            i32::from(self.map.width()) - 2,
            i32::from(self.map.height()) - 2,
        );
        let here = pos.tile();
        for distance in [FLEE_TILES, FLEE_TILES / 2, 2] {
            let to = oar_core::Tile::new(
                (here.ne + dn * distance).clamp(1, width),
                (here.se + ds * distance).clamp(1, height),
            );
            if let Some(path) = find_path(&self.grid_of(i), pos, to.center())
                && !path.is_empty()
            {
                self.units[i].task = Task::Move;
                self.units[i].path = path;
                return;
            }
        }
    }

    /// The widest gap from which unit `i` still hits unit `j`.
    pub(crate) fn reach(&self, i: usize, j: usize) -> Fixed {
        self.attack_against(i, j).0.range + contact()
    }

    /// Gap between unit `i`'s edge and unit `j`'s edge or footprint, in tiles.
    pub(crate) fn gap(&self, i: usize, j: usize) -> Fixed {
        self.gap_at(i, self.units[i].pos, j)
    }

    /// The gap `gap` would give were unit `i` standing at `at`.
    pub(crate) fn gap_at(&self, i: usize, at: Phys2, j: usize) -> Fixed {
        let (a, b) = (&self.units[i], &self.units[j]);
        let radius = self.type_of(a).radius;
        let target = self.type_of(b);
        match target.footprint {
            Some(size) => {
                let anchor = b.pos.tile();
                let clamp = |v: Fixed, lo: i32| {
                    v.max(Fixed::from_int(lo))
                        .min(Fixed::from_int(lo + i32::from(size)))
                };
                let nearest = Phys2::new(clamp(at.ne, anchor.ne), clamp(at.se, anchor.se));
                (at - nearest).length() - radius
            }
            // From square to square, as AoK measures to a unit (`0052b510`):
            // none where they touch.
            None => {
                let room = radius + target.radius;
                let out = |d: Fixed| Fixed::from_raw((d.raw().abs() - room.raw()).max(0));
                Phys2::new(out(at.ne - b.pos.ne), out(at.se - b.pos.se)).length()
            }
        }
    }

    pub(crate) fn idle(&mut self, i: usize) {
        self.units[i].task = Task::Idle;
        self.units[i].path.clear();
    }

    /// Whether unit `i` can hunt.
    fn hunts(&self, i: usize) -> bool {
        self.type_of(&self.units[i])
            .gatherer
            .as_ref()
            .is_some_and(|g| g.hunt.is_some())
    }

    /// Removes units at 0 hp and defeats players left without units.
    pub(crate) fn remove_dead(&mut self) {
        // What was inside a building that fell comes out first.
        let fallen: Vec<UnitId> = self
            .units
            .iter()
            .filter(|u| u.hp == 0 && !u.garrisoned.is_empty())
            .map(|u| u.id)
            .collect();
        for id in fallen {
            if let Some(b) = self.index_of(id) {
                self.eject_all(b);
            }
        }
        // A dead animal leaves its carcass where it fell.
        let carcasses: Vec<(UnitId, oar_data::UnitTypeId, Phys2, Option<u32>)> = self
            .units
            .iter()
            .filter(|u| u.hp == 0)
            .filter_map(|u| {
                let t = self.type_of(u);
                Some((u.id, t.leaves_id?, u.pos, t.carcass_food))
            })
            .collect();
        let before = self.units.len();
        self.units.retain(|u| u.hp > 0);
        if self.units.len() == before {
            return;
        }
        let mut left = std::collections::BTreeMap::new();
        for (animal, carcass_type, pos, food) in carcasses {
            let k = self.spawn(None, carcass_type, pos);
            if food.is_some() {
                self.units[k].supply_left = food;
            }
            left.insert(animal, self.units[k].id);
        }
        self.rebuild_blocked();
        for i in 0..self.units.len() {
            if let Task::Attack { target } = self.units[i].task
                && self.index_of(target).is_none()
            {
                // A villager that fought an animal off goes back to work, a
                // hunter goes on to gather what it killed.
                if self.units[i].work.is_some() {
                    self.idle(i);
                    self.take_up_work(i);
                    continue;
                }
                match left.get(&target) {
                    Some(&carcass) if self.hunts(i) => self.start_gather(i, carcass),
                    _ => self.idle(i),
                }
            }
        }
        self.check_conquest();
    }
}

/// The unit classes a Conquest game does not ask to destroy, from The Age of
/// Kings' help text (string 30568): Trade Carts (19), Trade Cogs (2),
/// Transport Ships (20), Fishing Ships (21), Farms and Fish Traps (49),
/// relics (42), Gates (39) and walls (27).
const CONQUEST_SPARES: [i16; 8] = [19, 2, 20, 21, 49, 42, 39, 27];

impl Sim {
    /// Conquest: a player is beaten when only units that need not be destroyed
    /// are left (`U-COMBAT-10`). Run whenever a player can have lost a unit:
    /// after a death or a conversion.
    pub(crate) fn check_conquest(&mut self) {
        for p in 0..self.defeated.len() {
            let alive = self.units.iter().any(|u| {
                // A unit still inside a converted building is its owner's.
                std::iter::once(u).chain(&u.garrisoned).any(|u| {
                    u.owner.is_some_and(|o| usize::from(o.0) == p) && self.counts_for_conquest(u)
                })
            });
            if !alive {
                self.defeated[p] = true;
            }
        }
    }

    /// Whether `u` keeps its owner in a Conquest game: not one of the
    /// spared classes, and not an animal (a player's sheep).
    pub fn counts_for_conquest(&self, u: &crate::unit::Unit) -> bool {
        let t = self.type_of(u);
        t.animal.is_none() && !CONQUEST_SPARES.contains(&t.class)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::{Fixed, Tile};
    use oar_data::{CivId, GameData, Hit, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, Rejected, Rejection};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::{Task, UnitId};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const SCOUT: UnitTypeId = UnitTypeId(2);
    const TREE: UnitTypeId = UnitTypeId(3);
    const TOWN_CENTER: UnitTypeId = UnitTypeId(7);
    const HOUSE: UnitTypeId = UnitTypeId(8);
    const ARCHER: UnitTypeId = UnitTypeId(10);
    const SPEARMAN: UnitTypeId = UnitTypeId(13);
    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);

    fn data_with(hp: &[(UnitTypeId, u32)]) -> Arc<GameData> {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        for &(t, h) in hp {
            data.unit_types[usize::from(t.0)].hp = h;
        }
        // These tests' villagers stand and take it (flee.rs tests the walk).
        data.unit_types[usize::from(VILLAGER.0)].class = 0;
        Arc::new(data)
    }

    fn unit(owner: Option<PlayerId>, unit_type: UnitTypeId, ne: i32, se: i32) -> StartUnit {
        StartUnit {
            owner,
            unit_type,
            pos: Tile::new(ne, se).center(),
        }
    }

    fn sim_of(data: Arc<GameData>, units: Vec<StartUnit>) -> Sim {
        let setup = GameSetup {
            seed: 11,
            players: 2,
            resources: [0; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(20, 20, TerrainId(0)),
            units,
        };
        Sim::new(data, &setup).unwrap()
    }

    fn sim(units: Vec<StartUnit>) -> Sim {
        sim_of(data_with(&[]), units)
    }

    /// A melee swing loops while the attacker is in reach: each reload arms
    /// one blow, which lands when the loop next reaches its strike, so blows
    /// follow the animation rather than the reload (`00401930`).
    #[test]
    fn a_melee_blow_lands_at_the_strike_of_the_looping_swing() {
        let mut data = (*data_with(&[(MILITIA, 1000)])).clone();
        let a = data.unit_types[usize::from(MILITIA.0)]
            .attack
            .as_mut()
            .unwrap();
        a.reload = Fixed::from_int(2);
        // A loop of 30 ticks that strikes 14 ticks in; the reload is 40.
        a.swing = Fixed::from_ratio(3, 2);
        a.launch = Fixed::from_ratio(7, 10);
        let mut sim = sim_of(
            Arc::new(data),
            vec![unit(Some(P0), MILITIA, 5, 5), unit(Some(P1), MILITIA, 6, 5)],
        );
        let mut hits = Vec::new();
        let mut hp = 1000;
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        for tick in 1..140 {
            sim.step(&[]).unwrap();
            let now = sim.unit(UnitId(1)).unwrap().hp;
            if now != hp {
                hp = now;
                hits.push(tick);
            }
        }
        assert_eq!(hits, [14, 44, 104, 134]);
    }

    /// On random battles of units and buildings, the enemy a unit finds in
    /// sight through the buckets is the one a look at every unit finds.
    #[test]
    fn the_nearest_enemy_in_sight_is_found_through_the_buckets() {
        let data = data_with(&[]);
        let mut seed = 3u32;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % n
        };
        for _ in 0..20 {
            let mut units = Vec::new();
            for _ in 0..60 {
                let owner = Some(PlayerId(next(2) as u8));
                let unit_type = [MILITIA, ARCHER, SCOUT, VILLAGER][next(4) as usize];
                units.push(unit(owner, unit_type, next(60) as i32, next(60) as i32));
            }
            for _ in 0..6 {
                let owner = Some(PlayerId(next(2) as u8));
                units.push(unit(owner, HOUSE, next(58) as i32, next(58) as i32));
            }
            let setup = GameSetup {
                seed: 11,
                players: 2,
                resources: [0; 4],
                civs: vec![CivId(0); 2],
                map: Map::new(60, 60, TerrainId(0)),
                units,
            };
            let mut sim = Sim::new(data.clone(), &setup).unwrap();
            sim.index_units();
            for i in 0..sim.units.len() {
                let sight = sim.type_of(&sim.units[i]).line_of_sight;
                let Some(owner) = sim.units[i].owner else {
                    continue;
                };
                let everyone = (0..sim.units.len())
                    .filter(|&j| sim.units[j].owner.is_some_and(|o| o != owner))
                    .map(|j| (sim.gap(i, j), sim.units[j].id))
                    .filter(|&(gap, _)| gap <= sight)
                    .min()
                    .map(|(_, id)| id);
                assert_eq!(sim.nearest_enemy(i), everyone, "unit {i}");
            }
        }
    }

    fn order(sim: &Sim, player: PlayerId, payload: CommandPayload) -> Vec<Command> {
        vec![Command {
            tick: sim.tick(),
            player,
            payload,
        }]
    }

    fn attack(sim: &Sim, units: &[u32], target: u32) -> Vec<Command> {
        let units = units.iter().map(|&u| UnitId(u)).collect();
        order(
            sim,
            P0,
            CommandPayload::Attack {
                units,
                target: UnitId(target),
            },
        )
    }

    fn hp(sim: &Sim, id: u32) -> Option<u32> {
        sim.unit(UnitId(id)).map(|u| u.hp)
    }

    #[test]
    fn melee_hits_every_reload_until_the_target_dies() {
        let mut sim = sim(vec![
            unit(Some(P0), MILITIA, 5, 5),
            unit(Some(P1), VILLAGER, 6, 5),
        ]);
        let mut hits = Vec::new();
        let mut last = hp(&sim, 1).unwrap();
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        for tick in 0..400u32 {
            if tick > 0 {
                sim.step(&[]).unwrap();
            }
            match hp(&sim, 1) {
                Some(now) if now < last => {
                    assert_eq!(last - now, 4, "militia deals 4 against no melee armor");
                    hits.push(tick);
                    last = now;
                }
                Some(_) => {}
                None => {
                    hits.push(tick);
                    break;
                }
            }
        }
        // 25 hp at 4 per hit: 7 hits, one every 40 ticks starting at once.
        assert_eq!(hits, vec![0, 40, 80, 120, 160, 200, 240]);
        assert_eq!(sim.unit(UnitId(0)).unwrap().task(), Task::Idle);
    }

    #[test]
    fn an_attacker_finishes_its_swing_before_chasing_a_target_that_walked_away() {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let militia = &mut data.unit_types[usize::from(MILITIA.0)];
        militia.attack.as_mut().unwrap().swing = oar_core::Fixed::from_int(1); // 20 ticks of the 40 of a reload
        let mut sim = sim_of(
            Arc::new(data),
            vec![
                unit(Some(P0), MILITIA, 5, 5),
                unit(Some(P1), VILLAGER, 6, 5),
            ],
        );
        let start = sim.unit(UnitId(0)).unwrap().pos;
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        assert!(hp(&sim, 1).unwrap() < 25, "hit on the first tick");
        sim.step(&order(
            &sim,
            P1,
            CommandPayload::Move {
                units: vec![UnitId(1)],
                target: Tile::new(15, 5).center(),
            },
        ))
        .unwrap();
        for _ in 0..15 {
            sim.step(&[]).unwrap();
        }
        let villager = sim.unit(UnitId(1)).unwrap().pos;
        assert!(
            villager.ne > Tile::new(6, 5).center().ne + oar_core::Fixed::from_ratio(1, 2),
            "the target walked off"
        );
        assert_eq!(
            sim.unit(UnitId(0)).unwrap().pos,
            start,
            "still swinging, 16 ticks after the hit"
        );
        for _ in 0..10 {
            sim.step(&[]).unwrap();
        }
        assert_ne!(
            sim.unit(UnitId(0)).unwrap().pos,
            start,
            "the swing is over: it chases"
        );
    }

    #[test]
    fn archers_hit_from_range_without_walking() {
        let mut sim = sim(vec![
            unit(Some(P0), ARCHER, 5, 5),
            unit(Some(P1), MILITIA, 8, 5),
        ]);
        let start = sim.unit(UnitId(0)).unwrap().pos;
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        assert_eq!(hp(&sim, 1), Some(40 - 3), "4 pierce against 1 pierce armor");
        assert_eq!(sim.unit(UnitId(0)).unwrap().pos, start);
    }

    #[test]
    fn archers_shoot_across_water_they_cannot_cross() {
        let mut map = Map::new(20, 20, TerrainId(0));
        for se in 0..20 {
            map.set(Tile::new(10, se), TerrainId(4));
        }
        let setup = GameSetup {
            seed: 11,
            players: 2,
            resources: [0; 4],
            civs: vec![CivId(0); 2],
            map,
            units: vec![
                unit(Some(P0), ARCHER, 2, 5),
                unit(Some(P1), VILLAGER, 12, 5),
            ],
        };
        let mut s = Sim::new(data_with(&[]), &setup).unwrap();
        let commands = attack(&s, &[0], 1);
        s.step(&commands).unwrap();
        for _ in 0..400 {
            s.step(&[]).unwrap();
        }
        let target = s.unit(UnitId(1));
        assert!(target.is_none_or(|t| t.hp < s.type_of(t).hp));
        assert!(s.unit(UnitId(0)).unwrap().pos.tile().ne < 10);
    }

    #[test]
    fn every_hit_deals_at_least_one_damage() {
        let mut sim = sim(vec![
            unit(Some(P0), VILLAGER, 6, 9),
            unit(Some(P1), TOWN_CENTER, 8, 8),
        ]);
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        let mut seen = vec![hp(&sim, 1).unwrap()];
        for _ in 0..200 {
            sim.step(&[]).unwrap();
            let now = hp(&sim, 1).unwrap();
            if now != *seen.last().unwrap() {
                seen.push(now);
            }
        }
        assert!(seen.len() >= 3, "{seen:?}");
        assert!(
            seen.windows(2).all(|w| w[0] - w[1] == 1),
            "3 melee against 3 armor: {seen:?}"
        );
    }

    #[test]
    fn chasers_follow_a_moving_target() {
        let mut sim = sim(vec![
            unit(Some(P0), SCOUT, 2, 5),
            unit(Some(P1), VILLAGER, 6, 5),
        ]);
        let flee = order(
            &sim,
            P1,
            CommandPayload::Move {
                units: vec![UnitId(1)],
                target: Tile::new(18, 15).center(),
            },
        );
        let mut both = attack(&sim, &[0], 1);
        both.extend(flee);
        sim.step(&both).unwrap();
        for _ in 0..300 {
            sim.step(&[]).unwrap();
        }
        assert!(
            hp(&sim, 1).is_none_or(|h| h < 25),
            "the faster scout caught up"
        );
    }

    #[test]
    fn invalid_attacks_are_rejected() {
        let mut sim = sim(vec![
            unit(Some(P0), MILITIA, 5, 5),
            unit(None, TREE, 6, 5),
            unit(Some(P0), VILLAGER, 5, 6),
            unit(Some(P0), TOWN_CENTER, 10, 10),
            unit(Some(P1), VILLAGER, 15, 15),
        ]);
        for (units, target, reason) in [
            (vec![0], 1, Rejection::CannotAttack(UnitId(1))),
            (vec![0], 2, Rejection::CannotAttack(UnitId(2))),
            (vec![3], 4, Rejection::CannotAttack(UnitId(3))),
            (vec![0], 9, Rejection::UnknownUnit(UnitId(9))),
        ] {
            sim.step(&attack(&sim, &units, target)).unwrap();
            assert_eq!(sim.rejections(), [Rejected { player: P0, reason }]);
        }
        assert_eq!(sim.unit(UnitId(0)).unwrap().task(), Task::Idle);
    }

    #[test]
    fn attackers_of_a_dead_target_go_idle() {
        let mut sim = sim(vec![
            unit(Some(P0), MILITIA, 5, 5),
            unit(Some(P0), MILITIA, 7, 5),
            unit(Some(P1), VILLAGER, 6, 5),
            unit(Some(P1), VILLAGER, 18, 18),
        ]);
        sim.step(&attack(&sim, &[0, 1], 2)).unwrap();
        for _ in 0..200 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.unit(UnitId(2)).is_none());
        for a in [0, 1] {
            assert_eq!(sim.unit(UnitId(a)).unwrap().task(), Task::Idle);
        }
    }

    #[test]
    fn delete_kills_own_units_only() {
        let mut sim = sim(vec![
            unit(Some(P0), VILLAGER, 5, 5),
            unit(Some(P1), VILLAGER, 8, 8),
        ]);
        let delete = CommandPayload::Delete {
            units: vec![UnitId(0), UnitId(1)],
        };
        sim.step(&order(&sim, P0, delete)).unwrap();
        assert!(sim.unit(UnitId(0)).is_none());
        assert!(sim.unit(UnitId(1)).is_some());
    }

    #[test]
    fn builders_of_a_destroyed_foundation_go_idle() {
        let mut sim = sim_of(
            data_with(&[(HOUSE, 5)]),
            vec![
                unit(Some(P0), MILITIA, 5, 5),
                unit(Some(P1), VILLAGER, 5, 8),
            ],
        );
        sim.stockpiles[1] = [100; 4];
        let build = CommandPayload::Build {
            units: vec![UnitId(1)],
            unit_type: HOUSE,
            at: Tile::new(6, 6),
        };
        sim.step(&order(&sim, P1, build)).unwrap();
        sim.step(&attack(&sim, &[0], 2)).unwrap();
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.unit(UnitId(2)).is_none(), "5 hp at 4 per hit: two hits");
        assert_eq!(sim.unit(UnitId(1)).unwrap().task(), Task::Idle);
    }

    #[test]
    fn deliveries_to_a_destroyed_dropsite_do_not_count() {
        // Player 0's villager does not attack on its own, only when ordered.
        let mut sim = sim_of(
            data_with(&[(TOWN_CENTER, 1)]),
            vec![
                unit(Some(P1), VILLAGER, 3, 3),
                unit(None, TREE, 4, 3),
                unit(Some(P1), TOWN_CENTER, 10, 2),
                unit(Some(P0), VILLAGER, 9, 7),
            ],
        );
        let gather = CommandPayload::Gather {
            units: vec![UnitId(0)],
            target: UnitId(1),
        };
        sim.step(&order(&sim, P1, gather)).unwrap();
        for _ in 0..2000 {
            if matches!(task(&sim, 0), Task::Deliver { .. }) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(matches!(task(&sim, 0), Task::Deliver { .. }));
        sim.step(&attack(&sim, &[3], 2)).unwrap();
        for _ in 0..400 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.unit(UnitId(2)).is_none());
        let villager = sim.unit(UnitId(0)).unwrap();
        assert_eq!(villager.task(), Task::Idle, "no dropsite left");
        assert!(villager.carrying.is_some());
        assert_eq!(sim.stockpile(P1), [0; 4]);
    }

    #[test]
    fn losing_the_last_unit_that_counts_defeats_the_player() {
        // The house plays a wall (class 27): Conquest spares walls.
        let mut data = (*data_with(&[])).clone();
        data.unit_types[usize::from(HOUSE.0)].class = 27;
        let mut sim = sim_of(
            Arc::new(data),
            vec![
                unit(Some(P0), MILITIA, 5, 5),
                unit(Some(P1), VILLAGER, 6, 5),
                unit(Some(P1), HOUSE, 15, 15),
            ],
        );
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        for _ in 0..1000 {
            if sim.unit(UnitId(1)).is_none() {
                break;
            }
            assert!(!sim.is_defeated(P1));
            sim.step(&[]).unwrap();
        }
        assert!(sim.is_defeated(P1));
        assert!(!sim.is_defeated(P0));
    }

    fn task(sim: &Sim, id: u32) -> Task {
        sim.unit(UnitId(id)).unwrap().task()
    }

    #[test]
    fn idle_military_attacks_an_enemy_coming_into_sight() {
        let mut sim = sim(vec![
            unit(Some(P0), MILITIA, 5, 5),
            unit(Some(P1), VILLAGER, 15, 5),
        ]);
        let approach = CommandPayload::Move {
            units: vec![UnitId(1)],
            target: Tile::new(8, 5).center(),
        };
        sim.step(&order(&sim, P1, approach)).unwrap();
        assert_eq!(task(&sim, 0), Task::Idle, "out of sight at first");
        for _ in 0..300 {
            sim.step(&[]).unwrap();
        }
        assert!(hp(&sim, 1).is_none_or(|h| h < 25), "attacked once in sight");
    }

    #[test]
    fn auto_attack_ignores_distant_enemies_gaia_and_own_units() {
        let mut sim = sim(vec![
            unit(Some(P0), MILITIA, 5, 5),
            unit(Some(P1), VILLAGER, 12, 5),
            unit(None, TREE, 6, 5),
            unit(Some(P0), VILLAGER, 5, 6),
        ]);
        for _ in 0..200 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(task(&sim, 0), Task::Idle);
        assert_eq!(hp(&sim, 1), Some(25));
        assert_eq!(hp(&sim, 3), Some(25));
    }

    #[test]
    fn idle_villagers_do_not_seek_fights() {
        let mut sim = sim(vec![
            unit(Some(P0), VILLAGER, 5, 5),
            unit(Some(P1), VILLAGER, 6, 5),
        ]);
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
        assert_eq!((task(&sim, 0), task(&sim, 1)), (Task::Idle, Task::Idle));
    }

    #[test]
    fn auto_attack_picks_the_nearest_enemy_then_the_lowest_id() {
        let mut nearest = sim(vec![
            unit(Some(P0), ARCHER, 5, 5),
            unit(Some(P1), VILLAGER, 8, 5),
            unit(Some(P1), VILLAGER, 5, 7),
        ]);
        nearest.step(&[]).unwrap();
        assert_eq!(task(&nearest, 0), Task::Attack { target: UnitId(2) });

        let mut tie = sim(vec![
            unit(Some(P0), ARCHER, 5, 5),
            unit(Some(P1), VILLAGER, 7, 5),
            unit(Some(P1), VILLAGER, 5, 7),
        ]);
        tie.step(&[]).unwrap();
        assert_eq!(task(&tie, 0), Task::Attack { target: UnitId(1) });
    }

    #[test]
    fn combat_changes_checksums() {
        // Out of sight, so only the order makes a difference.
        let units = || {
            vec![
                unit(Some(P0), MILITIA, 5, 5),
                unit(Some(P1), VILLAGER, 15, 5),
            ]
        };
        let (mut a, mut b) = (sim(units()), sim(units()));
        assert_ne!(a.step(&attack(&a, &[0], 1)).unwrap(), b.step(&[]).unwrap());
    }

    fn damage_of(data: &GameData, attacker: UnitTypeId, target: &oar_data::UnitType) -> u32 {
        let attack = data.unit_type(attacker).attack.as_ref().unwrap();
        super::damage(data, attack, target)
    }

    fn scout(data: &GameData) -> oar_data::UnitType {
        data.unit_type(SCOUT).clone()
    }

    #[test]
    fn bonuses_add_up() {
        let data = data_with(&[]);
        // 3 melee + 15 cavalry; the building hit meets default armor 10000.
        assert_eq!(damage_of(&data, SPEARMAN, &scout(&data)), 18);
    }

    #[test]
    fn unlisted_classes_use_default_armor() {
        let data = data_with(&[]);
        let mut target = scout(&data);
        target.armor.clear();
        target.default_armor = 10000;
        assert_eq!(damage_of(&data, SPEARMAN, &target), 1, "every part ignored");
        target.default_armor = 0;
        assert_eq!(damage_of(&data, SPEARMAN, &target), 19);
    }

    #[test]
    fn negative_armor_adds_damage() {
        let data = data_with(&[]);
        let mut target = data.unit_type(VILLAGER).clone();
        let melee = data.armor_class_by_number(oar_data::MELEE).unwrap();
        target.armor = vec![Hit {
            class: "melee".into(),
            amount: -2,
            class_id: melee,
        }];
        assert_eq!(damage_of(&data, MILITIA, &target), 6);
    }

    #[test]
    fn damage_is_at_least_one() {
        let data = data_with(&[]);
        let mut target = scout(&data);
        target.default_armor = 10000;
        for h in &mut target.armor {
            h.amount = 10000;
        }
        assert_eq!(damage_of(&data, SPEARMAN, &target), 1);
    }

    #[test]
    fn resistance_scales_bonus_classes_only() {
        let data = data_with(&[]);
        let mut target = scout(&data);
        target.bonus_damage_resistance = oar_core::Fixed::from_ratio(1, 2);
        // 3 melee (not reduced) + 15 * 0.5 = 10.5, rounded half up.
        assert_eq!(damage_of(&data, SPEARMAN, &target), 11);
    }

    #[test]
    #[ignore = "unconfirmed in DE: measure whether the minimum of 1 applies before or after resistance"]
    fn resistance_and_minimum_match_de() {}

    /// The sandbox with a town centre that shoots 4 tiles far (the archer's
    /// attack) and sees 8.
    fn tower_data() -> Arc<GameData> {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let mut attack = data.unit_types[usize::from(ARCHER.0)]
            .attack
            .clone()
            .unwrap();
        attack.range = oar_core::Fixed::from_int(4);
        attack.projectile = None;
        let tower = &mut data.unit_types[usize::from(TOWN_CENTER.0)];
        tower.attack = Some(attack);
        tower.line_of_sight = oar_core::Fixed::from_int(8);
        Arc::new(data)
    }

    #[test]
    fn a_building_shoots_an_enemy_in_range_and_stays_where_it_is() {
        let mut sim = sim_of(
            tower_data(),
            vec![
                unit(Some(P0), TOWN_CENTER, 5, 5),
                unit(Some(P1), VILLAGER, 9, 6),
            ],
        );
        let before = sim.unit(UnitId(0)).unwrap().pos;
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
        assert!(hp(&sim, 1).is_none_or(|h| h < 25), "the tower shot it");
        assert_eq!(sim.unit(UnitId(0)).unwrap().pos, before);
    }

    #[test]
    fn a_building_ignores_an_enemy_that_is_in_sight_but_out_of_range() {
        let mut sim = sim_of(
            tower_data(),
            vec![
                unit(Some(P0), TOWN_CENTER, 5, 5),
                unit(Some(P1), VILLAGER, 13, 6),
            ],
        );
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(task(&sim, 0), Task::Idle, "it does not chase");
        assert_eq!(hp(&sim, 1), Some(25));
        assert!(sim.unit(UnitId(0)).unwrap().path.is_empty());
    }

    #[test]
    fn a_building_that_is_not_finished_does_not_shoot() {
        let mut sim = sim_of(
            tower_data(),
            vec![
                unit(Some(P0), TOWN_CENTER, 5, 5),
                unit(Some(P1), VILLAGER, 9, 6),
            ],
        );
        sim.units[0].construction = Some(oar_core::Fixed::ZERO);
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(hp(&sim, 1), Some(25));
    }

    #[test]
    fn a_building_drops_a_target_that_walks_out_of_range() {
        let mut sim = sim_of(
            tower_data(),
            vec![
                unit(Some(P0), TOWN_CENTER, 5, 5),
                unit(Some(P1), VILLAGER, 9, 6),
            ],
        );
        // Ordered to attack a target it cannot reach.
        sim.units[0].task = Task::Attack { target: UnitId(1) };
        sim.units[1].pos = Tile::new(16, 6).center();
        sim.step(&[]).unwrap();
        assert_eq!(task(&sim, 0), Task::Idle);
    }

    /// The Town Center as converted: no first projectile, so a volley of 0
    /// and at most 10; its arrows' own pierce attack is its strength.
    #[test]
    fn an_empty_town_center_shoots_nothing_and_villagers_add_arrows() {
        let mut data = (*tower_data()).clone();
        data.unit_types[usize::from(VILLAGER.0)].class = 4;
        let a = data.unit_types[usize::from(TOWN_CENTER.0)]
            .attack
            .as_mut()
            .unwrap();
        a.projectile = Some(oar_data::Projectile {
            trail: None,
            debris: None,
            speed: Fixed::from_int(7),
            arc: Fixed::ZERO,
            hits_any: true,
            pierces: false,
            sprite: None,
            muzzle: oar_data::Muzzle::default(),
        });
        a.secondary = Some(a.hits.clone());
        a.volley = 0;
        a.max_volley = 10;
        let mut sim = sim_of(
            Arc::new(data),
            vec![
                unit(Some(P0), TOWN_CENTER, 5, 5),
                unit(Some(P1), VILLAGER, 9, 6),
            ],
        );
        sim.step(&[]).unwrap();
        assert!(sim.projectiles().is_empty(), "empty, it shoots nothing");
        // Four villagers of strength 2.5 over its 2.
        let inside = sim.units[1].clone();
        sim.units[0].garrisoned = vec![inside; 4];
        for u in &mut sim.units[0].garrisoned {
            u.owner = Some(P0);
        }
        sim.units[0].cooldown = 0;
        sim.step(&[]).unwrap();
        assert_eq!(sim.projectiles().len(), 5);
    }

    #[test]
    fn a_placed_town_center_stands_as_the_town_center() {
        let mut data = (*data_with(&[])).clone();
        data.unit_types[8].becomes_id = Some(TOWN_CENTER);
        let mut sim = sim_of(Arc::new(data), vec![unit(Some(P0), UnitTypeId(8), 5, 5)]);
        sim.units[0].construction = Some(Fixed::ZERO);
        sim.step(&[]).unwrap();
        assert_eq!(sim.units[0].unit_type, UnitTypeId(8), "a foundation");
        sim.units[0].construction = None;
        sim.step(&[]).unwrap();
        assert_eq!(sim.units[0].unit_type, TOWN_CENTER);
    }
}
