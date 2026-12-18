# Milestone 1i: All sounds, music and ambience design

Follows [1f](2026-12-18-m1f-sounds-design.md), which plays unit voices.
The user asked for all sounds, music and ambience, with polish. The user is away, so the calls below are the builder's.

## Findings

- **Opus:** music, long effects and voices are Wwise Opus, which Bevy cannot decode.
  - The pure-Rust `rusty-opus` crate (BSD-3, no dependencies) decodes DE's Opus with 82.7 dB SNR against libopus, at about 800 times real time.
  - `opus-decoder` reached only 52 dB and was 70 times slower.
- **Bank names** are in the game's executable, and a bank's id is the FNV-1 hash of its name: `Base_Music`, `Base_Civilization_Music`, `Base_SFX`, `Base_Taunts`, …
- **Music:**
  - One music switch picks a playlist by music state, through a decision tree of 12-byte entries (state, node, weights).
  - The state names found by hashing:
    - `frontend`: main menu, 2 tracks;
    - `lobby`: 19 tracks;
    - `map`: 1 track;
    - `win`: 5 stingers;
    - `lose`: 3 stingers;
    - `credits`;
    - `history`: 89 civilisation jingles of 2–12 s;
    - two more states, not named.
  - Playlists list their segments, and segments list their tracks; a track's media id sits at offset 9.
- **Interface events** are named in `resources/_common/dat/sounds.json`: buttons, age up, technology researched, under attack, error, victory, defeat, civilisation jingle, …
- **Ambience:** each terrain has a Wwise sound (`wwise_sound_id`), such as waves on water.
- **Graphics** carry sounds: a sound per graphic and, for attack graphics, up to three per angle, each with a frame delay. Attacks, chopping, mining and building make their noise this way.

## Decisions

- **Converter:**
  - Opus media become Ogg Opus files (`.opus`), without re-encoding.
  - The hierarchy follows music objects too:
    - playlists to segments, and segments to tracks, by scanning for ids of the right object type;
    - music switches through their decision-tree entries.
  - `sounds.ron` gains:
    - `music`: per music state (`menu` from `frontend`, `game` from `lobby`, `map` and the unnamed state, `victory`, `defeat`), a file list;
    - `events`: per `sounds.json` key, a `SoundSet` (civilisation voices kept apart);
    - `terrains`: per converted terrain name, its ambient files;
    - `graphics`: per converted graphic name, its sounds, each with the frame it plays on.
  - Unit death keeps the unit's own event. A dying graphic's sound now plays through `graphics`.
- **Game:**
  - **Opus playback:** an `OpusAudio` asset decodes Ogg Opus with `rusty-opus` as it plays, so a five-minute track is never held decoded in memory.
  - **Music:**
    - the menu playlist plays on the start screen;
    - in a game, the game playlist plays shuffled, never repeating a track until all have played;
    - tracks fade out when the state changes.
  - **Positional sound:** unit, graphic and death sounds are placed at the unit with Bevy's spatial audio (a listener on the camera), so they pan left and right. Sounds well off screen are skipped.
  - **Graphic sounds:** a visible unit's sound plays when its animation reaches the sound's frame. Each graphic is throttled, so a crowd does not deafen.
  - **Ambience:** one loop per terrain type, for the terrain types under the camera. Each loop's volume follows that terrain's share of the view, and loops fade in and out as the camera moves.
  - **Interface sounds:**
    - button clicks;
    - the error sound when an order is refused;
    - age up and technology researched, for the local player's progress;
    - under attack, throttled to once per 15 s, when the local player's units lose hit points to an enemy;
    - the local civilisation's jingle when the game starts.
  - **Volume:**
    - master, music, sound effects and ambience levels, changed with − and + buttons in a sound panel reachable from the start screen and the in-game menu;
    - kept in `settings.ron` in the game's config folder;
    - `--mute` starts silent.
- **Not in this part:** taunts (they need chat), campaign and scenario voice-over, and civilisation-specific in-game music.

## Approaches considered

- **Opus:**
  - Decoding Opus in the converter to WAV would cost about 690 MB per hour of music.
  - Re-encoding to Vorbis needs a C encoder.
  - Decoding in the game keeps files small and stays pure Rust.
- **Music selection:** following events would need music event names, which are not shipped. Music states are named by the switch, so the converter reads playlists per state instead.
- **Attack sounds:**
  - Simulation hit events would add sound concerns to the deterministic core.
  - Graphic frames are how the original plays them, and they stay on the client.

## Decision: the Opus decoder

The game decodes Opus with **rusty-opus** 1.2.1. It was chosen on 2026-12-18 after the alternatives were weighed, and it was kept after review.

- **Why:**
  - Pure Rust, with no dependencies of its own; BSD-3 licence.
  - Its output matches the reference libopus at 82.7 dB SNR on a DE voice line.
  - It decodes 7 s of audio in about 9 ms.
- **Known downsides:**
  - It is a young crate from a publisher without a track record (github.com/Remade-With-Rust/rusty-opus).
  - It uses `unsafe` in about 190 places, all in its signal-processing code (MDCT, PVQ, SILK), with no feature to turn them off.
    - A memory bug there is undefined behaviour, not a panic. It could crash or corrupt the game on any platform, and only for some inputs.
  - Upstream fixes and maintenance are uncertain.
- **Why the risk is acceptable for now:**
  - It decodes only the converted files from the player's own DE install, never anything from the network or other players.
  - `every_converted_opus_file_decodes` (in `crates/game/src/opus_audio.rs`, run with `OAR_SOUNDS_DIR` set) decodes all 270 converted Opus files to the end, without failure. That covers about 30 minutes of music and every long voice line.
- **Ways out, if it causes trouble:**
  - The decoder is used only in `crates/game/src/opus_audio.rs`, so swapping it is about ten lines.
  - **opus-decoder** 0.1.1 has no `unsafe`, but it measured only 52 dB SNR (faint noise is possible in quiet passages) and was about 70× slower. That is still fast enough for real-time playback.
  - The converter could instead decode Opus to WAV. The game would then need no Opus code at all, at the cost of roughly 690 MB per hour of audio on disk.
- **Revisit:**
  - when a crash or audio glitch points at decoding;
  - when rusty-opus is abandoned or a security issue is reported;
  - when a mature safe decoder appears;
  - before sounds from any untrusted source (mods, network) are decoded.
