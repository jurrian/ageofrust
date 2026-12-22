//! Network sessions: the lobby, then lockstep over QUIC links, with the host
//! forwarding every client's input to the other clients.

use std::net::SocketAddr;

use oar_core::Checksum;
use oar_sim::replay::Replay;
use oar_sim::{Command, CommandPayload, GameSetup, PlayerId, Tick};

use crate::lobby::{Host, client_hello};
use crate::lockstep::Lockstep;
use crate::message::{Message, NetError};
use crate::transport::{Link, Listener, connect};

/// A saved game that a lobby continues.
#[derive(Clone, Copy, Debug)]
pub struct Saved<'a> {
    /// The tick the save was made at.
    pub tick: Tick,
    /// The text of the saved state.
    pub state: &'a str,
}

/// The host's lobby: accepts clients until every player slot is taken.
#[derive(Debug)]
pub struct HostLobby {
    host: Host,
    listener: Listener,
    setup: GameSetup,
    delay: Tick,
    /// The tick the game continues from; 0 for a new game.
    tick: Tick,
    /// Connected clients that have not said hello yet.
    pending: Vec<Link>,
    /// Welcomed clients, in player order from player 1.
    players: Vec<Link>,
}

impl HostLobby {
    /// Opens a lobby for a saved game: `setup` describes it, `tick` is where
    /// the save was made and `snapshot` is the text of its state, which is sent
    /// to every client in parts.
    pub fn open_saved(
        name: String,
        game_version: String,
        data: Checksum,
        setup: GameSetup,
        delay: Tick,
        addr: SocketAddr,
        saved: Saved<'_>,
    ) -> Result<HostLobby, NetError> {
        let Saved {
            tick,
            state: snapshot,
        } = saved;
        let host = Host::new(name, game_version, data, setup.clone(), delay)
            .with_snapshot(tick, split_parts(snapshot));
        Ok(HostLobby {
            host,
            listener: Listener::bind(addr)?,
            setup,
            delay,
            tick,
            pending: Vec::new(),
            players: Vec::new(),
        })
    }

    /// Opens a lobby for `setup` on `addr`, hosted by `name`.
    pub fn open(
        name: String,
        game_version: String,
        data: Checksum,
        setup: GameSetup,
        delay: Tick,
        addr: SocketAddr,
    ) -> Result<HostLobby, NetError> {
        Ok(HostLobby {
            host: Host::new(name, game_version, data, setup.clone(), delay),
            listener: Listener::bind(addr)?,
            setup,
            delay,
            tick: 0,
            pending: Vec::new(),
            players: Vec::new(),
        })
    }

    /// The address clients connect to.
    pub fn local_addr(&self) -> Result<SocketAddr, NetError> {
        self.listener.local_addr()
    }

    /// Accepts new clients and answers their hellos, takes in their civilisation
    /// picks, and drops the clients who left; every change goes to every client.
    pub fn poll(&mut self) -> Result<(), NetError> {
        let mut changed = false;
        while let Some(link) = self.listener.try_accept() {
            self.pending.push(link);
        }
        let mut waiting = Vec::new();
        for link in self.pending.drain(..) {
            match link.try_recv() {
                None => waiting.push(link),
                Some(Ok(hello)) => {
                    let answer = self.host.hello(hello);
                    let welcomed = matches!(answer, Message::Welcome { .. });
                    // A client that cannot be answered has left already.
                    if link.send(&answer).is_ok() && welcomed {
                        let parts = self.host.snapshot_parts().unwrap_or(&[]);
                        let sent = parts.iter().enumerate().try_for_each(|(i, text)| {
                            link.send(&Message::Snapshot {
                                index: u32::try_from(i).unwrap_or(u32::MAX),
                                text: text.clone(),
                            })
                        });
                        if sent.is_ok() {
                            self.players.push(link);
                            changed = true;
                        } else {
                            self.host.leave(PlayerId(
                                u8::try_from(self.players.len() + 1).expect("few players"),
                            ));
                        }
                    }
                }
                // A stranger whose connection fails never joined.
                Some(Err(_)) => {}
            }
        }
        self.pending = waiting;
        let mut gone = Vec::new();
        for (i, link) in self.players.iter().enumerate() {
            let player = client_player(i);
            while let Some(message) = link.try_recv() {
                match message {
                    Ok(Message::Pick { civ }) => {
                        changed |= self.host.pick(player, civ);
                    }
                    Ok(m) => return Err(NetError::Malformed(format!("{m:?} in the lobby"))),
                    // A player leaving the lobby is not the end of the game.
                    Err(_) => {
                        gone.push(i);
                        break;
                    }
                }
            }
        }
        for &i in gone.iter().rev() {
            self.players.remove(i);
            self.host.leave(client_player(i));
            changed = true;
        }
        if changed {
            self.poll_changed();
        }
        Ok(())
    }

    /// Whether the lobby is for a saved game.
    pub fn is_saved(&self) -> bool {
        self.host.snapshot_parts().is_some()
    }

    /// The host chooses its own civilisation.
    pub fn pick(&mut self, civ: oar_data::CivId) {
        if self.host.pick(PlayerId(0), civ) {
            self.poll_changed();
        }
    }

    /// The civilisation of every slot.
    pub fn civs(&self) -> &[oar_data::CivId] {
        self.host.civs()
    }

    /// How many players the game is for.
    pub fn slots(&self) -> u8 {
        self.host.slots()
    }

    /// The map the host chose.
    pub fn map(&self) -> &str {
        self.host.map()
    }

    /// Chooses the number of players; false when it cannot be that many
    /// (fewer than the players who joined, fewer than 2, a saved game).
    pub fn set_slots(&mut self, slots: u8) -> bool {
        let ok = self.host.set_slots(slots);
        if ok {
            self.poll_changed();
        }
        ok
    }

    /// Chooses the map.
    pub fn set_map(&mut self, map: String) {
        self.host.set_map(map);
        self.poll_changed();
    }

    /// Tells every client how the lobby is. One that cannot be written to has
    /// left; the next poll sees it.
    fn poll_changed(&mut self) {
        for (i, link) in self.players.iter().enumerate() {
            let _ = link.send(&Message::Lobby {
                player: client_player(i),
                names: self.host.names().to_vec(),
                civs: self.host.civs().to_vec(),
                slots: self.host.slots(),
                map: self.host.map().to_string(),
            });
        }
    }

    /// Player names by slot.
    pub fn names(&self) -> &[String] {
        self.host.names()
    }

    /// Whether every player slot is taken.
    pub fn full(&self) -> bool {
        self.host.full()
    }

    /// Starts the game; the lobby must be full.
    pub fn start(self) -> Result<Session, NetError> {
        let setup = self.setup.clone();
        self.start_with(setup)
    }

    /// Starts the game with `setup`, which the host made from the lobby: for
    /// as many players as joined, with their civilisations.
    pub fn start_with(mut self, setup: GameSetup) -> Result<Session, NetError> {
        assert!(self.full(), "games start with every player");
        assert_eq!(
            usize::from(setup.players),
            self.host.names().len(),
            "the setup is for the players who joined"
        );
        for link in &self.players {
            link.send(&Message::Start {
                setup: setup.clone(),
            })?;
        }
        self.setup = setup;
        let links = self
            .players
            .into_iter()
            .enumerate()
            .map(|(i, link)| (client_player(i), link))
            .collect();
        Ok(Session {
            lockstep: Lockstep::starting_at(PlayerId(0), self.setup.players, self.delay, self.tick),
            links,
            host: true,
            chat: Vec::new(),
            _listener: Some(self.listener),
        })
    }
}

/// Player of the `i`th welcomed client; the host is player 0.
fn client_player(i: usize) -> PlayerId {
    PlayerId(u8::try_from(i + 1).expect("fewer than 256 players"))
}

/// A client's lobby: waits for the host's welcome and start.
#[derive(Debug)]
pub struct ClientLobby {
    link: Link,
    welcome: Option<Welcome>,
    /// The lobby as the host last told it: who joined and their civilisations.
    names: Vec<String>,
    civs: Vec<oar_data::CivId>,
    /// The civilisations the host started the game with.
    final_setup: Option<GameSetup>,
    /// How many players, and which map, as the host last told it.
    slots: u8,
    map: String,
    /// The parts of a saved game's state that arrived.
    parts: Vec<String>,
    started: bool,
}

/// What a client learns from the host's welcome.
#[derive(Debug)]
struct Welcome {
    player: PlayerId,
    setup: GameSetup,
    delay: Tick,
    tick: Tick,
    snapshot_parts: u32,
}

/// The most parts of a saved state a client accepts, so a host cannot make it
/// collect without end: 2048 parts of 128 KiB are 256 MiB.
const MAX_PARTS: u32 = 2048;

/// The size a part of a saved state is cut to, in bytes, small enough for one
/// message even when quotes in it are escaped.
pub const PART_BYTES: usize = 128 * 1024;

/// Cuts `text` into parts of at most [`PART_BYTES`] bytes, at characters.
pub fn split_parts(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut end = PART_BYTES.min(rest.len());
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (part, tail) = rest.split_at(end);
        parts.push(part.to_string());
        rest = tail;
    }
    parts
}

impl ClientLobby {
    /// Connects to the host at `addr` and asks to join as `name`.
    pub fn join(
        addr: SocketAddr,
        name: String,
        game_version: String,
        data: Checksum,
    ) -> Result<ClientLobby, NetError> {
        let link = connect(addr)?;
        link.send(&client_hello(name, game_version, data))?;
        Ok(ClientLobby {
            link,
            welcome: None,
            names: Vec::new(),
            civs: Vec::new(),
            final_setup: None,
            slots: 0,
            map: String::new(),
            parts: Vec::new(),
            started: false,
        })
    }

    /// Takes in the host's messages; true once the game started.
    pub fn poll(&mut self) -> Result<bool, NetError> {
        while !self.started {
            let Some(message) = self.link.try_recv() else {
                break;
            };
            match (message?, &self.welcome) {
                (
                    Message::Welcome {
                        player,
                        setup,
                        delay,
                        tick,
                        snapshot_parts,
                    },
                    None,
                ) => {
                    if snapshot_parts > MAX_PARTS {
                        return Err(NetError::Malformed(format!(
                            "{snapshot_parts} parts of a saved game are too many"
                        )));
                    }
                    self.welcome = Some(Welcome {
                        player,
                        setup,
                        delay,
                        tick,
                        snapshot_parts,
                    });
                }
                (Message::Snapshot { index, text }, Some(w))
                    if self.parts.len() < w.snapshot_parts as usize
                        && usize::try_from(index).is_ok_and(|i| i == self.parts.len()) =>
                {
                    self.parts.push(text);
                }
                (Message::Reject { reason }, None) => return Err(NetError::Rejected(reason)),
                (
                    Message::Lobby {
                        player,
                        names,
                        civs,
                        slots,
                        map,
                    },
                    Some(_),
                ) => {
                    if let Some(w) = &mut self.welcome {
                        w.player = player;
                    }
                    self.names = names;
                    self.civs = civs;
                    self.slots = slots;
                    self.map = map;
                }
                (Message::Start { setup }, Some(w))
                    if self.parts.len() == w.snapshot_parts as usize =>
                {
                    self.final_setup = Some(setup);
                    self.started = true;
                }
                (m, _) => return Err(NetError::Malformed(format!("{m:?} in the lobby"))),
            }
        }
        Ok(self.started)
    }

    /// The local player, once welcomed.
    pub fn player(&self) -> Option<PlayerId> {
        self.welcome.as_ref().map(|w| w.player)
    }

    /// The players who joined, by slot, as the host last told it.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The civilisation of every slot, as the host last told it.
    pub fn civs(&self) -> &[oar_data::CivId] {
        &self.civs
    }

    /// The number of players the game is for, once welcomed.
    pub fn slots(&self) -> usize {
        usize::from(self.slots)
    }

    /// The map the host chose, as it last told.
    pub fn map(&self) -> &str {
        &self.map
    }

    /// Chooses the local player's civilisation.
    pub fn pick(&self, civ: oar_data::CivId) -> Result<(), NetError> {
        self.link.send(&Message::Pick { civ })
    }

    /// The tick a saved game continues from, once welcomed; 0 for a new game.
    pub fn tick(&self) -> Tick {
        self.welcome.as_ref().map_or(0, |w| w.tick)
    }

    /// The text of the saved game's state, once the game started; `None` for
    /// a new game.
    pub fn snapshot(&self) -> Option<String> {
        let w = self.welcome.as_ref()?;
        (w.snapshot_parts > 0).then(|| self.parts.concat())
    }

    /// The game to play, once welcomed, with the civilisations the host
    /// started it with once it has.
    pub fn setup(&self) -> Option<GameSetup> {
        self.final_setup
            .clone()
            .or_else(|| self.welcome.as_ref().map(|w| w.setup.clone()))
    }

    /// The game's session; [`ClientLobby::poll`] must have returned true.
    pub fn start(self) -> Session {
        assert!(self.started, "the host started the game");
        let w = self.welcome.expect("started games were welcomed");
        Session {
            lockstep: Lockstep::starting_at(
                w.player,
                self.final_setup
                    .as_ref()
                    .map_or(w.setup.players, |s| s.players),
                w.delay,
                w.tick,
            ),
            links: vec![(PlayerId(0), self.link)],
            host: false,
            chat: Vec::new(),
            _listener: None,
        }
    }
}

/// A running network game: lockstep over the links to the other peers.
#[derive(Debug)]
pub struct Session {
    lockstep: Lockstep,
    /// Links and the player at their other end; a client's one link leads to the host.
    links: Vec<(PlayerId, Link)>,
    /// Whether this peer is the host, which forwards inputs between clients.
    host: bool,
    /// Chat lines that arrived and have not been taken yet.
    chat: Vec<(PlayerId, String)>,
    /// Keeps the host's connections open.
    _listener: Option<Listener>,
}

impl Session {
    /// The local player.
    pub fn player(&self) -> PlayerId {
        self.lockstep.player()
    }

    /// Sends a chat line to every other peer; it is no command and changes
    /// no simulation state.
    pub fn say(&mut self, text: &str) -> Result<(), NetError> {
        let message = Message::Chat {
            player: self.lockstep.player(),
            text: text.to_string(),
        };
        for (_, link) in &self.links {
            link.send(&message)?;
        }
        Ok(())
    }

    /// The chat lines that arrived since the last call.
    pub fn take_chat(&mut self) -> Vec<(PlayerId, String)> {
        std::mem::take(&mut self.chat)
    }

    /// Gives a local command; it executes after the input delay.
    pub fn queue(&mut self, payload: CommandPayload) {
        self.lockstep.queue(payload);
    }

    /// Sends the local input due while simulating `sim_tick` and takes in
    /// what arrived, forwarding it on the host.
    pub fn pump(&mut self, sim_tick: Tick) -> Result<(), NetError> {
        if let Some(input) = self.lockstep.outgoing(sim_tick) {
            let message = Message::Tick(input);
            for (_, link) in &self.links {
                link.send(&message)?;
            }
        }
        for i in 0..self.links.len() {
            while let Some(message) = self.links[i].1.try_recv() {
                let message = message?;
                if let Message::Chat { player, text } = message {
                    if self.host {
                        let from = self.links[i].0;
                        let line = Message::Chat {
                            player: from,
                            text: text.clone(),
                        };
                        for (j, (_, link)) in self.links.iter().enumerate() {
                            if j != i {
                                link.send(&line)?;
                            }
                        }
                        self.chat.push((from, text));
                    } else {
                        self.chat.push((player, text));
                    }
                    continue;
                }
                let Message::Tick(input) = message else {
                    return Err(NetError::Malformed(
                        "a lobby message during the game".into(),
                    ));
                };
                if self.host {
                    let from = self.links[i].0;
                    if input.player != from {
                        return Err(NetError::Malformed(format!(
                            "player {} sent input as player {}",
                            from.0, input.player.0
                        )));
                    }
                    let message = Message::Tick(input.clone());
                    for (j, (_, link)) in self.links.iter().enumerate() {
                        if j != i {
                            link.send(&message)?;
                        }
                    }
                }
                self.lockstep.receive(input)?;
            }
        }
        Ok(())
    }

    /// The commands of `tick`, once every player's input is in.
    pub fn ready(&self, tick: Tick) -> Option<Vec<Command>> {
        self.lockstep.ready(tick)
    }

    /// Records that `tick` was simulated; fails on a desync.
    pub fn advance(&mut self, tick: Tick, checksum: Checksum) -> Result<(), NetError> {
        self.lockstep.advance(tick, checksum)
    }

    /// The game so far as this peer simulated it, for a desync report.
    pub fn report(&self, setup: GameSetup, data: Checksum) -> Replay {
        self.lockstep.report(setup, data)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use oar_core::{Checksum, Tile};
    use oar_sim::{CommandPayload, Sim, UnitId};

    use super::{ClientLobby, HostLobby, Session};
    use crate::lockstep::tests::{DELAY, data, setup};
    use crate::message::NetError;
    use crate::transport::tests::loopback;

    const WAIT: Duration = Duration::from_secs(10);

    fn data_checksum() -> Checksum {
        data().checksum()
    }

    /// A host and two clients in a started game.
    fn started() -> Vec<Session> {
        let mut host = HostLobby::open(
            "host".into(),
            "0.1.0".into(),
            data_checksum(),
            setup(),
            DELAY,
            loopback(),
        )
        .unwrap();
        let addr = host.local_addr().unwrap();
        let mut clients: Vec<ClientLobby> = ["ana", "bo"]
            .iter()
            .map(|n| ClientLobby::join(addr, (*n).into(), "0.1.0".into(), data_checksum()).unwrap())
            .collect();
        let start = Instant::now();
        while !host.full() {
            host.poll().unwrap();
            assert!(start.elapsed() < WAIT, "clients never joined");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(host.names(), ["host", "ana", "bo"]);
        let mut sessions = vec![host.start().unwrap()];
        for mut client in clients.drain(..) {
            while !client.poll().unwrap() {
                assert!(start.elapsed() < WAIT, "the game never started");
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(client.setup(), Some(setup()));
            sessions.push(client.start());
        }
        sessions
    }

    /// Pumps every session and steps each simulation while its next tick is ready.
    fn pump(
        sessions: &mut [Session],
        sims: &mut [Sim],
        checksums: &mut [Vec<Checksum>],
    ) -> Result<(), NetError> {
        for ((session, sim), sums) in sessions
            .iter_mut()
            .zip(sims.iter_mut())
            .zip(checksums.iter_mut())
        {
            session.pump(sim.tick())?;
            while let Some(commands) = session.ready(sim.tick()) {
                let tick = sim.tick();
                let checksum = sim.step(&commands).unwrap();
                sums.push(checksum);
                session.advance(tick, checksum)?;
                session.pump(sim.tick())?;
            }
        }
        Ok(())
    }

    #[test]
    fn three_peers_play_in_lockstep() {
        let mut sessions = started();
        assert_eq!(
            sessions.iter().map(|s| s.player().0).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        let mut sims: Vec<Sim> = (0..3)
            .map(|_| Sim::new(data(), &setup()).unwrap())
            .collect();
        let mut checksums = vec![Vec::new(); 3];
        let walk = |unit, ne| CommandPayload::Move {
            units: vec![UnitId(unit)],
            target: Tile::new(ne, 12).center(),
        };
        for (p, session) in sessions.iter_mut().enumerate() {
            session.queue(walk(
                u32::try_from(p).unwrap(),
                3 + 4 * i32::try_from(p).unwrap(),
            ));
        }
        let start = Instant::now();
        while sims.iter().any(|s| s.tick() < 200) {
            pump(&mut sessions, &mut sims, &mut checksums).unwrap();
            assert!(
                start.elapsed() < WAIT,
                "stuck at ticks {:?}",
                sims.iter().map(Sim::tick).collect::<Vec<_>>()
            );
        }
        let common = checksums.iter().map(Vec::len).min().unwrap();
        assert!(common >= 200);
        for c in &checksums[1..] {
            assert_eq!(c[..common], checksums[0][..common]);
        }
        for p in 0..3 {
            assert!(
                sims[0].unit(UnitId(p)).unwrap().pos.tile().se > 2,
                "unit {p} walked"
            );
        }
    }

    #[test]
    fn clients_with_other_data_are_refused() {
        let mut host = HostLobby::open(
            "host".into(),
            "0.1.0".into(),
            data_checksum(),
            setup(),
            DELAY,
            loopback(),
        )
        .unwrap();
        let mut client = ClientLobby::join(
            host.local_addr().unwrap(),
            "eve".into(),
            "0.1.0".into(),
            Checksum(1),
        )
        .unwrap();
        let start = Instant::now();
        let error = loop {
            host.poll().unwrap();
            match client.poll() {
                Ok(false) => {}
                Ok(true) => panic!("a client with other data joined"),
                Err(e) => break e,
            }
            assert!(start.elapsed() < WAIT, "never refused");
            std::thread::sleep(Duration::from_millis(2));
        };
        assert!(matches!(error, NetError::Rejected(_)), "{error:?}");
        assert_eq!(host.names(), ["host"]);
    }

    #[test]
    fn a_vanished_client_ends_the_game() {
        let mut sessions = started();
        let mut sims: Vec<Sim> = (0..3)
            .map(|_| Sim::new(data(), &setup()).unwrap())
            .collect();
        let mut checksums = vec![Vec::new(); 3];
        for _ in 0..20 {
            pump(&mut sessions, &mut sims, &mut checksums).unwrap();
        }
        drop(sessions.pop());
        sims.pop();
        checksums.pop();
        let start = Instant::now();
        let error = loop {
            if let Err(e) = pump(&mut sessions, &mut sims, &mut checksums) {
                break e;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "nobody noticed");
            std::thread::sleep(Duration::from_millis(2));
        };
        assert!(matches!(error, NetError::Closed(_)), "{error:?}");
    }

    #[test]
    fn a_saved_game_goes_to_every_client_in_parts_and_they_play_on_from_its_tick() {
        // Enough text for several parts, with quotes and a multibyte letter
        // where a part may be cut.
        let text = "(\"naïve\": 1) ".repeat(40_000);
        assert!(text.len() > 3 * super::PART_BYTES);
        assert_eq!(super::split_parts(&text).concat(), text);
        let start_tick = 40;
        let mut host = HostLobby::open_saved(
            "host".into(),
            "0.1.0".into(),
            data_checksum(),
            setup(),
            DELAY,
            loopback(),
            super::Saved {
                tick: start_tick,
                state: &text,
            },
        )
        .unwrap();
        let addr = host.local_addr().unwrap();
        let mut clients: Vec<ClientLobby> = ["ana", "bo"]
            .iter()
            .map(|n| ClientLobby::join(addr, (*n).into(), "0.1.0".into(), data_checksum()).unwrap())
            .collect();
        let begin = Instant::now();
        while !host.full() {
            host.poll().unwrap();
            assert!(begin.elapsed() < WAIT, "clients never joined");
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut sessions = vec![host.start().unwrap()];
        for mut client in clients.drain(..) {
            while !client.poll().unwrap() {
                assert!(begin.elapsed() < WAIT, "the game never started");
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(client.tick(), start_tick);
            assert_eq!(client.snapshot().as_deref(), Some(text.as_str()));
            sessions.push(client.start());
        }
        // Every peer is at the saved tick and plays on.
        let mut sims: Vec<Sim> = (0..3)
            .map(|_| {
                let mut sim = Sim::new(data(), &setup()).unwrap();
                for _ in 0..start_tick {
                    sim.step(&[]).unwrap();
                }
                sim
            })
            .collect();
        let mut checksums = vec![Vec::new(); 3];
        for (p, session) in sessions.iter_mut().enumerate() {
            session.queue(CommandPayload::Move {
                units: vec![UnitId(p as u32)],
                target: Tile::new(10 + p as i32, 12).center(),
            });
        }
        let begin = Instant::now();
        while sims.iter().any(|s| s.tick() < start_tick + 60) {
            pump(&mut sessions, &mut sims, &mut checksums).unwrap();
            assert!(begin.elapsed() < WAIT, "the game stalled");
            std::thread::sleep(Duration::from_millis(2));
        }
        let n = checksums.iter().map(Vec::len).min().unwrap();
        assert!(n >= 60);
        for c in &checksums[1..] {
            assert_eq!(c[..n], checksums[0][..n], "the peers agree");
        }
    }

    #[test]
    fn a_host_that_claims_too_many_parts_is_refused() {
        // A real host never does this; a client must not collect without end.
        let listener = crate::transport::Listener::bind(loopback()).unwrap();
        let addr = listener.local_addr().unwrap();
        let mut client =
            ClientLobby::join(addr, "ana".into(), "0.1.0".into(), data_checksum()).unwrap();
        let begin = Instant::now();
        let link = loop {
            if let Some(link) = listener.try_accept() {
                break link;
            }
            assert!(begin.elapsed() < WAIT);
            std::thread::sleep(Duration::from_millis(2));
        };
        assert!(link.recv_timeout(WAIT).is_some(), "the hello");
        link.send(&crate::message::Message::Welcome {
            player: oar_sim::PlayerId(1),
            setup: setup(),
            delay: DELAY,
            tick: 5,
            snapshot_parts: u32::MAX,
        })
        .unwrap();
        loop {
            match client.poll() {
                Err(NetError::Malformed(_)) => break,
                Err(e) => panic!("unexpected {e:?}"),
                Ok(_) => {}
            }
            assert!(begin.elapsed() < WAIT, "the client took it");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Polls the host and the clients until `done` holds or the time is up.
    fn settle(
        host: &mut HostLobby,
        clients: &mut [ClientLobby],
        done: impl Fn(&HostLobby) -> bool,
    ) {
        let begin = Instant::now();
        while !done(host) {
            host.poll().unwrap();
            for c in clients.iter_mut() {
                c.poll().unwrap();
            }
            assert!(begin.elapsed() < WAIT, "the lobby never settled");
            std::thread::sleep(Duration::from_millis(2));
        }
        // A few more rounds, so that what the host sent arrives.
        for _ in 0..40 {
            host.poll().unwrap();
            for c in clients.iter_mut() {
                c.poll().unwrap();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn clients_see_who_joined_and_their_picks_and_the_game_starts_with_them() {
        use oar_data::CivId;
        let mut host = HostLobby::open(
            "host".into(),
            "0.1.0".into(),
            data_checksum(),
            setup(),
            DELAY,
            loopback(),
        )
        .unwrap();
        let addr = host.local_addr().unwrap();
        let mut clients: Vec<ClientLobby> = ["ana", "bo"]
            .iter()
            .map(|n| ClientLobby::join(addr, (*n).into(), "0.1.0".into(), data_checksum()).unwrap())
            .collect();
        settle(&mut host, &mut clients, |h| h.full());
        for c in &clients {
            assert_eq!(c.names(), ["host", "ana", "bo"]);
        }
        clients[1].pick(CivId(2)).unwrap();
        host.pick(CivId(1));
        settle(&mut host, &mut clients, |h| h.civs()[2] == CivId(2));
        for c in &clients {
            assert_eq!(c.civs(), [CivId(1), CivId(0), CivId(2)]);
        }
        let civs = host.civs().to_vec();
        let mut made = setup();
        made.civs.clone_from(&civs);
        let _host_session = host.start_with(made).unwrap();
        for c in &mut clients {
            let begin = Instant::now();
            while !c.poll().unwrap() {
                assert!(begin.elapsed() < WAIT);
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(c.setup().unwrap().civs, civs, "the picks are in the setup");
        }
    }

    #[test]
    fn a_client_leaving_the_lobby_frees_its_place_for_the_next() {
        let mut host = HostLobby::open(
            "host".into(),
            "0.1.0".into(),
            data_checksum(),
            setup(),
            DELAY,
            loopback(),
        )
        .unwrap();
        let addr = host.local_addr().unwrap();
        let join = |name: &str| {
            ClientLobby::join(addr, name.into(), "0.1.0".into(), data_checksum()).unwrap()
        };
        let mut clients = vec![join("ana"), join("bo")];
        settle(&mut host, &mut clients, |h| h.full());
        let ana = clients.remove(0);
        drop(ana);
        settle(&mut host, &mut clients, |h| h.names().len() == 2);
        assert_eq!(host.names(), ["host", "bo"], "bo moved up");
        assert_eq!(clients[0].player(), Some(oar_sim::PlayerId(1)));
        assert_eq!(clients[0].names(), ["host", "bo"]);
        clients.push(join("cy"));
        settle(&mut host, &mut clients, |h| h.full());
        assert_eq!(host.names(), ["host", "bo", "cy"]);
    }

    #[test]
    fn the_host_changes_the_number_of_players_and_the_map_and_clients_see_it() {
        let mut host = HostLobby::open(
            "host".into(),
            "0.1.0".into(),
            data_checksum(),
            setup(),
            DELAY,
            loopback(),
        )
        .unwrap();
        let addr = host.local_addr().unwrap();
        let mut clients =
            vec![ClientLobby::join(addr, "ana".into(), "0.1.0".into(), data_checksum()).unwrap()];
        settle(&mut host, &mut clients, |h| h.names().len() == 2);
        assert_eq!(clients[0].slots(), 3);
        assert!(!host.set_slots(1), "at least two players");
        assert!(host.set_slots(5));
        host.set_map("arabia".into());
        settle(&mut host, &mut clients, |h| h.slots() == 5);
        assert_eq!(clients[0].slots(), 5);
        assert_eq!(clients[0].map(), "arabia");
        assert_eq!(clients[0].civs().len(), 5);
        assert!(!host.full());
        // Not below the players who joined.
        assert!(!host.set_slots(1));
        assert!(host.set_slots(2));
        assert!(host.full(), "two places, two players");
    }
}
