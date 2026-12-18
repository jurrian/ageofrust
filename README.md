# ageofrust

A Rust engine for Age of Empires II: Definitive Edition, built from the knowledge and code of [openage](https://github.com/SFTtech/openage).
It runs on Windows, macOS and Ubuntu with deterministic cross-play.

Design: [docs/superpowers/specs/2026-12-17-openage-rust-design.md](docs/superpowers/specs/2026-12-17-openage-rust-design.md)

## Build

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

On Ubuntu, the game needs the ALSA headers for sound: `sudo apt install libasound2-dev`.

## Play

```sh
cargo run -p oar-game                                  # the sandbox, alone
cargo run -p oar-game -- --host 47000 --name ana       # host a 2-player game on UDP port 47000
cargo run -p oar-game -- --join 192.0.2.7:47000 --name bo
```

The game starts once every player has joined.
Over the internet, the host must forward its UDP port; there is no relay yet.

## Game files

ageofrust reads your own AoE2 DE installation:

```sh
cargo run --release -p oar-convert -- convert   # data, sprites, sounds and maps
```

Game files and converted assets are never committed or distributed.
DE's Vorbis sounds are rebuilt with the codebook library of [ww2ogg](https://github.com/hcs64/ww2ogg) (BSD), bundled in `crates/convert/assets`.

## License

GPL-3.0-or-later, see [LICENSE](LICENSE).
