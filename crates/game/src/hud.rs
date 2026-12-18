//! The HUD: a top bar, a panel for the selection, one for what it can do,
//! and messages; their text comes from the pure functions here.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use oar_core::Fixed;
use oar_data::{Attack, Cost, GameData, MELEE, PIERCE};
use oar_sim::{PlayerId, Production, Sim, UnitId};

use crate::input::{
    Ability, ActionKind, BUILD_KEYS, TRAIN_KEYS, able_to, key_name, research_options,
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
fn pretty(name: &str) -> String {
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
        format!(", range {}", whole(a.range))
    } else {
        String::new()
    };
    Some(format!("Attack {amount} {kind}{range}"))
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
            if let Some(front) = unit.queue().first() {
                let (verb, name, time) = match *front {
                    Production::Unit(u) => (
                        "Training",
                        sim.data().unit_type(u).name.clone(),
                        sim.data().unit_type(u).create_time.unwrap_or(Fixed::ZERO),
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
    let types = [
        (
            &BUILD_KEYS[..],
            Ability::Build as fn(_) -> _,
            ActionKind::Build as fn(_) -> _,
        ),
        (&TRAIN_KEYS[..], Ability::Train, ActionKind::Train),
    ];
    for (keys, ability, kind) in types {
        for &(key, name) in keys {
            let Some(id) = data.unit_type_id(name) else {
                continue;
            };
            if !sim.is_available(player, id) || able_to(sim, selected, ability(id)).is_empty() {
                continue;
            }
            let cost = &data.unit_type(id).cost;
            buttons.push(ActionButton {
                kind: kind(id),
                name: name.to_string(),
                key: key_name(key),
                cost: cost_text(cost),
                affordable: affordable(cost),
            });
        }
    }
    for (n, (building, tech)) in research_options(sim, player, selected)
        .into_iter()
        .take(9)
        .enumerate()
    {
        let t = data.tech(tech);
        buttons.push(ActionButton {
            kind: ActionKind::Research(building, tech),
            name: t.name.clone(),
            key: (n + 1).to_string(),
            cost: cost_text(&t.cost),
            affordable: affordable(&t.cost),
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
    lines.join("\n")
}

/// Placement hints, refusals, the network state, victory and defeat.
fn messages(game: &Game) -> String {
    let sim = &game.sim;
    let mut lines = Vec::new();
    if let Some(t) = game.placing {
        lines.push(format!(
            "Placing {}: left click to build, right click or Esc to cancel",
            sim.data().unit_type(t).name.replace('_', " ")
        ));
    }
    if let Some((reason, _)) = &game.feedback {
        lines.push(reason.clone());
    }
    match &game.net {
        Net::Offline | Net::Playing(_) => {}
        Net::Hosting(lobby) => {
            let port = lobby.local_addr().map_or(0, |a| a.port());
            lines.push(format!(
                "Hosting on UDP port {port}: {} of {} players ({})",
                lobby.names().len(),
                game.setup.players,
                lobby.names().join(", ")
            ));
        }
        Net::Joining(lobby) => lines.push(match lobby.player() {
            Some(p) => format!(
                "Joined as player {}, waiting for the host to start",
                p.0 + 1
            ),
            None => "Connecting to the host".into(),
        }),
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

/// A value shown in the skinned top bar.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopBarValue {
    /// Food, wood, gold or stone, by index.
    Stock(usize),
    Population,
    CivAge,
}

/// The top bar in DE's look: the stone strip, each resource's icon before its
/// number.
fn skinned_top_bar(commands: &mut Commands, skin: &Skin, node: Node) {
    let text = |value| {
        (
            value,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextShadow::default(),
        )
    };
    commands
        .spawn((
            TopBar,
            HudNode,
            DespawnOnExit(AppState::Playing),
            RelativeCursorPosition::default(),
            ImageNode::new(skin.top_bar.clone()).with_mode(NodeImageMode::Tiled {
                tile_x: true,
                tile_y: false,
                stretch_value: 1.0,
            }),
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(26.0),
                height: px(40.0),
                // No padding: the image would not fill it. Spacers instead.
                padding: UiRect::ZERO,
                ..node
            },
        ))
        .with_children(|bar| {
            bar.spawn(Node {
                width: px(0.0),
                ..default()
            });
            for (i, icon) in skin.resources.iter().enumerate() {
                bar.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(6.0),
                    ..default()
                })
                .with_children(|item| {
                    item.spawn((
                        ImageNode::new(icon.clone()),
                        Node {
                            width: px(28.0),
                            height: px(28.0),
                            ..default()
                        },
                    ));
                    item.spawn(text(TopBarValue::Stock(i)));
                });
            }
            bar.spawn(text(TopBarValue::Population));
            bar.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            bar.spawn(text(TopBarValue::CivAge));
            bar.spawn(Node {
                width: px(0.0),
                ..default()
            });
        });
}

/// Fills in the numbers of the skinned top bar.
pub fn draw_top_bar(game: Res<Game>, mut values: Query<(&TopBarValue, &mut Text)>) {
    if values.is_empty() {
        return;
    }
    let v = top_bar_values(&game.sim, game.player);
    for (value, mut text) in &mut values {
        let new = match value {
            TopBarValue::Stock(i) => &v.stockpile[*i],
            TopBarValue::Population => &v.population,
            TopBarValue::CivAge => &v.civ_age,
        };
        if &text.0 != new {
            text.0.clone_from(new);
        }
    }
}

/// Spawns the HUD's panels.
pub fn spawn(mut commands: Commands, skin: Option<Res<Skin>>) {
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
    match skin {
        Some(skin) => skinned_top_bar(&mut commands, skin, top),
        None => {
            panel(&mut commands, None, TopBar, top);
        }
    }
    panel(
        &mut commands,
        skin,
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
    let actions_panel = panel(
        &mut commands,
        skin,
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
    if skin.is_some() {
        // DE's icon buttons take the text's place, with a line naming the
        // hovered one.
        commands.entity(actions_panel).with_children(|panel| {
            panel.spawn((
                crate::action_ui::ActionGrid,
                Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(6.0),
                    row_gap: px(6.0),
                    ..default()
                },
            ));
            panel.spawn((
                crate::action_ui::ActionHint,
                Text::new(""),
                TextFont::from_font_size(14.0),
                TextShadow::default(),
            ));
        });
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use oar_data::GameData;
    use oar_sim::{Command, CommandPayload, Sim, UnitId};

    use super::{action_buttons, actions, attack_line, selection, top_bar, top_bar_values};
    use crate::input::ActionKind;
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
        let data =
            Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap());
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
    fn the_top_bar_values_are_what_each_icon_shows() {
        let v = top_bar_values(&sim(), sandbox::LOCAL_PLAYER);
        assert_eq!(
            v.stockpile,
            ["1000", "1000", "1000", "1000"].map(String::from)
        );
        assert_eq!(v.population, "5/5");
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
            "Pop 5/5",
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
}
