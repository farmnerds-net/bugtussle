# Status

Updated with every merged PR. Last update: 2026-12-14.

## Current milestone

**T2 · Full coverage**: every "v1 must" sequence, ConPTY and the Unix PTY,
real-app scripts and esctest2 in the harness. Its gate is the one the spec
says matters most: no renderer code is written until it passes.

T1's gate passed on 2026-12-13; report in [docs/reports/T1.md](reports/T1.md).
T0's is in [docs/reports/T0.md](reports/T0.md).

| T2 gate item | State |
| --- | --- |
| esctest2: live on Linux; on Windows the recorded run replayed into the core with identical replies and screens; every skip listed with a reason | Linux: runs in CI on every pull request. 575 pass, none fail, 37 are set aside by esctest2 itself, 28 skipped with reasons (`esctest2/skipped.txt`). Windows: the recorder and the replay job are not built yet |
| Every real-app script passes on Linux and Windows, headless | Linux: nine scripts run in CI on every pull request (vim, Neovim, tmux, less, man, git log, git diff, fzf, htop). Not yet: lazygit, which Ubuntu 24.04 has no package for; PowerShell with PSReadLine and cmd, which need ConPTY |
| Still no renderer code | Enforced in CI |

J.D. settled how esctest2 counts on Windows (2026-12-13): record the Linux run, replay it into the core on Windows, require identical replies and screens. Not WSL, which routes through ConPTY and would test ConPTY rather than BugTussle. The spec's wording was changed to say so.

| T2 work item | State |
| --- | --- |
| Walk the spec's "v1 must" table against the code and list what is missing | Done (2026-12-14). Everything the table asks of the screen is there and tested: controls, escape sequences, cursor and editing, margins, SGR, the private modes, reports, OSC, Unicode, resize. Missing are the three rows that go the other way, from the user to the program: keyboard encoding, mouse encoding (the modes are tracked), and selection. They are the next three items |
| Selection in the core | Not started |
| Input encoder: xterm legacy keys, application cursor and keypad modes, the kitty keyboard protocol, focus events, bracketed paste with escapes stripped | Keys done, both ways: the legacy encoding (every key of a PC keyboard with Shift, Alt and Control, the modes that change it, Caps Lock) and the kitty keyboard protocol (its flag stack on each screen and flags 1 to 16; Neovim uses it in its real-app script). Next: mouse reporting, focus events and paste. Still to decide: xterm's modifyOtherKeys, and the key codes XTGETTCAP is asked for |
| Mouse reporting in the encodings the spec lists | Modes are tracked; encoding not started |
| `bugtussle-pty`: ConPTY on Windows, the Unix PTY elsewhere | Unix PTY done and tested with real programs on Linux; ConPTY next |
| esctest2 runner in the harness, run from CI at a pinned commit (it is GPL: run as a program, never copied) | Done. The failing tests are listed in `crates/bugtussle-harness/esctest2/failing.txt`, which may only shrink |
| esctest2 on Windows: record the Linux run (bytes sent, replies, screens) and replay it into the core in the Windows job | Not started |
| Work the esctest2 failing list down to nothing | Done: the list is empty (281 at the start), and 575 tests pass. 28 tests are on the skip list, each with its reason: 21 set colours in X11's colour-management spaces (CIELab and the like), whose results come from the X server; 4 ask for a printer, national character sets and a Hebrew keyboard to be reported as present; 2 ask for xterm's whole list of device attributes, with a printer, a locator and character sets BugTussle does not have; and 1 expects of NEL what xterm's source and another esctest2 test contradict |
| Real-app scripts (the spec's list of programs) driving a real PTY | Linux scripts done for vim, Neovim, tmux (split, scrollback, nested), less, man, git log and diff, fzf and htop: `crates/bugtussle-harness/apps/README.md`. Left: lazygit, and the Windows programs with ConPTY |
| Recorded-session replay | A session can record what happened (output, replies, typing, resizes), and a test shows a recording replayed into a fresh core gives the same screen and replies. The file format and the replay of stored recordings are not started |
| vttest, scripted where possible | Not started |
| Settle T1's open assumptions (list in the T1 report) against esctest2 and real programs | Not started |
| Fuzz job: report how many inputs each run executed where the agent can read it | Not started |

Planned for T3, asked for by J.D.: a small live smoke test on the Windows VM that goes through ConPTY (start a shell, resize, a few queries), not a required check at first, with the known ConPTY differences listed in `docs/CONPTY.md`.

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
- Tags and releases put right by J.D. (2026-12-13): `v0.0.0` on `577c885`, `v0.1.0` on `66bcd73`, both published with builds and their reports as notes.
- Release workflow: a draft left behind by a moved tag is published again, not reused as a draft. The logic moved to `scripts/release-create.sh`, tested in CI against a stand-in for `gh`.
- T2: the kitty keyboard protocol: programs can ask for keys told apart from control characters, repeats and releases, other layouts' keys, every key as an escape code, and the text typed. Caps Lock now capitalises. The screen fuzz target presses keys.
- T2: the keyboard, the legacy way. The core turns key presses into what xterm sends for them, and the real-app scripts now press real keys.
- T2: real-app scripts. Nine programs driven on a real pseudo-terminal and compared screen by screen, in CI on Linux; sessions can be recorded.
- T2: device attributes settled. BugTussle answers as a VT520 with the features it has, and gives xterm's patch level 414 as its version, as programs expecting an xterm read that number. DECXCPR reports the page. The esctest2 failing list is empty.
- T2: carriage return from right of the right margin goes to the first column, as xterm's does; a cursor restored in origin mode stops at the right and bottom margins. `SM_LNM_LR` passes and the NEL test that contradicts it is skipped with the reason: 5 left.
- T2: the DEC status reports (printer, user-defined keys, keyboard, locator, macro space, memory checksum, data integrity, sessions), the cursor position report counted from the left margin in origin mode, HPA addressed as CHA is, and saving and restoring private modes (XTSAVE, XTRESTORE). 13 more esctest2 tests pass: 6 left.
- T2: xterm's special colours (OSC 5, OSC 105, and OSC 4 and 104 past 255) and XTGETTCAP for the number of colours, the terminal's name and direct colour. 6 more esctest2 tests pass and 21 are skipped as X11-only: 19 left.
- T2: column operations: insert and delete column (DECIC, DECDC) and the back and forward index (DECBI, DECFI). 20 more esctest2 tests pass: 46 left.
- T2: changing attributes in a rectangle or a stream (DECCARA, DECRARA, with DECSACE), and xterm's SGR report (XTREPORTSGR), which esctest2 uses to check them and the SGR tests. 59 more esctest2 tests pass: 66 left.
- T2: rectangle operations: fill (DECFRA), erase (DECERA), selective erase (DECSERA), copy (DECCRA), and the extent setting DECSACE. In origin mode rectangles now stay inside the margins, which the checksum report got wrong before. 28 more esctest2 tests pass: 125 left.
- T2: protected characters, the DEC way (DECSCA, respected by the selective erases DECSED and DECSEL) and the ISO way (SPA and EPA, respected by ED, EL and ECH too). 30 more esctest2 tests pass: 153 left.
- T2: mode reports as xterm gives them (permanently reset modes, keyboard lock, send/receive, smooth scroll, backarrow key, numeric keypad), reverse wrap (`?45`, `?1045`), the tab fix for old curses (`?41`), DECSNLS and four more status strings. 35 more esctest2 tests pass and 4 are skipped with reasons: 183 left.
- T2: the conformance level (DECSCL) with the features that depend on it, 132-column mode (DECCOLM) as a resize request, clipboard data decoded the way xterm decodes it, and pretend clipboards in the session. 8 more esctest2 tests pass: 222 left.
- T2: window operations (XTWINOPS), the title stack and title modes. Requests go to the application and are off by default, as are title reports. 29 more esctest2 tests pass: 230 left.
- T2: the soft reset (DECSTR), and both resets now put the numbered colours back as xterm does. 22 esctest2 tests fixed: 259 left.
- Spec reworded at J.D.'s request: esctest2 is live on Linux and replayed on Windows; a ConPTY live smoke test is planned for T3.
- T2: esctest2 runs in CI against the core, at a pinned commit, with a failing list that may only shrink. First full result: 315 pass, 281 fail, 44 set aside by esctest2 itself.
- T2: checksum reports (DECRQCRA) and xterm's switch for their form (XTCHECKSUM), following xterm 414's arithmetic. Off by default because they read the screen back. 31 tests, 3 golden cases.
- T2: the headless session (`harness::session`): a real program on a pseudo-terminal, shown on the core, replies sent back, every wait with a deadline and the screen in the error. 14 tests.
- T2: the Unix pseudo-terminal (`bugtussle-pty`): start a program, read its output through a bounded queue, write, resize, hang up, stop. 25 tests with real programs.

## Expectations changed in T2

Every test or golden screen whose expected output changed after it was merged, for the T2 report.

| What | Change | Why |
| --- | --- | --- |
| Core test `a_full_reset_keeps_colour_changes` and golden `osc-color-full-reset` | A full reset now puts the numbered colours back; the text, background and cursor colours still stay | T1 assumed xterm keeps them, from its terminfo entry sending OSC 104 after `ESC c`. xterm's source (`ReallyReset`, patch 414) resets them on every reset |
| Core test `data_that_is_not_base64_is_ignored` (replaced by two tests), one entry of `a_letter_outside_the_set_makes_the_sequence_invalid`, and golden `osc-clipboard-write` | OSC 52 data with stray characters is now decoded, skipping them, instead of being ignored. Data with no base64 character at all is still ignored | T1 believed xterm clears the selection on anything but clean base64. xterm's source (`AppendToSelectionBuffer`) decodes the alphabet's characters and skips the rest, and esctest2 depends on it: under Python 3 it sends a stray apostrophe after its data |
| Core test `ansi_mode_requests` and golden `report-modes` | The mode asked about as "one the terminal does not have" is now ANSI mode 6, not 2 or 3. Modes 2 and 3 now answer 2, "reset" | T1 knew only insert mode and newline mode. xterm answers for the keyboard lock (2), which BugTussle now has, and for control representation mode (3), which it reports as reset and never sets. The point of both expectations, that an unknown mode answers 0, is kept with a number nobody defines |
| Core test `in_origin_mode_the_rectangle_is_counted_from_the_margins` (checksum reports) | In origin mode a rectangle now ends at the bottom and right margins, both when an edge is left out and when it is given too large. Before, it could run on to the edge of the screen | A misreading of xterm when the checksum report was written. xterm's limits for a rectangle (`getMaxRow`, `getMaxCol` in `screen.c`) are the margins in origin mode, and esctest2's fill tests check exactly that (`DECFRA_outsideMarginsInOriginMode`). Found when the rectangle operations started using the same code |
| Core test `a_question_about_an_entry_that_does_not_exist_gets_no_answer` (OSC 4) | The colour number asked about as "does not exist" is now 261, not 256 | 256 to 260 are xterm's five special colours, which OSC 4 reaches after the 256 colours and BugTussle now has. The point of the test, that a number past the last colour gets no answer, is kept with the first number that is past it |
| Core test `other_device_control_strings_get_no_reply` and golden `report-unknown-requests` | The control string given as one BugTussle ignores is now XTSETTCAP (`DCS + p`), not XTGETTCAP (`DCS + q`) | XTGETTCAP is now answered: esctest2 asks it for the number of colours before every test of a special colour, and editors ask it too. XTSETTCAP, which changes what keys send, stays ignored |
| Core test `absolute_columns_count_from_the_left_margin_only_in_origin_mode` (margins), its HPA line | In origin mode HPA now counts from the left margin and stops at the right one, as CHA does. Before, it counted from the edge of the screen | The old line was written from the name of esctest2's `HPA_IgnoresOriginMode`. That test reads the column back with a cursor position report, and passed only because the report did not count from the left margin in origin mode either. xterm does both (`CursorSet` and the CPR case in `charproc.c`, patch 414), and esctest2's `CHA_`, `CUP_` and `HVP_RespectsOriginMode` need the report to |
| Core test `unknown_status_requests_get_no_reply` and golden `report-unknown-requests` | The status request given as one BugTussle does not answer is now `CSI ? 16 n`, not `CSI ? 15 n` | `CSI ? 15 n` asks for the printer's status and is now answered ("no printer"), as xterm answers it. The point of the test is unchanged |
| Core test `carriage_return_goes_to_the_left_margin_from_inside` (margins), its last line, now in `carriage_return_goes_to_the_screen_edge_from_right_of_the_right_margin` | A carriage return from right of the right margin now goes to the first column. Before, it went to the left margin | T1 took "at or right of the left margin" from esctest2's CR tests, none of which starts right of the right margin. xterm's `CarriageReturn` (`cursor.c`, patch 414, default `marginOptions` 7) returns to the first column from there, and esctest2's `SM_LNM_LR` expects it |
| Core tests `primary_device_attributes` and `secondary_device_attributes`, and golden `report-device` | Primary device attributes are now `?65;1;6;21;22;28` (were `?62;22`); secondary are `>64;414;0` (were `>1;` and the crate version as a number) | T1 left both as an open assumption. A VT220 answer contradicted the level 5 the terminal starts at, and the crate version is read by programs as an xterm patch level, which it is not. See DECISIONS, 2026-12-14, device attributes |
| Core tests `dec_cursor_position_report_carries_the_private_marker` and `in_origin_mode_the_cursor_position_counts_from_both_margins`, and golden `report-cursor-position` | DECXCPR (`CSI ? 6 n`) now ends with the page number, 1, from level 3 on | xterm adds it for a VT330 or later, and esctest2's `DECDSR_DECXCPR` expects it of a terminal whose secondary attributes say VT520. Left out in the status-reports change until the device attributes were settled |
| Core test `the_other_modifiers_do_not_change_what_a_key_types` (keys), its Caps Lock line for a letter | A letter typed with Caps Lock on is now a capital; with Shift as well, small again. Before, the lock was ignored | A bug in the first keyboard change: the host names a key by its unshifted character and had no way to say the lock applied. Found while writing the kitty protocol tests, which need the text a key types |
| Real-app script `nvim`, its stored screens 01 to 03 | Each has one more line, `keyboard 1 over 0` | Neovim asks whether the terminal has the kitty keyboard protocol, and now that it is answered turns on its first flag. Nothing else on the screens changed |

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
4. **Milestone tags.** Nothing is owed now: `v0.0.0` and `v0.1.0` are on
   the right commits and their releases are published. The agent's
   environment is not allowed to push or delete tags or releases, so each
   gate adds one tag to push. A milestone's tag goes on the commit that
   added its gate report; when `docs/reports/T2.md` lands, this is the
   command (the same line works for later milestones with the number
   changed):

   ```sh
   git fetch origin
   git tag v0.2.0 "$(git log --diff-filter=A --format=%H origin/main -- docs/reports/T2.md)"
   git push origin v0.2.0
   ```

   If a tag ever has to move, just move it. GitHub turns the release of a
   deleted tag into a draft; from the tag for T2 on, the workflow publishes
   such a draft again and gives it the milestone report as notes. (Tags on
   commits older than that fix still run the old workflow, which leaves the
   draft for you to publish.)

## Skipped desktop tests (waiting on the VM)

No tests yet: T0 and T1 have no desktop-level tests.

Waiting on the VM all the same: wall-clock benchmark numbers. CI gates on
instruction counts and only checks that the wall-clock benchmarks run; the
spec takes official timings from the VM. Until it exists, reports carry
instruction counts only.

## Notes for J.D.

- 2026-12-14: work resumed on J.D.'s word after a pause he asked for on
  2026-12-13. The carriage-return question parked then is settled as
  recommended (DECISIONS, 2026-12-14).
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
