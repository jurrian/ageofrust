//! The lobby handshake: clients ask the host to join and get a player slot
//! and the game setup, or a reason why not.

use oar_core::Checksum;
use oar_data::CivId;
use oar_sim::{GameSetup, PlayerId, Tick};

use crate::message::{Message, PROTOCOL_VERSION};

/// The host's side of the lobby; the host plays player 0.
#[derive(Debug)]
pub struct Host {
    /// The host's game version.
    game_version: String,
    data: Checksum,
    setup: GameSetup,
    delay: Tick,
    /// The tick and state of a saved game being continued.
    snapshot: Option<(Tick, Vec<String>)>,
    /// Player names by slot, the host's first.
    names: Vec<String>,
    /// The civilisation of every slot: the players' choices, and for the
    /// open slots what the setup has.
    civs: Vec<CivId>,
    /// How many players the game is for.
    slots: u8,
    /// The map the host chose; the game gives it meaning.
    map: String,
}

impl Host {
    /// A lobby for `setup` hosted by `name`, open to clients with game data matching `data`.
    pub fn new(
        name: String,
        game_version: String,
        data: Checksum,
        setup: GameSetup,
        delay: Tick,
    ) -> Host {
        Host {
            game_version,
            data,
            civs: setup.civs.clone(),
            slots: setup.players,
            map: String::new(),
            setup,
            delay,
            snapshot: None,
            names: vec![name],
        }
    }

    /// Makes the lobby one for a saved game: every client gets the state of
    /// tick `tick`, in `parts`, and continues from there.
    pub fn with_snapshot(mut self, tick: Tick, parts: Vec<String>) -> Host {
        self.snapshot = Some((tick, parts));
        self
    }

    /// The parts of the saved state to send after a welcome.
    pub fn snapshot_parts(&self) -> Option<&[String]> {
        self.snapshot.as_ref().map(|(_, parts)| parts.as_slice())
    }

    /// Answers a client's message: a [`Message::Welcome`] with the next free
    /// slot, or a [`Message::Reject`] saying why not.
    pub fn hello(&mut self, message: Message) -> Message {
        let reject = |reason: &str| Message::Reject {
            reason: reason.into(),
        };
        let Message::Hello {
            version,
            data,
            name,
            game_version,
        } = message
        else {
            return reject("expected a hello");
        };
        if version != PROTOCOL_VERSION {
            return reject("different game version");
        }
        // Lockstep needs the same simulation, which a patch release can
        // change, so the versions must match in all three numbers. The build
        // number is not compared.
        if release(&game_version) != release(&self.game_version) {
            return reject(&format!(
                "different game version: you have {}, the host has {}",
                shown(&game_version),
                shown(&self.game_version)
            ));
        }
        if data != self.data {
            return reject("different game data");
        }
        if self.full() {
            return reject("the game is full");
        }
        let player = PlayerId(u8::try_from(self.names.len()).expect("fewer than 256 players"));
        self.names.push(name);
        Message::Welcome {
            player,
            setup: self.setup.clone(),
            delay: self.delay,
            tick: self.snapshot.as_ref().map_or(0, |(t, _)| *t),
            snapshot_parts: self
                .snapshot
                .as_ref()
                .map_or(0, |(_, p)| u32::try_from(p.len()).unwrap_or(u32::MAX)),
        }
    }

    /// A player chooses a civilisation; false for a slot nobody holds.
    pub fn pick(&mut self, player: PlayerId, civ: CivId) -> bool {
        let slot = usize::from(player.0);
        // The civilisations of a saved game are the save's.
        if slot >= self.names.len() || self.snapshot.is_some() {
            return false;
        }
        self.civs[slot] = civ;
        true
    }

    /// A player leaves: the players after them move up a slot, and the slot
    /// at the end is open again with the civilisation the setup gave it.
    pub fn leave(&mut self, player: PlayerId) {
        let slot = usize::from(player.0);
        if slot == 0 || slot >= self.names.len() {
            return;
        }
        self.names.remove(slot);
        self.civs.remove(slot);
        let open = self.names.len();
        self.civs.truncate(open);
        for i in open..usize::from(self.slots) {
            self.civs
                .push(self.setup.civs.get(i).copied().unwrap_or(CivId(0)));
        }
    }

    /// How many players the game is for.
    pub fn slots(&self) -> u8 {
        self.slots
    }

    /// Changes the number of players, not below the players who joined or 2;
    /// the slots that appear take the civilisation the setup gave them, else
    /// the first. Refused for a saved game.
    pub fn set_slots(&mut self, slots: u8) -> bool {
        if self.snapshot.is_some() || slots < 2 || usize::from(slots) < self.names.len() {
            return false;
        }
        self.slots = slots;
        let wanted = usize::from(slots);
        self.civs.truncate(wanted);
        while self.civs.len() < wanted {
            let i = self.civs.len();
            self.civs
                .push(self.setup.civs.get(i).copied().unwrap_or(CivId(0)));
        }
        true
    }

    /// The map the host chose.
    pub fn map(&self) -> &str {
        &self.map
    }

    /// Chooses the map.
    pub fn set_map(&mut self, map: String) {
        self.map = map;
    }

    /// The civilisation of every slot.
    pub fn civs(&self) -> &[CivId] {
        &self.civs
    }

    /// Whether every player slot is taken.
    pub fn full(&self) -> bool {
        self.names.len() >= usize::from(self.slots)
    }

    /// Player names by slot.
    pub fn names(&self) -> &[String] {
        &self.names
    }
}

/// The `major.minor.patch` of a version, without the build number.
fn release(version: &str) -> &str {
    version.split('+').next().unwrap_or("")
}

/// A version for a message to the player.
fn shown(version: &str) -> &str {
    if version.is_empty() {
        "an unknown version"
    } else {
        release(version)
    }
}

/// A client's request to join, with its name, game version and game data checksum.
pub fn client_hello(name: String, game_version: String, data: Checksum) -> Message {
    Message::Hello {
        version: PROTOCOL_VERSION,
        data,
        name,
        game_version,
    }
}

#[cfg(test)]
mod tests {
    use oar_core::Checksum;
    use oar_data::CivId;
    use oar_sim::PlayerId;

    use super::{Host, client_hello};
    use crate::lockstep::tests::{DELAY, setup};
    use crate::message::{Message, PROTOCOL_VERSION};

    const DATA: Checksum = Checksum(0xda7a);
    const VERSION: &str = "0.16.0+10.abcdef";

    #[test]
    fn matching_clients_get_the_next_slot() {
        let mut host = Host::new("host".into(), VERSION.into(), DATA, setup(), DELAY);
        for p in 1..3 {
            assert!(!host.full());
            let welcome = host.hello(client_hello(format!("p{p}"), VERSION.into(), DATA));
            assert_eq!(
                welcome,
                Message::Welcome {
                    player: PlayerId(p),
                    setup: setup(),
                    delay: DELAY,
                    tick: 0,
                    snapshot_parts: 0,
                }
            );
        }
        assert!(host.full());
        assert_eq!(host.names(), ["host", "p1", "p2"]);
    }

    #[test]
    fn mismatched_or_surplus_clients_are_rejected() {
        let mut host = Host::new("host".into(), VERSION.into(), DATA, setup(), DELAY);
        let rejected = |m: Message| matches!(m, Message::Reject { .. });
        assert!(rejected(host.hello(client_hello(
            "other data".into(),
            VERSION.into(),
            Checksum(1)
        ))));
        let old = Message::Hello {
            version: PROTOCOL_VERSION + 1,
            data: DATA,
            name: "new".into(),
            game_version: VERSION.into(),
        };
        assert!(rejected(host.hello(old)));
        assert!(
            rejected(host.hello(Message::Pick { civ: CivId(0) })),
            "not a hello"
        );
        assert!(!host.full(), "rejected clients take no slot");
        host.hello(client_hello("a".into(), VERSION.into(), DATA));
        host.hello(client_hello("b".into(), VERSION.into(), DATA));
        assert!(
            rejected(host.hello(client_hello("c".into(), VERSION.into(), DATA))),
            "the game is full"
        );
    }

    fn reason(m: Message) -> String {
        match m {
            Message::Reject { reason } => reason,
            other => panic!("expected a rejection, got {other:?}"),
        }
    }

    #[test]
    fn another_patch_release_is_refused_with_both_versions() {
        let mut host = Host::new("host".into(), VERSION.into(), DATA, setup(), DELAY);
        let said = reason(host.hello(client_hello("a".into(), "0.16.1+3.fedcba".into(), DATA)));
        assert!(said.contains("0.16.1") && said.contains("0.16.0"), "{said}");
        assert!(
            !said.contains("abcdef"),
            "build numbers are not shown: {said}"
        );
        assert!(!host.full() && host.names().len() == 1, "no slot taken");
    }

    #[test]
    fn the_same_release_from_another_build_joins() {
        let mut host = Host::new("host".into(), VERSION.into(), DATA, setup(), DELAY);
        let m = host.hello(client_hello("a".into(), "0.16.0+99.123456".into(), DATA));
        assert!(matches!(m, Message::Welcome { .. }), "{m:?}");
    }

    #[test]
    fn a_client_that_sends_no_version_is_refused() {
        let mut host = Host::new("host".into(), VERSION.into(), DATA, setup(), DELAY);
        let said = reason(host.hello(client_hello("a".into(), String::new(), DATA)));
        assert!(said.contains("unknown version"), "{said}");
    }

    #[test]
    fn players_pick_civilisations_and_leaving_moves_the_others_up() {
        let mut host = Host::new("host".into(), VERSION.into(), DATA, setup(), DELAY);
        host.hello(client_hello("a".into(), VERSION.into(), DATA));
        host.hello(client_hello("b".into(), VERSION.into(), DATA));
        assert!(host.pick(PlayerId(0), CivId(5)));
        assert!(host.pick(PlayerId(2), CivId(7)));
        assert_eq!(host.civs(), [CivId(5), CivId(0), CivId(7)]);
        // `a` leaves: `b` is player 1 now, and the last slot is open again.
        host.leave(PlayerId(1));
        assert_eq!(host.names(), ["host", "b"]);
        assert_eq!(host.civs(), [CivId(5), CivId(7), CivId(0)]);
        assert!(!host.full());
        assert!(!host.pick(PlayerId(2), CivId(1)), "nobody holds slot 2");
        host.leave(PlayerId(0));
        assert_eq!(host.names().len(), 2, "the host cannot leave its own lobby");
    }

    #[test]
    fn a_saved_game_keeps_the_civilisations_it_has() {
        let mut host = Host::new("host".into(), VERSION.into(), DATA, setup(), DELAY)
            .with_snapshot(10, vec!["x".into()]);
        host.hello(client_hello("a".into(), VERSION.into(), DATA));
        assert!(!host.pick(PlayerId(1), CivId(4)));
        assert_eq!(host.civs(), setup().civs.as_slice());
    }

    #[test]
    fn the_places_grow_and_shrink_with_the_players_who_joined_kept() {
        let mut host = Host::new("host".into(), VERSION.into(), DATA, setup(), DELAY);
        host.hello(client_hello("a".into(), VERSION.into(), DATA));
        host.pick(PlayerId(1), CivId(6));
        assert!(!host.set_slots(1) && !host.set_slots(0));
        assert!(host.set_slots(6));
        assert_eq!(host.civs().len(), 6);
        assert_eq!(host.civs()[1], CivId(6), "a pick stays");
        assert!(host.set_slots(2));
        assert_eq!(host.civs(), [CivId(0), CivId(6)]);
        assert!(host.full());
        let mut saved =
            Host::new("host".into(), VERSION.into(), DATA, setup(), DELAY).with_snapshot(5, vec![]);
        assert!(!saved.set_slots(4), "a saved game has its players");
    }
}
