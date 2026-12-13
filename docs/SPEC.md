# BugTussle: build spec for Fable

Dec 12, 2026 · J.D. (James Tiller)

> Exported from the spec doc on 2026-12-12. The two diagrams are redrawn here as text. This file is the contract for the build; it changes only by PR with a dated entry in `docs/DECISIONS.md`.

## What we're building

A GPU-rendered terminal emulator in Rust that J.D. uses every day on Windows. It should feel instant, run tmux, vim, htop and Claude Code without a single glitch, and look like it belongs to the FarmNerds family. Its name is BugTussle. It is open source, in the public repo `farmnerds-net/bugtussle`.

The terminal is built in milestones by an AI coding agent (Fable), checked by machines at every step. Correctness is proven by test suites, never by "it looks right". The project never waits on J.D.: every gate is automatic, and his testing and bug reports feed in whenever he has time.

**Goals**

- **Correct first.** Pass the conformance suites in the judge section, and run the real-app list cleanly, before any polish milestone starts.
- **Fast, measurably.** Meet the budgets in the performance section, measured on J.D.'s hardware, in CI where possible.
- **Windows first, cross-platform by design.** Windows 10/11 is the first target; Linux and macOS build from the same code and get their own milestones.
- **A reusable core.** The parser and screen model are a library with no GPU or window code, so other projects can embed them. Mansfield's Terminal view is the first candidate.
- **Quiet when idle.** No redraws, no timers ticking, near-zero CPU when nothing changes.

**Non-goals for v1**

- A shell. The terminal runs PowerShell, cmd, bash or ssh; it is not one.
- A built-in SSH client, saved-host manager or password vault. A later milestone may add one; v1 runs `ssh` like any other program.
- AI features, plugins, scripting or a marketplace.
- Image protocols (sixel, kitty graphics). Planned after v1.
- Remote or browser rendering. The core library makes this possible later; v1 does not build it.

## Decisions

Rust is the language: memory safety without a garbage collector, the speed of C, and the ecosystem Alacritty and WezTerm already proved out. J.D. also writes his other projects in Rust. Zig (Ghostty's choice) was the runner-up and lost on ecosystem maturity and on adding a second language to J.D.'s stack.

| Area | Choice | Why |
| --- | --- | --- |
| Language | Rust, stable toolchain, 2021 edition or newer | Safety plus speed; matches J.D.'s other projects |
| First platform | Windows 10/11 x64, through ConPTY | J.D.'s daily machines |
| Later platforms | Linux (X11 and Wayland), then macOS on Apple silicon | Same code, own milestones |
| Windowing | `winit` | Established, cross-platform |
| GPU | `wgpu` (DX12 on Windows, Metal, Vulkan), plus a fallback path for machines without a usable GPU | One renderer for every platform; RDP sessions and VMs often lack a real GPU |
| Text shaping | An established shaping crate (HarfBuzz-compatible) plus a glyph atlas we own | Ligatures and complex scripts need real shaping |
| Font discovery | The OS font system (DirectWrite on Windows) behind a trait | Correct fallback fonts per platform |
| Unicode | `unicode-segmentation` for graphemes; a width table generated from the Unicode data files at build time | Width must match what programs expect, see the traps |
| Parser | Ours, built on the published DEC ANSI parser state machine (vt100.net) | It is the heart of the terminal and must be fuzzed and tuned by us |
| Config | One TOML file, reloaded live on save | Readable, diffable, no settings UI needed in v1 |
| Errors and logs | `thiserror` in modules, `anyhow` at the binary edge; `tracing` | Same rules as Mansfield |

**Crate policy.** Use well-established crates for windowing, GPU, shaping and Unicode data; write the parser, screen model, renderer logic and PTY layer ourselves. Discover crate versions from crates.io and pin them in `Cargo.lock`; never guess a version or an API from memory. Any new dependency is named in the checkpoint report with one line on why.

**Reference code and licences.** Read Alacritty (Apache-2.0), WezTerm (MIT), Ghostty (MIT) and Windows Terminal (MIT) freely. Code adapted from them keeps their licence notice and names its source in the file header. Do not copy code from GPL projects such as kitty; read them for behaviour only.

**Licence.** BugTussle is dual-licensed MIT OR Apache-2.0, the usual choice for Rust projects. Because both are permissive, code adapted from Alacritty, WezTerm, Ghostty or Windows Terminal is allowed, with their notice kept and the source named in the file header.

**Public repo, self-hosted runner.** A self-hosted runner on a public repo would run code from any stranger's pull request on J.D.'s VM. Set the repo to require approval before workflows run for outside contributors, and give self-hosted jobs only to pushes and to PRs from branches inside the repo. Fable's own work never waits on that approval. GitHub's hosted runners are free for public repos, so ordinary Linux, Windows and macOS CI runs there; the Windows VM handles what needs a real desktop: ConPTY end-to-end, rendering, input injection and timing.

**Runner setup.** J.D.'s existing self-hosted runners, `linbuild` and `winbuild`, build his private repos; BugTussle never uses them, because a machine that builds private code must not run jobs from a public repo. BugTussle gets its own Windows VM whose runner J.D. registers to this repo only, with the label `bugtussle-desktop`. Desktop-level jobs use `runs-on: [self-hosted, windows, bugtussle-desktop]`; every other job uses GitHub's standard hosted runners, never larger runners, which are billed even on public repos and would fail with no payment method on the org. Desktop-level jobs are never required checks for merging: when no `bugtussle-desktop` runner is online, Fable keeps merging on the hosted results and lists the skipped desktop tests in `docs/STATUS.md` as waiting on the VM.

**Job time limits.** A job on GitHub's hosted runners is stopped after 6 hours, and a self-hosted job after 5 days, so no single CI job may run longer than that. Long fuzz runs are split into parallel shards of at most 2 hours each. Soaks (24 hours at T3, 7 days at T6) do not run as Actions jobs: a soak script runs directly on the BugTussle VM against a frozen build, writes its results and logs to disk, and a short workflow collects them into the milestone report. While a soak runs, the VM's runner stays free for other desktop-level jobs.

**Build caching.** Every workflow caches the Cargo registry and build output between runs, keyed on `Cargo.lock` and the toolchain version, so cold builds of wgpu and winit on hosted Windows runners happen only when dependencies change. Keep total cache use under GitHub's 10 GB per-repo limit.

## Look and feel

Badass and cozy: warm, low-glare colours, a crisp font and no visual noise. The default theme is Gruvbox Dark (by Pavel Pertsev, MIT licensed), with these exact colours:

| Colour | Normal | Bright |
| --- | --- | --- |
| Black | `#282828` | `#928374` |
| Red | `#cc241d` | `#fb4934` |
| Green | `#98971a` | `#b8bb26` |
| Yellow | `#d79921` | `#fabd2f` |
| Blue | `#458588` | `#83a598` |
| Magenta | `#b16286` | `#d3869b` |
| Cyan | `#689d6a` | `#8ec07c` |
| White | `#a89984` | `#ebdbb2` |

Background `#282828`, foreground `#ebdbb2`, cursor `#fe8019` (Gruvbox orange), selection background `#504945`.

- **Font:** bundle JetBrains Mono (SIL Open Font License) as the default, ligatures on; any installed font can replace it in config.
- **Window:** a title bar and tab bar drawn in the theme's own colours, not the OS default; comfortable padding around the grid.
- **Cursor:** a block in Gruvbox orange with a gentle blink that stops after a few seconds idle, so an idle terminal draws nothing.
- **Themes:** Gruvbox Light ships alongside it; more themes and the theme format arrive at T6.

## Architecture

All terminal logic lives in one core library that knows nothing about windows, GPUs or the operating system. That keeps it testable without a screen and reusable in other projects.

```text
 programs (shell, vim, tmux, ssh ...)
        ^  bytes out / keystrokes in
        v
     +-------+   bytes    +--------------------------------------+
     |  pty  | ---------> |                core                  |
     |       | <--------- | parser -> screen model -> scrollback |
     +-------+ key bytes  | modes, selection, reflow, input enc. |
                          +--------------------------------------+
                             | read-only screen state      ^
                             v                             | drives directly,
     +------+  glyphs   +--------+                    +---------+ no window
     | font | --------> | render |                    | harness |
     +------+           +--------+                    +---------+
                             |
                             v
                        +---------+
                        |   app   |  window, event loop, config (winit)
                        +---------+
```

Programs talk to the PTY; the core turns their bytes into screen state and turns keystrokes back into bytes; the renderer only reads screen state, never changes it. The test harness drives the core directly, with no window at all.

| Crate | Holds | Depends on |
| --- | --- | --- |
| `core` | Parser, screen model, scrollback, modes, selection, reflow, input encoder | Unicode data only |
| `pty` | ConPTY on Windows, Unix PTY on Linux and macOS; reader thread; resize | OS APIs |
| `font` | Font discovery, shaping, rasterization, fallback cache | OS font system, shaping crate |
| `render` | Damage tracking, glyph atlas, GPU and no-GPU paths, procedural box drawing | `core` (read-only), `font`, `wgpu` |
| `app` | Window, event loop, config with live reload, later tabs and splits | all of the above, `winit` |
| `harness` | Golden screens, real-app driver, differential tests, recorded-session replay | `core`, `pty` |

## Correctness target

The reference is xterm. Where xterm and another terminal disagree, behave like xterm unless this spec says otherwise; where the spec is silent and xterm's behaviour is unclear, check Thomas Dickey's xterm control-sequence documentation and record the decision in `docs/DECISIONS.md`.

| Area | What must work | Tier |
| --- | --- | --- |
| C0 controls | BEL, BS, HT, LF, VT, FF, CR; unknown controls ignored safely | v1 must |
| ESC sequences | DECSC/DECRC (save and restore cursor), IND, NEL, RI, RIS, keypad modes, G0/G1 charsets with DEC line drawing | v1 must |
| Cursor and editing | CUU/CUD/CUF/CUB, CNL/CPL, CHA, CUP/HVP, VPA/HPA, ED, EL, ECH, ICH, DCH, IL, DL, SU, SD, REP, tab stops (HTS, TBC, CHT, CBT) | v1 must |
| Margins | Top/bottom scroll regions (DECSTBM); left/right margins (DECSLRM with mode 69); origin mode | v1 must |
| SGR (text style) | Bold, dim, italic, underline (straight, double, curly, dotted, dashed), underline colour, blink, inverse, hidden, strikethrough, overline; 16, 256 and 24-bit colour in both `;` and `:` forms | v1 must |
| DEC private modes | Cursor keys (1), reverse video (5), origin (6), autowrap (7), cursor blink (12) and visibility (25), alternate screen (47, 1047, 1049), focus events (1004), bracketed paste (2004), synchronized output (2026) | v1 must |
| Mouse | X10 (9), normal, button and any-event tracking (1000, 1002, 1003), SGR encoding (1006), alternate scroll (1007) | v1 must |
| Reports | DSR and cursor position report, DA1/DA2, DECRQSS, DECRQM mode queries, XTVERSION | v1 must |
| OSC | Titles (0, 1, 2), colour set and query (4, 10, 11, 12, 104, 110 to 112), working directory (7), hyperlinks (8), clipboard write (52), shell integration marks (133) | v1 must |
| Keyboard | xterm legacy encoding including modifiers on special keys; kitty keyboard protocol (CSI u, progressive enhancement); AltGr, dead keys and IME composition on Windows | v1 must |
| Unicode | Grapheme clusters as one cell or two; East Asian wide and emoji at width 2; VS15/VS16; ZWJ sequences; combining marks; invalid UTF-8 becomes U+FFFD | v1 must |
| Resize | Soft-wrapped lines reflow; hard line breaks never join; cursor stays on its logical position; alternate screen does not reflow | v1 must |
| Selection | Wrapped lines copy as one line; trailing blanks trimmed; wide characters selected whole; block selection with Alt; double-click word, triple-click line | v1 must |
| Grapheme mode | Mode 2027 (explicit grapheme clustering) | v1 should |
| Notifications | OSC 9 and OSC 777 desktop notifications | later |
| Images | Sixel and the kitty graphics protocol | later |

**Security defaults.** Reading the clipboard over OSC 52 is off by default (writing is on). Reports that echo text back to the program (title reports, some XTWINOPS queries) are disabled, because they let a malicious file typed with `cat` inject keystrokes. Hyperlinks only open on Ctrl+click and show the full URL on hover.

## Performance budgets

Every budget is measured, not estimated, and every checkpoint report prints the numbers next to the previous checkpoint's. These are the targets. The agent may tighten a budget, and loosens one only with a written reason in `docs/DECISIONS.md`. Official numbers come from the self-hosted Windows VM. GPU-path numbers come from that VM if it has a GPU passed through; otherwise from a bench script J.D. can run on BigWhiteBoy whenever he likes, which never holds up a milestone.

| Metric | Budget | How it's measured |
| --- | --- | --- |
| Keypress to pixels | The terminal adds at most one display frame over the screen's own latency; equal to or better than Alacritty on the same machine | A key-to-screen latency tool (Typometer-style), 200 samples, median and 99th percentile |
| Throughput | Equal to or better than Alacritty on every vtebench scenario | vtebench, same machine, same font and window size |
| Responsiveness under flood | While `cat` streams a 1 GB file, Ctrl+C stops it within 100 ms and the window keeps repainting | Scripted test in the harness |
| Frame time | 4 ms or less to draw a full 4K screen of text | Renderer timing, logged at `trace` |
| Startup | First frame within 150 ms on a warm start | Timestamp from process start to first present |
| Idle | 0% CPU and no redraws when nothing changes; cursor blink redraws only the cursor cell | OS counters over 60 s idle |
| Memory | 60 MB or less at idle with one tab; 100,000 lines of typical 80-column scrollback within 50 MB more | OS counters after a scripted fill |
| Resize | Reflowing 100,000 scrollback lines never freezes the window for more than one frame | Scripted resize test |

**Regressions fail the build.** Parser, screen-update and render micro-benchmarks run in CI (criterion). A drop of more than 5% against `main` fails the job unless the PR records why in `docs/DECISIONS.md`.

## The judge: how correctness is proven

The agent never decides on its own that something works; a test does. The harness is built in milestone T1, before any rendering, and every later milestone adds to it. A test is never deleted, skipped or loosened to make it pass: an expected output changes only with a written reason in the PR, and every such change is listed in the milestone report.

| Layer | What it catches | When it runs |
| --- | --- | --- |
| Parser unit and property tests | Wrong state transitions; any byte sequence that panics or loops | Every commit |
| Fuzzing (`cargo-fuzz`) of the parser and the whole screen model, with random resizes mixed in | Panics, hangs, unbounded memory, broken invariants (cursor inside the grid, line lengths consistent) | 10 minutes per commit in CI; 8 hours before each checkpoint, run as four 2-hour shards in parallel |
| Golden screens | A byte stream in, an exact screen out: text, attributes, cursor, modes. Stored as reviewable snapshot files | Every commit |
| Differential testing | The same byte streams fed to our core and to `alacritty_terminal` (test-only dependency); every disagreement is triaged and recorded as theirs, ours, or deliberate | Every commit, on a corpus of recorded sessions |
| esctest2 (Thomas Dickey's maintained fork of the iTerm2 conformance suite) | Sequence behaviour checked through the terminal's own reports | Every commit from T2 on; every skip listed with a reason. esctest2 runs live on Linux; on Windows the recorded run is replayed into the core and must produce identical replies and screens |
| vttest | The classic interactive VT100/VT220 screens | Scripted where possible; the rest compared with approved reference screenshots |
| Unicode width table | Our width for every code point versus the Unicode data files, with known disagreements against common `wcwidth` implementations listed | Every commit |
| Real-app scripts | Programs driven through a real PTY (ConPTY on Windows, a Unix PTY on Linux) with scripted keystrokes, compared screen by screen: vim and Neovim, tmux (splits, scrollback, nested), htop, less, man, git log and diff, fzf, lazygit, PowerShell with PSReadLine, cmd | Every PR; Linux in CI, Windows on the self-hosted Windows VM |
| Recorded sessions | asciinema casts of real work replayed and compared, so a bug J.D. hits becomes a permanent test | Every commit |
| Render snapshots | Known screens drawn offscreen to PNG and compared with approved images within a small tolerance | Every PR from T3 on |
| ConPTY live smoke test | The real Windows path: a shell started through ConPTY, a resize, a few queries, with every known ConPTY difference listed in `docs/CONPTY.md` | On the Windows VM, from the milestone that brings the window and process launching (T3); not a required check at first |
| Performance | The budgets in the section above | Micro-benchmarks every PR; full suite at each checkpoint |

**esctest2 on Windows is a replay, not a live run.** The suite needs a Unix terminal, and anything that runs it on Windows (WSL included) routes its output through ConPTY, which interprets sequences itself: that would test ConPTY rather than BugTussle. So the Linux run records what esctest2 sent and what the core answered, and Windows replays the recording into the same core and must produce identical replies and screens. The real Windows path through ConPTY gets its own coverage from the live smoke test in the table above.

**Every bug becomes a test first.** When J.D. reports a glitch, the agent reproduces it as a failing golden screen or recorded session, then fixes it. A fix without a test that failed before it is not done.

**Noise-proof benchmarks.** Shared CI runners give noisy timings. Gate CI on instruction counts (a callgrind-based harness on Linux) and take wall-clock numbers only from the Windows VM and J.D.'s own machines.

## Milestones

Eight milestones, each ending at an automatic gate. The order is deliberate: the core is proven correct with no window at all (T1, T2) before any pixels are drawn, and speed work (T5) comes after the behaviour it must not break is locked down by tests.

Nothing gets a window until the core passes the conformance suites. Each gate is automatic; soaks run on a frozen candidate while the next milestone starts.

| Milestone | Work | Automatic gate |
| --- | --- | --- |
| T0 · Setup | Repo, CI on Linux and Windows, pinned crates, references checked, open decisions answered | CI green on both platforms; core dependency check passes; decisions recorded |
| T1 · Headless core | Parser, screen model, scrollback, widths; golden screens, fuzzing, differential tests | 8-hour fuzz run clean; golden, differential and width tests pass; no window code exists yet |
| T2 · Full coverage | Every v1-must sequence, ConPTY and Unix PTY, real-app scripts and esctest2 in the harness | **Correctness gate:** esctest2 runs live on Linux; on Windows the recorded run is replayed into the core and must produce identical replies and screens. Every real-app script passes on Linux and Windows, headless |
| T3 · First window | GPU renderer, fonts, procedural box drawing, damage tracking, DPI, no-GPU fallback | Render snapshots match; 24-hour scripted soak of PowerShell, ssh and tmux on the VM is clean |
| T4 · Input | Kitty keyboard protocol, IME, AltGr, mouse, selection, paste safety, hyperlinks, search | Layout and IME tests pass (US, UK, German, Japanese), all scripted on the Windows VM |
| T5 · Speed | Latency, throughput, flood, memory and idle work until every budget is met | Every performance budget met on the Windows VM, GPU and no-GPU paths, numbers in the report |
| T6 · Daily driver | Tabs, splits, live config, themes, profiles (PowerShell, cmd, WSL, ssh), installer | 7-day scripted soak clean; tag v1.0; every bug J.D. reports later becomes a test first |
| T7 · Linux and macOS | Wayland and X11 on Linux, Metal on macOS, same harness, platform-specific input tests | Whole harness passes on Linux and macOS; green on GitHub's hosted runners |

T2's gate matters most: no renderer code is written until the headless core passes esctest2 (live on Linux, replayed on Windows) and every real-app script on both platforms. v1.0 is tagged at T6; T7 brings Linux and macOS up to the same bar.

## Working rules for Fable

These rules apply to every session. If a rule and a request in a session conflict, follow the rule, note the conflict in `docs/STATUS.md` for J.D., and keep working.

1. **Keep moving; J.D. is never a gate.** When a milestone's automatic gate passes, write its report and start the next milestone. A soak gate never idles the project: the soak runs on a frozen release candidate while work on the next milestone continues on main. A bug the soak finds is fixed on main, the candidate is rebuilt, and the soak restarts from zero; the gate passes, and v1.0.0 is tagged at T6, only after a clean, uninterrupted soak. Read this whole spec before the first session, and re-read the current milestone's gate at the start of every session.
2. **Branch and PR for every change.** Before every commit: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. The agent merges its own PR once every required check is green; `main` only changes through PRs.
3. **Reports, not approvals.** Each milestone ends with `docs/reports/T<n>.md`, also used as the PR description, with the same parts every time:
   - what was built, in plain English
   - every test suite with pass, fail and skip counts, and each skip's reason
   - performance numbers next to the previous milestone's
   - new dependencies, one line each on why
   - decisions made (also in `docs/DECISIONS.md`, dated)
   - parked items and known issues
   - things worth trying by hand, with exact steps, for whenever J.D. has time
4. **"I'm back."** When J.D. says he's back, start with a short catch-up: milestones finished since he left, what's in progress, headline numbers, decisions made, anything parked or waiting for him. Then take his feedback: each bug he reports becomes a failing test, then a fix, ahead of other work.
5. **Tests decide.** Never mark work done because it looks right. Never weaken, skip or delete a test to get green; change an expected output only with a reason in the PR.
6. **Don't guess.** Crate versions and APIs come from crates.io and docs.rs; sequence behaviour comes from xterm's documentation, the conformance suites or the reference terminals, cited in a code comment or the PR. If no source settles it, choose the xterm-compatible behaviour, record the assumption in `docs/DECISIONS.md` and continue.
7. **Stuck means park, not stop.** After three failed approaches to the same problem, open an issue with what was tried and learned, label it `parked`, and move to other work. A gate can't pass with a parked item inside it, so work on everything that isn't blocked, including headless parts of the next milestone. Stop only when nothing at all is unblocked, and leave a summary in `docs/STATUS.md`.
8. **What waits for J.D.** Only actions outside the repo: publishing to winget or other stores, public announcements, code-signing certificates, changing repo settings or visibility, adding secrets, and anything that costs money. List them under "Waiting for J.D." in `docs/STATUS.md` and keep working around them.
9. **Releases.** Tag a pre-release (`v0.<n>.0`) automatically when each milestone's gate passes, with unsigned builds attached. `v1.0.0` is tagged when T6's gate passes.
10. **Keep the core pure.** The core crate has no window, GPU, font or OS dependency; a CI check of its dependency tree enforces this.
11. **Code rules.** `thiserror` in modules, `anyhow` only at the binary edge, no `unwrap` or `expect` outside tests and startup. `unsafe` only in the PTY/OS layer and in measured fast paths, each block with a comment saying why it is sound, and covered by the fuzzer. Anything that can fire per byte, per cell or per frame logs at `trace` or is rate-limited.
12. **Keep the status current.** `docs/STATUS.md` says where the project stands: current milestone, what's done, what's next, what's parked, what's waiting for J.D. Update it with every merged PR.

## Traps

These are the places terminals usually go wrong. Each one needs a test in the judge before the milestone that touches it closes.

- **Width disagreements.** The program decides where it thinks the cursor is using its own width tables; if ours differ, the screen drifts into garbage. Emoji, variation selectors and East Asian "ambiguous" characters are the usual culprits. Ambiguous characters default to width 1, with a config option for 2; every known disagreement is listed in the width tests.
- **ConPTY is a translator, not a pipe.** On Windows, output passes through ConPTY, which re-renders it, can reorder or drop sequences it doesn't understand, and behaves differently across Windows builds. Test on Windows 10 and 11, look at how Windows Terminal and WezTerm handle it (some terminals ship a newer ConPTY build), and document every workaround in `docs/CONPTY.md`.
- **Don't invent a TERM name.** A custom `TERM` breaks every remote host that lacks its terminfo entry. Report `xterm-256color` and set `COLORTERM=truecolor`.
- **Never let the PTY block the window.** Read the PTY on its own thread, parse off the render thread, use bounded channels, and draw at most once per display frame however fast bytes arrive.
- **Draw only what changed.** Track damaged rows and redraw those; honour synchronized output (mode 2026) so programs can update the screen atomically.
- **Box drawing must join.** Font box-drawing and Powerline glyphs leave hairline gaps between cells; draw them procedurally so lines meet exactly at every font size and scale.
- **Ligatures fight the grid.** Shape runs of text for ligatures, but keep every glyph locked to its cell; a ligature never changes how many cells a line occupies.
- **Font fallback is expensive.** Cache which font covers which character, and fill the glyph atlas lazily with an eviction policy.
- **Scrollback eats memory.** Store lines at the length they actually use, not at the window width, in a ring buffer with a configurable line limit.
- **Resize storms.** Dragging a window edge fires hundreds of resizes. Reflow the display immediately, but tell the PTY the new size only when the drag settles; tmux in particular misbehaves under resize spam.
- **Windows keyboards are a swamp.** AltGr arrives as Ctrl+Alt, dead keys compose, IMEs show inline candidates. Test US, UK and German layouts and the Japanese IME.
- **Untrusted bytes.** Anything shown in the terminal may come from a hostile file or server. Cap every size taken from a parameter (`CSI 99999999 @` must not allocate), cap title length, keep echo-back reports off, and strip escape characters from pasted text so a paste can't end bracketed-paste mode early.
- **No GPU is a normal case.** RDP sessions, VMs and remote-desktop sessions often have no usable GPU, and a driver update or sleep can lose the GPU device mid-session. The terminal falls back cleanly and recovers a lost device without losing the session.
- **Per-monitor DPI.** Moving the window between monitors with different scaling must re-rasterize fonts and keep cell sizes in whole pixels, or seams appear.
- **Polish waits for correctness.** Tabs, themes and animations are tempting and come only after the correctness gates pass.

## Decisions made

J.D. settled these on 2026-12-12. Anything new goes in `docs/DECISIONS.md`.

| Decision | Answer |
| --- | --- |
| Name | BugTussle |
| Licence | Open source, MIT OR Apache-2.0 |
| Repo | `farmnerds-net/bugtussle`, public |
| Windows testing | A self-hosted runner on a Windows VM for desktop-level tests; GitHub's hosted runners for ordinary CI. Until J.D. registers the VM runner, Windows work runs on the hosted runners |
| Performance budgets | The proposed numbers stand; the agent may tighten them |
| Look | Badass and cozy: Gruvbox Dark, JetBrains Mono (see Look and feel) |
| After v1 | Built-in SSH and saved hosts, then Eternal Terminal (et) sessions, image protocols and embedding the core in Mansfield, once v1 is battle-tested |
| Persistent sessions | Eternal Terminal (et) first, right after built-in SSH. et is Apache-2.0, so its code may be read and ported; it keeps the normal byte stream, so the parser, scrollback and tests stay unchanged. Pin the et protocol version and test against a real et server. If upstream et stalls, J.D. may adopt it as a fork under a new name. Mosh is a maybe after et, only if typing lag proves to be the real problem; mosh is GPLv3, so any mosh support is a clean-room rewrite with no copied code |
| Feature scope | No feature parity with other terminals. Borrow per area: Ghostty for the core/app split, WezTerm for Windows and ConPTY, Alacritty for a lean, fast core |
| Checkpoints | All automatic. J.D. never blocks progress; he reads reports and tests when he has time (see Working rules) |

## References

Links written from memory; the agent confirms each one resolves at T0 and replaces any that moved.

- [xterm control sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html), the behaviour reference
- [DEC ANSI parser state machine](https://vt100.net/emu/dec_ansi_parser), the parser's design
- [esctest2](https://github.com/ThomasDickey/esctest2) and [vttest](https://invisible-island.net/vttest/), conformance suites
- [kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/)
- [UAX #11 East Asian Width](https://www.unicode.org/reports/tr11/) and [UAX #29 text segmentation](https://www.unicode.org/reports/tr29/)
- [vtebench](https://github.com/alacritty/vtebench) (throughput) and [Typometer](https://github.com/pavelfatin/typometer) (latency)
- Reference terminals: [Alacritty](https://github.com/alacritty/alacritty), [WezTerm](https://github.com/wez/wezterm), [Ghostty](https://github.com/ghostty-org/ghostty), [Windows Terminal](https://github.com/microsoft/terminal)
