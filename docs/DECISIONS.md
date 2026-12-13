# Decisions

Dated decisions made while building BugTussle, newest first. The spec's own
"Decisions" and "Decisions made" sections (settled by J.D. on 2026-12-12) are
not repeated here; this file holds everything decided after that.

## 2026-12-12 (T1, width table)

- **The width table is generated from Unicode 18.0.0**, the current release
  on this date (checked at unicode.org, not assumed). Six unmodified data
  files are vendored in `crates/bugtussle-core/unicode/` under the Unicode
  License v3, and `build.rs` turns them into the table. The build never
  downloads anything.
- **Width rules** are written out in `docs/WIDTH.md` and in the module docs
  of `bugtussle-core::width`. Three choices worth naming:
  - A regional indicator alone is one cell, because every `wcwidth` a program
    might use says so; a pair is two cells, handled by the screen model.
  - Prepended concatenation marks and the soft hyphen are format characters
    but visible, so they keep a cell.
  - U+2028 and U+2029 keep a cell, as in xterm's table.
- **Known disagreements with `unicode-width` are a checked-in list**
  (`tests/data/width-vs-unicode-width.txt`), compared on every commit. A first
  draft of the rules disagreed in 80 ranges; reviewing them led to the
  regional-indicator, prepended-mark and Hangul-jamo rules above, leaving 76,
  each explained by group in `docs/WIDTH.md`.
- **Lookup is a binary search over 600-odd ranges with an ASCII fast path.**
  Simple and correct first; T5 replaces it with a faster structure if the
  benchmarks ask for one, with these tests as the safety net.
- **New dependency: `unicode-width` 0.2.3, dev-only**, used only to produce
  the disagreement list. The core's shipped dependency tree is still empty.

## 2026-12-12 (T1, parser)

- **The parser is Paul Williams' DEC ANSI state machine with six stated
  deviations**, all listed in the module documentation of
  `bugtussle-core::parser` and each pinned by a test:
  1. Ground-state text is decoded as UTF-8; each maximal invalid subsequence
     becomes one U+FFFD (the rule `String::from_utf8_lossy` uses, which a
     property test checks against).
  2. No 8-bit C1 controls: bytes `0x80..=0x9F` are UTF-8 continuation bytes.
  3. A colon separates subparameters in CSI (`38:2::r:g:b`), which the spec's
     SGR row requires. The published machine sends a colon to "CSI ignore".
  4. BEL ends an OSC string, as in xterm.
  5. CAN and SUB cancel an OSC without dispatching it, and an OSC over 1 MiB
     is dropped whole (spec, "Untrusted bytes").
  6. Bytes `0x80..=0xFF` inside an escape or control sequence are ignored;
     inside OSC and DCS strings they pass through as data.
- **Assumption, to be settled at T2: C1 code points encoded as UTF-8 (U+0080
  to U+009F) are dropped**, neither printed nor executed. xterm can act on
  them as controls; most modern terminals do not, because it lets any text
  that merely contains U+009B start a control sequence. esctest2 has cases
  that exercise this. If it shows xterm-compatible behaviour is needed for a
  "v1 must" item, this changes and the test changes with a written reason.
- **Limits.** 32 parameter values per sequence (subparameters included), 4
  intermediate bytes (private marker included), each parameter value
  saturating at 65,535, OSC data capped at 1 MiB. A sequence that overflows a
  limit is still reported, flagged `ignore`, and must not be acted on.
- **ESC ends an OSC string and dispatches it**, as in the published machine,
  whether or not a backslash follows. The `ESC \` then arrives as an escape
  dispatch of `\`, which the screen model treats as a no-op.
- **New dependency: `proptest` 1.12.0, dev-only, in `bugtussle-core`.**
  Property tests for the parser. Dev-dependencies are not part of the core's
  shipped dependency tree, so the purity allowlist is unchanged.

## 2026-12-12 (T0)

- **Crate names carry a `bugtussle-` prefix.** The spec's architecture table
  calls the crates `core`, `pty`, `font`, `render`, `app` and `harness`. A
  crate named `core` would shadow Rust's built-in `core` library, so the
  packages are `bugtussle-core`, `bugtussle-pty` and so on, under `crates/`.
  The binary is still `bugtussle`.
- **Toolchain pinned to Rust 1.100.1, edition 2024.** 1.100.1 was the current
  stable release on this date (checked with `rustup check`). The spec asks for
  "2021 edition or newer"; 2024 is the newest stable edition. The pin lives in
  `rust-toolchain.toml` and moves only by PR.
- **Core purity is an allowlist, not a denylist.** `scripts/check-deps.sh`
  fails CI if `bugtussle-core`'s normal or build dependency tree contains any
  crate not named in `crates/bugtussle-core/allowed-deps.txt`. An allowlist
  cannot be dodged by a windowing crate nobody thought to ban. The check walks
  every target, so platform-only dependencies are covered. Each addition
  to the list needs an entry in this file.
- **The "no window before T2" rule is enforced by CI.** Until
  `docs/reports/T2.md` exists, the same script fails if winit, wgpu or a
  similar windowing/GPU crate appears anywhere in the workspace's dependency
  graph. This turns the spec's milestone order into a machine check.
- **Lint floor.** Workspace lints deny `unsafe_code`, `clippy::unwrap_used`,
  `clippy::expect_used`, `dbg!` and `todo!`; tests are exempt from the
  unwrap/expect rule via `clippy.toml`. The PTY crate will opt in to `unsafe`
  when it needs OS calls (T2), per working rule 11.
- **CI uses first-party actions only**: `actions/checkout`, pinned by commit
  SHA to v7.0.1, and `actions/cache@v4`. No third-party actions, so there is
  no outside code to audit in the pipeline. The toolchain is installed by the
  runner's own rustup from `rust-toolchain.toml`.
- **`actions/checkout` must be v7.0.1 or newer.** This repository uses Git's
  SHA-256 object format. `actions/checkout@v4` cannot fetch from it: the first
  CI run of the T0 redo failed on all three jobs with "couldn't find remote
  ref" for the 64-character commit id. The v7.0.1 SHA is the one PRs #1 to #3
  ran green with. Any other action that fetches Git objects needs the same
  check before it is added.
- **`LICENSE` became `LICENSE-MIT`, and `LICENSE-APACHE` was added**, the
  conventional layout for a dual MIT OR Apache-2.0 Rust project.
- **Milestone pre-releases are numbered `v0.<n>.0` for milestone T<n>**, so
  T0 is `v0.0.0`. A tag push runs `.github/workflows/release.yml`, which
  builds unsigned Windows and Linux binaries and attaches them with the
  runner's `gh`, so no artifact actions are involved.
- **Dependencies added at T0** (versions resolved from the crates.io index
  and pinned in `Cargo.lock`): `anyhow` (errors at the binary edge, per the
  spec), `tracing` and `tracing-subscriber` (logging, per the spec). All
  three are used only by `bugtussle-app`. The core has no dependencies yet.
