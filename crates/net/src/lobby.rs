//! The lobby handshake: clients ask the host to join and get a player slot
//! and the game setup, or a reason why not.

use oar_core::Checksum;
use oar_sim::{GameSetup, PlayerId, Tick};

use crate::message::{Message, PROTOCOL_VERSION};

/// The host's side of the lobby; the host plays player 0.
#[derive(Debug)]
pub struct Host {
    data: Checksum,
    setup: GameSetup,
    delay: Tick,
    /// Player names by slot, the host's first.
    names: Vec<String>,
}

impl Host {
    /// A lobby for `setup` hosted by `name`, open to clients with game data matching `data`.
    pub fn new(name: String, data: Checksum, setup: GameSetup, delay: Tick) -> Host {
        Host {
            data,
            setup,
            delay,
            names: vec![name],
        }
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
        } = message
        else {
            return reject("expected a hello");
        };
        if version != PROTOCOL_VERSION {
            return reject("different game version");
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
        }
    }

    /// Whether every player slot is taken.
    pub fn full(&self) -> bool {
        self.names.len() >= usize::from(self.setup.players)
    }

    /// Player names by slot.
    pub fn names(&self) -> &[String] {
        &self.names
    }
}

/// A client's request to join, with its name and game data checksum.
pub fn client_hello(name: String, data: Checksum) -> Message {
    Message::Hello {
        version: PROTOCOL_VERSION,
        data,
        name,
    }
}

#[cfg(test)]
mod tests {
    use oar_core::Checksum;
    use oar_sim::PlayerId;

    use super::{Host, client_hello};
    use crate::lockstep::tests::{DELAY, setup};
    use crate::message::{Message, PROTOCOL_VERSION};

    const DATA: Checksum = Checksum(0xda7a);

    #[test]
    fn matching_clients_get_the_next_slot() {
        let mut host = Host::new("host".into(), DATA, setup(), DELAY);
        for p in 1..3 {
            assert!(!host.full());
            let welcome = host.hello(client_hello(format!("p{p}"), DATA));
            assert_eq!(
                welcome,
                Message::Welcome {
                    player: PlayerId(p),
                    setup: setup(),
                    delay: DELAY
                }
            );
        }
        assert!(host.full());
        assert_eq!(host.names(), ["host", "p1", "p2"]);
    }

    #[test]
    fn mismatched_or_surplus_clients_are_rejected() {
        let mut host = Host::new("host".into(), DATA, setup(), DELAY);
        let rejected = |m: Message| matches!(m, Message::Reject { .. });
        assert!(rejected(
            host.hello(client_hello("other data".into(), Checksum(1)))
        ));
        let old = Message::Hello {
            version: PROTOCOL_VERSION + 1,
            data: DATA,
            name: "new".into(),
        };
        assert!(rejected(host.hello(old)));
        assert!(rejected(host.hello(Message::Start)), "not a hello");
        assert!(!host.full(), "rejected clients take no slot");
        host.hello(client_hello("a".into(), DATA));
        host.hello(client_hello("b".into(), DATA));
        assert!(
            rejected(host.hello(client_hello("c".into(), DATA))),
            "the game is full"
        );
    }
}
