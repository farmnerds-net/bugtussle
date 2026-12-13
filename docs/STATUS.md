# Status

Last updated: 2026-12-13

## Current milestone: T0 Setup

| T0 gate item | State |
| --- | --- |
| Repo exists, MIT OR Apache-2.0 | Done |
| CI green on Linux and Windows | In PR #1 |
| Core-crate dependency check passes | In PR #1 |
| docs/DECISIONS.md and docs/STATUS.md exist | In PR #1 |
| Crates pinned | Policy in place (D3); no external crates yet |
| Every reference link in the spec checked | **Blocked: no spec** |
| Decisions checked against the spec | **Blocked: no spec** |

## Waiting for J.D.

- **docs/SPEC.md.** The repo has no spec. It is the contract for all work, so
  T0 cannot pass its gate and T1 cannot start until it is committed. Everything
  done so far is spec-independent and provisional.
- **Self-hosted runner** on the BugTussle VM with label `bugtussle-desktop`.
  Needed for the T3 soak, T4 IME tests, T5 budgets and T6 soak. Until then,
  merges go on hosted results and desktop tests are listed as waiting on the VM.
- **"Require approval for outside contributor workflows"** setting, since the
  repo is public.
- **Secrets**, if any are later needed (none so far).
- **Anything that costs money** (none so far).

## Conflicts with the spec

None recorded (no spec yet).

## Parked problems

None.
