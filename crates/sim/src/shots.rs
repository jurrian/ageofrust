//! Projectiles: a ranged attack with a projectile does not hurt at once. The
//! shot waits for the attack animation to reach the moment the arrow leaves,
//! flies for as long as the projectile's speed needs, and hurts only if the
//! target is still where the arrow lands. It leaves from the shooter's weapon
//! offset, and a volley's extra projectiles spread over its spawning area.
//! Accuracy decides whether the arrow is aimed true; otherwise it lands in a
//! square around its aim as wide as the dispersion times the distance.
//!
//! Stand-ins (see U-COMBAT-11 in `docs/de-unknowns.md`): what counts as a hit (the aim point within the target's radius,
//! or inside a building's footprint), and that a shot is cancelled if its
//! shooter is gone before it leaves.

use oar_core::{Fixed, Phys2};
use oar_data::UnitTypeId;

use crate::combat::ticks;
use crate::command::{PlayerId, Tick};
use crate::sim::Sim;
use crate::unit::UnitId;

/// A shot in the air, or about to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shot {
    pub shooter: UnitId,
    pub target: UnitId,
    /// The shooter's player and type, to find its attack and upgrades later.
    pub owner: Option<PlayerId>,
    pub unit_type: UnitTypeId,
    /// Whether it is the hunter's attack that shoots.
    pub hunting: bool,
    /// Whether it is one of a volley's extra projectiles.
    pub extra: bool,
    /// Whether it was aimed off (`004066b0`): it then hurts others on its way.
    pub missed: bool,
    pub phase: ShotPhase,
}

/// Where a shot is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotPhase {
    /// The attack animation has not reached the arrow's leaving yet.
    Waiting { launch_at: Tick },
    /// The arrow flies from `from` to `aim`, leaving at `launched`, landing at `arrives`.
    Flying {
        from: Phys2,
        aim: Phys2,
        launched: Tick,
        arrives: Tick,
    },
}

impl Shot {
    /// Where the arrow is `now`, if it flies: on the straight line from where
    /// it left to where it lands, by the share of its flight that has passed.
    pub fn position(&self, now: Tick) -> Option<Phys2> {
        let ShotPhase::Flying {
            from,
            aim,
            launched,
            arrives,
        } = self.phase
        else {
            return None;
        };
        let length = arrives.saturating_sub(launched).max(1);
        let done = now.saturating_sub(launched).min(length);
        let t = Fixed::from_ratio(
            i64::try_from(done).unwrap_or(i64::MAX),
            i64::try_from(length).unwrap_or(i64::MAX),
        );
        Some(Phys2::new(
            from.ne + (aim.ne - from.ne) * t,
            from.se + (aim.se - from.se) * t,
        ))
    }
}

impl Sim {
    /// The shots waiting or in the air, in the order they were started.
    pub fn projectiles(&self) -> &[Shot] {
        &self.shots
    }

    /// One tick of every shot: launches the ones whose moment has come, and
    /// lands the ones that arrive.
    pub(crate) fn step_shots(&mut self) {
        if self.shots.is_empty() {
            return;
        }
        let now = self.tick;
        let shots = std::mem::take(&mut self.shots);
        let mut kept = Vec::with_capacity(shots.len());
        for mut shot in shots {
            match shot.phase {
                ShotPhase::Waiting { launch_at } if launch_at <= now => {
                    if let Some((phase, missed)) = self.launch(&shot, now) {
                        shot.phase = phase;
                        shot.missed = missed;
                        // A flight of one tick lands on the next.
                        kept.push(shot);
                    }
                }
                ShotPhase::Flying { arrives, .. } if arrives <= now => self.land(&shot),
                _ => kept.push(shot),
            }
        }
        // Shots started while these were stepped (none are, but keep order).
        kept.append(&mut self.shots);
        self.shots = kept;
    }

    /// The flying phase of a shot that leaves now, or `None` if it is
    /// cancelled because the shooter or the target is gone.
    fn launch(&mut self, shot: &Shot, now: Tick) -> Option<(ShotPhase, bool)> {
        let stand = self.unit(shot.shooter)?.pos;
        let target = self.unit(shot.target).filter(|t| t.hp > 0)?.pos;
        let attack = self.shot_attack(shot)?;
        let projectile = attack.projectile?;
        let accuracy = attack.accuracy;
        let dispersion = attack.dispersion;
        let smart = attack.smart;
        // One roll decides whether it is aimed true.
        let true_aim = Fixed::from_int(i32::try_from(self.rng.below(100)).unwrap_or(99)) < accuracy;
        let muzzle = projectile.muzzle;
        // The weapon offset and the spread turn with the way the shooter
        // faces: toward its target (`00434fb0`, `00534c10`).
        let line = target - stand;
        let length = line.length();
        let ahead_dir = if length > Fixed::ZERO {
            Phys2::new(line.ne / length, line.se / length)
        } else {
            Phys2::new(Fixed::ONE, Fixed::ZERO)
        };
        let turned = |forward: Fixed, side: Fixed| {
            Phys2::new(
                ahead_dir.ne * forward - ahead_dir.se * side,
                ahead_dir.se * forward + ahead_dir.ne * side,
            )
        };
        let mut from = stand + turned(muzzle.forward, muzzle.side);
        // A volley's extra projectiles leave from around that spot, and are
        // aimed at spots around the target (`00534940`, `00534c10`).
        let mut around = Phys2::new(Fixed::ZERO, Fixed::ZERO);
        if (shot.extra || muzzle.spread_first)
            && (muzzle.spread_width > Fixed::ZERO || muzzle.spread_length > Fixed::ZERO)
        {
            let side = self.within(muzzle.spread_width);
            let forward = self.within(muzzle.spread_length);
            around = turned(forward, side);
            if muzzle.spread_divisor > Fixed::ZERO {
                from = from
                    + turned(
                        forward / muzzle.spread_divisor,
                        side / muzzle.spread_divisor,
                    );
            }
        }
        // A smart shot is aimed where the target will be, as far as it walks
        // its path in the arrow's flight (stand-in, see U-COMBAT-15 in `docs/de-unknowns.md`).
        let ahead = if smart {
            self.lead(shot.target, from, projectile.speed)
                .unwrap_or(target)
        } else {
            target
        } + around;
        // A shot aimed off lands in a square around its aim whose side grows
        // with the distance (`004066b0`).
        let aim = if true_aim {
            ahead
        } else {
            let side = dispersion * (ahead - from).length();
            let x = self.within(side);
            let y = self.within(side);
            ahead + Phys2::new(x, y)
        };
        // Saves keep a flight's ends on the map.
        let (from, aim) = (self.on_map(from), self.on_map(aim));
        let flight = ticks((aim - from).length() / projectile.speed).max(1);
        Some((
            ShotPhase::Flying {
                from,
                aim,
                launched: now,
                arrives: now + u64::from(flight),
            },
            !true_aim,
        ))
    }

    /// Where unit `target` will be when an arrow of `speed` from `from` arrives,
    /// walking along its path at its speed; two rounds of refining.
    fn lead(&self, target: UnitId, from: Phys2, speed: Fixed) -> Option<Phys2> {
        let t = self.unit(target)?;
        let walk = self.type_of(t).speed?;
        let mut aim = t.pos;
        for _ in 0..2 {
            let seconds = (aim - from).length() / speed;
            let mut left = walk * seconds;
            let mut at = t.pos;
            for &p in &t.path {
                let leg = (p - at).length();
                if leg >= left {
                    if leg > Fixed::ZERO {
                        at = Phys2::new(
                            at.ne + (p.ne - at.ne) * left / leg,
                            at.se + (p.se - at.se) * left / leg,
                        );
                    }
                    left = Fixed::ZERO;
                    break;
                }
                left -= leg;
                at = p;
            }
            let _ = left;
            aim = at;
        }
        Some(aim)
    }

    /// A uniform value from `-size / 2` to `size / 2`.
    fn within(&mut self, size: Fixed) -> Fixed {
        let size = size.raw().max(0);
        if size == 0 {
            return Fixed::ZERO;
        }
        let span = u64::try_from(size).unwrap_or(0) + 1;
        let at = u64::from(self.rng.next_u32()) % span;
        Fixed::from_raw(i64::try_from(at).unwrap_or(0) - size / 2)
    }

    /// The nearest spot to `p` on the map.
    fn on_map(&self, p: Phys2) -> Phys2 {
        let last = |tiles: u16| Fixed::from_raw(Fixed::from_int(i32::from(tiles)).raw() - 1);
        Phys2::new(
            p.ne.clamp(Fixed::ZERO, last(self.map.width())),
            p.se.clamp(Fixed::ZERO, last(self.map.height())),
        )
    }

    /// The attack that fired `shot`, with the shooter's player's upgrades.
    fn shot_attack(&self, shot: &Shot) -> Option<&oar_data::Attack> {
        let t = self.unit_type(shot.owner, shot.unit_type);
        if shot.hunting {
            t.gatherer.as_ref()?.hunt.as_ref()
        } else {
            t.attack.as_ref()
        }
    }

    /// An arrow lands: it hurts the target if it is there.
    fn land(&mut self, shot: &Shot) {
        let ShotPhase::Flying { from, aim, .. } = shot.phase else {
            return;
        };
        let Some(attack) = self.shot_attack(shot) else {
            return;
        };
        // A volley's extra projectile hits with its own projectile's attack.
        let mut attack = attack.clone();
        if shot.extra
            && let Some(hits) = attack.secondary.clone()
        {
            attack.hits = hits;
        }
        let attack = &attack;
        let blast = (attack.blast, attack.blast_level);
        let shooter = self.index_of(shot.shooter);
        let (hits_any, pierces) = attack
            .projectile
            .map_or((false, false), |p| (p.hits_any, p.pierces));
        let attack = attack.clone();
        // A shot that hurts others on its way: a projectile with `hit_mode`
        // 1 (tower and castle arrows, scorpion bolts) or any shot aimed off
        // (`00406b70`).
        if hits_any || shot.missed {
            self.stray(shot, from, aim, &attack, pierces);
            if let Some(s) = shooter {
                self.blast_around(s, aim, blast, None);
            }
            return;
        }
        let Some(j) = self.index_of(shot.target).filter(|&j| self.units[j].hp > 0) else {
            // The target is gone; the shot still lands where it was aimed.
            if let Some(s) = shooter {
                self.blast_around(s, aim, blast, None);
            }
            return;
        };
        let target = &self.units[j];
        let t = self.type_of(target);
        let hit = match t.footprint {
            Some(size) => {
                let anchor = target.pos.tile();
                let size = i32::from(size);
                aim.ne >= Fixed::from_int(anchor.ne)
                    && aim.ne < Fixed::from_int(anchor.ne + size)
                    && aim.se >= Fixed::from_int(anchor.se)
                    && aim.se < Fixed::from_int(anchor.se + size)
            }
            None => (aim - target.pos).length() <= t.radius,
        };
        if !hit {
            if let Some(s) = shooter {
                self.blast_around(s, aim, blast, None);
            }
            return;
        }
        let damage = crate::combat::damage(self.data(), &attack, t);
        let target_id = target.id;
        self.strike(j, damage, shot.shooter, from);
        if let Some(s) = shooter {
            self.blast_around(s, aim, blast, Some(target_id));
        }
    }
}

impl Sim {
    /// Another player's living unit (to `owner`) under the point `at`, the
    /// lowest ID first.
    fn unit_at(&self, at: Phys2, owner: Option<PlayerId>) -> Option<usize> {
        self.units.iter().position(|u| {
            u.hp > 0 && u.owner.is_some() && u.owner != owner && {
                let t = self.type_of(u);
                match t.footprint {
                    Some(size) => {
                        let a = u.pos.tile();
                        let size = i32::from(size);
                        at.ne >= Fixed::from_int(a.ne)
                            && at.ne < Fixed::from_int(a.ne + size)
                            && at.se >= Fixed::from_int(a.se)
                            && at.se < Fixed::from_int(a.se + size)
                    }
                    None => (at - u.pos).length() <= t.radius,
                }
            }
        })
    }

    /// A shot on its way from `from` to `aim` that hurts others, as AoK's
    /// missile does with hit mode 1 (`00406b70`): each other player's living
    /// unit its line crosses, nearest first, takes a hit, its target in full
    /// and anyone else at half, if their blast defense is at least the shot's
    /// level. A shot that does not pass through (`vanish_mode` 0) stops at
    /// the first it hurts, and one that does stops at its target if the
    /// target's defense is below its level. A target the shot has not
    /// reached it hurts where it lands, if it lies there.
    fn stray(
        &mut self,
        shot: &Shot,
        from: Phys2,
        aim: Phys2,
        attack: &oar_data::Attack,
        pierces: bool,
    ) {
        let line = aim - from;
        let length2 = line.ne * line.ne + line.se * line.se;
        let mut crossed: Vec<(Fixed, usize)> = self
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.hp > 0 && u.owner.is_some() && u.owner != shot.owner)
            .filter_map(|(k, u)| {
                let r = self.type_of(u).radius;
                let to = u.pos - from;
                let t = if length2 > Fixed::ZERO {
                    ((to.ne * line.ne + to.se * line.se) / length2).clamp(Fixed::ZERO, Fixed::ONE)
                } else {
                    Fixed::ZERO
                };
                let near = Phys2::new(from.ne + line.ne * t, from.se + line.se * t);
                ((u.pos - near).length() <= r).then_some((t, k))
            })
            .collect();
        crossed.sort_by_key(|&(t, k)| (t, k));
        let level = attack.blast_level;
        let mut target_hit = false;
        for (_, k) in crossed {
            let u = &self.units[k];
            let t = self.type_of(u);
            let is_target = u.id == shot.target;
            if !is_target && t.blast_defense < level {
                continue;
            }
            let full = crate::combat::damage(self.data(), attack, t);
            let damage = if is_target { full } else { (full / 2).max(1) };
            let stops = !pierces || (is_target && t.blast_defense < level);
            target_hit |= is_target;
            self.strike(k, damage, shot.shooter, from);
            if stops {
                return;
            }
        }
        if target_hit {
            return;
        }
        // The target where the shot lands.
        if let Some(j) = self.index_of(shot.target).filter(|&j| self.units[j].hp > 0)
            && self.units[j].owner != shot.owner
            && self.unit_at(aim, shot.owner) == Some(j)
        {
            let damage = crate::combat::damage(self.data(), attack, self.type_of(&self.units[j]));
            self.strike(j, damage, shot.shooter, from);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::UnitId;

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const ARCHER: UnitTypeId = UnitTypeId(10);
    const P0: PlayerId = PlayerId(0);
    const P1: PlayerId = PlayerId(1);

    /// The sandbox with the archer shooting arrows: `accuracy` percent,
    /// `dispersion` tiles, leaving `launch` seconds into the attack, at 7
    /// tiles a second. The villager holds `hp`.
    fn data(accuracy: u32, dispersion: &str, launch: &str, hp: u32) -> Arc<GameData> {
        let from = "ranged: true, range: 4, reload: 2";
        let text = include_str!("../../../assets/sandbox.ron").replace(
            from,
            &format!(
                "{from}, accuracy: {accuracy}, dispersion: {dispersion}, launch: {launch}, projectile: (speed: 7, arc: -0.06)"
            ),
        );
        let mut data = GameData::from_ron(&text).unwrap();
        data.unit_types[usize::from(VILLAGER.0)].hp = hp;
        // The target stands and takes it.
        data.unit_types[usize::from(VILLAGER.0)].class = 0;
        Arc::new(data)
    }

    fn sim_of(data: Arc<GameData>, seed: u64, units: &[(PlayerId, UnitTypeId, i32, i32)]) -> Sim {
        let setup = GameSetup {
            seed,
            players: 2,
            resources: [0; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(30, 30, TerrainId(0)),
            units: units
                .iter()
                .map(|&(p, t, ne, se)| StartUnit {
                    owner: Some(p),
                    unit_type: t,
                    pos: Tile::new(ne, se).center(),
                })
                .collect(),
        };
        Sim::new(data, &setup).unwrap()
    }

    fn attack(sim: &Sim, shooters: &[u32], target: u32) -> Vec<Command> {
        vec![Command {
            tick: sim.tick(),
            player: P0,
            payload: CommandPayload::Attack {
                units: shooters.iter().map(|&u| UnitId(u)).collect(),
                target: UnitId(target),
            },
        }]
    }

    fn hp(sim: &Sim, id: u32) -> Option<u32> {
        sim.unit(UnitId(id)).map(|u| u.hp)
    }

    /// An archer at (5, 5) and a villager 4 tiles away, which it shoots.
    fn duel(data: Arc<GameData>, seed: u64) -> Sim {
        sim_of(data, seed, &[(P0, ARCHER, 5, 5), (P1, VILLAGER, 9, 5)])
    }

    #[test]
    fn an_arrow_leaves_after_the_delay_flies_and_then_hurts() {
        let mut sim = duel(data(100, "0", "0.75", 1000), 1);
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        // 0.75 s is 15 ticks; 4 tiles at 7 a second is 12 ticks more.
        for step in 1..27 {
            assert_eq!(hp(&sim, 1), Some(1000), "nothing lands at step {step}");
            sim.step(&[]).unwrap();
        }
        assert_eq!(hp(&sim, 1), Some(1000), "still in the air");
        assert_eq!(sim.projectiles().len(), 1, "the arrow flies");
        sim.step(&[]).unwrap();
        assert_eq!(
            hp(&sim, 1),
            Some(996),
            "4 pierce against no armour, at step 27"
        );
        assert!(sim.projectiles().is_empty(), "the arrow is spent");
    }

    #[test]
    fn a_sure_shot_hits_a_standing_target_every_time() {
        let mut sim = duel(data(100, "0", "0.75", 10_000), 2);
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        for _ in 1..800 {
            sim.step(&[]).unwrap();
        }
        // One shot every 40 ticks: at 0, 40, ..., 760: twenty, the last landed.
        assert_eq!(hp(&sim, 1), Some(10_000 - 20 * 4));
    }

    #[test]
    fn a_target_that_walks_away_dodges_the_arrow() {
        let mut sim = duel(data(100, "0", "0.75", 1000), 3);
        let flee = vec![Command {
            tick: sim.tick(),
            player: P1,
            payload: CommandPayload::Move {
                units: vec![UnitId(1)],
                target: Tile::new(25, 5).center(),
            },
        }];
        let mut both = attack(&sim, &[0], 1);
        both.extend(flee);
        sim.step(&both).unwrap();
        for _ in 1..32 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(hp(&sim, 1), Some(1000), "the first arrow found nobody");
    }

    #[test]
    fn no_shooter_means_no_arrow() {
        let mut sim = duel(data(100, "0", "0.75", 1000), 4);
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        for _ in 0..5 {
            sim.step(&[]).unwrap();
        }
        sim.units.retain(|u| u.id != UnitId(0));
        for _ in 0..40 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(hp(&sim, 1), Some(1000));
        assert!(sim.projectiles().is_empty());
    }

    #[test]
    fn a_target_gone_in_flight_is_no_trouble() {
        let mut sim = duel(data(100, "0", "0.75", 1000), 5);
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.projectiles().len(), 1);
        sim.units.retain(|u| u.id != UnitId(1));
        for _ in 0..40 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.projectiles().is_empty());
    }

    #[test]
    fn an_arrow_outlives_its_shooter() {
        let mut sim = duel(data(100, "0", "0.75", 1000), 6);
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        for _ in 0..16 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.projectiles().len(), 1, "in the air");
        sim.units[0].hp = 0;
        for _ in 0..16 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.unit(UnitId(0)).is_none(), "the archer died");
        assert_eq!(hp(&sim, 1), Some(996), "its arrow still hit");
    }

    #[test]
    fn two_arrows_at_a_target_the_first_kills() {
        let mut sim = sim_of(
            data(100, "0", "0.75", 4),
            7,
            &[(P0, ARCHER, 5, 5), (P0, ARCHER, 5, 6), (P1, VILLAGER, 9, 5)],
        );
        sim.step(&attack(&sim, &[0, 1], 2)).unwrap();
        for _ in 0..60 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.unit(UnitId(2)).is_none(), "dead");
        assert!(sim.projectiles().is_empty());
    }

    /// Whether the first arrow at a standing villager hit, for a seed.
    fn hits(seed: u64) -> bool {
        let mut sim = duel(data(50, "0.5", "0.75", 1000), seed);
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        for _ in 1..36 {
            sim.step(&[]).unwrap();
        }
        hp(&sim, 1) != Some(1000)
    }

    #[test]
    fn accuracy_and_dispersion_make_some_shots_miss_the_same_way_for_a_seed() {
        let first: Vec<bool> = (1..=40).map(hits).collect();
        let again: Vec<bool> = (1..=40).map(hits).collect();
        assert_eq!(first, again, "deterministic per seed");
        let n = first.iter().filter(|&&h| h).count();
        assert!(n > 0 && n < 40, "{n} of 40 hit");
    }

    #[test]
    fn the_checksum_sees_the_arrows() {
        let mut sim = duel(data(100, "0", "0.75", 1000), 8);
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        for _ in 0..5 {
            sim.step(&[]).unwrap();
        }
        let with = sim.checksum();
        sim.shots.clear();
        assert_ne!(sim.checksum(), with);
    }

    fn flying(
        save: &mut crate::save::SimSave,
    ) -> (&mut [i64; 2], &mut [i64; 2], &mut u64, &mut u64) {
        let crate::save::ShotPhaseSave::Flying {
            from,
            aim,
            launched,
            arrives,
        } = &mut save.shots[0].phase
        else {
            panic!("the arrow should be flying");
        };
        (from, aim, launched, arrives)
    }

    fn restored(sim: &Sim) -> Sim {
        Sim::from_save(sim.data.clone(), &sim.to_save()).unwrap()
    }

    #[test]
    fn arrows_waiting_and_in_flight_survive_a_save() {
        let mut sim = duel(data(80, "0.5", "0.75", 10_000), 21);
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        // Step 5: waiting. Step 20: in the air.
        for stop in [5, 20] {
            while sim.tick() < stop {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.projectiles().len(), 1);
            let mut copy = restored(&sim);
            assert_eq!(copy.checksum(), sim.checksum(), "at {stop}");
            let mut original = sim.clone();
            for _ in 0..100 {
                original.step(&[]).unwrap();
                copy.step(&[]).unwrap();
                assert_eq!(copy.checksum(), original.checksum());
            }
        }
    }

    #[test]
    fn hostile_shots_are_errors_not_panics() {
        let mut sim = duel(data(100, "0", "0.75", 10_000), 22);
        sim.step(&attack(&sim, &[0], 1)).unwrap();
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        let good = sim.to_save();
        assert!(Sim::from_save(sim.data.clone(), &good).is_ok());
        type Change = Box<dyn Fn(&mut crate::save::SimSave)>;
        let cases: Vec<(&str, Change)> = vec![
            (
                "unknown type",
                Box::new(|s| s.shots[0].unit_type = "nope".into()),
            ),
            ("unknown shooter", Box::new(|s| s.shots[0].shooter = 9_999)),
            ("unknown target", Box::new(|s| s.shots[0].target = 9_999)),
            ("unknown owner", Box::new(|s| s.shots[0].owner = Some(77))),
            (
                "time backwards",
                Box::new(|s| {
                    let (_, _, launched, arrives) = flying(s);
                    *arrives = *launched - 1;
                }),
            ),
            (
                "huge flight",
                Box::new(|s| {
                    let (_, _, _, arrives) = flying(s);
                    *arrives = u64::MAX;
                }),
            ),
            (
                "off the map",
                Box::new(|s| {
                    let (_, aim, _, _) = flying(s);
                    *aim = [i64::MAX, 0];
                }),
            ),
            (
                "too many",
                Box::new(|s| {
                    let one = s.shots[0].clone();
                    s.shots = vec![one; 100_001];
                }),
            ),
        ];
        for (name, change) in cases {
            let mut bad = good.clone();
            change(&mut bad);
            assert!(Sim::from_save(sim.data.clone(), &bad).is_err(), "{name}");
        }
    }

    #[test]
    fn a_smart_shot_leads_a_walking_target_and_a_plain_one_does_not() {
        let aim_of = |smart: bool| {
            let mut d = (*data(100, "0", "0", 1000)).clone();
            d.unit_types[usize::from(ARCHER.0)]
                .attack
                .as_mut()
                .unwrap()
                .smart = smart;
            let mut sim = duel(Arc::new(d), 3);
            let walk = Command {
                tick: sim.tick(),
                player: P1,
                payload: CommandPayload::Move {
                    units: vec![UnitId(1)],
                    target: Tile::new(9, 15).center(),
                },
            };
            sim.step(&[walk]).unwrap();
            let shoot = attack(&sim, &[0], 1);
            sim.step(&shoot).unwrap();
            for _ in 0..40 {
                sim.step(&[]).unwrap();
                if let Some(crate::shots::ShotPhase::Flying { aim, .. }) =
                    sim.shots.first().map(|s| s.phase)
                {
                    return (aim, sim.unit(UnitId(1)).unwrap().pos);
                }
            }
            panic!("no arrow flew");
        };
        let (plain, _) = aim_of(false);
        let (smart, _) = aim_of(true);
        assert_eq!(plain.ne, smart.ne);
        assert!(
            smart.se > plain.se,
            "a smart arrow goes ahead: {smart:?} vs {plain:?}"
        );
    }

    #[test]
    fn a_blast_hurts_the_units_around_where_a_shot_lands_friends_too() {
        let mut d = (*data(100, "0", "0", 1000)).clone();
        let archer = d.unit_types[usize::from(ARCHER.0)].attack.as_mut().unwrap();
        archer.blast = oar_core::Fixed::from_int(1);
        archer.blast_level = 2;
        let mut sim = sim_of(
            Arc::new(d),
            3,
            &[
                (P0, ARCHER, 5, 5),
                (P1, VILLAGER, 9, 5),
                (P1, VILLAGER, 9, 6),
                (P1, VILLAGER, 9, 9),
                (P0, VILLAGER, 9, 4),
            ],
        );
        let shoot = attack(&sim, &[0], 1);
        sim.step(&shoot).unwrap();
        for _ in 0..60 {
            sim.step(&[]).unwrap();
        }
        assert!(hp(&sim, 1).unwrap() < 1000, "the target");
        assert!(hp(&sim, 2).unwrap() < 1000, "its neighbour");
        assert_eq!(hp(&sim, 3), Some(1000), "one far away");
        assert!(hp(&sim, 4).unwrap() < 1000, "the shooter's own unit too");
    }
}
