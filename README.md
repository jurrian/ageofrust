# openage_rust

A Rust engine for Age of Empires II: Definitive Edition, built from the knowledge and code of [openage](https://github.com/SFTtech/openage).
It runs on Windows, macOS and Ubuntu with deterministic cross-play.

Design: [docs/superpowers/specs/2026-12-17-openage-rust-design.md](docs/superpowers/specs/2026-12-17-openage-rust-design.md)

## Build

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

On Ubuntu, the presenter (later milestones) also needs `libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev`.

## Game files

openage_rust reads your own AoE2 DE installation.
Game files and converted assets are never committed or distributed.

## License

GPL-3.0-or-later, see [LICENSE](LICENSE).
