//! The chat line and the cheat codes typed into it.
//!
//! Enter opens the line and sends it; Esc closes it. A line is chat for the
//! other players, unless it is a cheat code. Cheats are off until the player
//! says "i am weak" (the user's enabler; `U-CHEAT-1`), and only in a
//! single-player game. Chat is no command and never touches the simulation.

use std::time::Duration;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use oar_data::ResourceKind;
use oar_sim::{Cheat, CommandPayload, PlayerId};

use crate::Game;
use crate::net::Net;

/// How long a chat line stays on the screen.
const SHOWN: Duration = Duration::from_secs(8);

/// What the player must say to switch the cheats on.
const ENABLER: &str = "i am weak";

/// The chat line being typed, the lines shown, and whether cheats are on.
#[derive(Default)]
pub struct Chat {
    /// The text being typed, while the line is open.
    pub typing: Option<String>,
    /// Lines to show, newest last, with the time they still stay.
    pub lines: Vec<(String, Duration)>,
    /// Whether "i am weak" was said.
    pub cheats: bool,
}

/// What a sent line asks the game to do.
#[derive(Default, PartialEq, Eq, Debug)]
pub struct Sent {
    /// A command for the simulation (a cheat).
    pub command: Option<CommandPayload>,
    /// Text for the other players.
    pub say: Option<String>,
    /// What a map cheat asks of the fog, which only the player's own screen has.
    pub fog: Option<MapCheat>,
}

/// AoK's map cheats, which change what the player sees, not the game.
#[derive(PartialEq, Eq, Debug, Clone, Copy)]
pub enum MapCheat {
    /// `marco`: the whole map is explored (seen dim, with what stands on it as
    /// last seen), while the fog still hides what moves there.
    Marco,
    /// `polo`: the fog of war is lifted and everything is seen as it happens.
    Polo,
}

/// The cheat code a line is, if any.
fn code(line: &str) -> Option<CommandPayload> {
    Some(match line {
        "cheese steak jimmy's" => CommandPayload::Cheat(Cheat::Give(ResourceKind::Food)),
        "lumberjack" => CommandPayload::Cheat(Cheat::Give(ResourceKind::Wood)),
        "robin hood" | "coinage" => CommandPayload::Cheat(Cheat::Give(ResourceKind::Gold)),
        "rock on" => CommandPayload::Cheat(Cheat::Give(ResourceKind::Stone)),
        "i r winner" => CommandPayload::Cheat(Cheat::Win),
        "black death" => CommandPayload::Cheat(Cheat::BlackDeath),
        "resign" | "hari kari" => CommandPayload::Resign,
        _ => return None,
    })
}

impl Chat {
    /// Shows a line for a while.
    pub fn show(&mut self, line: String) {
        self.lines.push((line, SHOWN));
        if self.lines.len() > 6 {
            self.lines.remove(0);
        }
    }

    /// Takes a finished line: a cheat, the enabler or chat.
    pub fn send(&mut self, text: &str, player: PlayerId, offline: bool) -> Sent {
        let text = text.trim();
        let lower = text.to_lowercase();
        if text.is_empty() {
            return Sent::default();
        }
        if lower == ENABLER {
            if offline {
                self.cheats = true;
                self.show("Cheats enabled".into());
            } else {
                self.show("Cheats are not available in a multiplayer game".into());
            }
            return Sent::default();
        }
        if self.cheats
            && offline
            && let Some(command) = code(&lower)
        {
            self.show("Cheat code enabled".into());
            return Sent {
                command: Some(command),
                ..Sent::default()
            };
        }
        if self.cheats
            && offline
            && let Some(fog) = match lower.as_str() {
                "marco" => Some(MapCheat::Marco),
                "polo" => Some(MapCheat::Polo),
                _ => None,
            }
        {
            self.show("Cheat code enabled".into());
            return Sent {
                fog: Some(fog),
                ..Sent::default()
            };
        }
        self.show(format!("{}: {text}", name(player)));
        Sent {
            say: Some(text.to_string()),
            ..Sent::default()
        }
    }

    /// Lets the shown lines age.
    pub fn age(&mut self, by: Duration) {
        for (_, left) in &mut self.lines {
            *left = left.saturating_sub(by);
        }
        self.lines.retain(|(_, left)| !left.is_zero());
    }

    /// The lines for the message area: those shown, and the one being typed.
    pub fn text(&self) -> Vec<String> {
        let mut lines: Vec<String> = self.lines.iter().map(|(l, _)| l.clone()).collect();
        if let Some(typing) = &self.typing {
            lines.push(format!("Say: {typing}_"));
        }
        lines
    }
}

/// A player's name in chat.
pub fn name(player: PlayerId) -> String {
    format!("Player {}", player.0 + 1)
}

/// Types into the chat line, and takes the keys away from the hotkeys while
/// it is open.
pub fn keys(
    mut events: MessageReader<KeyboardInput>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    time: Res<Time>,
    game: Option<ResMut<Game>>,
) {
    let Some(mut game) = game else { return };
    let game = &mut *game;
    game.chat.age(time.delta());
    if game.in_lobby() {
        return;
    }
    let mut typing = game.chat.typing.take();
    for event in events.read() {
        if event.state != ButtonState::Pressed {
            continue;
        }
        match (&mut typing, &event.logical_key) {
            (None, Key::Enter) if !game.menu_open => typing = Some(String::new()),
            (None, _) => {}
            (Some(_), Key::Escape) => typing = None,
            (Some(line), Key::Enter) => {
                let line = std::mem::take(line);
                typing = None;
                let offline = matches!(game.net, Net::Offline);
                let sent = game.chat.send(&line, game.player, offline);
                game.pending.extend(sent.command);
                match sent.fog {
                    Some(MapCheat::Marco) => game.fog.explore_all(),
                    Some(MapCheat::Polo) => game.fog.reveal_all(),
                    None => {}
                }
                if let (Some(say), Net::Playing(session)) = (sent.say, &mut game.net) {
                    // A lost link shows up as the game's own network error.
                    let _ = session.say(&say);
                }
            }
            (Some(line), Key::Backspace) => {
                line.pop();
            }
            (Some(line), _) => {
                if let Some(text) = &event.text
                    && line.chars().count() < 80
                {
                    line.extend(text.chars().filter(|c| !c.is_control()));
                }
            }
        }
    }
    if typing.is_some() {
        keys.reset_all();
    }
    game.chat.typing = typing;
}

/// Takes in what the other players said.
pub fn receive(game: Option<ResMut<Game>>) {
    let Some(mut game) = game else { return };
    let game = &mut *game;
    if let Net::Playing(session) = &mut game.net {
        for (player, text) in session.take_chat() {
            game.chat.show(format!("{}: {text}", name(player)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cheats_need_the_enabler_and_a_single_player_game() {
        let me = PlayerId(0);
        let mut chat = Chat::default();
        // Before the enabler a code is only chat.
        let sent = chat.send("Rock On", me, true);
        assert_eq!(sent.command, None);
        assert_eq!(sent.say.as_deref(), Some("Rock On"));
        // The enabler is swallowed, and then the code works.
        assert_eq!(chat.send("I am weak", me, true), Sent::default());
        assert!(chat.cheats);
        assert_eq!(
            chat.send("ROCK ON", me, true).command,
            Some(CommandPayload::Cheat(Cheat::Give(ResourceKind::Stone)))
        );
        // Map cheats go to the fog, not to the simulation.
        let marco = chat.send("marco", me, true);
        assert_eq!((marco.fog, marco.command), (Some(MapCheat::Marco), None));
        assert_eq!(chat.send("polo", me, true).fog, Some(MapCheat::Polo));
        // Not in a multiplayer game.
        assert_eq!(chat.send("rock on", me, false).command, None);
        let mut online = Chat::default();
        online.send("i am weak", me, false);
        assert!(!online.cheats);
    }
}
