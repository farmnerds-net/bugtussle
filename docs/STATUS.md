# Status

Updated with every merged PR. Last update: 2026-12-13.

## Current milestone

**T2 · Full coverage**: every "v1 must" sequence, ConPTY and the Unix PTY,
real-app scripts and esctest2 in the harness. Its gate is the one the spec
says matters most: no renderer code is written until it passes.

T1's gate passed on 2026-12-13; report in [docs/reports/T1.md](reports/T1.md).
T0's is in [docs/reports/T0.md](reports/T0.md).

| T2 gate item | State |
| --- | --- |
| esctest2 passes on Linux and Windows, headless; every skip listed with a reason | Not started |
| Every real-app script passes on Linux and Windows, headless | Not started |
| Still no renderer code | Enforced in CI |

| T2 work item | State |
| --- | --- |
| Walk the spec's "v1 must" table against the code and list what is missing | Not started |
| Selection in the core | Not started |
| Input encoder: xterm legacy keys, application cursor and keypad modes, the kitty keyboard protocol, focus events, bracketed paste with escapes stripped | Not started |
| Mouse reporting in the encodings the spec lists | Modes are tracked; encoding not started |
| `bugtussle-pty`: ConPTY on Windows, the Unix PTY elsewhere | Not started |
| esctest2 runner in the harness, run from CI at a pinned commit (it is GPL: run as a program, never copied) | Not started |
| Real-app scripts (the spec's list of programs) driving a real PTY | Not started |
| Recorded-session replay | Not started |
| vttest, scripted where possible | Not started |
| Settle T1's open assumptions (list in the T1 report) against esctest2 and real programs | Not started |
| Fuzz job: report how many inputs each run executed where the agent can read it | Not started |

Carried from T1 and not part of T2's gate: compact scrollback storage and
faster scrolling (T5), a palette-changed signal for the renderer (T3).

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
- T1 gate passed: 8-hour fuzz run clean on `2e70cde`; report written; workspace version set to 0.1.0.
- The Release workflow has run end to end (2026-12-13, on J.D.'s tag pushes): it created the releases and attached Windows and Linux builds.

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
4. **Put the milestone tags on the right commits.** The agent's environment
   is not allowed to push or delete tags or releases. A milestone's tag
   belongs on the commit that added its gate report:

   | Tag | Commit | On the remote as of 2026-12-13 18:40 UTC |
   | --- | --- | --- |
   | `v0.0.0` | `577c885` | Exists, but on `2e70cde`, which is T1's code |
   | `v0.1.0` | the commit that added `docs/reports/T1.md` | Exists on `2e70cde`: the commit the T1 gate was run on, one before the report. Usable as it is; moving it gives the build the right version number (0.1.0) and the report as release notes |
   | `0.0.0`, `0.1.0` (no `v`) | should not exist | Still there, each with an empty release, plus a draft release named `v0.0.0` |

   To put everything right: delete all the releases on the Releases page
   first (the workflow recreates the two real ones with their notes), then
   from any clone:

   ```sh
   git fetch origin --tags --force
   git push origin :refs/tags/0.0.0 :refs/tags/0.1.0 :refs/tags/v0.0.0 :refs/tags/v0.1.0
   git tag -d 0.0.0 0.1.0 v0.0.0 v0.1.0
   git tag v0.0.0 577c885
   git tag v0.1.0 "$(git log --diff-filter=A --format=%H origin/main -- docs/reports/T1.md)"
   git push origin v0.0.0 v0.1.0
   ```

   For later milestones the same line works with the report's number:
   `v0.<n>.0` goes on the commit that added `docs/reports/T<n>.md`.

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
  GitHub Actions logs, change repo settings, or push or delete tags and
  releases, and it does not keep running between replies.
- Branches safe to delete on GitHub whenever convenient: every `t0/*`,
  `t1/*`, `docs/*` and `ci/*` branch (all merged, or the other session's
  leftovers `t0/setup` and `t0/gate-report`), and `gate/t1` (the T1 fuzz
  gate ran on it and its result is in the T1 report). The agent deletes
  nothing on the remote without being asked.
