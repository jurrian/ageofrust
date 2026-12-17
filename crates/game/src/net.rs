//! Network play from the game's side: command-line options and the state of
//! the connection to the other players.

use std::net::{SocketAddr, ToSocketAddrs};

use oar_net::{ClientLobby, HostLobby, Session};

/// How to start the game.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Play the sandbox alone.
    Offline,
    /// Host a game on this UDP port.
    Host(u16),
    /// Join the game hosted at this address.
    Join(SocketAddr),
}

/// The command-line options.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Options {
    /// How to start.
    pub mode: Mode,
    /// The player's name in the lobby.
    pub name: String,
    /// Stop at this tick, log its checksum and quit 5 s later.
    pub exit_at: Option<u64>,
    /// Save the window to this PNG at the `exit_at` tick.
    pub screenshot: Option<std::path::PathBuf>,
}

/// How to use the options.
pub const USAGE: &str = "usage: oar-game [--host PORT | --join ADDRESS:PORT] [--name NAME] [--exit-at TICK [--screenshot PATH.png]]";

/// Parses the command-line arguments, without the program name.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        mode: Mode::Offline,
        name: "player".into(),
        exit_at: None,
        screenshot: None,
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--host" | "--join" if options.mode != Mode::Offline => {
                return Err("--host and --join exclude each other".into());
            }
            "--host" => {
                let port = value()?;
                options.mode = Mode::Host(port.parse().map_err(|_| format!("bad port {port:?}"))?);
            }
            "--join" => {
                let addr = value()?;
                let resolved = addr.to_socket_addrs().ok().and_then(|mut a| a.next());
                options.mode = Mode::Join(
                    resolved
                        .ok_or_else(|| format!("bad address {addr:?}, expected ADDRESS:PORT"))?,
                );
            }
            "--name" => options.name = value()?,
            "--screenshot" => options.screenshot = Some(value()?.into()),
            "--exit-at" => {
                let tick = value()?;
                options.exit_at = Some(tick.parse().map_err(|_| format!("bad tick {tick:?}"))?);
            }
            _ => return Err(format!("unknown option {arg:?}")),
        }
    }
    if options.screenshot.is_some() && options.exit_at.is_none() {
        return Err("--screenshot needs --exit-at".into());
    }
    Ok(options)
}

/// The connection to the other players.
#[derive(Debug)]
pub enum Net {
    /// No other players.
    Offline,
    /// Waiting for clients to join.
    Hosting(HostLobby),
    /// Waiting for the host to start.
    Joining(ClientLobby),
    /// In a network game.
    Playing(Session),
    /// The network game ended with this error.
    Ended(String),
}

#[cfg(test)]
mod tests {
    use super::{Mode, Options, parse};

    fn args(line: &str) -> Result<Options, String> {
        parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn no_options_play_offline() {
        assert_eq!(
            args(""),
            Ok(Options {
                mode: Mode::Offline,
                name: "player".into(),
                exit_at: None,
                screenshot: None
            })
        );
    }

    #[test]
    fn options_parse() {
        assert_eq!(
            args("--host 47000 --name ana").unwrap().mode,
            Mode::Host(47000)
        );
        assert_eq!(args("--host 47000 --name ana").unwrap().name, "ana");
        let join = args("--join 127.0.0.1:47000 --exit-at 400").unwrap();
        assert_eq!(join.mode, Mode::Join("127.0.0.1:47000".parse().unwrap()));
        assert_eq!(join.exit_at, Some(400));
    }

    #[test]
    fn screenshots_need_a_stop_tick() {
        let shot = args("--exit-at 100 --screenshot shot.png").unwrap();
        assert_eq!(shot.screenshot, Some("shot.png".into()));
        assert!(args("--screenshot shot.png").is_err());
        assert!(args("--exit-at 100 --screenshot").is_err());
    }

    #[test]
    fn bad_options_are_errors() {
        for line in [
            "--host",
            "--host port",
            "--join nowhere",
            "--host 1 --join 127.0.0.1:2",
            "--fly",
            "--exit-at soon",
            "--name",
        ] {
            assert!(args(line).is_err(), "{line}");
        }
    }
}
