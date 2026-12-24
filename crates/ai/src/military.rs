//! Soldiers: the buildings that train them, research, what is trained, and
//! when and whom they attack.

use oar_core::Phys2;
use oar_data::UnitTypeId;
use oar_sim::{CommandPayload, Difficulty, TICKS_PER_SECOND, Task, Unit, UnitId};

use crate::level::{CASTLE, FEUDAL, researches_from};
use crate::{Mind, THINK_EVERY, distance2, tiles2};

/// Enemies this close to one of the player's buildings are answered.
const DEFEND_RADIUS: i64 = 10;
/// How near a Town Center an attack rings its bell: about what its arrows reach.
const BELL_RADIUS: i64 = 8;
/// Soldiers farther than this from home are out attacking.
const OUT: i64 = 24;
/// The enemy is finished off without waiting for a wave's numbers once it has
/// fewer soldiers than this and no castle or tower. Not AoK's: the user asked
/// for it (`U-AI-1`).
const BEATEN: usize = 5;
/// The share of the soldiers that attacks from a full population
/// (`sn-percent-attack-soldiers 75`).
const AT_POP_CAP: usize = 75;
/// Game time from which a player without villagers sends everyone (the
/// scripts' desperation rule).
const DESPERATE_AFTER: u64 = 600;
/// The unit classes of walls and gates, attacked only to get through.
const WALLS_AND_GATES: [i16; 2] = [27, 39];

/// The techs the AI researches, most wanted first.
const RESEARCH: [&str; 33] = [
    "double_bit_axe",
    "horse_collar",
    "wheelbarrow",
    "gold_mining",
    "fletching",
    "forging",
    "man_at_arms_222",
    "pikeman_197",
    "scale_mail_armor",
    "padded_archer_armor",
    "scale_barding_armor",
    "bow_saw",
    "heavy_plow",
    "hand_cart",
    "crossbow",
    "elite_skirmisher_98",
    "long_swordsman_207",
    "light_cavalry_254",
    "iron_casting",
    "bodkin_arrow",
    "chain_mail_armor",
    "leather_archer_armor",
    "chain_barding_armor",
    "gold_shaft_mining",
    "cavalier_209",
    "arbalest_237",
    "two_man_saw",
    "crop_rotation",
    "blast_furnace",
    "bracer",
    "plate_mail_armor",
    "ring_archer_armor",
    "plate_barding_armor",
];

impl<'a> Mind<'a> {
    /// The player's soldiers: every unit that walks and fights but villagers.
    pub(crate) fn soldiers(&self) -> Vec<&'a Unit> {
        let villager = self.id("villager");
        self.own
            .iter()
            .copied()
            .filter(|u| Some(u.unit_type) != villager)
            .filter(|u| {
                let t = self.sim.type_of(u);
                t.attack.is_some() && t.speed.is_some()
            })
            .collect()
    }

    pub(crate) fn military_buildings(&mut self, home: &Unit) {
        let villagers = self.villagers.len();
        let mut wanted: Vec<&str> = Vec::new();
        if villagers >= 14 {
            wanted.push("barracks");
        }
        if self.age >= FEUDAL && villagers >= 20 {
            wanted.extend(["archery_range", "blacksmith", "stable"]);
        }
        if self.age >= CASTLE && villagers >= 40 && self.may_advance_to(self.age + 1) {
            wanted.extend(["monastery", "university"]);
        }
        for name in wanted {
            if self.mine(name).is_empty() {
                // One at a time: the next is chosen when this one stands.
                self.build_at(name, home.pos, (6, 24));
                return;
            }
        }
        // More of them when wood piles up.
        if self.sim.difficulty(self.player) >= Difficulty::Moderate && self.budget[1] > 350 {
            for name in ["archery_range", "barracks", "stable"] {
                let built = self.mine(name);
                if self.age >= CASTLE && built.len() < 3 && built.iter().all(|b| b.is_complete()) {
                    self.build_at(name, home.pos, (6, 24));
                    return;
                }
            }
        }
    }

    pub(crate) fn research(&mut self) {
        let level = self.sim.difficulty(self.player);
        let soldiers = self.soldiers().len();
        for name in RESEARCH {
            if researches_from(name).is_none_or(|from| level < from) {
                continue;
            }
            let Some(tech) = self.sim.data().tech_id(name) else {
                continue;
            };
            let farms = self.mine("farm").len();
            let needed_farms = match name {
                "horse_collar" => 3,
                "heavy_plow" => 8,
                "crop_rotation" => 12,
                _ => 0,
            };
            // Upgrades of the army wait for an army.
            let eco = matches!(
                name,
                "double_bit_axe"
                    | "horse_collar"
                    | "wheelbarrow"
                    | "gold_mining"
                    | "bow_saw"
                    | "heavy_plow"
                    | "hand_cart"
                    | "gold_shaft_mining"
                    | "two_man_saw"
                    | "crop_rotation"
            );
            let villagers = self.villagers.len();
            if farms < needed_farms
                || (eco && villagers < 18)
                || (!eco && soldiers < 4)
                || (name == "hand_cart" && villagers < 40)
            {
                continue;
            }
            let building = self
                .own
                .iter()
                .find(|b| b.queue().is_empty() && self.sim.can_research(self.player, b.id, tech))
                .map(|b| b.id);
            if let Some(building) = building
                && self.spend(self.sim.tech_price(self.player, tech), self.saving)
            {
                self.commands
                    .push(CommandPayload::Research { building, tech });
            }
        }
    }

    /// How many of the enemies' soldiers wear the armour class named.
    fn enemies_of_class(&self, class: &str) -> (usize, usize) {
        let villager = self.id("villager");
        let soldiers: Vec<_> = self
            .enemies
            .iter()
            .filter(|u| Some(u.unit_type) != villager)
            .map(|u| self.sim.type_of(u))
            .filter(|t| t.attack.is_some() && t.speed.is_some())
            .collect();
        let of = soldiers
            .iter()
            .filter(|t| t.armor.iter().any(|a| a.class == class))
            .count();
        (of, soldiers.len())
    }

    fn can_train(&self, building: &Unit, name: &str) -> Option<UnitTypeId> {
        let id = self.id(name)?;
        (self.sim.type_of(building).train_ids.contains(&id) && self.can_make(id)).then_some(id)
    }

    /// Trains, at each military building with nothing to do, what counters the
    /// enemy's army.
    pub(crate) fn train_soldiers(&mut self) {
        let (used, space) = self.sim.population(self.player);
        let soldiers = self.soldiers().len();
        let (cavalry, army) = self.enemies_of_class("cavalry");
        let (archers, _) = self.enemies_of_class("archer");
        // Few in the Dark Age, and fewer while villagers are wanted.
        let threatened = !self.threats().is_empty();
        let limit = match self.age {
            0 if threatened => 8,
            0 => 0,
            _ if self.villagers.len() < 18 && !threatened => 0,
            _ => usize::MAX,
        };
        if used >= space.min(self.level.unit_max) || soldiers >= limit {
            return;
        }
        // The next age is put by for once there is an army to hold on with.
        let army_first = [4, 10, 30][usize::from(self.age).min(2)];
        let mut keep = self.saving;
        if threatened || soldiers < army_first {
            keep = [0; 4];
        }
        if self.villagers.len() < 30 {
            keep[0] = keep[0].max(50);
        }
        let countered = |n: usize| army > 0 && 3 * n >= army;
        for (building, choices) in [
            (
                "barracks",
                if countered(cavalry) {
                    ["spearman", "militia"]
                } else {
                    ["militia", "spearman"]
                },
            ),
            (
                "archery_range",
                if countered(archers) {
                    ["skirmisher", "archer"]
                } else {
                    ["archer", "skirmisher"]
                },
            ),
            ("stable", ["knight", "scout_cavalry"]),
        ] {
            for b in self.mine(building) {
                if !b.is_complete() || !b.queue().is_empty() {
                    continue;
                }
                for name in choices {
                    if let Some(id) = self.can_train(b, name)
                        && self.train(b.id, id, keep)
                    {
                        break;
                    }
                }
            }
        }
    }

    /// Whether nothing is left that could still win or even fight: no unit
    /// that moves and counts for Conquest, and nothing being trained or
    /// affordable to train. The computer player then resigns, as AoK's does,
    /// instead of leaving its last houses to be hunted down (`U-AI-1`).
    pub(crate) fn is_beaten(&self) -> bool {
        let fights =
            |u: &Unit| self.sim.type_of(u).speed.is_some() && self.sim.counts_for_conquest(u);
        !self.own.iter().any(|u| {
            fights(u)
                || u.garrisoned().iter().any(fights)
                || (u.is_complete()
                    && (!u.queue().is_empty()
                        || self.sim.type_of(u).train_ids.iter().any(|&t| {
                            self.can_make(t)
                                && self
                                    .price(t)
                                    .iter()
                                    .zip(self.budget)
                                    .all(|(&need, have)| need <= have)
                        })))
        })
    }

    /// Rings a Town Center's bell when something of the player's within
    /// [`BELL_RADIUS`] of it is being attacked, so that the villagers go
    /// inside and add their arrows, and calls them out once no enemy that
    /// fights is near (`U-AI-1`).
    pub(crate) fn town_bell(&mut self) {
        let near = |a: Phys2, b: Phys2, tiles: i64| distance2(a, b) <= tiles2(tiles);
        for centre in self.mine("town_center") {
            if !centre.is_complete() || self.sim.type_of(centre).garrison.is_none() {
                continue;
            }
            let attacked = self.enemies.iter().any(|e| {
                matches!(e.task(), Task::Attack { target }
                if self.sim.unit(target).is_some_and(|t| {
                    t.owner == Some(self.player) && near(t.pos, centre.pos, BELL_RADIUS)
                }))
            });
            if attacked && !centre.bell_rung() {
                self.commands.push(CommandPayload::TownBell {
                    building: centre.id,
                    ring: true,
                });
            } else if !attacked
                && centre.bell_rung()
                && !self
                    .threats()
                    .iter()
                    .any(|e| near(e.pos, centre.pos, BELL_RADIUS))
            {
                self.commands.push(CommandPayload::TownBell {
                    building: centre.id,
                    ring: false,
                });
            }
        }
    }

    /// The enemy units that fight and are close to one of the player's
    /// buildings.
    fn threats(&self) -> Vec<&'a Unit> {
        let buildings: Vec<_> = self
            .own
            .iter()
            .filter(|u| self.sim.type_of(u).footprint.is_some())
            .map(|u| u.pos)
            .collect();
        let villager = self.id("villager");
        self.enemies
            .iter()
            .copied()
            .filter(|e| {
                let t = self.sim.type_of(e);
                // Enemy villagers count only when they build or fight here.
                t.footprint.is_some()
                    || t.attack.is_some()
                        && (Some(e.unit_type) != villager
                            || !matches!(e.task(), Task::Idle | Task::Gather { .. }))
            })
            .filter(|e| {
                buildings
                    .iter()
                    .any(|&b| distance2(e.pos, b) <= tiles2(DEFEND_RADIUS))
            })
            .collect()
    }

    /// Whom `soldier` attacks: soldiers close by first, then villagers close
    /// by, then what Conquest asks to destroy, the nearest the soldier can
    /// get to; Hard and Hardest go for villagers and the buildings that train
    /// before the rest. Walls and gates only when nothing else can be reached.
    fn target(&self, soldier: &Unit) -> Option<UnitId> {
        let villager = self.id("villager");
        let hard = self.sim.difficulty(self.player) >= Difficulty::Hard;
        let mut wanted: Vec<_> = self
            .enemies
            .iter()
            .filter_map(|e| {
                let t = self.sim.type_of(e);
                let d = distance2(e.pos, soldier.pos);
                let is_villager = Some(e.unit_type) == villager;
                let rank = if !self.sim.counts_for_conquest(e) {
                    if !WALLS_AND_GATES.contains(&t.class) {
                        return None;
                    }
                    5
                } else if t.footprint.is_none() && !is_villager && d <= tiles2(6) {
                    0
                } else if is_villager && d <= tiles2(8) {
                    1
                } else if hard && (is_villager || !t.train_ids.is_empty()) {
                    2
                } else if t.footprint.is_some() {
                    3
                } else {
                    4
                };
                Some((rank, d, e.id))
            })
            .collect();
        wanted.sort_unstable();
        wanted
            .into_iter()
            .map(|(.., id)| id)
            .find(|&id| self.sim.can_reach(soldier.id, id))
    }

    fn attack(&mut self, soldier: UnitId, target: UnitId) {
        self.commands.push(CommandPayload::Attack {
            units: vec![soldier],
            target,
        });
    }

    /// Whether waves have begun for this level: its age and game time.
    fn waves_begun(&self) -> bool {
        let tick = self.sim.tick();
        tick >= self.level.wave_after * u64::from(TICKS_PER_SECOND)
            && self.age >= self.level.wave_age
            && (!self.level.waves_wait_for_humans || self.humans_reached(CASTLE))
    }

    /// Whether a wave of attackers sets out now.
    fn wave_time(&self) -> bool {
        let every = self.level.wave_every * u64::from(TICKS_PER_SECOND);
        self.sim.tick() % every < THINK_EVERY && self.waves_begun()
    }

    fn count_of(&self, name: &str) -> usize {
        let Some(id) = self.id(name) else {
            return 0;
        };
        self.enemies
            .iter()
            .filter(|e| e.unit_type == id || e.unit_type == self.form_of(e, id))
            .count()
    }

    /// The form `unit`'s owner has upgraded `id` to.
    fn form_of(&self, unit: &Unit, id: UnitTypeId) -> UnitTypeId {
        unit.owner
            .map_or(id, |owner| self.sim.current_form(owner, id))
    }

    /// The soldiers a wave needs, by how strong the enemy is (the scripts'
    /// `enemy-soldiers` goal), how many soldiers it has, and whether it is
    /// beaten.
    fn enemy_strength(&self) -> (usize, bool) {
        let (_, army) = self.enemies_of_class("infantry");
        let towers = self.count_of("watch_tower");
        let castles = self.count_of("castle");
        let centres = self.count_of("town_center");
        let wave = if army > 20 || towers > 4 || castles > 1 || centres > 2 {
            30
        } else if army > 10 || towers > 2 || castles > 0 || centres > 1 {
            20
        } else {
            10
        };
        (wave, army < BEATEN && towers == 0 && castles == 0)
    }

    pub(crate) fn fight(&mut self, home: &Unit) {
        let soldiers = self.soldiers();
        let threats = self.threats();
        let is_out = |s: &Unit| distance2(s.pos, home.pos) > tiles2(OUT);
        let at_war = |s: &Unit| matches!(s.task(), Task::Attack { .. });
        let mut ordered: Vec<UnitId> = Vec::new();
        // Defend: the share of the soldiers this level sends, nearest first.
        if let Some(threat) = threats
            .iter()
            .min_by_key(|e| (distance2(e.pos, home.pos), e.id))
        {
            let answer = (soldiers.len() * self.level.response).div_ceil(100);
            let mut nearest = soldiers.clone();
            nearest.sort_by_key(|s| (distance2(s.pos, threat.pos), s.id));
            for s in nearest.into_iter().take(answer) {
                if let Task::Attack { target } = s.task()
                    && threats.iter().any(|t| t.id == target)
                {
                    ordered.push(s.id);
                    continue;
                }
                let mut near = threats.clone();
                near.sort_by_key(|e| {
                    (
                        self.sim.type_of(e).footprint.is_some(),
                        distance2(e.pos, s.pos),
                        e.id,
                    )
                });
                if let Some(e) = near.iter().find(|e| self.sim.can_reach(s.id, e.id)) {
                    self.attack(s.id, e.id);
                    ordered.push(s.id);
                }
            }
        }
        // The rest go on with the offensive: the scripts keep attacking while
        // their town is under attack.
        let (needed, beaten) = self.enemy_strength();
        let beaten = beaten && self.waves_begun() && self.level.wave_percent == 100;
        // Hard and Hardest finish a beaten enemy off at once.
        let finish = beaten && self.sim.difficulty(self.player) >= Difficulty::Hard;
        // Those already out go on to their next target.
        for s in &soldiers {
            if !ordered.contains(&s.id)
                && (is_out(s) || finish)
                && s.task() == Task::Idle
                && !s.is_moving()
                && let Some(target) = self.target(s)
            {
                self.attack(s.id, target);
                ordered.push(s.id);
            }
        }
        if !self.wave_time() {
            return;
        }
        let ready: Vec<&Unit> = soldiers
            .iter()
            .copied()
            .filter(|s| !ordered.contains(&s.id) && !is_out(s) && !at_war(s))
            .collect();
        let (used, space) = self.sim.population(self.player);
        let full = used >= space.min(self.level.unit_max) && space >= self.level.unit_max;
        let desperate = self.villagers.is_empty()
            && self.sim.tick() >= DESPERATE_AFTER * u64::from(TICKS_PER_SECOND);
        // Easiest sends one in a hundred whatever it has.
        let all_out = self.level.wave_percent < 100 || full || beaten || desperate;
        if ready.is_empty() || (!all_out && ready.len() < needed) {
            return;
        }
        let percent = if full && ready.len() >= needed && !beaten && !desperate {
            self.level.wave_percent.min(AT_POP_CAP)
        } else {
            self.level.wave_percent
        };
        let send = (ready.len() * percent / 100).max(1);
        for s in ready.into_iter().take(send) {
            if let Some(target) = self.target(s) {
                self.attack(s.id, target);
            }
        }
    }
}
