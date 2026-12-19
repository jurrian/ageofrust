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
    /// The game to start at once, or `None` for the start screen.
    pub mode: Option<Mode>,
    /// The player's name in the lobby.
    pub name: String,
    /// Stop at this tick, log its checksum and quit 5 s later.
    pub exit_at: Option<u64>,
    /// Save the window to this PNG: at the `exit_at` tick in a game, or
    /// after a second on the start screen.
    pub screenshot: Option<std::path::PathBuf>,
    /// Where `--bench` writes its frame-time figures.
    pub bench: Option<std::path::PathBuf>,
    /// Which data to play.
    pub content: Content,
    /// The random map script for converted data, such as `arabia`.
    pub map: String,
    /// The map seed; a fresh one each game when not given.
    pub seed: Option<u64>,
    /// Whether the computer plays the other players in single player.
    pub ai: bool,
    /// Whether the game starts silent, leaving the saved volumes alone.
    pub mute: bool,
    /// Continue the game saved in this slot.
    pub load: Option<String>,
    /// Save the game to this slot at the `exit_at` tick.
    pub save: Option<String>,
    /// The converted name of the civilisation the local player plays, in a
    /// single player game; the data's first civ when not given.
    pub civ: Option<String>,
    /// Whose rules are played when the data is the default: The Age of Kings
    /// unless `--ruleset de` says otherwise.
    pub ruleset: oar_data::Ruleset,
    /// Enemy units to place next to the local player's town centre at the
    /// start of a single player game: the unit type name and how many.
    pub enemy: Option<(String, usize)>,
}

/// Which data to play.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Content {
    /// Converted data from the default folder if there is any, else the sandbox.
    Default,
    /// The hand-written sandbox.
    Sandbox,
    /// Converted data from this folder.
    Dir(std::path::PathBuf),
}

/// How to use the options.
pub const USAGE: &str = "usage: oar-game [--play | --host PORT | --join ADDRESS:PORT] [--sandbox | --data DIR] [--ruleset aok|de] [--map NAME] [--seed N] [--no-ai] [--mute] [--civ NAME] [--enemy NAME[:COUNT]] [--name NAME] [--load SLOT] [--save SLOT] [--exit-at TICK] [--screenshot PATH.png] [--bench FILE] | --version";

/// Parses the command-line arguments, without the program name.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        mode: None,
        name: "player".into(),
        exit_at: None,
        screenshot: None,
        bench: None,
        content: Content::Default,
        map: "arabia".into(),
        seed: None,
        ai: true,
        mute: false,
        load: None,
        save: None,
        civ: None,
        ruleset: oar_data::Ruleset::DEFAULT,
        enemy: None,
    };
    let mut map_given = false;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--play" | "--host" | "--join" if options.mode.is_some() => {
                return Err("--play, --host and --join exclude each other".into());
            }
            "--play" => options.mode = Some(Mode::Offline),
            "--host" => options.mode = Some(Mode::Host(port(&value()?)?)),
            "--join" => options.mode = Some(Mode::Join(address(&value()?)?)),
            "--name" => options.name = value()?,
            "--map" => {
                options.map = value()?.to_lowercase();
                map_given = true;
            }
            "--no-ai" => options.ai = false,
            "--mute" => options.mute = true,
            "--civ" => options.civ = Some(value()?.to_lowercase()),
            "--ruleset" => {
                let name = value()?;
                options.ruleset = oar_data::Ruleset::parse(&name)
                    .ok_or_else(|| format!("unknown ruleset {name:?}, expected aok or de"))?;
            }
            "--enemy" => options.enemy = Some(crate::enemies::parse_enemy(&value()?)?),
            "--seed" => {
                let seed = value()?;
                options.seed = Some(seed.parse().map_err(|_| format!("bad seed {seed:?}"))?);
            }
            "--sandbox" | "--data" if options.content != Content::Default => {
                return Err("--sandbox and --data exclude each other".into());
            }
            "--sandbox" => options.content = Content::Sandbox,
            "--data" => options.content = Content::Dir(value()?.into()),
            "--screenshot" => options.screenshot = Some(value()?.into()),
            "--bench" => {
                options.bench = Some(value()?.into());
                options.mode.get_or_insert(Mode::Offline);
            }
            "--load" => options.load = Some(value()?),
            "--save" => options.save = Some(value()?),
            "--exit-at" => {
                let tick = value()?;
                options.exit_at = Some(tick.parse().map_err(|_| format!("bad tick {tick:?}"))?);
            }
            _ => return Err(format!("unknown option {arg:?}")),
        }
    }
    if options.load.is_some() {
        // `--host` is allowed: the other players join the saved game.
        if matches!(options.mode, Some(Mode::Offline | Mode::Join(_)))
            || map_given
            || options.seed.is_some()
            || !options.ai
        {
            return Err(
                "--load excludes --play, --join, --bench, --map, --seed and --no-ai".into(),
            );
        }
        options.mode.get_or_insert(Mode::Offline);
    }
    if options.save.is_some() {
        if options.exit_at.is_none() {
            return Err("--save needs --exit-at".into());
        }
        if options.bench.is_some() || matches!(options.mode, Some(Mode::Host(_) | Mode::Join(_))) {
            return Err(
                "--save works only in a single player game, not with --host, --join or --bench"
                    .into(),
            );
        }
    }
    if (options.civ.is_some() || options.enemy.is_some())
        && matches!(options.mode, Some(Mode::Host(_) | Mode::Join(_)))
    {
        return Err(
            "--civ and --enemy are for single player games: the host decides in a network game"
                .into(),
        );
    }
    if options.exit_at.is_some() && options.mode.is_none() {
        options.mode = Some(Mode::Offline);
    }
    if options.screenshot.is_some() && options.mode.is_some() && options.exit_at.is_none() {
        return Err("--screenshot in a game needs --exit-at".into());
    }
    Ok(options)
}

/// What the start screen was asked to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    /// Play the sandbox alone.
    Play,
    /// Host a game on the port field's port.
    Host,
    /// Join the game at the address field's address.
    Join,
}

/// Turns a start screen choice and its fields into a mode.
pub fn menu_mode(choice: Choice, port_field: &str, address_field: &str) -> Result<Mode, String> {
    match choice {
        Choice::Play => Ok(Mode::Offline),
        Choice::Host => port(port_field.trim()).map(Mode::Host),
        Choice::Join => address(address_field.trim()).map(Mode::Join),
    }
}

fn port(text: &str) -> Result<u16, String> {
    text.parse().map_err(|_| format!("bad port {text:?}"))
}

fn address(text: &str) -> Result<SocketAddr, String> {
    let resolved = text.to_socket_addrs().ok().and_then(|mut a| a.next());
    resolved.ok_or_else(|| format!("bad address {text:?}, expected ADDRESS:PORT"))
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
    use super::{Choice, Content, Mode, Options, menu_mode, parse};

    fn args(line: &str) -> Result<Options, String> {
        parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn no_options_open_the_menu() {
        assert_eq!(
            args(""),
            Ok(Options {
                mode: None,
                name: "player".into(),
                exit_at: None,
                screenshot: None,
                bench: None,
                content: Content::Default,
                map: "arabia".into(),
                seed: None,
                ai: true,
                mute: false,
                load: None,
                save: None,
                civ: None,
                ruleset: oar_data::Ruleset::Aok,
                enemy: None,
            })
        );
        assert_eq!(args("--play").unwrap().mode, Some(Mode::Offline));
    }

    #[test]
    fn the_age_of_kings_is_played_unless_the_ruleset_says_otherwise() {
        assert_eq!(args("--play").unwrap().ruleset, oar_data::Ruleset::Aok);
        assert_eq!(
            args("--play --ruleset de").unwrap().ruleset,
            oar_data::Ruleset::De
        );
        assert_eq!(
            args("--ruleset AoK").unwrap().ruleset,
            oar_data::Ruleset::Aok
        );
        assert!(args("--ruleset tc").is_err(), "no guessing");
        assert!(args("--ruleset").is_err(), "needs a name");
    }

    #[test]
    fn a_saved_game_can_be_hosted() {
        for line in ["--load x --host 5", "--host 5 --load x"] {
            let o = args(line).unwrap();
            assert_eq!(o.mode, Some(Mode::Host(5)), "{line}");
            assert_eq!(o.load.as_deref(), Some("x"));
        }
    }

    #[test]
    fn load_excludes_network_and_map_flags() {
        for flag in [
            "--join 1.2.3.4:5",
            "--play",
            "--map arabia",
            "--seed 1",
            "--no-ai",
            "--bench f",
        ] {
            for line in [format!("--load x {flag}"), format!("{flag} --load x")] {
                let e = args(&line).unwrap_err();
                assert!(e.contains("--load"), "{line}: {e}");
            }
        }
    }

    #[test]
    fn load_allows_data_choice() {
        assert_eq!(
            args("--load x --sandbox").unwrap().content,
            Content::Sandbox
        );
        assert_eq!(
            args("--load x --data dir").unwrap().content,
            Content::Dir("dir".into())
        );
        assert_eq!(
            args("--sandbox --load x").unwrap().load.as_deref(),
            Some("x")
        );
    }

    #[test]
    fn load_starts_offline() {
        assert_eq!(args("--load x").unwrap().mode, Some(Mode::Offline));
    }

    #[test]
    fn save_needs_exit_at_and_an_offline_game() {
        assert!(args("--save x").is_err());
        assert!(args("--save x --host 1").is_err());
        assert!(args("--save x --exit-at 5 --host 1").is_err());
        assert!(args("--save x --bench f").is_err());
        assert!(args("--save x --bench f --exit-at 5").is_err());
        let o = args("--save x --exit-at 5").unwrap();
        assert_eq!(o.save.as_deref(), Some("x"));
        assert_eq!(o.mode, Some(Mode::Offline));
    }

    #[test]
    fn a_civ_can_be_chosen_for_single_player_only() {
        assert_eq!(
            args("--play --civ Vietnamese").unwrap().civ.as_deref(),
            Some("vietnamese")
        );
        assert_eq!(args("").unwrap().civ, None);
        assert!(
            args("--host 47000 --civ vikings").is_err(),
            "the host decides"
        );
        assert!(args("--join 127.0.0.1:47000 --civ vikings").is_err());
        assert!(args("--civ").is_err(), "needs a name");
    }

    #[test]
    fn enemies_can_be_asked_for_in_single_player_only() {
        assert_eq!(
            args("--play --enemy militia:3").unwrap().enemy,
            Some(("militia".to_string(), 3))
        );
        assert_eq!(
            args("--enemy archer").unwrap().enemy,
            Some(("archer".to_string(), 1))
        );
        assert!(args("--enemy militia:0").is_err());
        assert!(args("--host 47000 --enemy militia").is_err());
    }

    #[test]
    fn options_parse() {
        assert_eq!(
            args("--host 47000 --name ana").unwrap().mode,
            Some(Mode::Host(47000))
        );
        assert_eq!(args("--host 47000 --name ana").unwrap().name, "ana");
        let join = args("--join 127.0.0.1:47000 --exit-at 400").unwrap();
        assert_eq!(
            join.mode,
            Some(Mode::Join("127.0.0.1:47000".parse().unwrap()))
        );
        assert_eq!(join.exit_at, Some(400));
    }

    #[test]
    fn a_stop_tick_starts_the_sandbox() {
        assert_eq!(args("--exit-at 100").unwrap().mode, Some(Mode::Offline));
    }

    #[test]
    fn a_benchmark_plays_alone_and_names_its_report() {
        let o = args("--bench frames.ron").unwrap();
        assert_eq!(o.bench, Some("frames.ron".into()));
        assert_eq!(o.mode, Some(Mode::Offline));
        assert!(args("--bench").is_err());
    }

    #[test]
    fn screenshots_need_a_stop_tick_in_games() {
        let shot = args("--exit-at 100 --screenshot shot.png").unwrap();
        assert_eq!(shot.screenshot, Some("shot.png".into()));
        let menu = args("--screenshot menu.png").unwrap();
        assert_eq!(
            (menu.mode, menu.screenshot),
            (None, Some("menu.png".into()))
        );
        assert!(args("--play --screenshot shot.png").is_err());
        assert!(args("--exit-at 100 --screenshot").is_err());
    }

    #[test]
    fn bad_options_are_errors() {
        for line in [
            "--host",
            "--host port",
            "--join nowhere",
            "--host 1 --join 127.0.0.1:2",
            "--play --host 1",
            "--fly",
            "--exit-at soon",
            "--name",
        ] {
            assert!(args(line).is_err(), "{line}");
        }
    }

    #[test]
    fn maps_and_seeds_can_be_chosen() {
        let o = args("--map Black_Forest --seed 42").unwrap();
        assert_eq!((o.map.as_str(), o.seed), ("black_forest", Some(42)));
        assert!(args("--seed soon").is_err());
        assert!(!args("--no-ai").unwrap().ai);
        assert!(args("--mute").unwrap().mute);
        assert!(!args("--play").unwrap().mute);
    }

    #[test]
    fn content_can_be_chosen() {
        assert_eq!(args("--sandbox").unwrap().content, Content::Sandbox);
        assert_eq!(
            args("--data /x/de2").unwrap().content,
            Content::Dir("/x/de2".into())
        );
        assert!(args("--sandbox --data /x").is_err());
        assert!(args("--data").is_err());
    }

    #[test]
    fn menu_fields_become_modes() {
        assert_eq!(menu_mode(Choice::Play, "", ""), Ok(Mode::Offline));
        assert_eq!(
            menu_mode(Choice::Host, " 47000 ", ""),
            Ok(Mode::Host(47000))
        );
        assert_eq!(
            menu_mode(Choice::Join, "", " 127.0.0.1:47000 "),
            Ok(Mode::Join("127.0.0.1:47000".parse().unwrap()))
        );
        assert_eq!(menu_mode(Choice::Host, "", ""), Err("bad port \"\"".into()));
        assert!(menu_mode(Choice::Host, "70000", "").is_err());
        assert!(menu_mode(Choice::Join, "", "nowhere").is_err());
        assert!(menu_mode(Choice::Join, "", "").is_err());
    }
}
