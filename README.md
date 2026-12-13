# BugTussle

A GPU-rendered terminal emulator in Rust. Windows first, Linux and macOS to
follow. Correct first, then fast, then pretty.

**Status: early.** There is no window yet, on purpose: the terminal core has
to pass its conformance suites headless before any pixels are drawn. See
[docs/STATUS.md](docs/STATUS.md) for where things stand today.

## How it's built

BugTussle is built milestone by milestone by an AI coding agent, against a
written spec, with every gate checked by machines rather than by eye.

- [docs/SPEC.md](docs/SPEC.md): the build spec and the contract
- [docs/STATUS.md](docs/STATUS.md): current milestone, what's done, what's parked
- [docs/DECISIONS.md](docs/DECISIONS.md): dated decisions and their reasons
- [docs/reports/](docs/reports/): one report per milestone gate

## Layout

| Crate | Holds |
| --- | --- |
| `bugtussle-core` | Parser, screen model, scrollback, modes, selection, reflow, input encoder. No window, GPU, font or OS code |
| `bugtussle-pty` | ConPTY on Windows, Unix PTY on Linux and macOS |
| `bugtussle-font` | Font discovery, shaping, rasterization, fallback cache |
| `bugtussle-render` | Damage tracking, glyph atlas, GPU and no-GPU paths |
| `bugtussle-app` | The `bugtussle` binary: window, event loop, config |
| `bugtussle-harness` | Golden screens, real-app driver, differential tests, session replay |

Fuzz targets live in `fuzz/`, outside the workspace (they need a nightly toolchain); see [fuzz/README.md](fuzz/README.md).

## Building

```sh
cargo build --release -p bugtussle-app
cargo test --workspace
```

The toolchain is pinned in `rust-toolchain.toml`; rustup installs it on first use.

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option. Unless you explicitly state
otherwise, any contribution intentionally submitted for inclusion in this
project by you, as defined in the Apache-2.0 licence, shall be dual licensed
as above, without any additional terms or conditions.
