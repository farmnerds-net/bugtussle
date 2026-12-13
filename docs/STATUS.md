# Status

Updated with every merged PR. Last update: 2026-12-13.

## Current milestone

**T1 · Headless core**: parser, screen model, scrollback, widths; golden
screens, fuzzing, differential tests against `alacritty_terminal`.

T0's gate passed; report in [docs/reports/T0.md](reports/T0.md).

| T1 gate item | State |
| --- | --- |
| 8-hour fuzz run clean (four 2-hour shards) | Workflow ready; the gate run is made on the final T1 commit |
| Golden-screen tests pass | Passing: 87 cases |
| Differential tests pass | Passing: 71 golden cases and 3,000 generated streams per run, compared on text, cursor, styles, hyperlinks and history; 29 disagreements triaged |
| Width tests pass | Passing: every code point against the Unicode data files; cluster widths covered by the screen and golden tests |
| No window code exists | Enforced in CI |

| T1 work item | State |
| --- | --- |
| Parser (state machine, UTF-8, parameters, OSC, DCS) | Done: 42 example tests, 5 property tests |
| Unicode width table generated from the Unicode data files | Done: Unicode 18.0.0, every code point checked, disagreements listed in `docs/WIDTH.md` |
| Screen model: printing, wrapping, wide characters, grapheme clusters, C0, cursor movement, erase, insert/delete, scroll regions, SGR, tabs, save/restore, line drawing, alternate screen | Done: 69 example tests, 3 property tests |
| Screen model: resize with reflow | Done: 30 tests including 3 property tests, 13 golden cases |
| Screen model: replies to the program (DSR, CPR, DA1, DA2, DECRQM, DECRQSS, XTVERSION, size) | Done: 24 tests including a property test, 7 golden cases |
| Screen model: OSC colours (4, 10 to 12, 104, 110 to 112), set, query and reset | Done: 32 tests including 2 property tests, 4 golden cases |
| Screen model: hyperlinks (OSC 8) | Done: 34 tests including 2 property tests, 6 golden cases |
| Screen model: clipboard (OSC 52), write on, read off by default | Done: 29 tests including 5 property tests, 2 golden cases |
| Screen model: working directory (OSC 7, OSC 9;9), shell marks (OSC 133), icon name (OSC 1) | Done: 31 tests including 2 property tests, 4 golden cases |
| Screen model: left and right margins (DECLRMM, DECSLRM) | Done: 33 tests including 2 property tests, 5 golden cases |
| Selection and input encoder | Moved to T2, with mouse reporting and keyboard encodings; see `docs/DECISIONS.md` |
| Scrollback | Bounded and working; compact ring-buffer storage is T5 work |
| Harness: golden screens | Done: format, runner, 87 reviewed cases |
| Harness: differential tests against `alacritty_terminal` | Done: text, cursor, cell styles, hyperlinks and history compared |
| Fuzz targets (`cargo-fuzz`) and the sharded CI job | Done: two targets, 10 minutes per commit in CI, gate run by pushing a `gate/` branch |
| Parser and screen-update micro-benchmarks | Done: 14 workloads; CI fails a change that costs over 5% more instructions on any of them; wall-clock runs wait for the VM |

## Done

- Spec committed as `docs/SPEC.md`, with its two diagrams redrawn as text.
- Cargo workspace with the six crates from the spec's architecture, toolchain
  pinned to Rust 1.100.1, `Cargo.lock` committed.
- CI on `ubuntu-latest` and `windows-latest`: format, clippy with warnings as
  errors, tests, build, smoke-run. Cargo registry and build output cached,
  keyed on `Cargo.lock` and the toolchain version.
- Dependency gates in CI: core purity (allowlist) and no windowing/GPU crate
  before the T2 gate.
- Release workflow: a `v*` tag builds unsigned Windows and Linux binaries and
  publishes a GitHub release (pre-release for `v0.x`).
- Dual licence files, README, decisions log.
- Reference links from the spec checked (results in `docs/reports/T0.md`).
- T1: escape-sequence parser in `bugtussle-core::parser`.
- T1: character width table in `bugtussle-core::width`.
- T1: first slice of the screen model in `bugtussle-core::screen`, and `Terminal` (parser plus screen).
- T1: golden-screen harness in `bugtussle-harness::golden`, now 87 cases.
- T1: resize with reflow in `bugtussle-core::screen`.
- T1: replies to the program (cursor position, device attributes, mode and setting queries).
- T1: differential tests against `alacritty_terminal`; two bugs of ours found and fixed.
- T1: fuzz targets and CI jobs; one crash found and fixed.
- T1: benchmarks. Instruction counts gate every change in CI; criterion wall-clock benchmarks over the same workloads.
- T1: the colour palette and the OSC sequences that set, query and reset it.
- T1: hyperlinks (OSC 8); a wide-character bug in delete found and fixed; cells shrank from 48 to 40 bytes.
- T1: clipboard access (OSC 52). Programs can write; reading is off unless the application allows it.
- T1: shell integration: working directory, prompt and command marks, icon name. Every OSC on the spec's "v1 must" list is now handled.
- T1: left and right margins (DECLRMM, DECSLRM).
- T1: differential tests widened to styles, hyperlinks and history; no bug of ours found, four differences triaged.

## Parked

Nothing.

## Waiting for J.D.

None of these block work; everything below is worked around until done.

1. **Register the BugTussle VM runner.** A dedicated Windows VM, runner
   registered to this repo only, label `bugtussle-desktop`. Not `linbuild` or
   `winbuild`: those build private repos and must never run jobs from a public
   one. Needed from T2 (ConPTY end-to-end) and T3 (rendering, soaks). Until
   then, desktop-level tests are skipped and listed here.
2. **Repo setting: require approval for outside contributors' workflows.**
   Settings → Actions → General → "Require approval for all external
   contributors". Do this before registering the self-hosted runner.
3. **Repo setting: protect `main`.** Require a pull request and the checks
   `test (ubuntu-latest)`, `test (windows-latest)`, `dependency gates` and
   `benchmarks (instruction counts)`. The fuzz jobs cannot be required:
   they are skipped for changes that do not touch the core.
   Desktop-level jobs must never be required. Until this is set, the agent
   follows the PR-only rule by convention.
4. **Repo setting: let Actions create releases.** If the release workflow's
   publish job fails with a permissions error, set Settings → Actions →
   General → Workflow permissions to "Read and write".

5. **Push the milestone tags.** The agent's environment is not allowed to
   push tags, so the pre-release for each passed gate waits for one command
   from any clone: `git fetch && git tag v0.0.0 origin/main && git push origin
   v0.0.0` (T0). The Release workflow then builds and publishes it. Tags owed:
   `v0.0.0` at merge commit of PR #4.

## Skipped desktop tests (waiting on the VM)

No tests yet: T0 and T1 have no desktop-level tests.

Waiting on the VM all the same: wall-clock benchmark numbers. CI gates on
instruction counts and only checks that the wall-clock benchmarks run; the
spec takes official timings from the VM. Until it exists, reports carry
instruction counts only.

## Notes for J.D.

- 2026-12-12: two agent sessions briefly worked on this repo at once. J.D.
  named the Claude cloud session as the builder and asked for the other
  session's T0 (PRs #1 and #2) to be replaced; PR "T0 redo" did that. The
  older commits remain in `main`'s history, and the branches `t0/setup` and
  `t0/gate-report` on GitHub are that session's leftovers.
- The cloud session can push branches and open and merge PRs. It cannot read
  GitHub Actions logs or change repo settings, and it does not keep running
  between replies.
