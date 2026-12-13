# BugTussle

A GPU-rendered terminal emulator written in Rust.

Status: early setup (milestone T0). Nothing usable yet. See
[docs/STATUS.md](docs/STATUS.md) for where things stand and
[docs/DECISIONS.md](docs/DECISIONS.md) for why things are the way they are.

## Layout

- `crates/bugtussle-core`: headless terminal core (parser, screen model,
  scrollback, widths). No window, GPU, font or platform code, enforced in CI by
  `scripts/check-core-deps.sh`.
- `crates/bugtussle`: the application binary.

## Building

The toolchain is pinned in `rust-toolchain.toml`; rustup installs it
automatically.

```sh
cargo build --locked
cargo test --locked
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in this project by you, as defined in the Apache-2.0 license,
shall be dual licensed as above, without any additional terms or conditions.
