# Milestone 6a: Lockstep protocol design

First half of milestone 6 (multiplayer) of [the main design](2026-12-17-openage-rust-design.md).
This part is the protocol, independent of the network: a new `oar-net` crate, tested with in-memory connections.
6b adds a real transport (QUIC via `quinn`, pending the user's approval of the dependency) and wires the protocol into the game.
The user asked for autonomous progress; the calls below are the builder's.

## Decisions

- **Topology: host and clients (a star).**
  - The host's lobby assigns player slots and the game setup.
  - During the game, every peer's tick messages reach every other peer; in a star the host forwards them.
  - The protocol only needs "deliver each message to every peer, in order per sender", so a later relay server or a full mesh changes nothing here.
- **Input delay:**
  - A command issued while simulating tick `t` executes at tick `t + delay`. The default delay is 4 ticks (200 ms), set per game.
  - Ticks `0..delay` hold no commands for anyone.
- **Tick messages:** every peer sends exactly one message for each tick: `TickInput { tick, player, commands, checksum }`. An empty message means "no commands", which keeps everyone advancing.
  - A peer may simulate tick `t` once it holds every player's input for `t`. Otherwise it waits.
- **Checksums:**
  - Every `CHECKSUM_INTERVAL` (20) ticks, each peer attaches its state checksum for that tick to its next tick message.
  - A mismatch with the local checksum is a `Desync { tick, local, remote, player }` error. The game stops and writes a desync report.
- **Desync report:** a RON file holding the replay so far (setup, commands, checksums), the tick, and both checksums. `oar_sim::replay::verify` can replay it for debugging.
- **Lobby handshake:**
  - A client sends `Hello { version, data, name }`.
  - The host answers with `Welcome { player, setup, delay }`, or `Reject { reason }` when the protocol version or the game data checksum differs.
  - The game starts when the host sends `Start`.
- **Wire format:** RON text through serde, behind `encode` and `decode` functions, so the format can change without touching the protocol.
  - At 20 messages per second per player, the size is irrelevant.
  - It avoids a new dependency, and messages stay readable when debugging.
- **Errors fail hard:** messages that are malformed, duplicated, for a tick already simulated, or from an unknown player are errors. They are never ignored.

Out of scope for 6a: sockets, NAT traversal, relay servers, reconnecting, lag compensation (adaptive delay), observers.
