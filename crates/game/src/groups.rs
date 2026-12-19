//! DE's game-wide keys for the units of the player: control groups (make,
//! select, add to, select and centre on), jumping the camera to the next
//! building of a kind, and selecting idle or all military. The keys come from
//! `hotkeys.json` (the converted `shared` table).
//!
//! Not in DE's data, so left to be measured: whether a unit can be in two
//! groups, what pressing a group's key twice does, and whether a jump to a
//! building also selects it (here it only moves the camera).
//! See U-UI-4 in `docs/de-unknowns.md`.

use std::collections::BTreeSet;

use bevy::prelude::*;
use oar_data::hotkeys::{Hotkey, Hotkeys};
use oar_sim::{PlayerId, Sim, UnitId};

use crate::Game;
use crate::input::{Modifiers, key_code};

/// The control groups, 1 to 10.
#[derive(Resource, Default)]
pub struct ControlGroups {
    groups: [Vec<UnitId>; 10],
    /// The tick last seen, to start afresh in a new game.
    seen: u64,
}

impl ControlGroups {
    /// Makes group `n` (0 to 9) of `units`.
    pub fn set(&mut self, n: usize, units: &BTreeSet<UnitId>) {
        self.groups[n] = units.iter().copied().collect();
    }

    /// Adds `units` to group `n` (0 to 9).
    pub fn append(&mut self, n: usize, units: &BTreeSet<UnitId>) {
        for &u in units {
            if !self.groups[n].contains(&u) {
                self.groups[n].push(u);
            }
        }
    }

    /// The units of group `n` that are still alive and the player's.
    pub fn units(&self, n: usize, sim: &Sim, player: PlayerId) -> BTreeSet<UnitId> {
        self.groups[n]
            .iter()
            .copied()
            .filter(|&id| sim.unit(id).is_some_and(|u| u.owner == Some(player)))
            .collect()
    }
}

/// The player's idle military: units that fight, are not gatherers and can
/// walk, standing still. In unit number order.
pub fn idle_military(sim: &Sim, player: PlayerId) -> Vec<UnitId> {
    military(sim, player, true)
}

/// The player's military, in unit number order.
pub fn all_military(sim: &Sim, player: PlayerId) -> Vec<UnitId> {
    military(sim, player, false)
}

fn military(sim: &Sim, player: PlayerId, idle_only: bool) -> Vec<UnitId> {
    let mut found: Vec<UnitId> = sim
        .units()
        .iter()
        .filter(|u| u.owner == Some(player) && u.hp > 0)
        .filter(|u| {
            let t = sim.type_of(u);
            t.attack.is_some() && t.gatherer.is_none() && t.speed.is_some() && t.animal.is_none()
        })
        .filter(|u| !idle_only || (u.task() == oar_sim::Task::Idle && !u.is_moving()))
        .map(|u| u.id)
        .collect();
    found.sort();
    found
}

/// The player's finished buildings of the unit type called `name`, in unit
/// number order.
pub fn buildings_named(sim: &Sim, player: PlayerId, name: &str) -> Vec<UnitId> {
    let mut found: Vec<UnitId> = sim
        .units()
        .iter()
        .filter(|u| u.owner == Some(player) && u.is_complete() && u.hp > 0)
        .filter(|u| sim.type_of(u).name == name)
        .map(|u| u.id)
        .collect();
    found.sort();
    found
}

/// The one after `after` in `ids` (sorted), going round; the first when
/// there is no `after` or it was the last.
pub fn next_after(ids: &[UnitId], after: Option<UnitId>) -> Option<UnitId> {
    after
        .and_then(|a| ids.iter().find(|&&id| id > a).copied())
        .or_else(|| ids.first().copied())
}

fn pressed(keys: &ButtonInput<KeyCode>, held: Modifiers, h: &Hotkey) -> bool {
    let wanted = Modifiers {
        shift: h.shift,
        ctrl: h.ctrl,
        alt: h.alt,
    };
    key_code(&h.key).is_some_and(|(code, _)| keys.just_pressed(code)) && wanted == held
}

/// Handles the keys of the groups and the cycles.
pub fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    content: Res<crate::content::Content>,
    mut groups: ResMut<ControlGroups>,
    mut game: ResMut<Game>,
) {
    let Some(table) = content.hotkeys.as_deref() else {
        return;
    };
    if keys.get_just_pressed().next().is_none() {
        return;
    }
    let held = Modifiers {
        shift: keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight),
        ctrl: keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight),
        alt: keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight),
    };
    let game = &mut *game;
    if game.sim.tick() < groups.seen {
        *groups = ControlGroups::default();
    }
    groups.seen = game.sim.tick();
    let hit = |action: &str| {
        table
            .shared(action)
            .is_some_and(|h| pressed(&keys, held, h))
    };
    apply(table, &hit, &mut groups, game);
}

/// Carries out the action whose key is down, if any.
fn apply(table: &Hotkeys, hit: &dyn Fn(&str) -> bool, groups: &mut ControlGroups, game: &mut Game) {
    for n in 0..10 {
        let number = n + 1;
        if hit(&format!("CREATE_GROUP{number}")) {
            let own = own_selection(game);
            if !own.is_empty() {
                groups.set(n, &own);
            }
        } else if hit(&format!("APPEND_GROUP{number}")) {
            let own = own_selection(game);
            groups.append(n, &own);
        } else if hit(&format!("SELECT_CENTER_GROUP{number}")) {
            select(game, groups.units(n, &game.sim, game.player), true);
        } else if hit(&format!("SELECT_GROUP{number}")) {
            select(game, groups.units(n, &game.sim, game.player), false);
        }
    }
    let (sim, player) = (&game.sim, game.player);
    let after = (game.selected.len() == 1)
        .then(|| game.selected.first().copied())
        .flatten();
    if hit("NEXT_IDLE_MILITARY_UNIT") {
        if let Some(id) = next_after(&idle_military(sim, player), after) {
            select(game, [id].into(), true);
        }
    } else if hit("SELECT_ALL_IDLE_MILITARY") {
        select(
            game,
            idle_military(sim, player).into_iter().collect(),
            false,
        );
    } else if hit("SELECT_ALL_LAND_MILITARY") {
        select(game, all_military(sim, player).into_iter().collect(), false);
    } else if hit("SELECT_ALL_IDLE_VILLAGERS_AND_TRADE_CARTS") {
        let mut idle = Vec::new();
        let mut at = None;
        while let Some(id) = crate::hud::next_idle_villager(sim, player, at) {
            if idle.contains(&id) {
                break;
            }
            idle.push(id);
            at = Some(id);
        }
        select(game, idle.into_iter().collect(), false);
    }
    // Jumps to the next building of a kind: `GOTO_BARRACKS` is the type
    // `barracks`.
    for h in &table.shared {
        let Some(kind) = h.action.strip_prefix("GOTO_") else {
            continue;
        };
        if !hit(&h.action) {
            continue;
        }
        let name = kind.to_ascii_lowercase();
        let sim = &game.sim;
        let ids = buildings_named(sim, game.player, &name);
        let after = game.focus_after.filter(|a| ids.contains(a));
        if let Some(id) = next_after(&ids, after) {
            game.focus = Some(id);
            game.focus_after = Some(id);
        }
        break;
    }
}

fn own_selection(game: &Game) -> BTreeSet<UnitId> {
    game.selected
        .iter()
        .copied()
        .filter(|&id| {
            game.sim
                .unit(id)
                .is_some_and(|u| u.owner == Some(game.player))
        })
        .collect()
}

fn select(game: &mut Game, units: BTreeSet<UnitId>, centre: bool) {
    if units.is_empty() {
        return;
    }
    let first = units.first().copied();
    game.selected = units;
    game.inspected = None;
    game.action_page = 0;
    if centre {
        game.focus = first;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[u32]) -> Vec<UnitId> {
        v.iter().map(|&i| UnitId(i)).collect()
    }

    #[test]
    fn the_next_one_goes_round() {
        let list = ids(&[2, 5, 9]);
        assert_eq!(next_after(&list, None), Some(UnitId(2)));
        assert_eq!(next_after(&list, Some(UnitId(2))), Some(UnitId(5)));
        assert_eq!(next_after(&list, Some(UnitId(9))), Some(UnitId(2)));
        assert_eq!(next_after(&list, Some(UnitId(6))), Some(UnitId(9)));
        assert_eq!(next_after(&[], None), None);
    }

    #[test]
    fn a_group_is_made_added_to_and_remade() {
        let mut g = ControlGroups::default();
        g.set(0, &[UnitId(1), UnitId(2)].into());
        g.append(0, &[UnitId(2), UnitId(3)].into());
        assert_eq!(g.groups[0], ids(&[1, 2, 3]));
        g.set(0, &[UnitId(7)].into());
        assert_eq!(g.groups[0], ids(&[7]));
        assert!(g.groups[1].is_empty());
    }

    fn sandbox_sim() -> Sim {
        let data = std::sync::Arc::new(
            oar_data::GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap(),
        );
        let setup = crate::sandbox::setup(&data);
        Sim::new(data, &setup).unwrap()
    }

    #[test]
    fn the_sandbox_has_a_town_centre_and_military_to_find() {
        let sim = sandbox_sim();
        let me = PlayerId(0);
        assert!(!buildings_named(&sim, me, "town_center").is_empty());
        assert!(buildings_named(&sim, me, "no_such_building").is_empty());
        let all = all_military(&sim, me);
        assert!(
            all.iter()
                .all(|&id| sim.unit(id).unwrap().owner == Some(me))
        );
        assert!(idle_military(&sim, me).len() <= all.len());
        let mut sorted = all.clone();
        sorted.sort();
        assert_eq!(all, sorted);
    }

    #[test]
    fn a_group_keeps_only_living_units_of_the_player() {
        let sim = sandbox_sim();
        let mut g = ControlGroups::default();
        let mine: BTreeSet<UnitId> = sim
            .units()
            .iter()
            .filter(|u| u.owner == Some(PlayerId(0)))
            .map(|u| u.id)
            .collect();
        let theirs = sim
            .units()
            .iter()
            .find(|u| u.owner != Some(PlayerId(0)))
            .map(|u| u.id);
        g.set(2, &mine);
        g.append(2, &[UnitId(9_999)].into());
        if let Some(t) = theirs {
            g.append(2, &[t].into());
        }
        assert_eq!(g.units(2, &sim, PlayerId(0)), mine);
    }
}
