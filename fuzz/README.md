# Fuzz targets

Coverage-guided fuzzing of the terminal core with
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) (libFuzzer).

| Target | What it feeds | What must hold |
| --- | --- | --- |
| `parser` | Any bytes to the escape-sequence parser | No panic or hang; every event within the documented limits; splitting the input never changes the events; CAN always recovers |
| `screen` | A script to the whole headless terminal: output, resizes and reply collection | No panic, hang or unbounded growth; `Screen::check_invariants` passes after every step; replies are whole control sequences and nothing else |

This crate is its own workspace, outside the main one, because it needs a
nightly toolchain.

## Running

```sh
rustup toolchain install nightly-2026-12-13 --profile minimal
cargo install cargo-fuzz --locked --version 0.13.2
FUZZ_TOOLCHAIN=nightly-2026-12-13 scripts/fuzz.sh screen 300   # five minutes
```

`scripts/fuzz.sh` runs from the repository root and exits non-zero if the
fuzzer finds anything.

## In CI

`.github/workflows/fuzz.yml` runs each target for five minutes on every push
to `main` and on pull requests that touch the core or these targets. The
8-hour run a milestone gate needs is four 2-hour shards; it starts when a
branch named `gate/<anything>` is pushed.

## Reproducing a crash found in CI

The failing check run carries an error annotation holding the input,
base64-encoded. Save it and replay it:

```sh
echo '<base64 from the annotation>' | base64 -d > /tmp/crash
cd fuzz && cargo +nightly-2026-12-13 fuzz run screen /tmp/crash
```

Then, as with any bug: write a failing test in the core's test suite first,
fix it, and keep the test.

## The screen script

The first three bytes choose the width, the height and the scrollback limit.
After that, bytes are program output, except `0xFF c r`, which resizes the
screen, and `0xFE`, which collects pending replies. Neither byte can occur in
valid UTF-8.
