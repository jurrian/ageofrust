# Milestone 6b: Network play design

Second half of milestone 6 of [the main design](2026-12-17-openage-rust-design.md).
It carries [6a's lockstep protocol](2026-12-17-m6a-lockstep-design.md) over a real network and wires it into the game.
The user approved `quinn`; the other calls below are the builder's.

## Decisions

- **Transport: QUIC through `quinn` 0.11**, using the `ring` crypto backend. The `aws-lc-rs` backend needs CMake and NASM on Windows.
  - Its runtime, `tokio`, runs on one network thread per game. The game thread talks to it through channels and never blocks, which keeps the game loop and the simulation synchronous.
  - Each client opens one bidirectional stream to the host and keeps it for the game. Messages are framed as a 4-byte little-endian length followed by the encoded message. Frames over 1 MiB are `Malformed`.
- **Encryption, not authentication:**
  - The host makes a throwaway self-signed certificate per game with `rcgen`, and clients accept any certificate. Traffic is encrypted, but a man in the middle is possible.
  - This is acceptable for direct play with friends. A relay server or certificate fingerprints in invite codes can add authentication later.
- **Topology: a star around the host,** as 6a planned. The host forwards every client's tick input to the other clients. Peers address each other by IP address and port. NAT traversal and a relay are out of scope, so internet play needs a forwarded UDP port on the host.
- **Sessions:** `Session` joins 6a's `Lockstep` to the links. The game queues commands, pumps the session each frame, and steps the simulation only when the session says a tick is ready.
  - A closed connection or a desync ends the game with an error. Reconnecting is out of scope.
  - On a desync the game writes a report to `desync-<tick>.ron` in the working directory.
- **Game:**
  - `oar-game` with no arguments plays the sandbox alone, as now.
  - `--host PORT` waits for the other players of the sandbox (2), then starts.
  - `--join ADDRESS:PORT` joins as the next player.
  - `--name NAME` sets the player name (default `player`).
  - The bar shows the lobby state while waiting and the error when the game ends.
  - The local player is no longer the constant player 0, and the camera starts at the local player's units.

Out of scope: NAT traversal, relay and public lobby, reconnecting, observers, choosing civs and teams in the lobby, adaptive input delay.
