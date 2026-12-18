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

## Status: paused after task 1, then resumed

Tracing real unit events changed the picture:

- **Structure:** event → play action → switch container (one voice set per civilisation; 181 children for the villager's selection) → random containers → sounds.
  - A sound's media id is at offset 5 of its body, after the plugin id (u32) and stream type (u8).
  - Container bodies also hold their parent's id, so a child scan must check that each child's parent field points back.
- **Codecs:**
  - Most unit sounds are embedded in the banks as **Wwise Vorbis** (plugin `0x00040001`): 2,658 of the first 3,000 sounds. Only 241 are Opus (`0x00140001`) and 72 PCM. Opus is mostly long streamed audio (voices, music).
  - DE's Wwise Vorbis uses packed setup headers that refer to an external codebook library (ww2ogg's `packed_codebooks_aoTuV_603.bin`, BSD), which is not in the game files.
  - Playing unit sounds therefore needs a port of ww2ogg's header and codebook rebuilding into standard Ogg Vorbis, which Bevy plays with its pure-Rust decoder, plus bundling that codebook file.
- **Build:** Bevy audio on Linux needs the ALSA development headers (`libasound2-dev`), which are not installed on the development machine; installing them needs the user's consent.

Done and kept: reading AKPK packages, and converting Wwise Opus to Ogg Opus without re-encoding (task 1).

## Resumed: what was built

The user asked for working sound, which settled both open questions.

- **Vorbis:** `wwise/vorbis.rs` ports ww2ogg's setup and packet rebuilding for the one layout DE uses (0x42-byte `fmt`, 2-byte packet headers, modified packets, external codebooks). The aoTuV 6.03 codebook library is bundled with its BSD licence. Granule positions are computed from the block sizes, so files decode and seek normally. All 5,845 embedded Vorbis sounds convert; 63 prefetched ones embed only their start and are taken whole from the stream tables.
- **PCM** media become plain WAV files. **Opus** media are not used by any unit sound and stay out; Bevy has no Opus decoder.
- **Hierarchy:**
  - Children are found by parent pointers, at offset 26 in sounds and 8 in containers. This replaced the body-scanning heuristic.
  - Events hold 7 bytes, a count byte, then action ids. Play actions are type 0x0403.
  - Switch containers list `(state, count, children)` entries. A state is the FNV-1 hash of a lowercased name, and DE switches voices by civilisation. Converted civilisation names match these states directly, in plural form, or through a two-entry alias table (`british` → `britons`, `french` → `franks`).
- **Manifest:** `sounds.ron` gives, per unit type, selection, command, creation and death `SoundSet`s. Each set holds shared files and per-civilisation files. Death uses the unit's own event, else its dying graphic's. Arabia's conversion writes 2,294 files (36 MB) for 344 unit types in about 3 s.
- **Game:**
  - Bevy audio with the `vorbis` and `wav` features.
  - Sounds play on selection, on orders, when the local player's unit is trained, and when the player sees a unit die. A unit counts as trained when its id comes after the start units and it is complete.
  - Each occasion keeps a minimum gap between sounds.
  - Files are picked with client-only random numbers.
  - A civilisation without its own voice uses the shared files, then the British voice.
- **Still out:** ambient sounds, music, attack and gathering sounds, positional audio and volume settings.
