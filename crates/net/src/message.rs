//! The messages peers exchange, and their wire format.
//!
//! Messages travel as RON text: at 20 tick messages per second per player
//! the size does not matter, and readable messages help debugging. Only
//! [`encode`] and [`decode`] know the format.

use std::fmt;

use oar_core::Checksum;
use oar_data::CivId;
use oar_sim::{CommandPayload, GameSetup, PlayerId, Tick};
use serde::{Deserialize, Serialize};

/// Version of the messages and their meaning; peers must match exactly.
///
/// Raise it in any release that changes a message, adds a command, or changes
/// what the simulation does: peers on different releases would start together
/// and then drift apart. 2: `Reseed`, and gatherers keep to sites they may use.
/// 3: `Garrison` and `Ungarrison`. 82: the Town Center's bell and back to work.
/// 83: the computer player's difficulty. 84: units take square room. 85: arrows
/// fly their own arcs and volleys spread. 86: civilians walk away when hit.
/// 87: lumberjacks look for the next tree near their camp. 88: farms, gather
/// points and the Market's shared prices. 89: the Town Center's arrows, a built
/// one stands as `town_center`, and a decided match stops. 90: the computer
/// player, which every peer runs, goes for the win. 91: new units work at their
/// gather point. 92: the computer
/// player rings its town bell and resigns. 93: idle monks heal.
pub const PROTOCOL_VERSION: u32 = 93;

/// A message between peers.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Message {
    /// A client asks the host to join.
    Hello {
        /// The client's [`PROTOCOL_VERSION`].
        version: u32,
        /// Checksum of the client's game data.
        data: Checksum,
        /// The player's display name.
        name: String,
        /// The client's game version, `major.minor.patch` and a build number
        /// (empty from a client that predates this field).
        #[serde(default)]
        game_version: String,
    },
    /// The host accepts a client.
    Welcome {
        /// The client's player slot.
        player: PlayerId,
        /// The game to play.
        setup: GameSetup,
        /// Input delay in ticks.
        delay: u64,
        /// The tick the game continues from, when it is a saved game; 0 for a
        /// new one.
        #[serde(default)]
        tick: Tick,
        /// How many [`Message::Snapshot`] parts follow, when it is a saved
        /// game; 0 for a new one.
        #[serde(default)]
        snapshot_parts: u32,
    },
    /// One part of the saved game's state, which the host sends after the
    /// welcome: the parts joined are the text of the save.
    Snapshot {
        /// Which part, from 0.
        index: u32,
        /// The text of this part.
        text: String,
    },
    /// The host refuses a client.
    Reject {
        /// Why, for the player to read.
        reason: String,
    },
    /// The lobby as it is now, which the host sends to every client after a
    /// welcome and whenever it changes.
    Lobby {
        /// The receiving client's own player slot (it changes when a player
        /// before it leaves).
        player: PlayerId,
        /// The players who joined, by slot, the host's first.
        names: Vec<String>,
        /// The civilisation of each slot, taken ones and open ones.
        civs: Vec<CivId>,
        /// How many players the game is for.
        #[serde(default)]
        slots: u8,
        /// The map the host chose.
        #[serde(default)]
        map: String,
    },
    /// A client chooses its civilisation.
    Pick {
        /// The civilisation.
        civ: CivId,
    },
    /// The host starts the game, with the setup it made from the lobby: the
    /// players, their civilisations, the map.
    Start {
        /// The game to play.
        setup: GameSetup,
    },
    /// One player's input for one tick.
    Tick(TickInput),
    /// A chat line, which is no part of the simulation: it changes no state
    /// and no checksum. A client sends it to the host, which forwards it.
    Chat {
        /// The sender.
        player: PlayerId,
        /// What they typed.
        text: String,
    },
}

/// One player's commands for one tick, sent for every tick, empty or not.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TickInput {
    /// The tick the commands execute on.
    pub tick: Tick,
    /// The sending player.
    pub player: PlayerId,
    /// The commands, in the order the player gave them.
    pub commands: Vec<CommandPayload>,
    /// The sender's state checksum after an earlier checkpoint tick, if one is due.
    pub checksum: Option<(Tick, Checksum)>,
}

/// What went wrong between peers; every one ends the game.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NetError {
    /// A message could not be decoded.
    Malformed(String),
    /// An input for a tick that holds one from this player already.
    Duplicate {
        /// The tick.
        tick: Tick,
        /// The sender.
        player: PlayerId,
    },
    /// An input for a tick simulated already.
    Late {
        /// The tick.
        tick: Tick,
        /// The sender.
        player: PlayerId,
    },
    /// An input that skips ticks: each player's inputs arrive in tick order.
    OutOfOrder {
        /// The input's tick.
        tick: Tick,
        /// The tick due from that player.
        expected: Tick,
        /// The sender.
        player: PlayerId,
    },
    /// An input from a player not in the game.
    UnknownPlayer(PlayerId),
    /// The host refused to let this client join.
    Rejected(String),
    /// The connection to a peer ended.
    Closed(String),
    /// The network could not be used.
    Io(String),
    /// A player's state differs from the local one at a checkpoint.
    Desync {
        /// The checkpoint tick.
        tick: Tick,
        /// The player whose checksum differs.
        player: PlayerId,
        /// The local checksum.
        local: Checksum,
        /// The player's checksum.
        remote: Checksum,
    },
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetError::Malformed(e) => write!(f, "malformed message: {e}"),
            NetError::Duplicate { tick, player } => {
                write!(f, "second input from player {} for tick {tick}", player.0)
            }
            NetError::Late { tick, player } => {
                write!(
                    f,
                    "input from player {} for tick {tick}, simulated already",
                    player.0
                )
            }
            NetError::OutOfOrder {
                tick,
                expected,
                player,
            } => write!(
                f,
                "input from player {} for tick {tick}, expected tick {expected}",
                player.0
            ),
            NetError::UnknownPlayer(p) => write!(f, "input from unknown player {}", p.0),
            NetError::Rejected(reason) => write!(f, "the host refused: {reason}"),
            NetError::Closed(e) => write!(f, "connection lost: {e}"),
            NetError::Io(e) => write!(f, "network error: {e}"),
            NetError::Desync {
                tick,
                player,
                local,
                remote,
            } => write!(
                f,
                "desync at tick {tick}: player {} has {:x}, this peer {:x}",
                player.0, remote.0, local.0
            ),
        }
    }
}

impl std::error::Error for NetError {}

/// Encodes a message for the wire.
pub fn encode(message: &Message) -> String {
    ron::to_string(message).expect("messages always serialize")
}

/// Decodes a message from the wire.
pub fn decode(text: &str) -> Result<Message, NetError> {
    ron::from_str(text).map_err(|e| NetError::Malformed(e.to_string()))
}

#[cfg(test)]
mod tests {
    use oar_core::{Checksum, Phys2, Tile};
    use oar_data::{CivId, TerrainId, UnitTypeId};
    use oar_sim::{CommandPayload, GameSetup, Map, PlayerId, StartUnit, UnitId};

    use super::{Message, NetError, PROTOCOL_VERSION, TickInput, decode, encode};

    fn setup() -> GameSetup {
        GameSetup {
            seed: 1,
            players: 2,
            resources: [200; 4],
            civs: vec![CivId(0), CivId(1)],
            map: Map::new(8, 8, TerrainId(0)),
            units: vec![StartUnit {
                owner: Some(PlayerId(1)),
                unit_type: UnitTypeId(0),
                pos: Tile::new(2, 3).center(),
            }],
        }
    }

    #[test]
    fn every_message_round_trips() {
        let tick = TickInput {
            tick: 42,
            player: PlayerId(1),
            commands: vec![
                CommandPayload::Move {
                    units: vec![UnitId(3)],
                    target: Phys2::default(),
                },
                CommandPayload::Resign,
            ],
            checksum: Some((39, Checksum(0xdead_beef))),
        };
        for message in [
            Message::Hello {
                version: PROTOCOL_VERSION,
                data: Checksum(7),
                name: "ana".into(),
                game_version: "0.16.0+1.abc".into(),
            },
            Message::Welcome {
                player: PlayerId(1),
                setup: setup(),
                delay: 4,
                tick: 0,
                snapshot_parts: 0,
            },
            Message::Welcome {
                player: PlayerId(2),
                setup: setup(),
                delay: 4,
                tick: 1234,
                snapshot_parts: 2,
            },
            Message::Snapshot {
                index: 1,
                text: "(tick: 5, \"quoted\")".into(),
            },
            Message::Reject {
                reason: "full".into(),
            },
            Message::Start { setup: setup() },
            Message::Lobby {
                player: PlayerId(2),
                names: vec!["host".into(), "ana".into()],
                civs: vec![CivId(1), CivId(2), CivId(2)],
                slots: 3,
                map: "arabia".into(),
            },
            Message::Pick { civ: CivId(9) },
            Message::Tick(tick),
        ] {
            assert_eq!(decode(&encode(&message)).unwrap(), message);
        }
    }

    #[test]
    fn garbage_is_malformed() {
        assert!(matches!(
            decode("Tick((tick: banana))"),
            Err(NetError::Malformed(_))
        ));
        assert!(matches!(decode(""), Err(NetError::Malformed(_))));
    }
}
