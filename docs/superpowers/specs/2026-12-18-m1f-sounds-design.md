# Milestone 1f: Sounds design

Sixth part of milestone 1, after [1e](2026-12-18-m1e-terrain-design.md). The main design marked DE's Wwise audio as open research; this part does that research and builds on it. The user is away, so the calls below are the builder's.

## Findings

- **Packages:** audio lives in `wwise/*.pck` and `wwise/en/*.pck`. These are AKPK packages:
  - a header;
  - a language map;
  - a sound bank table and a stream table, with entries `id, block size, size, start block, language` (20 bytes each, 32-bit ids, version 1).
- **Codecs:**
  - Most streams are Wwise Opus (format `0x3041`):
    - RIFF with `fmt` (channels, 48 kHz; extra data with 960 samples per frame and pre-skip 312);
    - a `seek` chunk of 16-bit packet sizes;
    - `data` holding those raw Opus packets back to back.
  - The packets are standard Opus, so they can be put into an Ogg Opus file unchanged, without re-encoding.
  - A minority are Wwise Vorbis (`0xFFFF`), which needs Wwise's private codebooks; it is left out.
- **Banks** are version 172:
  - `BKHD` holds the version;
  - `DIDX` and `DATA` hold embedded media;
  - `HIRC` holds objects as `type u8, size u32, id u32, body`. Types: 2 sound, 3 action, 4 event, 5 random/sequence container, 6 switch container, 7 actor-mixer, …
- **Units** name Wwise event ids: creation, selection, dying (and damage), command and stop. These are HIRC events in `Base.pck`; the villager's selection event, for one, is there.

## Decisions

- **Converter:** `oar-convert/src/wwise/` with `akpk.rs`, `bank.rs` and `opus.rs`.
  - **Event resolution:**
    - an event lists action ids;
    - a play action's body starts with its type (u16) and target id;
    - a sound's body gives its media id after the plugin id and stream type.
  - **Containers:** their children are found by scanning the body for 32-bit values that are ids of known sounds or containers. This is a heuristic, chosen over parsing version-specific node parameters; a false match needs a 32-bit coincidence.
  - Resolution stops at depth 8.
  - **Media:** streamed wem files come from the package stream tables, embedded ones from `DIDX`/`DATA`. Opus media are written as `sounds/<media id>.opus` (Ogg Opus), with the pre-skip in the header; Vorbis media are counted in the report.
  - **Manifest:** `sounds.ron` (`oar-data::SoundManifest`) maps each converted unit name to its selection, command, creation and death sound lists (media ids). Only exported media are listed.
- **Game:**
  - Bevy audio is enabled. On Linux this needs ALSA headers to build (`libasound2-dev`), added to CI. This is a build dependency every Bevy game with sound has.
  - `.opus` files are decoded at load with a pure-Rust Opus decoder (no C) into a Bevy audio source.
  - **When sounds play:**
    - selecting own units plays one selection sound;
    - giving an order plays a command sound;
    - a trained unit's creation sound plays when it appears;
    - a death sound plays where one exists.
  - The variant is chosen at random on the client only, which does not touch the simulation.
- **Not in this part:**
  - ambient sounds and music;
  - Vorbis media;
  - positional audio and volume settings;
  - civilisation voice languages beyond what the events give.
