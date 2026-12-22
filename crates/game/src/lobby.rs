//! The lobby of a network game: who has joined, each player's civilisation,
//! and the host's button to start. It shows over the game while the game
//! waits for its players (`Net::Hosting` and `Net::Joining`).

use bevy::prelude::*;
use oar_data::CivId;
use oar_sim::Sim;

use crate::content::Content;
use crate::menu::{Action, button, label, title};
use crate::net::Net;
use crate::skin::Skin;
use crate::{AppState, Game, HudNode};

/// What the lobby panel shows; the panel is built again when it changes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Summary {
    /// Each place: the player's name or none, and their civilisation's name.
    pub rows: Vec<(Option<String>, String)>,
    /// Which place is the local player's, once known.
    pub me: Option<usize>,
    pub host: bool,
    /// A saved game: its civilisations are fixed.
    pub saved: bool,
    pub port: Option<u16>,
    /// The map the host chose; empty when there is no choice.
    pub map: String,
    /// What the host can change here.
    pub can_players: bool,
    pub can_map: bool,
    /// Why the host could not start yet.
    pub notice: String,
}

impl Summary {
    pub fn full(&self) -> bool {
        !self.rows.is_empty() && self.rows.iter().all(|(name, _)| name.is_some())
    }

    fn joined(&self) -> usize {
        self.rows.iter().filter(|(n, _)| n.is_some()).count()
    }
}

/// A civilisation's name as a player reads it: `british` is `British`.
pub fn civ_title(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The lobby as the local player sees it; `None` outside a lobby.
pub fn summary(game: &Game, content: &Content) -> Option<Summary> {
    let data = &game.data;
    let civ = |id: CivId| {
        data.civs
            .get(usize::from(id.0))
            .map_or_else(String::new, |c| civ_title(&c.name))
    };
    let rows = |names: &[String], civs: &[CivId], slots: usize| -> Vec<(Option<String>, String)> {
        (0..slots)
            .map(|i| {
                (
                    names.get(i).cloned(),
                    civs.get(i).copied().map(civ).unwrap_or_default(),
                )
            })
            .collect()
    };
    match &game.net {
        Net::Hosting(lobby) => Some(Summary {
            rows: rows(lobby.names(), lobby.civs(), usize::from(lobby.slots())),
            me: Some(0),
            host: true,
            saved: lobby.is_saved(),
            port: lobby.local_addr().ok().map(|a| a.port()),
            map: lobby.map().to_string(),
            can_players: !lobby.is_saved() && content.max_players() > 2,
            can_map: !lobby.is_saved() && content.maps().len() > 1,
            notice: String::new(),
        }),
        Net::Joining(lobby) => Some(Summary {
            rows: rows(lobby.names(), lobby.civs(), lobby.slots()),
            me: lobby.player().map(|p| usize::from(p.0)),
            host: false,
            saved: lobby.tick() > 0,
            port: None,
            map: lobby.map().to_string(),
            can_players: false,
            can_map: false,
            notice: String::new(),
        }),
        _ => None,
    }
}

/// Shows the lobby panel while the game waits for its players, and keeps it
/// up to date.
pub fn show(
    mut commands: Commands,
    game: Res<Game>,
    content: Res<Content>,
    skin: Option<Res<Skin>>,
    notice: Res<Notice>,
    shown: Query<(Entity, &Panel)>,
) {
    let now = summary(&game, &content).map(|mut s| {
        s.notice.clone_from(&notice.0);
        s
    });
    match (now, shown.single()) {
        (Some(s), Ok((_, Panel(before)))) if *before == s => {}
        (Some(s), found) => {
            if let Ok((entity, _)) = found {
                commands.entity(entity).despawn();
            }
            spawn(&mut commands, &s, skin.as_deref());
        }
        (None, Ok((entity, _))) => commands.entity(entity).despawn(),
        (None, Err(_)) => {}
    }
}

/// The lobby panel, with what it shows.
#[derive(Component)]
pub struct Panel(Summary);

fn spawn(commands: &mut Commands, s: &Summary, skin: Option<&Skin>) {
    commands
        .spawn((
            Panel(s.clone()),
            HudNode,
            bevy::ui::RelativeCursorPosition::default(),
            DespawnOnExit(AppState::Playing),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.0),
                height: percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgb(0.02, 0.02, 0.03)),
            GlobalZIndex(9),
        ))
        .with_children(|root| {
            let mut frame = root.spawn(Node {
                width: px(480.0),
                ..default()
            });
            match skin {
                Some(skin) => frame.insert(skin.panel_node()),
                None => frame.insert(BackgroundColor(Color::srgba(0.08, 0.08, 0.11, 0.95))),
            };
            frame.with_children(|frame| {
                frame
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: px(10.0),
                        padding: px(24.0).all(),
                        flex_grow: 1.0,
                        ..default()
                    })
                    .with_children(|panel| {
                        title(
                            panel,
                            if s.host {
                                "Hosting a game"
                            } else {
                                "Game lobby"
                            },
                        );
                        let status = match (s.host, s.port) {
                            (true, Some(port)) => format!(
                                "UDP port {port}: {} of {} players",
                                s.joined(),
                                s.rows.len()
                            ),
                            (false, _) if s.me.is_none() => "Connecting to the host".to_string(),
                            _ => format!("{} of {} players", s.joined(), s.rows.len()),
                        };
                        label(panel, &status);
                        if !s.map.is_empty() {
                            label(panel, &format!("Map: {}", civ_title(&s.map)));
                        }
                        if s.can_players {
                            button(
                                panel,
                                skin,
                                Action::CyclePlayers,
                                &format!("Players: {}", s.rows.len()),
                            );
                        }
                        if s.can_map {
                            button(panel, skin, Action::CycleMap, "Change map");
                        }
                        for (i, (name, civ)) in s.rows.iter().enumerate() {
                            let you = if s.me == Some(i) { "  (you)" } else { "" };
                            let text = match name {
                                Some(name) => format!("{}. {name}{you}  -  {civ}", i + 1),
                                None => format!("{}. Open", i + 1),
                            };
                            label(panel, &text);
                        }
                        if s.me.is_some() && !s.saved {
                            button(panel, skin, Action::CycleCiv, "Change civilisation");
                        }
                        if s.host {
                            if s.full() {
                                button(panel, skin, Action::StartGame, "Start game");
                            } else {
                                label(panel, "The game starts when every place is taken.");
                            }
                        } else {
                            label(panel, "Waiting for the host to start.");
                        }
                        if !s.notice.is_empty() {
                            label(panel, &s.notice);
                        }
                        button(panel, skin, Action::Leave, "Leave");
                    });
            });
        });
}

/// The local player picks the next civilisation.
pub fn cycle_civ(game: &mut Game) {
    let n = game.data.civs.len();
    if n == 0 {
        return;
    }
    let next = |c: CivId| CivId(u16::try_from((usize::from(c.0) + 1) % n).unwrap_or(0));
    match &mut game.net {
        Net::Hosting(lobby) => {
            let current = lobby.civs().first().copied().unwrap_or(CivId(0));
            lobby.pick(next(current));
        }
        Net::Joining(lobby) => {
            let me = lobby.player().map_or(0, |p| usize::from(p.0));
            let current = lobby.civs().get(me).copied().unwrap_or(CivId(0));
            // A failure shows when the game next polls the connection.
            let _ = lobby.pick(next(current));
        }
        _ => {}
    }
}

/// The host chooses another number of players: one more, and from the most
/// back to the fewest the lobby may have.
pub fn cycle_players(game: &mut Game, content: &Content) {
    let Net::Hosting(lobby) = &mut game.net else {
        return;
    };
    let (most, now) = (content.max_players(), lobby.slots());
    let joined = u8::try_from(lobby.names().len()).unwrap_or(u8::MAX);
    let mut next = now;
    for _ in 0..=most {
        next = if next >= most { 2 } else { next + 1 };
        if next >= joined && lobby.set_slots(next) {
            return;
        }
    }
}

/// The host chooses the next map.
pub fn cycle_map(game: &mut Game, content: &Content) {
    let Net::Hosting(lobby) = &mut game.net else {
        return;
    };
    let maps = content.maps();
    if maps.len() < 2 {
        return;
    }
    let at = maps.iter().position(|m| m == lobby.map()).unwrap_or(0);
    lobby.set_map(maps[(at + 1) % maps.len()].clone());
}

/// The host starts the game with the players, civilisations and map of the
/// lobby. The game is made again for them: a map for this many players, and
/// each civilisation decides what its player starts with.
pub fn start_hosted(game: &mut Game, content: &Content) -> Result<(), String> {
    // Everything that can fail is checked while the lobby is still open.
    let setup = match &game.net {
        Net::Hosting(lobby) if !lobby.is_saved() => {
            let players = u8::try_from(lobby.names().len()).unwrap_or(u8::MAX);
            let mut setup = content
                .setup_for(lobby.map(), game.setup.seed, players)
                .map_err(|e| format!("No map for {players} players: {e}"))?;
            setup.civs = lobby.civs().to_vec();
            crate::content::civ_start_units(&mut setup, &game.data);
            let sim = Sim::new(game.data.clone(), &setup)
                .map_err(|e| format!("The map does not start: {e}"))?;
            Some((setup, sim))
        }
        _ => None,
    };
    let Net::Hosting(lobby) = std::mem::replace(&mut game.net, Net::Offline) else {
        return Ok(());
    };
    let Some((setup, sim)) = setup else {
        game.net = Net::Playing(lobby.start().map_err(|e| e.to_string())?);
        return Ok(());
    };
    game.net = Net::Playing(lobby.start_with(setup.clone()).map_err(|e| e.to_string())?);
    game.sim = sim;
    game.previous = crate::positions(&game.sim);
    game.setup = setup;
    game.fog = crate::fog::Fog::new(game.sim.map().width(), game.sim.map().height());
    game.fog_tick = None;
    game.recenter = true;
    Ok(())
}

/// Why the host's last try to start the game failed; the lobby shows it.
#[derive(Resource, Default)]
pub struct Notice(pub String);

#[cfg(test)]
mod tests {
    use super::civ_title;

    #[test]
    fn civilisation_names_read_as_titles() {
        assert_eq!(civ_title("british"), "British");
        assert_eq!(civ_title("holy_roman_empire"), "Holy Roman Empire");
        assert_eq!(civ_title(""), "");
    }
}
