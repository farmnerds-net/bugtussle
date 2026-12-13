# BugTussle: instructions for coding agents

1. `docs/SPEC.md` is the contract. Read all of it before your first change, and
   re-read the current milestone's gate at the start of every session.
2. `docs/STATUS.md` says where the project stands. Start there, and update it
   with every merged PR.
3. Follow the spec's "Working rules for Fable". The short version: branch and
   PR for every change; `cargo fmt --check`, `cargo clippy --all-targets -- -D
   warnings` and `cargo test` before every commit; tests decide; never weaken
   a test to get green; don't guess versions or behaviour; park after three
   failed approaches; J.D. is never a gate.
4. Decisions go in `docs/DECISIONS.md`, dated. Each milestone gate gets a
   report in `docs/reports/T<n>.md`.
5. `scripts/check-deps.sh` enforces core purity and the no-window-before-T2
   rule. Don't edit it or `allowed-deps.txt` to get green without a decision
   entry.
6. Only one agent session builds this repo at a time. Before pushing, fetch and
   check that `main` and the open PRs are where you left them.
