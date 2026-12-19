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

/// The host's lobby: accepts clients until every player slot is taken.
#[derive(Debug)]
pub struct HostLobby {
    host: Host,
    listener: Listener,
    setup: GameSetup,
    delay: Tick,
    /// Connected clients that have not said hello yet.
    pending: Vec<Link>,
    /// Welcomed clients, in player order from player 1.
    players: Vec<Link>,
}

impl HostLobby {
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
            pending: Vec::new(),
            players: Vec::new(),
        })
    }

    /// The address clients connect to.
    pub fn local_addr(&self) -> Result<SocketAddr, NetError> {
        self.listener.local_addr()
    }

    /// Accepts new clients and answers their hellos; fails if a welcomed client leaves.
    pub fn poll(&mut self) -> Result<(), NetError> {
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
                        self.players.push(link);
                    }
                }
                // A stranger whose connection fails never joined.
                Some(Err(_)) => {}
            }
        }
        self.pending = waiting;
        for link in &self.players {
            match link.try_recv() {
                None => {}
                Some(Ok(m)) => return Err(NetError::Malformed(format!("{m:?} in the lobby"))),
                Some(Err(e)) => return Err(e),
            }
        }
        Ok(())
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
        assert!(self.full(), "games start with every player");
        for link in &self.players {
            link.send(&Message::Start)?;
        }
        let links = self
            .players
            .into_iter()
            .enumerate()
            .map(|(i, link)| (client_player(i), link))
            .collect();
        Ok(Session {
            lockstep: Lockstep::new(PlayerId(0), self.setup.players, self.delay),
            links,
            host: true,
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
    welcome: Option<(PlayerId, GameSetup, Tick)>,
    started: bool,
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
                    },
                    None,
                ) => self.welcome = Some((player, setup, delay)),
                (Message::Reject { reason }, None) => return Err(NetError::Rejected(reason)),
                (Message::Start, Some(_)) => self.started = true,
                (m, _) => return Err(NetError::Malformed(format!("{m:?} in the lobby"))),
            }
        }
        Ok(self.started)
    }

    /// The local player, once welcomed.
    pub fn player(&self) -> Option<PlayerId> {
        self.welcome.as_ref().map(|w| w.0)
    }

    /// The game to play, once welcomed.
    pub fn setup(&self) -> Option<&GameSetup> {
        self.welcome.as_ref().map(|w| &w.1)
    }

    /// The game's session; [`ClientLobby::poll`] must have returned true.
    pub fn start(self) -> Session {
        assert!(self.started, "the host started the game");
        let (player, setup, delay) = self.welcome.expect("started games were welcomed");
        Session {
            lockstep: Lockstep::new(player, setup.players, delay),
            links: vec![(PlayerId(0), self.link)],
            host: false,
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
    /// Keeps the host's connections open.
    _listener: Option<Listener>,
}

impl Session {
    /// The local player.
    pub fn player(&self) -> PlayerId {
        self.lockstep.player()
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
                let Message::Tick(input) = message? else {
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
            assert_eq!(client.setup(), Some(&setup()));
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
}
