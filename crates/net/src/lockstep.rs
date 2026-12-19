//! Lockstep: every peer simulates a tick only once it holds every player's
//! input for it; local commands execute `delay` ticks after they are given.

use std::collections::BTreeMap;

use oar_core::Checksum;
use oar_sim::replay::{CHECKSUM_INTERVAL, REPLAY_FORMAT, Replay};
use oar_sim::{Command, CommandPayload, GameSetup, PlayerId, Tick};

use crate::message::{NetError, TickInput};

/// One peer's view of the lockstep: its unsent commands and every player's
/// inputs for the ticks not simulated yet.
#[derive(Debug)]
pub struct Lockstep {
    player: PlayerId,
    players: u8,
    delay: Tick,
    /// The tick the game started from: 0, or the tick of a loaded save.
    start: Tick,
    /// Local commands not sent yet.
    queued: Vec<CommandPayload>,
    /// The next tick to send local input for.
    next_send: Tick,
    /// The next tick to simulate.
    next_tick: Tick,
    /// The next tick due from each player.
    expected: Vec<Tick>,
    /// Inputs for ticks from `next_tick` on, one slot per player.
    inputs: BTreeMap<Tick, Vec<Option<Vec<CommandPayload>>>>,
    /// Every command simulated so far, in order.
    history: Vec<Command>,
    /// Local checksums after every [`CHECKSUM_INTERVAL`] ticks, as replays store them.
    checksums: Vec<(Tick, Checksum)>,
    /// The checksum after the last simulated tick.
    last: Option<Checksum>,
    /// The latest local checkpoint, not sent yet.
    unsent: Option<(Tick, Checksum)>,
    /// Other players' checkpoints this peer has not reached yet.
    remote: BTreeMap<Tick, Vec<(PlayerId, Checksum)>>,
}

impl Lockstep {
    /// The lockstep of `player` in a game of `players` with an input delay
    /// of `delay` ticks; ticks before `delay` have no commands.
    pub fn new(player: PlayerId, players: u8, delay: Tick) -> Lockstep {
        Lockstep::starting_at(player, players, delay, 0)
    }

    /// Like [`Lockstep::new`] for a game that continues a save made at tick
    /// `start`: the first `delay` ticks from there have no commands.
    pub fn starting_at(player: PlayerId, players: u8, delay: Tick, start: Tick) -> Lockstep {
        assert!(player.0 < players, "the local player is in the game");
        Lockstep {
            player,
            players,
            delay,
            start,
            queued: Vec::new(),
            next_send: start + delay,
            next_tick: start,
            expected: vec![start + delay; usize::from(players)],
            inputs: BTreeMap::new(),
            history: Vec::new(),
            checksums: Vec::new(),
            last: None,
            unsent: None,
            remote: BTreeMap::new(),
        }
    }

    /// The local player.
    pub fn player(&self) -> PlayerId {
        self.player
    }

    /// Gives a local command; it goes out with the next input.
    pub fn queue(&mut self, payload: CommandPayload) {
        self.queued.push(payload);
    }

    /// The local input due while simulating `sim_tick`, for every other peer;
    /// `None` when it went out already.
    pub fn outgoing(&mut self, sim_tick: Tick) -> Option<TickInput> {
        let tick = sim_tick + self.delay;
        if tick < self.next_send {
            return None;
        }
        assert_eq!(tick, self.next_send, "the simulation skipped a tick");
        self.next_send += 1;
        let commands = std::mem::take(&mut self.queued);
        let (player, slot) = (self.player, self.slot(tick));
        slot[usize::from(player.0)] = Some(commands.clone());
        Some(TickInput {
            tick,
            player,
            commands,
            checksum: self.unsent.take(),
        })
    }

    /// Takes in another player's input.
    pub fn receive(&mut self, input: TickInput) -> Result<(), NetError> {
        let (tick, player) = (input.tick, input.player);
        if player.0 >= self.players {
            return Err(NetError::UnknownPlayer(player));
        }
        if tick < self.next_tick.max(self.start + self.delay) {
            return Err(NetError::Late { tick, player });
        }
        // A peer never receives its own input: one claiming to be is a duplicate.
        if player == self.player {
            return Err(NetError::Duplicate { tick, player });
        }
        let expected = &mut self.expected[usize::from(player.0)];
        if tick < *expected {
            return Err(NetError::Duplicate { tick, player });
        }
        if tick > *expected {
            let expected = *expected;
            return Err(NetError::OutOfOrder {
                tick,
                expected,
                player,
            });
        }
        *expected += 1;
        self.slot(tick)[usize::from(player.0)] = Some(input.commands);
        if let Some((at, checksum)) = input.checksum {
            if at == 0 || !at.is_multiple_of(CHECKSUM_INTERVAL) {
                return Err(NetError::Malformed(format!(
                    "checksum for tick {at}, not a checkpoint"
                )));
            }
            self.remote.entry(at).or_default().push((player, checksum));
            self.compare()?;
        }
        Ok(())
    }

    /// The commands of `tick`, in player order, once every player's input is in.
    pub fn ready(&self, tick: Tick) -> Option<Vec<Command>> {
        if tick < self.start + self.delay {
            return Some(Vec::new());
        }
        let slots = self.inputs.get(&tick)?;
        let mut commands = Vec::new();
        for (p, slot) in slots.iter().enumerate() {
            let player = PlayerId(u8::try_from(p).expect("fewer than 256 players"));
            commands.extend(slot.as_ref()?.iter().map(|payload| Command {
                tick,
                player,
                payload: payload.clone(),
            }));
        }
        Some(commands)
    }

    /// Records that `tick` was simulated, ending in `checksum`; fails if a
    /// checkpoint differs from another player's.
    pub fn advance(&mut self, tick: Tick, checksum: Checksum) -> Result<(), NetError> {
        assert_eq!(tick, self.next_tick, "ticks are simulated in order");
        let commands = self.ready(tick).expect("only ready ticks are simulated");
        self.history.extend(commands);
        self.inputs.remove(&tick);
        self.next_tick += 1;
        self.last = Some(checksum);

        let after = tick + 1;
        if after.is_multiple_of(CHECKSUM_INTERVAL) {
            self.checksums.push((after, checksum));
            self.unsent = Some((after, checksum));
        }
        self.compare()
    }

    /// The game so far as this peer simulated it, for a desync report.
    pub fn report(&self, setup: GameSetup, data: Checksum) -> Replay {
        let mut checksums = self.checksums.clone();
        if let Some(last) = self.last
            && checksums.last().is_none_or(|&(t, _)| t != self.next_tick)
        {
            checksums.push((self.next_tick, last));
        }
        Replay {
            format: REPLAY_FORMAT,
            data,
            setup,
            ticks: self.next_tick,
            commands: self.history.clone(),
            checksums,
        }
    }

    /// Checks other players' checkpoints this peer has reached, then forgets them.
    fn compare(&mut self) -> Result<(), NetError> {
        while let Some(entry) = self.remote.first_entry() {
            let tick = *entry.key();
            if tick > self.next_tick {
                break;
            }
            let (_, local) = *self
                .checksums
                .iter()
                .rfind(|(t, _)| *t == tick)
                .expect("every checkpoint reached is stored");
            for (player, remote) in entry.remove() {
                if remote != local {
                    return Err(NetError::Desync {
                        tick,
                        player,
                        local,
                        remote,
                    });
                }
            }
        }
        Ok(())
    }

    fn slot(&mut self, tick: Tick) -> &mut Vec<Option<Vec<CommandPayload>>> {
        let players = usize::from(self.players);
        self.inputs
            .entry(tick)
            .or_insert_with(|| vec![None; players])
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;

    use oar_core::{Checksum, Tile};
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};
    use oar_sim::{Command, CommandPayload, GameSetup, Map, PlayerId, Sim, StartUnit, UnitId};

    use super::Lockstep;
    use crate::message::{NetError, TickInput};

    pub(crate) const DELAY: u64 = 4;

    pub(crate) fn data() -> Arc<GameData> {
        Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap())
    }

    /// Three players with a villager each: player p owns unit p.
    pub(crate) fn setup() -> GameSetup {
        let villager = |p: u8, ne| StartUnit {
            owner: Some(PlayerId(p)),
            unit_type: UnitTypeId(0),
            pos: Tile::new(ne, 2).center(),
        };
        GameSetup {
            seed: 29,
            players: 3,
            resources: [0; 4],
            civs: vec![CivId(0); 3],
            map: Map::new(16, 16, TerrainId(0)),
            units: vec![villager(0, 2), villager(1, 6), villager(2, 10)],
        }
    }

    /// A peer: its simulation, its lockstep and the inputs delivered to it.
    pub(crate) struct Peer {
        pub(crate) sim: Sim,
        pub(crate) lockstep: Lockstep,
        pub(crate) inbox: VecDeque<TickInput>,
        pub(crate) checksums: Vec<Checksum>,
        /// Whether it still sends and simulates.
        pub(crate) running: bool,
        /// Commands it applies to its own next step without sending them.
        pub(crate) tamper: Vec<CommandPayload>,
    }

    pub(crate) fn peers() -> Vec<Peer> {
        let setup = setup();
        (0..setup.players)
            .map(|p| Peer {
                sim: Sim::new(data(), &setup).unwrap(),
                lockstep: Lockstep::new(PlayerId(p), setup.players, DELAY),
                inbox: VecDeque::new(),
                checksums: Vec::new(),
                running: true,
                tamper: Vec::new(),
            })
            .collect()
    }

    /// Every running peer sends its due input to all others, takes in its inbox
    /// and simulates the next tick if it can.
    pub(crate) fn round(peers: &mut [Peer]) -> Result<(), NetError> {
        for i in 0..peers.len() {
            if !peers[i].running {
                continue;
            }
            let tick = peers[i].sim.tick();
            if let Some(input) = peers[i].lockstep.outgoing(tick) {
                for (j, other) in peers.iter_mut().enumerate() {
                    if j != i {
                        other.inbox.push_back(input.clone());
                    }
                }
            }
        }
        for peer in peers.iter_mut().filter(|p| p.running) {
            while let Some(input) = peer.inbox.pop_front() {
                peer.lockstep.receive(input)?;
            }
            let tick = peer.sim.tick();
            if let Some(mut commands) = peer.lockstep.ready(tick) {
                // Player 0's unit, so the command is valid and changes the state.
                for payload in peer.tamper.drain(..) {
                    commands.push(Command {
                        tick,
                        player: PlayerId(0),
                        payload,
                    });
                }
                let checksum = peer.sim.step(&commands).unwrap();
                peer.checksums.push(checksum);
                peer.lockstep.advance(tick, checksum)?;
            }
        }
        Ok(())
    }

    pub(crate) fn walk(unit: u32, ne: i32) -> CommandPayload {
        CommandPayload::Move {
            units: vec![UnitId(unit)],
            target: Tile::new(ne, 12).center(),
        }
    }

    #[test]
    fn peers_agree_on_every_tick() {
        let mut peers = peers();
        for r in 0..200 {
            if r == 10 {
                peers[0].lockstep.queue(walk(0, 3));
                peers[2].lockstep.queue(walk(2, 9));
            }
            if r == 50 {
                peers[1].lockstep.queue(walk(1, 7));
            }
            round(&mut peers).unwrap();
        }
        assert!(peers[0].checksums.len() >= 190);
        for p in &peers[1..] {
            assert_eq!(p.checksums, peers[0].checksums);
        }
        for (id, p) in [(0, 0), (1, 1), (2, 2)] {
            assert!(
                peers[p].sim.unit(UnitId(id)).unwrap().pos.tile().se > 2,
                "unit {id} walked"
            );
        }
    }

    #[test]
    fn commands_execute_after_the_input_delay() {
        let mut peers = peers();
        while peers[0].sim.tick() < 10 {
            round(&mut peers).unwrap();
        }
        peers[0].lockstep.queue(walk(0, 3));
        while peers[0].sim.tick() < 10 + DELAY {
            round(&mut peers).unwrap();
            assert!(
                !peers[0].sim.unit(UnitId(0)).unwrap().is_moving(),
                "tick {}",
                peers[0].sim.tick()
            );
        }
        round(&mut peers).unwrap();
        assert!(peers[0].sim.unit(UnitId(0)).unwrap().is_moving());
    }

    #[test]
    fn a_silent_peer_stalls_everyone() {
        let mut peers = peers();
        while peers[2].sim.tick() < 30 {
            round(&mut peers).unwrap();
        }
        peers[2].running = false;
        for _ in 0..100 {
            round(&mut peers).unwrap();
        }
        // Player 2 sent inputs up to tick 30 + DELAY - 1: everyone stops before the next.
        let stalled = 30 + DELAY;
        for p in &peers[..2] {
            assert_eq!(p.sim.tick(), stalled);
            assert!(p.lockstep.ready(stalled).is_none());
        }
    }

    #[test]
    fn desyncs_are_caught_at_the_next_checkpoint() {
        let mut peers = peers();
        while peers[1].sim.tick() < 25 {
            round(&mut peers).unwrap();
        }
        peers[1].tamper.push(walk(0, 3));
        let error = loop {
            match round(&mut peers) {
                Ok(()) => assert!(peers[0].sim.tick() <= 41, "no desync found by tick 41"),
                Err(e) => break e,
            }
        };
        let NetError::Desync {
            tick,
            local,
            remote,
            ..
        } = error
        else {
            panic!("{error:?}")
        };
        assert_eq!(tick, 40, "the first checkpoint after tick 25");
        assert_ne!(local, remote);
    }

    #[test]
    fn skipped_ticks_are_errors() {
        let mut lockstep = Lockstep::new(PlayerId(0), 2, DELAY);
        let input = |tick| TickInput {
            tick,
            player: PlayerId(1),
            commands: Vec::new(),
            checksum: None,
        };
        assert_eq!(lockstep.receive(input(DELAY)), Ok(()));
        assert_eq!(
            lockstep.receive(input(DELAY + 2)),
            Err(NetError::OutOfOrder {
                tick: DELAY + 2,
                expected: DELAY + 1,
                player: PlayerId(1)
            })
        );
    }

    #[test]
    fn bad_inputs_are_errors() {
        let mut peers = peers();
        for _ in 0..10 {
            round(&mut peers).unwrap();
        }
        let input = |tick, player| TickInput {
            tick,
            player: PlayerId(player),
            commands: Vec::new(),
            checksum: None,
        };
        let lockstep = &mut peers[0].lockstep;
        assert_eq!(
            lockstep.receive(input(2, 1)),
            Err(NetError::Late {
                tick: 2,
                player: PlayerId(1)
            })
        );
        assert_eq!(
            lockstep.receive(input(30, 7)),
            Err(NetError::UnknownPlayer(PlayerId(7)))
        );
        let next = peers[1].sim.tick() + DELAY;
        let lockstep = &mut peers[0].lockstep;
        assert_eq!(lockstep.receive(input(next, 1)), Ok(()));
        assert_eq!(
            lockstep.receive(input(next, 1)),
            Err(NetError::Duplicate {
                tick: next,
                player: PlayerId(1)
            })
        );
        assert_eq!(
            lockstep.receive(input(next + 5, 0)),
            Err(NetError::Duplicate {
                tick: next + 5,
                player: PlayerId(0)
            }),
            "a peer's own inputs never come back"
        );
    }
}
