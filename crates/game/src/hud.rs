//! The HUD: a top bar, a panel for the selection, one for what it can do,
//! and messages; their text comes from the pure functions here.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use oar_core::Fixed;
use oar_data::{Attack, Cost, GameData, MELEE, PIERCE};
use oar_sim::{PlayerId, Production, Sim, UnitId};

use crate::input::{
    Ability, ActionKind, BUILD_KEYS, BuildMenu, TRAIN_KEYS, able_to, key_name, research_options,
};
use crate::net::Net;
use crate::skin::Skin;
use crate::{AppState, Game, HudNode};

/// Background of the panels.
const PANEL: Color = Color::srgba(0.05, 0.05, 0.07, 0.85);

/// The resource bar along the top.
#[derive(Component)]
pub struct TopBar;

/// The selection panel, bottom left.
#[derive(Component)]
pub struct SelectionPanel;

/// What the selection can do, bottom centre.
#[derive(Component)]
pub struct ActionsPanel;

/// Messages, centred below the top bar.
#[derive(Component)]
pub struct Messages;

/// A type name for people: `town_center` becomes `Town center`.
pub(crate) fn pretty(name: &str) -> String {
    let spaced = name.replace('_', " ");
    let mut chars = spaced.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// A cost such as `50 food, 20 gold`.
fn cost_text(cost: &Cost) -> String {
    ["food", "wood", "gold", "stone"]
        .iter()
        .zip(cost.as_array())
        .filter(|(_, n)| *n > 0)
        .map(|(name, n)| format!("{n} {name}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn whole(v: Fixed) -> i64 {
    v.raw() >> Fixed::FRAC_BITS
}

/// How much of `total` is `done`, in whole percent.
fn percent(done: Fixed, total: Fixed) -> i64 {
    if total <= Fixed::ZERO {
        100
    } else {
        whole(done * Fixed::from_int(100) / total)
    }
}

/// The counts shown on the badges of the top bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TopBarCounts {
    /// Villagers gathering wood, food, gold and stone, in the bar's order.
    pub gatherers: [u32; 4],
    /// Own villagers doing nothing.
    pub idle_villagers: u32,
}

/// The gatherer and idle villager counts of `player`.
pub fn top_bar_counts(sim: &Sim, player: PlayerId) -> TopBarCounts {
    use oar_data::ResourceKind;
    use oar_sim::Task;
    let mut counts = TopBarCounts::default();
    for unit in sim.units().iter().filter(|u| u.owner == Some(player)) {
        if sim.type_of(unit).gatherer.is_none() {
            continue;
        }
        match unit.task() {
            Task::Idle => counts.idle_villagers += 1,
            Task::Gather { site } => {
                let kind = sim
                    .unit(site)
                    .and_then(|s| sim.type_of(s).supply)
                    .map(|s| s.kind);
                // The bar's order: wood, food, gold, stone.
                let slot = match kind {
                    Some(ResourceKind::Wood) => 0,
                    Some(ResourceKind::Food) => 1,
                    Some(ResourceKind::Gold) => 2,
                    Some(ResourceKind::Stone) => 3,
                    None => continue,
                };
                counts.gatherers[slot] += 1;
            }
            _ => {}
        }
    }
    counts
}

/// One line of the list of players.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerRow {
    /// The player's number, from 1.
    pub number: u8,
    /// Their name: the local player's own, else `Player 2`.
    pub name: String,
    /// Their civilisation, such as `Britons`.
    pub civ: String,
    /// Whether they have lost.
    pub defeated: bool,
}

/// The rows of the list of players, in player order.
pub fn player_rows(sim: &Sim, players: u8, local: PlayerId, local_name: &str) -> Vec<PlayerRow> {
    (0..players)
        .map(|p| {
            let player = PlayerId(p);
            PlayerRow {
                number: p + 1,
                name: if player == local {
                    local_name.to_string()
                } else {
                    format!("Player {}", p + 1)
                },
                civ: pretty(&sim.data().civ(sim.civ(player)).name),
                defeated: sim.is_defeated(player),
            }
        })
        .collect()
}

/// The player's next idle villager after `after`, going round by unit
/// number; the first one when `after` is none or was the last.
pub fn next_idle_villager(sim: &Sim, player: PlayerId, after: Option<UnitId>) -> Option<UnitId> {
    let mut idle: Vec<UnitId> = sim
        .units()
        .iter()
        .filter(|u| {
            u.owner == Some(player)
                && sim.type_of(u).gatherer.is_some()
                && u.task() == oar_sim::Task::Idle
                && !u.is_moving()
        })
        .map(|u| u.id)
        .collect();
    idle.sort();
    after
        .and_then(|a| idle.iter().find(|&&id| id > a).copied())
        .or_else(|| idle.first().copied())
}

/// What the top bar shows: each resource, the population, civilization and age.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopBarValues {
    /// Food, wood, gold and stone.
    pub stockpile: [String; 4],
    /// Used and available, such as `4/5`.
    pub population: String,
    /// Such as `Britons, Dark Age`.
    pub civ_age: String,
}

/// The values of the top bar.
pub fn top_bar_values(sim: &Sim, player: PlayerId) -> TopBarValues {
    let (used, space) = sim.population(player);
    let age = match sim.data().tech_id("feudal_age") {
        Some(feudal) if sim.has_researched(player, feudal) => "Feudal Age",
        _ => "Dark Age",
    };
    let civ = pretty(&sim.data().civ(sim.civ(player)).name);
    TopBarValues {
        stockpile: sim.stockpile(player).map(|n| n.to_string()),
        population: format!("{used}/{space}"),
        civ_age: format!("{civ}, {age}"),
    }
}

/// Resources, population, civilization and age.
pub fn top_bar(sim: &Sim, player: PlayerId) -> String {
    let v = top_bar_values(sim, player);
    let [food, wood, gold, stone] = &v.stockpile;
    format!(
        "Food {food}    Wood {wood}    Gold {gold}    Stone {stone}    Pop {}        {}",
        v.population, v.civ_age
    )
}

/// The attack line: the larger of the base melee and pierce damage the attack
/// lists, labelled by its class (pierce on a tie if ranged, else melee), with
/// the range; `None` if it lists neither.
fn attack_line(data: &GameData, a: &Attack) -> Option<String> {
    let (kind, amount, range) = attack_figures(data, a)?;
    let range = if range > 0 {
        format!(", range {range}")
    } else {
        String::new()
    };
    Some(format!("Attack {amount} {kind}{range}"))
}

/// The class, damage and range of an attack, as [`attack_line`] tells them.
fn attack_figures(data: &GameData, a: &Attack) -> Option<(&'static str, i32, i64)> {
    let amount = |number| data.armor_class_by_number(number).and_then(|c| a.amount(c));
    let (melee, pierce) = (amount(MELEE), amount(PIERCE));
    let (kind, amount) = match (melee, pierce) {
        (None, None) => return None,
        (Some(m), None) => ("melee", m),
        (None, Some(p)) => ("pierce", p),
        (Some(m), Some(p)) if p > m || (p == m && a.ranged) => ("pierce", p),
        (Some(m), Some(_)) => ("melee", m),
    };
    let range = if a.range > Fixed::ZERO {
        whole(a.range)
    } else {
        0
    };
    Some((kind, amount, range))
}

/// What the selection panel shows of the selection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionInfo {
    /// The unit's name, or `3 units`.
    pub title: String,
    /// The converted name of the unit whose portrait to show; none for several.
    pub portrait: Option<String>,
    /// Hit points and their maximum.
    pub hp: Option<(u32, u32)>,
    /// The attack and its range in tiles; the range is 0 for melee.
    pub attack: Option<(i32, i64)>,
    /// Melee and pierce armour.
    pub armour: Option<(i32, i32)>,
    /// More lines: what it carries, its queue, its construction.
    pub details: Vec<String>,
    /// For several units: how many of each type, by converted type name.
    pub members: Vec<(String, usize)>,
    /// What a building is training or researching, front first.
    pub queue: Vec<QueueItem>,
    /// For one unit: its owner's player number, `None` for the map's own
    /// things such as trees and animals.
    pub owner: Option<u8>,
}

/// One place in a building's queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueItem {
    /// The converted name of the unit or technology.
    pub name: String,
    /// Whether it is a technology, which has its own icons.
    pub tech: bool,
    /// How far along it is in whole percent; only the front item is.
    pub percent: Option<i64>,
}

/// The queue of a building, front first.
fn queue_items(sim: &Sim, unit: &oar_sim::Unit) -> Vec<QueueItem> {
    unit.queue()
        .iter()
        .enumerate()
        .map(|(place, production)| {
            let (name, tech, time) = match *production {
                Production::Unit(u) => {
                    let t = sim.data().unit_type(u);
                    let time = t.create_time_at(&sim.type_of(unit).name);
                    (t.name.clone(), false, time.unwrap_or(Fixed::ZERO))
                }
                Production::Tech(tech) => {
                    let t = sim.data().tech(tech);
                    (t.name.clone(), true, t.research_time)
                }
            };
            QueueItem {
                name,
                tech,
                percent: (place == 0).then(|| percent(unit.progress(), time)),
            }
        })
        .collect()
}

/// The figures of the selection, `None` when nothing is selected.
pub fn selection_info(sim: &Sim, selected: &BTreeSet<UnitId>) -> Option<SelectionInfo> {
    let units: Vec<_> = selected.iter().filter_map(|&id| sim.unit(id)).collect();
    match units.as_slice() {
        [] => None,
        [unit] => {
            let t = sim.type_of(unit);
            let data = sim.data();
            let armour = |number| {
                data.armor_class_by_number(number)
                    .map_or(0, |c| t.armor_against(c))
            };
            let plain_resource = t.supply.is_some() && t.attack.is_none() && t.speed.is_none();
            Some(SelectionInfo {
                title: pretty(&t.name),
                portrait: Some(t.name.clone()),
                // A tree or a mine, which cannot fight or move, shows no health
                // and no armour, only what it holds.
                hp: (t.hp > 0 && !plain_resource).then_some((unit.hp, t.hp)),
                attack: t
                    .attack
                    .as_ref()
                    .and_then(|a| attack_figures(data, a))
                    .map(|(_, amount, range)| (amount, range)),
                armour: (!plain_resource).then_some((armour(MELEE), armour(PIERCE))),
                details: detail_lines(sim, unit, false),
                members: Vec::new(),
                queue: queue_items(sim, unit),
                owner: unit.owner.map(|p| p.0),
            })
        }
        many => {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for unit in many {
                *counts.entry(sim.type_of(unit).name.as_str()).or_default() += 1;
            }
            Some(SelectionInfo {
                title: format!("{} units", many.len()),
                members: counts
                    .into_iter()
                    .map(|(name, n)| (name.to_string(), n))
                    .collect(),
                ..SelectionInfo::default()
            })
        }
    }
}

/// What a unit carries, has left, is under construction as, or has queued.
fn detail_lines(sim: &Sim, unit: &oar_sim::Unit, with_queue: bool) -> Vec<String> {
    let t = sim.type_of(unit);
    let mut lines = Vec::new();
    if let Some(g) = &t.garrison {
        lines.push(format!(
            "Garrison: {}/{}",
            unit.garrisoned().len(),
            g.capacity
        ));
    }
    if let Some((kind, amount)) = unit.carrying {
        lines.push(format!(
            "Carrying {} {}",
            whole(amount),
            format!("{kind:?}").to_lowercase()
        ));
    }
    if let (Some(left), Some(supply)) = (unit.supply_left, &t.supply) {
        lines.push(format!(
            "{} left: {left}",
            pretty(&format!("{:?}", supply.kind).to_lowercase())
        ));
    }
    if let Some(done) = unit.construction {
        let percent = percent(done, t.create_time.unwrap_or(Fixed::ZERO));
        lines.push(format!("Under construction: {percent}%"));
    }
    if let Some(front) = unit.queue().first().filter(|_| with_queue) {
        let (verb, name, time) = match *front {
            Production::Unit(u) => (
                "Training",
                sim.data().unit_type(u).name.clone(),
                sim.data()
                    .unit_type(u)
                    .create_time_at(&t.name)
                    .unwrap_or(Fixed::ZERO),
            ),
            Production::Tech(tech) => (
                "Researching",
                sim.data().tech(tech).name.clone(),
                sim.data().tech(tech).research_time,
            ),
        };
        let percent = percent(unit.progress(), time);
        let mut line = format!("{verb} {} {percent}%", name.replace('_', " "));
        if unit.queue().len() > 1 {
            line += &format!(", {} more queued", unit.queue().len() - 1);
        }
        lines.push(line);
    }
    lines
}

/// The selected unit's stats and queue, or counts by type for several.
pub fn selection(sim: &Sim, selected: &BTreeSet<UnitId>) -> String {
    let units: Vec<_> = selected.iter().filter_map(|&id| sim.unit(id)).collect();
    match units.as_slice() {
        [] => String::new(),
        [unit] => {
            let t = sim.type_of(unit);
            let mut lines = vec![pretty(&t.name), format!("HP {}/{}", unit.hp, t.hp)];
            let data = sim.data();
            let class = |number| data.armor_class_by_number(number);
            if let Some(line) = t.attack.as_ref().and_then(|a| attack_line(data, a)) {
                lines.push(line);
            }
            let armour = |number| class(number).map_or(0, |c| t.armor_against(c));
            lines.push(format!("Armour {}/{}", armour(MELEE), armour(PIERCE)));
            lines.extend(detail_lines(sim, unit, true));
            lines.join("\n")
        }
        many => {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for unit in many {
                *counts.entry(sim.type_of(unit).name.as_str()).or_default() += 1;
            }
            let parts: Vec<String> = counts
                .iter()
                .map(|(name, n)| format!("{n} {}", name.replace('_', " ")))
                .collect();
            format!("{} units\n{}", many.len(), parts.join(", "))
        }
    }
}

/// One action button: what it does and how to show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionButton {
    pub kind: ActionKind,
    /// The converted name of what it builds, trains or researches.
    pub name: String,
    /// The hotkey, such as `H` or `1`.
    pub key: String,
    /// Such as `50 food`.
    pub cost: String,
    /// Whether the player has the resources.
    pub affordable: bool,
    /// Whether what it asks for is unlocked: the age and technologies it
    /// needs are researched.
    pub unlocked: bool,
}

/// Buttons in a page when there are several pages; the last slot of a page
/// is the button for the next one.
pub const PAGE_SIZE: usize = 14;

/// Where the grid has room for every button, there is no paging.
pub const GRID_SLOTS: usize = 15;

/// The place of a building among the others in the build menus: the order of
/// the button slots the Age of Kings' data file gives them in the builder's
/// panel (economic: house, mill, mining camp, lumber camp, dock, farm,
/// blacksmith, market, monastery, university, town centre, wonder; military:
/// barracks, archery range, stable, siege workshop, outpost, palisade, stone
/// wall, watch tower, gate, castle). Unlisted buildings come after.
pub fn build_rank(name: &str) -> usize {
    const ORDER: [&str; 30] = [
        "house",
        "mill",
        "mining_camp",
        "lumber_camp",
        "dock",
        "farm",
        "blacksmith",
        "market",
        "monastery",
        "university",
        "town_center",
        "wonder",
        "barracks",
        "archery_range",
        "stable",
        "siege_workshop",
        "outpost",
        "palisade_wall",
        "stone_wall",
        "fortified_wall",
        "watch_tower",
        "guard_tower",
        "keep",
        "bombard_tower",
        "krepost",
        "donjon",
        "palisade_gate",
        "gate",
        "castle",
        "feitoria",
    ];
    ORDER.iter().position(|&n| n == name).unwrap_or(ORDER.len())
}

/// The buttons of one page: all of them when they fit the grid, else
/// `PAGE_SIZE` of them and a button for the next page; `page` counts round.
pub fn page_of(buttons: &[ActionButton], page: usize) -> Vec<ActionButton> {
    if buttons.iter().any(is_goods) {
        return market_page(buttons, page);
    }
    if buttons.len() <= GRID_SLOTS {
        return buttons.to_vec();
    }
    let pages = buttons.len().div_ceil(PAGE_SIZE);
    let mut shown = buttons
        .chunks(PAGE_SIZE)
        .nth(page % pages)
        .map(<[ActionButton]>::to_vec)
        .unwrap_or_default();
    shown.push(next_page_button());
    shown
}

fn next_page_button() -> ActionButton {
    ActionButton {
        kind: ActionKind::NextPage,
        name: "next_page".into(),
        key: String::new(),
        cost: String::new(),
        affordable: true,
        unlocked: true,
    }
}

fn is_goods(b: &ActionButton) -> bool {
    matches!(b.kind, ActionKind::Goods { .. })
}

/// The Market's pages: the Age of Kings' panel first. It has no tribute there
/// (that is in its Diplomacy screen, which the game does not have yet), so
/// tribute is on the pages after it.
fn market_page(buttons: &[ActionButton], page: usize) -> Vec<ActionButton> {
    let (tribute, own): (Vec<ActionButton>, Vec<ActionButton>) = buttons
        .iter()
        .cloned()
        .partition(|b| matches!(b.kind, ActionKind::Tribute { .. }));
    if tribute.is_empty() {
        return own;
    }
    let pages = 1 + tribute.len().div_ceil(PAGE_SIZE);
    let mut shown = match (page % pages).checked_sub(1) {
        None => own,
        Some(n) => tribute
            .chunks(PAGE_SIZE)
            .nth(n)
            .map(<[ActionButton]>::to_vec)
            .unwrap_or_default(),
    };
    shown.push(next_page_button());
    shown
}

/// The labels in the Market's panel, by place: AoK's strings 20650 and 20652.
pub const MARKET_LABELS: [(usize, &str); 2] = [(5, "Sell:"), (10, "Buy:")];

/// A button's place in the Market's panel of five by three, as the Age of
/// Kings' executable lays it out: selling wood, food and stone in the second
/// row and buying them in the third, after the words; the trade cart and the
/// technologies at the data's button numbers.
fn market_place(data: &GameData, kind: ActionKind) -> Option<usize> {
    let button = match kind {
        ActionKind::Goods { buy, resource } => {
            let column = match resource {
                oar_data::ResourceKind::Wood => 1,
                oar_data::ResourceKind::Food => 2,
                oar_data::ResourceKind::Stone => 3,
                oar_data::ResourceKind::Gold => return None,
            };
            return Some(if buy { 10 } else { 5 } + column);
        }
        ActionKind::NextPage => return Some(GRID_SLOTS - 1),
        ActionKind::Train(t) => data.unit_type(t).train_button,
        ActionKind::Research(_, t) => data.tech(t).research_button,
        _ => return None,
    };
    usize::from(button)
        .checked_sub(1)
        .filter(|&place| place < GRID_SLOTS)
}

/// Where each button goes in the grid, `None` being an empty place: one after
/// the other, but for the Market's own places.
pub fn grid_places(data: &GameData, buttons: &[ActionButton]) -> Vec<Option<ActionButton>> {
    if !buttons.iter().any(is_goods) {
        return buttons.iter().cloned().map(Some).collect();
    }
    let mut places: Vec<Option<ActionButton>> = vec![None; GRID_SLOTS];
    let mut rest = Vec::new();
    for b in buttons {
        let Some(place) = market_place(data, b.kind) else {
            rest.push(b);
            continue;
        };
        let research = matches!(b.kind, ActionKind::Research(..));
        match &places[place] {
            None => places[place] = Some(b.clone()),
            // A technology and the one after it share a button, which shows
            // the one that can be researched.
            Some(there) if research && matches!(there.kind, ActionKind::Research(..)) => {
                if b.unlocked && !there.unlocked {
                    places[place] = Some(b.clone());
                }
            }
            Some(_) => rest.push(b),
        }
    }
    for b in rest {
        let free = (0..GRID_SLOTS)
            .find(|&i| places[i].is_none() && MARKET_LABELS.iter().all(|&(l, _)| l != i));
        if let Some(i) = free {
            places[i] = Some(b.clone());
        }
    }
    places
}

/// DE's layout of the command panel: each button gets DE's key, and a
/// builder's buildings are folded into its economic and military menus, which
/// are two buttons until one is opened. `buttons` are the flat buttons of
/// [`action_buttons`].
pub fn de_buttons(
    sim: &Sim,
    selected: &BTreeSet<UnitId>,
    buttons: Vec<ActionButton>,
    hotkeys: &oar_data::hotkeys::Hotkeys,
    menu: Option<BuildMenu>,
) -> Vec<ActionButton> {
    // The unit types selected, whose panels the keys come from.
    let panels: Vec<String> = selected
        .iter()
        .filter_map(|&id| sim.unit(id))
        .map(|u| sim.type_of(u).name.clone())
        .collect();
    let key_of = |target: &str| -> Option<&oar_data::hotkeys::Hotkey> {
        panels.iter().find_map(|p| hotkeys.for_target(p, target))
    };
    let label = |h: &oar_data::hotkeys::Hotkey| {
        let mut parts = Vec::new();
        if h.ctrl {
            parts.push("Ctrl");
        }
        if h.shift {
            parts.push("Shift");
        }
        if h.alt {
            parts.push("Alt");
        }
        parts.push(h.key.as_str());
        parts.join("+")
    };
    let menu_button = |kind: ActionKind, name: &str, action: &str| ActionButton {
        kind,
        name: name.to_string(),
        key: hotkeys.command(action).map(&label).unwrap_or_default(),
        cost: String::new(),
        affordable: true,
        unlocked: true,
    };
    let mut out = Vec::new();
    let mut economic = false;
    let mut military = false;
    let mut shown_builds = Vec::new();
    for mut b in buttons {
        let command = match b.kind {
            ActionKind::TownBell { .. } => Some("TOWN_BELL"),
            ActionKind::BackToWork(_) => Some("BACK_TO_WORK"),
            _ => None,
        };
        b.key = match command {
            Some(action) => hotkeys.command(action).map(&label).unwrap_or_default(),
            None => key_of(&b.name).map(&label).unwrap_or_default(),
        };
        if matches!(b.kind, ActionKind::Build(_)) {
            // A building DE gives no menu goes with the economic ones.
            let context = key_of(&b.name)
                .and_then(|h| h.context.as_deref())
                .unwrap_or("economic")
                .to_string();
            if context == "military" {
                military = true;
            } else {
                economic = true;
            }
            if menu.is_some_and(|m| m.word() == context) {
                shown_builds.push(b);
            }
        } else {
            out.push(b);
        }
    }
    match menu {
        None => {
            // Two menu buttons come first, in front of everything else.
            let mut head = Vec::new();
            if economic {
                head.push(menu_button(
                    ActionKind::OpenMenu(BuildMenu::Economic),
                    "economic",
                    "BUILD_ECONOMIC",
                ));
            }
            if military {
                head.push(menu_button(
                    ActionKind::OpenMenu(BuildMenu::Military),
                    "military",
                    "BUILD_MILITARY",
                ));
            }
            head.extend(out);
            head
        }
        Some(_) => {
            shown_builds.push(ActionButton {
                kind: ActionKind::CloseMenu,
                name: "back".into(),
                key: "Esc".into(),
                cost: String::new(),
                affordable: true,
                unlocked: true,
            });
            shown_builds
        }
    }
}

/// The buttons for what the selection can build, train and research, in that
/// order.
pub fn action_buttons(
    sim: &Sim,
    player: PlayerId,
    selected: &BTreeSet<UnitId>,
) -> Vec<ActionButton> {
    let data = sim.data();
    let stock = sim.stockpile(player);
    let affordable = |cost: &Cost| {
        cost.as_array()
            .iter()
            .zip(stock)
            .all(|(&c, have)| have >= c)
    };
    let mut buttons = Vec::new();
    // Every building the selected builders can build, in the menu's order.
    let mut builds: Vec<oar_data::UnitTypeId> = selected
        .iter()
        .filter_map(|&id| sim.unit(id))
        .flat_map(|u| sim.type_of(u).build_ids.iter().copied())
        // A building an upgrade has replaced shows what it became.
        .map(|b| sim.current_form(player, b))
        .filter(|&b| sim.is_available(player, b))
        .collect();
    builds.sort_by_key(|&b| (build_rank(&data.unit_type(b).name), b));
    builds.dedup();
    for id in builds {
        let t = data.unit_type(id);
        let key = BUILD_KEYS
            .iter()
            .find(|(_, name)| *name == t.name)
            .map_or(String::new(), |&(key, _)| key_name(key));
        buttons.push(ActionButton {
            kind: ActionKind::Build(id),
            name: t.name.clone(),
            key,
            cost: cost_text(&t.cost),
            affordable: affordable(&t.cost),
            unlocked: sim.meets_requirements(player, id),
        });
    }
    // Everything the selected buildings train that the player's civ has and
    // the researched techs enable, in the order of the data's train buttons
    // (as The Age of Kings hides what is not enabled yet, so do we).
    let mut trains: Vec<oar_data::UnitTypeId> = selected
        .iter()
        .filter_map(|&id| sim.unit(id))
        .filter(|u| u.owner == Some(player) && u.is_complete())
        .flat_map(|u| sim.type_of(u).train_ids.iter().copied())
        .filter(|&t| sim.is_available(player, t) && sim.meets_requirements(player, t))
        // A unit an upgrade has replaced shows what it became (militia:
        // the man-at-arms), which the same button trains.
        .map(|t| sim.current_form(player, t))
        .collect();
    trains.sort_by_key(|&t| (data.unit_type(t).train_button, t));
    trains.dedup();
    for id in trains {
        let t = data.unit_type(id);
        let cost = &sim.unit_type(Some(player), id).cost;
        let key = TRAIN_KEYS
            .iter()
            .find(|(_, name)| *name == t.name)
            .map_or(String::new(), |&(key, _)| key_name(key));
        buttons.push(ActionButton {
            kind: ActionKind::Train(id),
            name: t.name.clone(),
            key,
            cost: cost_text(cost),
            affordable: affordable(cost),
            unlocked: true,
        });
    }
    // A building with units inside can let them out.
    for unit in selected.iter().filter_map(|&id| sim.unit(id)) {
        if unit.owner == Some(player) && !unit.garrisoned().is_empty() {
            buttons.push(ActionButton {
                kind: ActionKind::Unload(unit.id),
                name: "unload".to_string(),
                key: String::new(),
                cost: String::new(),
                affordable: true,
                unlocked: true,
            });
        }
    }
    // A Town Center has a bell; villagers inside a Town Center, tower or
    // Castle can be sent back to their work.
    for unit in selected.iter().filter_map(|&id| sim.unit(id)) {
        if unit.owner != Some(player) || !unit.is_complete() {
            continue;
        }
        let mut command = |kind, name: &str, key: &str| {
            buttons.push(ActionButton {
                kind,
                name: name.to_string(),
                key: key.to_string(),
                cost: String::new(),
                affordable: true,
                unlocked: true,
            });
        };
        if sim.type_of(unit).name == "town_center" {
            let ring = !unit.bell_rung();
            let name = if ring { "town_bell" } else { "town_bell_back" };
            let building = unit.id;
            command(ActionKind::TownBell { building, ring }, name, "B");
        }
        if sim.can_send_back_to_work(unit.id) {
            command(ActionKind::BackToWork(unit.id), "back_to_work", "W");
        }
    }
    // Selected fighting units take a stance.
    if selected.iter().filter_map(|&id| sim.unit(id)).any(|u| {
        u.owner == Some(player)
            && sim.type_of(u).attack.is_some()
            && sim.type_of(u).footprint.is_none()
            && sim.type_of(u).gatherer.is_none()
    }) {
        for (stance, name) in ["Aggressive", "Defensive", "Stand ground", "No attack"]
            .into_iter()
            .enumerate()
        {
            buttons.push(ActionButton {
                kind: ActionKind::Stance(stance as u8),
                name: format!("{name} stance"),
                key: String::new(),
                cost: String::new(),
                affordable: true,
                unlocked: true,
            });
        }
    }
    // A selected Market buys and sells, and sends tribute.
    if selected
        .iter()
        .filter_map(|&id| sim.unit(id))
        .any(|u| u.owner == Some(player) && u.is_complete() && sim.type_of(u).market)
    {
        use oar_data::ResourceKind::{Food, Gold, Stone, Wood};
        for (buy, verb) in [(false, "Sell"), (true, "Buy")] {
            for resource in [Wood, Food, Stone] {
                let Some(gold) = sim.market_gold(player, resource, buy) else {
                    continue;
                };
                buttons.push(ActionButton {
                    kind: ActionKind::Goods { buy, resource },
                    name: format!("{verb} 100 {}", resource_word(resource)),
                    key: String::new(),
                    // The price in gold, shown on the button.
                    cost: gold.to_string(),
                    affordable: if buy {
                        stock[Gold.index()] >= gold
                    } else {
                        stock[resource.index()] >= oar_sim::LOT
                    },
                    unlocked: true,
                });
            }
        }
        for other in (0..sim.player_count())
            .map(oar_sim::PlayerId)
            .filter(|&p| p != player)
        {
            for resource in [Wood, Food, Gold, Stone] {
                buttons.push(ActionButton {
                    kind: ActionKind::Tribute {
                        to: other,
                        resource,
                    },
                    name: format!(
                        "Tribute 100 {} to player {}",
                        resource_word(resource),
                        other.0 + 1
                    ),
                    key: String::new(),
                    cost: String::new(),
                    affordable: true,
                    unlocked: true,
                });
            }
        }
    }
    // A farm that ran dry can be filled again for its price.
    for unit in selected.iter().filter_map(|&id| sim.unit(id)) {
        let t = sim.type_of(unit);
        if unit.owner == Some(player)
            && unit.is_complete()
            && unit.supply_left == Some(0)
            && t.supply.is_some()
        {
            let cost = sim.unit_type(Some(player), unit.unit_type).cost;
            buttons.push(ActionButton {
                kind: ActionKind::Reseed(unit.id),
                name: t.name.clone(),
                key: String::new(),
                cost: cost_text(&cost),
                affordable: affordable(&cost),
                unlocked: true,
            });
        }
    }
    for (n, (building, tech)) in research_options(sim, player, selected)
        .into_iter()
        .enumerate()
    {
        let t = data.tech(tech);
        let [food, wood, gold, stone] = sim.tech_price(player, tech);
        let price = Cost {
            food,
            wood,
            gold,
            stone,
        };
        buttons.push(ActionButton {
            kind: ActionKind::Research(building, tech),
            name: t.name.clone(),
            key: if n < 9 {
                (n + 1).to_string()
            } else {
                String::new()
            },
            cost: cost_text(&price),
            affordable: affordable(&price),
            unlocked: sim.requirements_met(player, tech),
        });
    }
    buttons
}

/// What the selection can build, train and research, with keys and costs.
pub fn actions(sim: &Sim, player: PlayerId, selected: &BTreeSet<UnitId>) -> String {
    let data = sim.data();
    let mut lines = Vec::new();
    let offered = |keys: &[(KeyCode, &str)], ability: fn(oar_data::UnitTypeId) -> Ability| {
        keys.iter()
            .filter_map(|&(key, name)| {
                let id = data.unit_type_id(name)?;
                let can =
                    sim.is_available(player, id) && !able_to(sim, selected, ability(id)).is_empty();
                can.then(|| {
                    format!(
                        "{} {} ({})",
                        key_name(key),
                        name.replace('_', " "),
                        cost_text(&data.unit_type(id).cost)
                    )
                })
            })
            .collect::<Vec<_>>()
    };
    let build = offered(&BUILD_KEYS, Ability::Build);
    if !build.is_empty() {
        lines.push(format!("Build: {}", build.join("   ")));
    }
    let train = offered(&TRAIN_KEYS, Ability::Train);
    if !train.is_empty() {
        lines.push(format!("Train: {}", train.join("   ")));
    }
    let research: Vec<String> = research_options(sim, player, selected)
        .iter()
        .take(9)
        .enumerate()
        .map(|(n, (_, tech))| {
            let t = data.tech(*tech);
            format!(
                "{} {} ({})",
                n + 1,
                t.name.replace('_', " "),
                cost_text(&t.cost)
            )
        })
        .collect();
    if !research.is_empty() {
        lines.push(format!("Research: {}", research.join("   ")));
    }
    let commands: Vec<String> = action_buttons(sim, player, selected)
        .iter()
        .filter(|b| {
            matches!(
                b.kind,
                ActionKind::TownBell { .. } | ActionKind::BackToWork(_)
            )
        })
        .map(|b| format!("{} {}", b.key, b.name.replace('_', " ")))
        .collect();
    if !commands.is_empty() {
        lines.push(format!("Commands: {}", commands.join("   ")));
    }
    lines.join("\n")
}

/// Placement hints, refusals, the network state, victory and defeat.
fn messages(game: &Game) -> String {
    let sim = &game.sim;
    let mut lines = Vec::new();
    if let Some(t) = game.placing {
        let ty = sim.data().unit_type(t);
        let name = ty.name.replace('_', " ");
        if ty.class == oar_sim::build::WALL_CLASS {
            let mut line =
                format!("Placing {name}: drag to lay a wall, right click or Esc to cancel");
            if let Some((from, to)) = game.placing_line {
                let n = oar_sim::build::line_tiles(from, to)
                    .into_iter()
                    .filter(|&tile| sim.can_place(t, tile))
                    .count();
                let n = u32::try_from(n).unwrap_or(0);
                let total = Cost {
                    food: ty.cost.food * n,
                    wood: ty.cost.wood * n,
                    gold: ty.cost.gold * n,
                    stone: ty.cost.stone * n,
                };
                line = format!("{name}: {n} segments, {}", cost_text(&total));
            }
            lines.push(line);
        } else {
            lines.push(format!(
                "Placing {name}: left click to build, right click or Esc to cancel"
            ));
        }
    }
    if let Some((reason, _)) = &game.feedback {
        lines.push(reason.clone());
    }
    lines.extend(game.chat.text());
    match &game.net {
        Net::Offline | Net::Playing(_) => {}
        // The lobby panel says it (`lobby.rs`).
        Net::Hosting(_) | Net::Joining(_) => {}
        Net::Ended(e) => lines.push(format!("Game over: {e}")),
    }
    let others = (0..game.setup.players)
        .map(PlayerId)
        .filter(|&p| p != game.player);
    if sim.is_defeated(game.player) {
        lines.push("Defeat".into());
    } else if others.into_iter().all(|p| sim.is_defeated(p)) {
        lines.push("Victory".into());
    }
    lines.join("\n")
}

/// A panel with a text inside, taking the mouse: DE's frame behind it, or a
/// dark colour without the skin.
fn panel(
    commands: &mut Commands,
    skin: Option<&Skin>,
    marker: impl Component,
    node: Node,
) -> Entity {
    let mut panel = commands.spawn((
        marker,
        HudNode,
        DespawnOnExit(AppState::Playing),
        RelativeCursorPosition::default(),
        node,
    ));
    match skin {
        Some(skin) => {
            // The frame fills the panel behind its text, padding included.
            panel.with_child((
                skin.panel_node(),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    top: px(0.0),
                    right: px(0.0),
                    bottom: px(0.0),
                    ..default()
                },
            ));
        }
        None => {
            panel.insert(BackgroundColor(PANEL));
        }
    }
    panel.with_child((
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(15.0),
            ..default()
        },
        TextShadow::default(),
    ));
    panel.id()
}

/// Spawns the HUD's panels.
pub fn spawn(
    mut commands: Commands,
    skin: Option<Res<Skin>>,
    game: Res<Game>,
    mut images: ResMut<Assets<Image>>,
    minimap: Query<Entity, With<crate::minimap::Minimap>>,
    launch: Res<crate::Launch>,
    windows: Query<&Window>,
) {
    let skin = skin.as_deref();
    let padding = UiRect::axes(Val::Px(12.0), Val::Px(6.0));
    let top = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(0.0),
        left: Val::Px(0.0),
        right: Val::Px(0.0),
        padding,
        ..default()
    };
    // DE's panels need the art of the player's civ style.
    let civ = &game.sim.data().civ(game.sim.civ(game.player)).name;
    let style = skin.and_then(|skin| skin.style_art(civ, &mut images).map(|art| (skin, art)));
    let aok = skin
        .zip(Some(crate::aok_hud::is_aok(&game)))
        .filter(|(_, aok)| *aok);
    let aok_done = aok.is_some_and(|(skin, _)| {
        let height = windows.iter().next().map_or(720.0, |w| w.height());
        let rows = player_rows(&game.sim, game.setup.players, game.player, &launch.name);
        crate::aok_hud::spawn(
            &mut commands,
            skin,
            civ,
            height,
            &mut images,
            minimap.single().ok(),
            &rows,
            game.player.0,
        )
    });
    if aok_done {
    } else if let Some((skin, art)) = style {
        crate::de_hud::spawn_top_bar(&mut commands, skin, &art);
        crate::de_hud::spawn_bottom_left(&mut commands, skin, &art);
        crate::de_hud::spawn_bottom_right(&mut commands, skin, &art, minimap.single().ok());
        let crest = skin.crest_art(civ, &mut images);
        let rows = player_rows(&game.sim, game.setup.players, game.player, &launch.name);
        crate::de_hud::spawn_players(
            &mut commands,
            skin,
            &rows,
            game.player.0,
            crate::de_hud::d(420.0),
            true,
        );
        crate::de_hud::spawn_top_right(&mut commands, skin, &art, crest);
        commands.insert_resource(crate::de_hud::DeStyle(art));
    } else {
        panel(&mut commands, None, TopBar, top);
        panel(
            &mut commands,
            None,
            SelectionPanel,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                bottom: Val::Px(12.0),
                width: Val::Px(280.0),
                min_height: Val::Px(140.0),
                padding,
                ..default()
            },
        );
        panel(
            &mut commands,
            None,
            ActionsPanel,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(304.0),
                right: Val::Px(304.0),
                bottom: Val::Px(12.0),
                min_height: Val::Px(140.0),
                flex_direction: FlexDirection::Column,
                padding,
                ..default()
            },
        );
    }
    commands
        .spawn((
            Messages,
            DespawnOnExit(AppState::Playing),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(48.0),
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_child((
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextLayout {
                justify: Justify::Center,
                ..default()
            },
            TextShadow::default(),
        ));
}

/// Fills the panels; empty ones are hidden.
#[allow(clippy::type_complexity)]
pub fn draw(
    game: Res<Game>,
    skin: Option<Res<Skin>>,
    mut panels: Query<(
        &mut Visibility,
        &Children,
        Has<TopBar>,
        Has<SelectionPanel>,
        Has<ActionsPanel>,
        Has<Messages>,
    )>,
    mut texts: Query<&mut Text>,
) {
    for (mut visibility, children, top, selected, offered, messages_node) in &mut panels {
        let text = if top {
            top_bar(&game.sim, game.player)
        } else if selected {
            selection(&game.sim, &game.selected)
        } else if offered {
            actions(&game.sim, game.player, &game.selected)
        } else if messages_node {
            messages(&game)
        } else {
            continue;
        };
        visibility.set_if_neq(if text.is_empty() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        // The skinned actions panel shows buttons, not text.
        if offered && skin.is_some() {
            continue;
        }
        for &child in children {
            if let Ok(mut t) = texts.get_mut(child)
                && t.0 != text
            {
                t.0 = text.clone();
            }
        }
    }
}

/// The resource as a word on a button.
fn resource_word(resource: oar_data::ResourceKind) -> &'static str {
    match resource {
        oar_data::ResourceKind::Food => "food",
        oar_data::ResourceKind::Wood => "wood",
        oar_data::ResourceKind::Gold => "gold",
        oar_data::ResourceKind::Stone => "stone",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use oar_data::{Cost, GameData};
    use oar_sim::{Command, CommandPayload, Sim, UnitId};

    use super::{
        ActionButton, GRID_SLOTS, PAGE_SIZE, action_buttons, actions, attack_line, build_rank,
        de_buttons, grid_places, next_idle_villager, page_of, player_rows, selection,
        selection_info, top_bar, top_bar_counts, top_bar_values,
    };
    use crate::input::{ActionKind, BuildMenu};
    use crate::sandbox;

    fn attack(
        data: &GameData,
        melee: i32,
        pierce: i32,
        ranged: bool,
        range: i32,
    ) -> oar_data::Attack {
        let hit = |number, amount| oar_data::Hit {
            class: String::new(),
            amount,
            class_id: data.armor_class_by_number(number).unwrap(),
        };
        let mut hits = vec![];
        if melee > 0 {
            hits.push(hit(oar_data::MELEE, melee));
        }
        if pierce > 0 {
            hits.push(hit(oar_data::PIERCE, pierce));
        }
        oar_data::Attack {
            hits,
            ranged,
            range: oar_core::Fixed::from_int(range),
            reload: oar_core::Fixed::from_int(2),
            swing: oar_core::Fixed::ZERO,
            accuracy: oar_core::Fixed::from_int(100),
            dispersion: oar_core::Fixed::ZERO,
            launch: oar_core::Fixed::ZERO,
            projectile: None,
            min_range: oar_core::Fixed::ZERO,
            smart: false,
            unpack: oar_core::Fixed::ZERO,
            blast: oar_core::Fixed::ZERO,
            blast_level: 3,
            volley: 1,
            max_volley: 0,
            secondary: None,
        }
    }

    #[test]
    fn the_attack_line_shows_the_larger_of_melee_and_pierce() {
        let data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let line = |m, p, ranged, range| attack_line(&data, &attack(&data, m, p, ranged, range));
        assert_eq!(line(4, 0, false, 0).unwrap(), "Attack 4 melee");
        assert_eq!(line(0, 6, true, 4).unwrap(), "Attack 6 pierce, range 4");
        assert_eq!(line(40, 0, true, 7).unwrap(), "Attack 40 melee, range 7");
        assert_eq!(line(5, 5, true, 3).unwrap(), "Attack 5 pierce, range 3");
        assert_eq!(line(5, 5, false, 0).unwrap(), "Attack 5 melee");
        assert_eq!(line(0, 0, false, 0), None);
    }

    fn sim() -> Sim {
        // Room for the units the tests queue.
        let ron = include_str!("../../../assets/sandbox.ron").replacen(
            "pop_space: 5, trains: [\"villager\"]",
            "pop_space: 25, trains: [\"villager\"]",
            1,
        );
        let data = Arc::new(GameData::from_ron(&ron).unwrap());
        Sim::new(data.clone(), &sandbox::setup(&data)).unwrap()
    }

    fn all(sim: &Sim, name: &str) -> BTreeSet<UnitId> {
        sim.units()
            .iter()
            .filter(|u| {
                u.owner == Some(sandbox::LOCAL_PLAYER)
                    && sim.data().unit_type(u.unit_type).name == name
            })
            .map(|u| u.id)
            .collect()
    }

    fn one(sim: &Sim, name: &str) -> BTreeSet<UnitId> {
        all(sim, name).into_iter().take(1).collect()
    }

    #[test]
    fn the_selection_info_has_the_figures_of_one_unit() {
        let sim = sim();
        let info = selection_info(&sim, &one(&sim, "town_center")).expect("a selection");
        assert_eq!(info.title, "Town center");
        assert_eq!(info.portrait.as_deref(), Some("town_center"));
        assert_eq!(info.hp, Some((2400, 2400)));
        assert_eq!(
            info.attack.is_some(),
            selection(&sim, &one(&sim, "town_center")).contains("Attack"),
            "the figures and the text agree"
        );
        assert!(info.members.is_empty());
        let militia = sim
            .units()
            .iter()
            .find(|u| sim.type_of(u).name == "militia")
            .map(|u| u.id)
            .unwrap();
        let fighter = selection_info(&sim, &[militia].into()).unwrap();
        let (amount, range) = fighter.attack.expect("militia attack");
        assert!(amount > 0 && range == 0, "a melee attack: {fighter:?}");
        assert!(fighter.armour.is_some());
        let villager = selection_info(&sim, &one(&sim, "villager")).unwrap();
        assert_eq!(villager.hp, Some((25, 25)));
        assert_eq!(villager.attack.map(|a| a.1), Some(0), "melee has no range");
        assert_eq!(selection_info(&sim, &BTreeSet::new()), None);
    }

    fn queue_up(sim: &mut Sim, command: oar_sim::CommandPayload) {
        sim.step(&[oar_sim::Command {
            tick: sim.tick(),
            player: sandbox::LOCAL_PLAYER,
            payload: command,
        }])
        .unwrap();
    }

    #[test]
    fn a_queue_is_a_list_of_icons_with_only_the_front_in_progress() {
        use oar_sim::CommandPayload;
        let mut sim = sim();
        let building = *one(&sim, "town_center").iter().next().unwrap();
        let villager = sim.data().unit_type_id("villager").unwrap();
        let loom = sim.data().tech_id("loom").unwrap();
        queue_up(
            &mut sim,
            CommandPayload::Train {
                building,
                unit_type: villager,
            },
        );
        queue_up(
            &mut sim,
            CommandPayload::Train {
                building,
                unit_type: villager,
            },
        );
        queue_up(
            &mut sim,
            CommandPayload::Research {
                building,
                tech: loom,
            },
        );
        let info = selection_info(&sim, &one(&sim, "town_center")).unwrap();
        let names: Vec<(&str, bool)> = info
            .queue
            .iter()
            .map(|q| (q.name.as_str(), q.tech))
            .collect();
        assert_eq!(
            names,
            [("villager", false), ("villager", false), ("loom", true)]
        );
        assert!(
            info.queue[0].percent.is_some(),
            "the front one is in progress"
        );
        assert!(info.queue[1..].iter().all(|q| q.percent.is_none()));
        assert!(
            !info
                .details
                .iter()
                .any(|l| l.starts_with("Training") || l.starts_with("Researching")),
            "the queue is no longer text: {:?}",
            info.details
        );
        let text = selection(&sim, &one(&sim, "town_center"));
        assert!(
            text.contains("Training"),
            "the plain text still says it: {text:?}"
        );
    }

    #[test]
    fn a_tree_or_an_enemy_can_be_described_too() {
        let sim = sim();
        let tree = sim
            .units()
            .iter()
            .find(|u| sim.type_of(u).name == "tree")
            .map(|u| u.id)
            .unwrap();
        let info = selection_info(&sim, &[tree].into()).unwrap();
        assert_eq!(info.title, "Tree");
        assert_eq!(info.owner, None, "nobody's");
        assert_eq!(
            (info.hp, info.armour, info.attack),
            (None, None, None),
            "a tree has no figures"
        );
        assert!(
            info.details.iter().any(|l| l.starts_with("Wood left")),
            "{:?}",
            info.details
        );
        let enemy = sim
            .units()
            .iter()
            .find(|u| sim.type_of(u).name == "militia")
            .map(|u| u.id)
            .unwrap();
        let info = selection_info(&sim, &[enemy].into()).unwrap();
        assert_eq!(info.owner, Some(1), "the other player");
        assert!(info.hp.is_some() && info.attack.is_some());
    }

    #[test]
    fn the_selection_info_counts_a_group_by_type() {
        let sim = sim();
        let mut group = one(&sim, "villager");
        group.extend(one(&sim, "town_center"));
        let info = selection_info(&sim, &group).unwrap();
        assert_eq!(info.title, "2 units");
        assert_eq!(info.portrait, None);
        assert_eq!(
            info.members,
            vec![("town_center".to_string(), 1), ("villager".to_string(), 1)]
        );
    }

    #[test]
    fn idle_villagers_are_visited_one_after_the_other_and_round() {
        let sim = sim();
        let me = sandbox::LOCAL_PLAYER;
        let idle = top_bar_counts(&sim, me).idle_villagers;
        assert!(idle >= 2, "the sandbox starts with several idle villagers");
        let first = next_idle_villager(&sim, me, None).expect("an idle villager");
        let mut seen = vec![first];
        let mut at = first;
        for _ in 1..idle {
            at = next_idle_villager(&sim, me, Some(at)).unwrap();
            seen.push(at);
        }
        let mut distinct = seen.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), idle as usize, "each once: {seen:?}");
        assert_eq!(
            next_idle_villager(&sim, me, Some(at)),
            Some(first),
            "and round"
        );
        for id in &seen {
            let u = sim.unit(*id).unwrap();
            assert_eq!(u.owner, Some(me));
            assert!(sim.type_of(u).gatherer.is_some());
        }
    }

    #[test]
    fn the_list_of_players_names_each_with_their_civ() {
        let sim = sim();
        let rows = player_rows(&sim, 2, sandbox::LOCAL_PLAYER, "ana");
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].number, rows[0].name.as_str()), (1, "ana"));
        assert_eq!((rows[1].number, rows[1].name.as_str()), (2, "Player 2"));
        assert_eq!(rows[0].civ, "Britons");
        assert!(!rows[0].defeated && !rows[1].defeated);
        assert!(player_rows(&sim, 0, sandbox::LOCAL_PLAYER, "ana").is_empty());
    }

    #[test]
    fn nobody_idle_means_nothing_to_visit() {
        let sim = sim();
        // The other player has no villagers in the sandbox.
        assert_eq!(next_idle_villager(&sim, oar_sim::PlayerId(1), None), None);
    }

    #[test]
    fn the_top_bar_counts_gatherers_by_resource_and_idle_villagers() {
        use oar_sim::{Command, CommandPayload};
        let mut sim = sim();
        let me = sandbox::LOCAL_PLAYER;
        let start = top_bar_counts(&sim, me);
        assert_eq!(start.gatherers, [0; 4]);
        assert!(start.idle_villagers > 0, "villagers start idle");
        let tree = sim
            .units()
            .iter()
            .find(|u| sim.data().unit_type(u.unit_type).name == "tree")
            .unwrap()
            .id;
        let villager = *one(&sim, "villager").iter().next().unwrap();
        sim.step(&[Command {
            tick: sim.tick(),
            player: me,
            payload: CommandPayload::Gather {
                units: vec![villager],
                target: tree,
            },
        }])
        .unwrap();
        let now = top_bar_counts(&sim, me);
        assert_eq!(now.gatherers, [1, 0, 0, 0], "wood comes first in the bar");
        assert_eq!(now.idle_villagers, start.idle_villagers - 1);
    }

    #[test]
    fn the_top_bar_values_are_what_each_icon_shows() {
        let v = top_bar_values(&sim(), sandbox::LOCAL_PLAYER);
        assert_eq!(
            v.stockpile,
            ["1000", "1000", "1000", "1000"].map(String::from)
        );
        assert_eq!(v.population, "5/25");
        assert_eq!(v.civ_age, "Britons, Dark Age");
    }

    #[test]
    fn the_top_bar_text_is_made_of_its_values() {
        let sim = sim();
        let v = top_bar_values(&sim, sandbox::LOCAL_PLAYER);
        let text = top_bar(&sim, sandbox::LOCAL_PLAYER);
        assert!(text.contains(&format!("Food {}", v.stockpile[0])));
        assert!(text.contains(&format!("Pop {}", v.population)));
        assert!(text.ends_with(&v.civ_age));
    }

    #[test]
    fn the_top_bar_shows_the_economy() {
        let bar = top_bar(&sim(), sandbox::LOCAL_PLAYER);
        for part in [
            "Food 1000",
            "Wood 1000",
            "Gold 1000",
            "Stone 1000",
            "Pop 5/25",
            "Britons",
            "Dark Age",
        ] {
            assert!(bar.contains(part), "{part:?} in {bar:?}");
        }
    }

    #[test]
    fn a_single_unit_shows_its_stats() {
        let sim = sim();
        let text = selection(&sim, &one(&sim, "villager"));
        for part in ["Villager", "HP 25/25", "Attack 3 melee", "Armour 0/0"] {
            assert!(text.contains(part), "{part:?} in {text:?}");
        }
        assert_eq!(selection(&sim, &BTreeSet::new()), "");
    }

    #[test]
    fn buildings_show_their_queue() {
        let mut sim = sim();
        let centre = one(&sim, "town_center");
        let building = *centre.first().unwrap();
        let villager = sim.data().unit_type_id("villager").unwrap();
        let train = |tick| Command {
            tick,
            player: sandbox::LOCAL_PLAYER,
            payload: CommandPayload::Train {
                building,
                unit_type: villager,
            },
        };
        sim.step(&[train(0), train(0)]).unwrap();
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
        let text = selection(&sim, &centre);
        assert!(text.contains("Town center"), "{text:?}");
        assert!(text.contains("Training villager 20%"), "{text:?}");
        assert!(text.contains("1 more queued"), "{text:?}");
    }

    #[test]
    fn several_units_are_counted_by_type() {
        let sim = sim();
        let mut group = all(&sim, "villager");
        group.extend(one(&sim, "scout"));
        let text = selection(&sim, &group);
        assert!(
            text.contains("4 villager") && text.contains("1 scout"),
            "{text:?}"
        );
    }

    fn named(name: &str) -> ActionButton {
        ActionButton {
            kind: ActionKind::Train(oar_data::UnitTypeId(0)),
            name: name.into(),
            key: String::new(),
            cost: String::new(),
            affordable: true,
            unlocked: true,
        }
    }

    #[test]
    fn buildings_come_economy_first_then_military_then_defence() {
        let rank = |n: &str| build_rank(n);
        assert!(rank("house") < rank("mill") && rank("mill") < rank("farm"));
        assert!(rank("farm") < rank("barracks"), "economy before military");
        assert!(
            rank("stable") < rank("watch_tower"),
            "military before defence"
        );
        assert!(rank("wonder") < rank("settlement"), "unlisted ones last");
        assert_eq!(rank("settlement"), rank("shipyard2"));
    }

    #[test]
    fn many_buttons_are_paged_with_a_button_for_the_next_page() {
        let all: Vec<ActionButton> = (0..20).map(|n| named(&format!("b{n}"))).collect();
        let first = page_of(&all, 0);
        assert_eq!(first.len(), PAGE_SIZE + 1);
        assert_eq!(first[0].name, "b0");
        assert_eq!(first[PAGE_SIZE - 1].name, "b13");
        assert_eq!(first[PAGE_SIZE].kind, ActionKind::NextPage);
        let second = page_of(&all, 1);
        assert_eq!(second.len(), 6 + 1, "six left and the page button");
        assert_eq!(second[0].name, "b14");
        assert_eq!(page_of(&all, 2), first, "it wraps round to the first page");
        assert_eq!(page_of(&all, 5), second);
    }

    #[test]
    fn buttons_that_fit_the_grid_are_not_paged() {
        let few: Vec<ActionButton> = (0..GRID_SLOTS).map(|n| named(&format!("b{n}"))).collect();
        assert_eq!(page_of(&few, 0), few);
        assert_eq!(page_of(&few, 7), few, "no page to turn to");
        assert!(page_of(&[], 3).is_empty());
    }

    /// The sandbox with a bush of the local player that has no food left,
    /// priced 60 wood, standing in for an emptied farm: its unit's id.
    fn sim_with_an_emptied_farm() -> (Sim, UnitId) {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let bush = data.unit_type_id("berry_bush").unwrap();
        let t = &mut data.unit_types[usize::from(bush.0)];
        t.supply.as_mut().unwrap().amount = 0;
        t.cost = Cost {
            food: 0,
            wood: 60,
            gold: 0,
            stone: 0,
        };
        let data = Arc::new(data);
        let mut setup = sandbox::setup(&data);
        let first_new = setup.units.len();
        setup.units.push(oar_sim::StartUnit {
            owner: Some(sandbox::LOCAL_PLAYER),
            unit_type: bush,
            pos: oar_core::Tile::new(12, 12).center(),
        });
        let sim = Sim::new(data, &setup).unwrap();
        let farm = sim.units()[first_new].id;
        (sim, farm)
    }

    fn de_keys() -> oar_data::hotkeys::Hotkeys {
        use oar_data::hotkeys::{Hotkey, Hotkeys};
        let key = |action: &str, key: &str, context: Option<&str>, target: &str| Hotkey {
            action: action.into(),
            key: key.into(),
            context: context.map(String::from),
            targets: vec![target.into()],
            ..Hotkey::default()
        };
        Hotkeys {
            shared: Vec::new(),
            groups: [
                (
                    "villager".to_string(),
                    vec![
                        key("B_HOUSE", "Q", Some("economic"), "house"),
                        key("B_TC", "Z", Some("economic"), "town_center"),
                        key("B_SMITH", "S", Some("economic"), "blacksmith"),
                        key("B_BARRACKS", "Q", Some("military"), "barracks"),
                        key("B_RANGE", "W", Some("military"), "archery_range"),
                    ],
                ),
                (
                    "town_center".to_string(),
                    vec![
                        key("TC_VILLAGER", "Q", None, "villager"),
                        key("TC_LOOM", "A", None, "loom"),
                    ],
                ),
            ]
            .into(),
            commands: vec![
                key("BUILD_ECONOMIC", "Q", None, ""),
                key("BUILD_MILITARY", "W", None, ""),
            ],
        }
    }

    fn de_view(name: &str, menu: Option<BuildMenu>) -> Vec<(String, String)> {
        let sim = sim();
        let selected = one(&sim, name);
        let flat = action_buttons(&sim, sandbox::LOCAL_PLAYER, &selected);
        de_buttons(&sim, &selected, flat, &de_keys(), menu)
            .into_iter()
            .map(|b| (b.name, b.key))
            .collect()
    }

    #[test]
    fn a_builder_first_shows_its_two_menus_not_its_buildings() {
        let view = de_view("villager", None);
        assert_eq!(
            view,
            [
                ("economic".to_string(), "Q".to_string()),
                ("military".to_string(), "W".to_string())
            ]
        );
    }

    #[test]
    fn an_open_menu_shows_its_buildings_with_de_s_keys_and_a_way_back() {
        let view = de_view("villager", Some(BuildMenu::Economic));
        let names: Vec<&str> = view.iter().map(|(n, _)| n.as_str()).collect();
        for want in ["house", "town_center", "blacksmith"] {
            assert!(names.contains(&want), "{want} in {names:?}");
        }
        assert!(!names.contains(&"barracks"), "that is military: {names:?}");
        let key = |n: &str| view.iter().find(|(name, _)| name == n).unwrap().1.clone();
        assert_eq!(
            (key("house"), key("town_center"), key("blacksmith")),
            ("Q".into(), "Z".into(), "S".into())
        );
        assert_eq!(view.last().unwrap().0, "back", "the way out comes last");
        let military = de_view("villager", Some(BuildMenu::Military));
        let key = |n: &str| {
            military
                .iter()
                .find(|(name, _)| name == n)
                .unwrap()
                .1
                .clone()
        };
        assert_eq!(
            (key("barracks"), key("archery_range")),
            ("Q".to_string(), "W".to_string())
        );
        assert!(!military.iter().any(|(n, _)| n == "house"));
    }

    #[test]
    fn a_building_s_buttons_take_the_keys_of_its_own_panel() {
        let view = de_view("town_center", None);
        let key = |n: &str| {
            view.iter()
                .find(|(name, _)| name == n)
                .map(|(_, k)| k.clone())
        };
        assert_eq!(key("villager"), Some("Q".to_string()));
        assert_eq!(key("loom"), Some("A".to_string()));
        assert!(
            !view.iter().any(|(n, _)| n == "economic"),
            "no menus for a town centre"
        );
    }

    #[test]
    fn a_building_without_a_hotkey_still_has_a_button_without_a_key() {
        let sim = sim();
        let selected = one(&sim, "town_center");
        let flat = action_buttons(&sim, sandbox::LOCAL_PLAYER, &selected);
        let none = oar_data::hotkeys::Hotkeys::default();
        let view = de_buttons(&sim, &selected, flat.clone(), &none, None);
        assert_eq!(view.len(), flat.len(), "nothing is lost");
        assert!(view.iter().all(|b| b.key.is_empty()));
    }

    #[test]
    fn a_building_with_a_hotkey_but_no_menu_is_offered_in_the_economic_menu() {
        use oar_data::hotkeys::Hotkeys;
        let mut keys: Hotkeys = de_keys();
        keys.groups
            .get_mut("villager")
            .unwrap()
            .retain(|h| h.action != "B_SMITH");
        let sim = sim();
        let selected = one(&sim, "villager");
        let flat = action_buttons(&sim, sandbox::LOCAL_PLAYER, &selected);
        let view = de_buttons(&sim, &selected, flat, &keys, Some(BuildMenu::Economic));
        let smith = view
            .iter()
            .find(|b| b.name == "blacksmith")
            .expect("still offered");
        assert!(smith.key.is_empty());
    }

    #[test]
    fn a_building_with_units_inside_offers_unload_and_shows_how_full_it_is() {
        use oar_sim::{Command, CommandPayload};
        let text = include_str!("../../../assets/sandbox.ron").replace(
            "cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8,",
            "cost: (wood: 275, stone: 100), create_time: 150, pop_space: 5, trains: [\"villager\"], line_of_sight: 8, garrison: (capacity: 5, accepts: [\"villager\"]),",
        );
        let data = Arc::new(GameData::from_ron(&text).unwrap());
        let mut sim = Sim::new(data.clone(), &sandbox::setup(&data)).unwrap();
        let me = sandbox::LOCAL_PLAYER;
        let centre = *one(&sim, "town_center").iter().next().unwrap();
        let villager = *one(&sim, "villager").iter().next().unwrap();
        let centre_set: BTreeSet<UnitId> = [centre].into();
        assert!(
            !action_buttons(&sim, me, &centre_set)
                .iter()
                .any(|b| matches!(b.kind, ActionKind::Unload(_))),
            "nothing inside, nothing to unload"
        );
        assert!(selection(&sim, &centre_set).contains("Garrison: 0/5"));
        sim.step(&[Command {
            tick: sim.tick(),
            player: me,
            payload: CommandPayload::Garrison {
                units: vec![villager],
                building: centre,
            },
        }])
        .unwrap();
        for _ in 0..600 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.unit(villager).is_none(), "the villager went inside");
        let buttons = action_buttons(&sim, me, &centre_set);
        assert!(buttons.iter().any(|b| b.kind == ActionKind::Unload(centre)));
        // The bell is there whatever is inside; a villager can be sent back.
        let ring = ActionKind::TownBell {
            building: centre,
            ring: true,
        };
        for (kind, key) in [(ring, "B"), (ActionKind::BackToWork(centre), "W")] {
            assert!(buttons.iter().any(|b| b.kind == kind && b.key == key));
        }
        assert!(selection(&sim, &centre_set).contains("Garrison: 1/5"));
    }

    #[test]
    fn an_emptied_farm_offers_a_button_to_reseed_it() {
        let (sim, farm) = sim_with_an_emptied_farm();
        let buttons = action_buttons(&sim, sandbox::LOCAL_PLAYER, &[farm].into());
        let reseed = buttons
            .iter()
            .find(|b| b.kind == ActionKind::Reseed(farm))
            .expect("a reseed button");
        assert_eq!(reseed.name, "berry_bush");
        assert_eq!(reseed.cost, "60 wood");
        assert!(reseed.affordable, "the player has the wood");
        // A farm with food left offers nothing.
        let full = sim.units().iter().find(|u| {
            u.supply_left.is_some_and(|n| n > 0) && u.owner == Some(sandbox::LOCAL_PLAYER)
        });
        assert!(
            full.is_none()
                || !action_buttons(&sim, sandbox::LOCAL_PLAYER, &[full.unwrap().id].into())
                    .iter()
                    .any(|b| matches!(b.kind, ActionKind::Reseed(_)))
        );
    }

    #[test]
    fn a_builder_is_offered_every_building_its_type_builds() {
        let sim = sim();
        let me = sandbox::LOCAL_PLAYER;
        let villager = *one(&sim, "villager").iter().next().unwrap();
        let t = sim.type_of(sim.unit(villager).unwrap());
        let mut expected: Vec<&str> = t
            .build_ids
            .iter()
            .filter(|&&b| sim.is_available(me, b))
            .map(|&b| sim.data().unit_type(b).name.as_str())
            .collect();
        expected.sort_by_key(|n| build_rank(n));
        let buttons = action_buttons(&sim, me, &one(&sim, "villager"));
        let built: Vec<&str> = buttons
            .iter()
            .filter(|b| matches!(b.kind, ActionKind::Build(_)))
            .map(|b| b.name.as_str())
            .collect();
        assert_eq!(built, expected);
        let house = buttons.iter().find(|b| b.name == "house").unwrap();
        assert_eq!(house.key, "H", "buildings with a hotkey show it");
        assert!(
            buttons
                .iter()
                .filter(|b| matches!(b.kind, ActionKind::Build(_)))
                .any(|b| b.key.is_empty())
                || built.len() <= 5,
            "the others have no key"
        );
    }

    #[test]
    fn buttons_offer_what_the_selection_can_do_in_order() {
        let sim = sim();
        let buttons = action_buttons(&sim, sandbox::LOCAL_PLAYER, &one(&sim, "town_center"));
        let train = buttons
            .iter()
            .find(|b| b.name == "villager")
            .expect("train villager");
        assert!(matches!(train.kind, ActionKind::Train(_)));
        assert_eq!((train.key.as_str(), train.cost.as_str()), ("V", "50 food"));
        assert!(train.affordable);
        let first_research = buttons
            .iter()
            .position(|b| matches!(b.kind, ActionKind::Research(..)))
            .expect("research offered");
        let last_train = buttons
            .iter()
            .rposition(|b| matches!(b.kind, ActionKind::Train(_)))
            .unwrap();
        assert!(last_train < first_research, "train before research");
        let research = &buttons[first_research];
        assert_eq!(research.key, "1", "research keys count from 1");
        assert!(
            action_buttons(&sim, sandbox::LOCAL_PLAYER, &BTreeSet::new()).is_empty(),
            "nothing selected, nothing offered"
        );
    }

    #[test]
    fn a_building_offers_what_it_trains_once_the_age_enables_it() {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        let mut setup = sandbox::setup(&data);
        setup.units.push(oar_sim::StartUnit {
            owner: Some(sandbox::LOCAL_PLAYER),
            unit_type: data.unit_type_id("barracks").unwrap(),
            pos: oar_core::Tile::new(20, 20).center(),
        });
        let sim = Sim::new(data, &setup).unwrap();
        let buttons = action_buttons(&sim, sandbox::LOCAL_PLAYER, &one(&sim, "barracks"));
        let names: Vec<&str> = buttons
            .iter()
            .filter(|b| matches!(b.kind, ActionKind::Train(_)))
            .map(|b| b.name.as_str())
            .collect();
        // The Spearman waits for the Feudal Age; the Archer (not a keyed
        // unit of this building) shows where it is trained.
        assert_eq!(names, ["militia"]);
    }

    #[test]
    fn a_button_is_not_affordable_without_the_resources() {
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
        let mut setup = sandbox::setup(&data);
        setup.resources = [0; 4];
        let sim = Sim::new(data, &setup).unwrap();
        let buttons = action_buttons(&sim, sandbox::LOCAL_PLAYER, &one(&sim, "town_center"));
        let train = buttons.iter().find(|b| b.name == "villager").unwrap();
        assert!(!train.affordable);
    }

    #[test]
    fn the_actions_text_is_made_of_the_buttons() {
        let sim = sim();
        let selected = one(&sim, "town_center");
        let text = actions(&sim, sandbox::LOCAL_PLAYER, &selected);
        for b in action_buttons(&sim, sandbox::LOCAL_PLAYER, &selected) {
            assert!(
                text.contains(&format!("{} {}", b.key, b.name.replace('_', " "))),
                "{b:?} in {text:?}"
            );
        }
    }

    #[test]
    fn actions_list_what_the_selection_can_do() {
        let sim = sim();
        let builders = actions(&sim, sandbox::LOCAL_PLAYER, &one(&sim, "villager"));
        assert!(builders.contains("H house (25 wood)"), "{builders:?}");
        assert!(builders.contains("K blacksmith"), "{builders:?}");
        let centre = actions(&sim, sandbox::LOCAL_PLAYER, &one(&sim, "town_center"));
        assert!(centre.contains("V villager (50 food)"), "{centre:?}");
        assert!(centre.contains("1 loom (50 gold)"), "{centre:?}");
        assert_eq!(actions(&sim, sandbox::LOCAL_PLAYER, &BTreeSet::new()), "");
    }

    #[test]
    fn the_market_sells_in_its_second_row_and_buys_in_its_third() {
        use oar_data::ResourceKind::{Food, Stone, Wood};
        let button = |kind| ActionButton {
            kind,
            name: String::new(),
            key: String::new(),
            cost: String::new(),
            affordable: true,
            unlocked: true,
        };
        let mut all = Vec::new();
        for buy in [false, true] {
            for resource in [Wood, Food, Stone] {
                all.push(button(ActionKind::Goods { buy, resource }));
            }
        }
        all.push(button(ActionKind::Tribute {
            to: oar_sim::PlayerId(1),
            resource: Wood,
        }));
        let data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        let kinds = |page| -> Vec<(usize, ActionKind)> {
            grid_places(&data, &page_of(&all, page))
                .into_iter()
                .enumerate()
                .filter_map(|(i, b)| Some((i, b?.kind)))
                .collect()
        };
        let places: Vec<usize> = kinds(0).iter().map(|&(i, _)| i).collect();
        assert_eq!(places, [6, 7, 8, 11, 12, 13, 14]);
        assert_eq!(
            kinds(0)[1].1,
            ActionKind::Goods {
                buy: false,
                resource: Food
            }
        );
        assert!(matches!(kinds(1)[0], (0, ActionKind::Tribute { .. })));
    }
}
