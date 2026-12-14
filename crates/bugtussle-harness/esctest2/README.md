# esctest2

[esctest2](https://github.com/ThomasDickey/esctest2) is Thomas Dickey's
maintained fork of the iTerm2 conformance suite: about 640 tests that send
control sequences to a terminal and check the result through the terminal's
own reports. The spec makes passing it part of the T2 gate.

It is GPL-2.0, so none of it is in this repository. It is fetched at the
commit in `COMMIT` and run as a program.

## Running it

```sh
git init /tmp/esctest2
git -C /tmp/esctest2 fetch --depth 1 https://github.com/ThomasDickey/esctest2 "$(cat crates/bugtussle-harness/esctest2/COMMIT)"
git -C /tmp/esctest2 checkout FETCH_HEAD

ESCTEST2_DIR=/tmp/esctest2 cargo test -p bugtussle-harness --test esctest2 -- --ignored --nocapture
```

It needs Python 3 and a Unix system. CI runs it on every pull request, in the
Linux test job. A full run takes about two minutes today and will take well
under one once nothing waits for a report that never comes.

The test starts esctest2's Python program on a pseudo-terminal with the core
on the other end (`harness::session`), 80 columns by 25 rows, no window.

## How the terminal is set up for it

| Setting | Value | Why |
| --- | --- | --- |
| `--expected-terminal` | `xterm` | The spec's reference |
| `--xterm-version` | `414` | The xterm whose source the core is checked against |
| `--xterm-margin-opts` | `7` | xterm's default; esctest2 assumes 0 from patch 413 on |
| `--options` | `xtermWinopsEnabled` | The session allows window operations (below), and esctest2 has to be told: otherwise it expects the tests that need them to fail |
| Checksum reports | allowed | esctest2 reads the screen with them; off by default in the core |
| Checksum form | 23 | What esctest2's README has xterm set to (`checksumExtension: 23`) |
| Window operations | allowed, with a pretend window | esctest2 resizes, moves and iconifies the window, and resets its size before every test. Off by default in the core. The session keeps a model window (10x20 pixel cells on a 1920x1080 screen) and carries the requests out |
| Clipboard reads | allowed, with pretend clipboards | esctest2 writes the clipboard with OSC 52 and reads it back. Reading is off by default in the core |
| Text and background colours | black on white | xterm's defaults. esctest2 sets exactly these before each test and expects a reset of the text colour to bring black back |
| Title reports | allowed | esctest2 reads titles back to check the title stack and title modes. Off by default in the core |

## Working on one group of tests

```sh
ESCTEST2_DIR=/tmp/esctest2 ESCTEST2_ONLY='DECSTR|XtermWinops' \
  cargo test -p bugtussle-harness --test esctest2 -- --ignored --nocapture
```

`ESCTEST2_ONLY` is a regular expression matched against `Class.test_name`.
Only the matching tests run, and the last lines of each failure are printed,
with a note on whether the test is on the failing list. A partial run proves
nothing about the lists, so it always ends as a failed test.

## The two lists

`failing.txt` holds the tests that fail today. It may only shrink:

- a test that fails and is not listed fails the run;
- a listed test that passes fails the run too, until it is taken off;
- `BUGTUSSLE_BLESS=1` on the command above takes passing tests off the list,
  and does nothing else. Nothing adds a name except a person, in a pull
  request that says why.

`skipped.txt` holds tests that are not run, each with its reason. It is for
things BugTussle will not do. Things not done yet belong in `failing.txt`.

The T2 gate needs `failing.txt` empty, and lists every line of `skipped.txt`
in its report.

esctest2 also sets some tests aside itself ("known bugs" in its summary):
known bugs in xterm, and tests that need an option the terminal is not run
with. The run prints how many; they are neither passes nor failures.

## Windows

esctest2 runs live on Linux. On Windows the recorded run is replayed into the
core and must produce identical replies and screens. That is the spec's
wording, settled by J.D. on 2026-12-13.

The suite cannot run on Windows as it is: it puts its terminal in raw mode
through Python's `tty` module, which does not exist there. Running it under
WSL would route its output through ConPTY, which interprets sequences itself,
so the test would be of ConPTY rather than of BugTussle.

The core is the same code on both systems. The Linux run will record what
esctest2 sent and what the core answered, and a Windows job will replay the
recording into the core and require the same answers and the same screens,
byte for byte. Neither half is built yet.

The real Windows path, through ConPTY, gets a small live smoke test on the
Windows VM from T3 on.
