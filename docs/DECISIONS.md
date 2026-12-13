# Decisions

Each entry records what was decided, why, and whether docs/SPEC.md has
confirmed it. docs/SPEC.md has not been committed yet (see docs/STATUS.md), so
every decision below is **provisional** and will be revisited against the spec
when it arrives. Where the spec disagrees, the spec wins and the change is noted
in docs/STATUS.md.

## D1. Dual license MIT OR Apache-2.0 (2026-12-13)

Requested directly by J.D. The original `LICENSE` (MIT) was renamed to
`LICENSE-MIT` and `LICENSE-APACHE` added, following the usual Rust convention.
Every crate declares `license = "MIT OR Apache-2.0"` through the workspace.

## D2. Toolchain pinned to Rust 1.100.1 (2026-12-13)

Latest stable on the day of setup. Pinned in `rust-toolchain.toml` and as
`rust-version` so CI and local builds are identical. Bumps happen in their own
PR. Edition 2024, resolver 3.

## D3. Crate pinning policy (2026-12-13)

`Cargo.lock` is committed and every CI cargo command runs with `--locked`.
External crates are declared once in `[workspace.dependencies]` with exact
`=x.y.z` requirements, and member crates use `workspace = true`. Dependency
updates are deliberate, one PR each.

## D4. Workspace layout (2026-12-13)

- `bugtussle-core`: headless core. Must build and test with no window, GPU,
  font, async runtime or OS/PTY crates, so T1 and T2 can be finished and
  verified entirely headless.
- `bugtussle`: the binary.

Further crates (PTY, renderer, config) will be added at the milestone that needs
them, named per the spec once it is available.

## D5. Core-crate dependency check (2026-12-13)

`scripts/check-core-deps.sh` walks `cargo tree` for `bugtussle-core` across all
targets and fails on a deny list of window, GPU, font, platform, async and PTY
crates. It runs on Linux and Windows in CI. Verified locally that adding `libc`
makes it fail.

## D6. CI runners and action pinning (2026-12-13)

CI runs on `ubuntu-latest` and `windows-latest` GitHub-hosted standard runners
only, never larger runners. Third-party actions are pinned to commit SHAs with
the tag in a comment. Steps: rustfmt, clippy with warnings denied, tests, core
dependency check. Required checks on `main` are the two `build` jobs. Desktop
jobs for the self-hosted `bugtussle-desktop` runner will be a separate workflow
and are never required.

## D7. `unsafe_code = "deny"` workspace-wide (2026-12-13)

Platform layers (ConPTY, GPU) will need `unsafe` in specific modules; those will
opt in locally with an `allow` and a comment. The core crate forbids it.
