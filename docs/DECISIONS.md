# Decisions

Dated decisions made while building BugTussle, newest first. The spec's own
"Decisions" and "Decisions made" sections (settled by J.D. on 2026-12-12) are
not repeated here; this file holds everything decided after that.

## 2026-12-14 (T2, the kitty keyboard protocol)

- **Written from the protocol's specification**, kitty's
  `docs/keyboard-protocol.rst`, and not from kitty's code, which is GPL.
  Where the specification leaves something open, Alacritty's
  implementation (Apache-2.0) was read to see how another terminal took
  it. The tests quote the specification section by section.
- **Flags 1, 2, 4, 8 and 16 are implemented; 32 is not.** Flag 32 adds a
  serial number to each event for kitty's protocol for opening URLs,
  which BugTussle does not have. The specification says a terminal
  reports only the flags it supports, so 32 is never set and never
  reported, and a program that asks finds out.
- **Each screen, main and alternate, has its own flags and its own stack
  of 16.** A push onto a full stack drops the oldest entry and a pop past
  the bottom resets the flags, as the specification says. The limit is
  BugTussle's choice; the specification asks only for one.
- **Both resets clear the flags and stacks of both screens.** The
  specification does not mention resets. A reset is what a user reaches
  for when a program has died and left the keyboard in its mode, so it
  has to undo this; the soft reset already undoes the other keyboard
  modes.
- **With the first flag, Enter, Tab and Backspace send their legacy bytes
  only when nothing is held.** The specification excepts the three keys
  so that a shell stays usable after a program left the flag on, and
  does not say whether that covers Shift+Enter. It cannot: telling
  Shift+Enter from Enter is what programs turn the flag on for.
  Alacritty reads it the same way. Lock keys do not count as held.
- **Lock modifiers are left out for keys that type and for those three
  keys unless every key is reported (flag 8)**, which is the
  specification's rule for keys that type, extended to the three keys
  that share its reason. Cursor, editing and function keys carry them
  under any flag, as the specification's general rule on modifiers has
  it: Up with Num Lock on is `CSI 1 ; 129 A`.
- **Under any flag the cursor, editing and function keys use the
  protocol's forms**: `CSI` where the legacy encoding had `SS3` for
  application cursor keys, F3 as `CSI 13 ~`, F13 up and the keys with no
  legacy encoding as numbers in the private use area. The keypad's own
  numbers come with flag 1 or 8, as the specification says; with only
  the other flags its cursor keys and Enter are the keys they are named
  for.
- **Flag 2 by itself reports repeats and releases of the keys that are
  escape codes anyway**, and the release of Escape, which is not one of
  the three excepted keys. The specification defines the flag and does
  not say what it means without flag 1; this is what Alacritty does.
- **A key types text when nothing but Shift is held.** With flags 8 and
  16 a key's text is added only then, or when the host composed it:
  Control+A and Alt+A carry none. The specification's own Alt example is
  one where the system used Alt up in making the text.
- **The key number of text with no key is 0**, as specified, and such
  text (an input method committing a word) is sent as text unless flag 8
  is set, and dropped when flag 8 is set without 16: the program asked
  for keys and not for text.
- **Alternate keys: the shifted key only with Shift held, and the
  base-layout key only when it differs from the key.** The first is the
  specification's rule; the second leaves out a field that would repeat
  the key's own number.
- **The first field of a text report's modifiers is left empty when
  there are none** (`CSI 97 ; ; 97 u`), as in the specification's
  examples. Alacritty writes a 1 there; both are valid to read.
- **A control character is never a key or part of a key's text.**
  `Key::Char` with one sends nothing in any encoding, and one in composed
  text is dropped. The specification requires the second for reported
  text; doing it everywhere means nothing the host passes as text can
  arrive at a program as a control sequence.
- **Caps Lock capitalises letters in the core**, with Shift undoing it.
  The host names keys by their unshifted character, so the lock cannot be
  applied anywhere else. The first keyboard change ignored it; listed
  under "Expectations changed in T2".
- **Neovim 0.9 uses the protocol when it finds it**, which the real-app
  script now shows: it asks with `CSI ? u`, pushes flag 1, and takes
  Escape as `CSI 27 u` and Control+W as `CSI 119 ; 5 u` from the script.
  It does this on the alternate screen; back in the shell the flags are
  clear.

## 2026-12-14 (T2, the keyboard: legacy encoding)

- **The host names keys; the core encodes them.** A key event says which
  key (by what it is: a character key, Enter, F5, keypad 7), which
  modifiers were held or locked, and whether it went down, repeated or
  came up. `Terminal::key` answers with the bytes to write to the
  program, for the modes the program has set. No layout or platform
  knowledge is in the core: the host says what character a key types and,
  when it knows, what Shift makes of it.
- **The legacy encoding is xterm's for a PC keyboard with its default
  settings**, taken from its control sequences document and `input.c`:
  cursor keys and Home and End as `CSI` or, with DECCKM, `SS3`; the
  editing and function keys as `CSI number ~`; F1 to F4 as `SS3 P` to
  `S`; modifiers as a second parameter, 1 plus Shift (1), Alt (2) and
  Control (4); F13 to F20 with the VT220's numbers and F21 up numbered
  from 42; the menu key as the VT220's Do key.
- **Alt puts ESC in front of what the key sends.** xterm calls this
  `metaSendsEscape`. Built with its defaults it has it off and sets the
  eighth bit of the character instead, which cannot work in UTF-8.
  Every current terminal sends the ESC, and programs expect it.
- **Control turns a character into a control character by Xlib's rule**
  (`XLookupString`, read from libX11's `KeyBind.c`): `@` to `~` and space
  lose their top bits; 2 is NUL, 3 to 7 are ESC to US, 8 is DEL, `/` is
  US; anything else is left alone. xterm's one addition is kept: Control
  with `?` is DEL. As in X, the rule is applied to the character Shift
  gave, so Control+Shift+2 on a US keyboard is NUL by way of `@`.
- **Backspace sends DEL, and BS with Control; DECBKM (`?67`) swaps
  them.** xterm's own default is BS unless it is built or configured
  otherwise, and Linux distributions configure it to DEL; `kbs` in
  Ubuntu's terminfo entry for `xterm-256color`, which is what programs
  look the key up in, is DEL.
- **Super, Hyper, Meta and the lock keys do not appear in the legacy
  encoding.** xterm leaves Meta out of its parameters unless
  `alwaysUseMods` is set. They will be reported under the kitty keyboard
  protocol, which has a place for them.
- **The keypad follows xterm, Num Lock included.** In numeric mode a
  keypad key sends the character on it, whatever is held. With the
  application keypad on (DECKPAM, `?66`) it sends its `SS3` code, with
  xterm's modifier parameter between the two when something is held,
  unless Num Lock is lit, which overrides application mode: vim turns
  the application keypad on at startup and expects digits. The keypad's
  cursor and editing keys (what the host reports with Num Lock off) are
  the keys they are named for, as in xterm, which converts them before
  anything else. A host on a platform without Num Lock says it is on.
- **Composed text is sent as it is.** When the host's keyboard layer
  made text the key and modifiers do not explain (AltGr, a dead key, an
  input method), the event carries the text and the modifiers are taken
  as used up in making it. How Windows reports those is T4's work.
- **Keys with no legacy encoding send nothing**: Caps Lock, Scroll Lock,
  Num Lock, Print Screen, Pause, and any key coming up. kitty sends
  `CSI u` for some of these even in legacy mode; xterm sends nothing,
  and a program that never asked for `CSI u` cannot read it.
- **With SRM reset, what a key sends is also shown on the terminal.**
  xterm echoes everything it sends this way, its own reports included;
  BugTussle echoes what is typed and not its reports.
- **A locked keyboard (KAM) sends nothing**, as in xterm.
- **The real-app scripts press keys through the encoder** where they
  used to type the bytes: Page Down and End in less, Page Up in tmux's
  copy mode, the cursor keys in vim (which sets application cursor
  keys) and fzf. The stored screens did not change.

## 2026-12-14 (T2, real-app scripts)

- **A real-app script is a test that types at a real program and compares
  the whole terminal with a stored screen after each step.** The stored
  screen is the golden-screen snapshot, so styles, modes and the cursor
  count as much as the text. A failing check does not stop the script:
  one run reports every screen that differs. A stored screen no step
  checks, a step checked twice and a program that does not end by itself
  are failures too.
- **The scripts are ignored by default and CI runs all of them**, the same
  arrangement as esctest2: they need programs installed. A program that
  is missing fails its script.
- **They run in a CI job of their own on `ubuntu-24.04`, by name.** A
  stored screen is right for one version of a program. `ubuntu-latest`
  had already moved to a newer Ubuntu, which the first run showed: four
  scripts differed, none through a fault of the terminal (vim's ruler on
  unasked, Neovim's new default colours, less leaving the cursor one
  column further, fzf turning on bracketed paste). 24.04 is what the
  workspace runs, so what CI sees can be reproduced and read there. The
  job installs the programs with apt and prints their versions in a
  notice. It is a new check, so it is not one of the required ones;
  the agent waits for it like the rest. The existing jobs stay on
  `ubuntu-latest`.
- **Each script gets an empty home directory and a fixed environment**, and
  programs start without configuration, so a screen shows the terminal's
  behaviour and not the machine's. Where a program shows the machine or
  the clock whatever is done, nothing is stored and the script checks
  what is always there: htop's screen, and tmux's copy mode, which shows
  the time each line was written.
- **tmux turns on left and right margins once the device attributes say
  the terminal has them** (entry 21, added earlier today). The tmux
  script's screens were stored before that change and again after it,
  and differ only in that the mode is on: scrolling a pane with DECSLRM
  draws the same screen as scrolling it without.
- **tmux drops keys that arrive in the same write as a key opening its
  prompt or copy mode.** Seen first as a script failure and then
  reproduced on a bare pseudo-terminal with no terminal emulator at all,
  so it is tmux's doing. The script types such a key, waits for the
  screen, and types the rest.
- **lazygit is not scripted yet.** Ubuntu 24.04 has no package for it,
  and fetching a binary into CI is new outside code in the pipeline,
  which so far has none. To be settled with the next batch of scripts:
  a release download pinned by checksum, or leaving it to the Windows
  VM.
- **A session can record itself**: the program's output piece by piece,
  the core's replies, what was typed, and resizes, in order. A test
  shows that the output and resizes of a recording, fed to a fresh core,
  end on the same screen with the same replies. This is the mechanism
  the esctest2 replay on Windows and the recorded sessions will use;
  neither has a file format yet.

## 2026-12-14 (T2, device attributes)

- **Secondary device attributes are `CSI > 64 ; 414 ; 0 c`.** 64 is a
  VT520, which matches the conformance level the terminal starts at. 414
  is the patch level of the xterm whose source the core is checked
  against, kept as one constant to raise when the core is checked against
  a newer xterm. A program that sees `TERM=xterm-256color` reads the
  number as an xterm patch level, and esctest2 checks that it looks like
  one (314 to 999). T1 sent the crate version as a number, 100 for 0.1.0,
  which says nothing true in those terms. XTVERSION (`CSI > q`) still
  says "BugTussle" and the real version, for programs that want to know
  who they are talking to.
- **What vim 9.1 does with it, recorded on a real pseudo-terminal** with
  both answers. It sends `CSI > c` at startup either way. With 414 it
  goes on to ask for 37 capabilities with XTGETTCAP (the number
  of colours and its key codes) and for the cursor style with DECRQSS;
  with 100 it asks for neither. BugTussle answers the colours and the
  cursor style, and "not known" for the keys until the input encoder
  exists, which leaves vim with the key codes of its terminfo entry. Its
  choice of mouse protocol is SGR with either answer. (An earlier draft
  of this entry said the number decides that; the recording says it does
  not.)
- **What the number may promise that BugTussle does not have:** vim sends
  `CSI > 4 ; 2 m` (modifyOtherKeys) whatever the version, and asks for it
  back with `CSI ? 4 m`. Neither is answered today, and vim carries on
  with ordinary keys. Whether to implement modifyOtherKeys is decided
  with the input encoder; the spec asks for the kitty keyboard protocol,
  not this. Other programs that read the number have not been run yet;
  the real-app scripts are where a bad effect would show.
- **Primary device attributes are `CSI ? 65 ; 1 ; 6 ; 21 ; 22 ; 28 c`**: a
  level-5 terminal with 132 columns, selective erase, horizontal
  scrolling, ANSI colour and rectangular editing. These are the entries
  of xterm's list for a VT520 that BugTussle has. Left out because
  BugTussle does not have them: printer (2), user-defined keys (8),
  national replacement character sets (9), the DEC technical set (15),
  locator (16, 29), terminal state interrogation (17) and user windows
  (18). Like xterm's, the answer says what the terminal is and does not
  change with DECSCL. `ESC Z` gets the same answer.
- **esctest2's two primary-attribute tests are skipped** with that
  reason: they pass only for a terminal that claims xterm's whole list.
  This is the outcome foreseen on 2026-12-13 (conformance level).
- **DECXCPR ends with the page number, 1, from level 3**, which is
  xterm's rule for a terminal that is a VT330 or later.
- This settles T1's open assumption about the version number, and empties
  the esctest2 failing list.

## 2026-12-14 (T2, carriage return and cursor restore with margins)

- **A carriage return from right of the right margin goes to the first
  column.** With left and right margins set, the cursor returns to the
  left margin only from between the two margins; from outside them on
  either side it returns to the first column, whatever row it is on. In
  origin mode it always returns to the left margin. This is xterm's
  `CarriageReturn` with its default `marginOptions` of 7, which is also
  what esctest2 is told BugTussle does (`--xterm-margin-opts=7`). LF, VT
  and FF in new-line mode, and NEL, return the same way, since in xterm
  each is an index followed by that carriage return. XTMARGINS, the
  sequence xterm 413 added to switch these options, is not implemented.
- **Autowrap is not a carriage return.** Text that wraps continues at
  the left margin wherever the line was, as xterm's `WrapLine` has it,
  and so does the wrap a tab takes first under `?41`.
- **`NEL_MovesDoesNotScrollOutsideLeftRight` is skipped**, the one
  esctest2 test skipped for being wrong and not for asking for something
  BugTussle will not have. It expects NEL from right of the right margin
  to end on the left margin. For margin option 2 it first moves its own
  starting point to column 1, then asks the suite's model of carriage
  return where column 1 returns to, and the model answers "the left
  margin". xterm's source says the first column, and `SM_LNM_LR`, which
  checks the same motion without that extra step, expects the first
  column. The two tests cannot both pass under one option value. The
  other way out was to keep the old behaviour and tell esctest2 the
  options are 5, which passes all three option-dependent tests with no
  skip, and was turned down because it leaves BugTussle unlike a stock
  xterm for the sake of a test that disagrees with xterm. Two core tests
  hold the behaviour the skipped test would have checked. Put to J.D. on
  2026-12-13 with this recommendation; he said to continue.
- **A cursor restored in origin mode stops at the right and bottom
  margins.** Found while testing the above: xterm's `CursorRestoreFlags`
  sends the saved position through the same addressing as CUP when the
  restored state has origin mode on, so margins set after the save still
  hold it. It does not pull the cursor right to the left margin or down
  to the top one, and neither does BugTussle. Out of origin mode the
  cursor goes back exactly where it was.

## 2026-12-13 (T2, status reports, saved modes)

- **The DEC status requests are answered as a terminal with nothing
  attached answers them**, each from the conformance level xterm gives it
  at: no printer (`?15n`, reply `?13n`), user-defined keys locked
  (`?25n`, `?20n`: BugTussle has none to define), a North American
  keyboard (`?26n`, `?27;1n`, with the ready and LK201 fields added at
  levels 3 and 4), no locator (`?55n`, `?53n`; `?56n`, `?57;0n`), no macro
  space (`?62n`), a memory checksum of zero (`?63n`), no data errors
  (`?75n`, `?70n`) and no other sessions (`?85n`, `?83n`). All fixed
  text: nothing a program sends comes back, bar the checksum's request
  number, which is a number.
- **In origin mode the cursor position report counts columns from the
  left margin**, as it already counted rows from the top margin. xterm
  does (the CPR case in `charproc.c`).
- **HPA is addressed as CHA is**, from the left margin in origin mode
  and no further than the right one (xterm's `CursorSet`). T1 had it
  count from the screen's edge, from the name of an esctest2 test that
  passed either way until the report above was corrected. Listed under
  "Expectations changed in T2".
- **The page number xterm adds to DECXCPR at level 4, and the shape of
  the keyboard report esctest2 expects, wait for the device-attribute
  decision.** esctest2 works out what to expect from the terminal type
  DA2 claims, so these can only be settled together with it.
  `DECDSR_DSRKeyboard` stays on the failing list with the four
  device-attribute tests.
- **XTSAVE and XTRESTORE (`CSI ? Pm s`, `CSI ? Pm r`) save and restore
  the private modes BugTussle has**, one remembered value per mode,
  restored through the same code that sets the mode. Two differences
  from xterm, both deliberate. Restoring a mode that was never saved
  does nothing; xterm sets it to "reset", the value its table starts
  with, which would switch autowrap off and hide the cursor for a
  program that restores without saving. And a full reset forgets what
  was saved, where xterm's table outlives it (nothing in `ReallyReset`
  touches it); a soft reset keeps it in both.
- **Carriage return from right of the right margin is left as it was,
  and parked.** xterm's source and one esctest2 test say the first
  column, another esctest2 test says the left margin from the same
  place. See "Parked" in STATUS for the two ways out.

## 2026-12-13 (T2, special colours, XTGETTCAP, X11 colour spaces)

- **xterm's five special colours are kept and reported, and not drawn
  with.** They are the colours xterm can show bold, underlined, blinking,
  reversed and italic text in, in place of the attribute, when a resource
  for each says so; none does by default, and the sequence that turns
  them on (OSC 6) is not implemented. OSC 5 sets and asks for them by
  their own numbers 0 to 4, OSC 4 reaches them as 256 to 260, OSC 105
  resets them, and so does OSC 104, by number or all at once, and both
  terminal resets, exactly as xterm's code has it. Each is the text
  colour until a program sets it, as in xterm's resources.
- **XTGETTCAP (`DCS + q`) is answered** for the number of colours (`Co`,
  `colors`: 256), the terminal's name (`TN`, `name`: the value of
  `TERM`) and direct colour (`RGB`: 8 bits a channel). The reply has
  xterm's shape to the letter, including that a name it does not know is
  echoed back and ends the reply. Only hexadecimal digits from the
  request are echoed, and the values are fixed, so nothing a program
  sends comes back as text. Key capabilities, which xterm also answers,
  wait for the input encoder. A request longer than 256 bytes is
  answered as unknown without being read. XTSETTCAP stays ignored.
- **Colours named in X11's colour-management spaces are not read:**
  `CIELab:`, `CIELuv:`, `CIEXYZ:`, `CIEuvY:`, `CIExyY:`, `TekHVC:` and
  `rgbi:`. xterm hands colour names to Xlib, whose Xcms converts these
  using the X server's description of its screen; esctest2 expects, for
  one, that `rgbi:0.5/0.5/0.5` reads back as `c1c1/bbbb/bbbb`, which is
  one server's gamma table and nothing a terminal that is not an X
  client can know. The 21 esctest2 tests for them are on `skipped.txt`
  with that reason and go in the T2 report. The `rgb:` and `#` forms are
  read as before.
- **The esctest2 run gives the terminal xterm's default colours, black
  text on white.** The suite sets exactly those before each test and one
  test expects OSC 110 to bring the same colour back. It is a setting of
  the run, like the window size; the app's own default theme is not
  changed.
- **The esctest2 log reader passes over lines a test logs itself**
  between its name and its verdict. The first test to pass while doing
  that showed it could not.

## 2026-12-13 (T2, column operations)

- **DECIC and DECDC work on every line of the scrolling region**, between
  the left and right margins, at the cursor's column, and only when the
  cursor is inside the region both ways (xterm's `xtermColScroll`). They
  are ICH and DCH done on each line, so the same code does both, wide
  characters included. The cursor does not move and a pending wrap stays
  pending, since xterm puts the cursor back exactly as it was.
- **DECBI and DECFI follow xterm's `xtermColIndex`.** Away from the
  margin they are cursor-left and cursor-right, with everything those do
  (the back index reverse-wraps if reverse wrap is on). At the left
  margin DECBI inserts a column there; at the right margin DECFI deletes
  the column at the left margin. If the cursor's line is outside the
  scrolling region, at the margin nothing happens at all.
- **All four need level 4**, as in xterm.

## 2026-12-13 (T2, attribute rectangles, SGR report)

- **XTREPORTSGR (`CSI Pt;Pl;Pb;Pr # |`) is answered without asking.**
  It reports the rendition the cells of a rectangle share, as SGR
  parameters. Unlike the checksum report it says nothing about what is
  written in the cells, and its reply is digits, `;`, `:` and `m`, which
  cannot carry text into a shell. xterm does not gate it either, by
  permission or by level. A rectangle that is none reports a reset, as in
  xterm.
- **Double underline is reported as 21**, in XTREPORTSGR and in the SGR
  status string (DECRQSS), which until now said `4:2`. xterm writes 21
  in both, esctest2 looks for 21, and two reports of one thing should
  agree. No test or golden screen depended on the old form. The kinds of
  underline xterm does not have (curly, dotted, dashed) keep `4:3` to
  `4:5`, the only form they have. An underline counts as shared only
  between cells with the same kind.
- **DECCARA and DECRARA follow xterm's `ScrnMarkRectangle`.** The
  attributes are bold, underline, blink, inverse and invisible; 0 means
  the first four (xterm's "SGR mask"), not all five. DECCARA also takes
  22, 24, 25, 27 and 28 to clear; DECRARA only toggles. With no
  attribute given nothing changes: xterm does not read a missing
  parameter as 0 here, and skips an empty place in the list.
- **Stream or rectangle (DECSACE).** As a stream, the default, the first
  line is changed from the left number, the last up to the right number
  and lines between whole, along the lines of the screen even in origin
  mode; cells nothing was written to are skipped. As a rectangle those
  cells become blanks first, even when no attribute is given. All of it
  is xterm's. A last column left of the first is refused in both modes,
  because xterm checks the numbers as a rectangle before reading them as
  a stream.
- **Underline and the kinds xterm lacks:** setting underline leaves a
  cell that is already underlined some way as it is; clearing or toggling
  removes any kind.

## 2026-12-13 (T2, rectangle operations)

- **In origin mode a rectangle is the margins' business entirely.** Its
  numbers count from the top and left margins and none of its edges can
  pass a margin; an edge left out is that margin. This is xterm, and it
  corrects the checksum report, which let the far edges run to the edge
  of the screen. One thing is not xterm's: it adds the margin offset
  twice to a top or left edge that was left out, which looks like an
  oversight; here an edge left out is the margin.
- **DECFRA fills with the pen's rendition, protection included, and
  xterm's rule for colours:** if the pen has a foreground or background
  colour the cells get the pen's pair, otherwise they keep their own.
  The character may be printable ASCII, Latin-1 from 160, or any other
  character one cell wide. xterm also accepts two-cell characters and
  puts one in each cell; those are refused, with controls and combining
  marks. No character, or 0, is a space.
- **DECERA erases as ED erases**: the cells become unwritten, plain, in
  the pen's background, protected or not. xterm instead writes spaces in
  the pen's rendition and keeps each cell's colours when the pen has
  none, so an erased rectangle can stay red. No DEC terminal does that
  (the manuals have DECERA remove the attributes), and a second kind of
  "erased" would be one more thing for the renderer, selection and reflow
  to tell apart.
- **DECSERA turns unprotected characters into spaces and leaves their
  rendition**, as the manuals say and xterm does. It looks only for DEC
  protection: with the ISO marks in use it spares nothing, which is
  xterm's behaviour and what esctest2 tests.
- **DECCRA reads the whole source, then writes**, so overlapping copies
  work. Page numbers are ignored: there is one page. What would land
  past the screen, or in origin mode past the margins, is dropped.
- **A wide character cut by a rectangle's edge is blanked whole**, both
  halves, in the fill, the selective erase and at the destination of a
  copy; half of one at the edge of a copy's source arrives as a blank.
  xterm does the first three and leaves an orphan half in some copies.
- **DECSACE keeps 0, 1 or 2** and ignores other values (xterm stores
  whatever it is sent). It survives a soft reset and not a full one, as
  in xterm. DECCARA and DECRARA, which use it, come next.
- **None of these needs permission.** They write to the screen the
  program already owns and report nothing.

## 2026-12-13 (T2, protected characters)

- **Two ways to protect characters, one mark, as in xterm.** DECSCA
  (`CSI Ps " q`) and SPA/EPA (`ESC V`, `ESC W`) both set the same mark on
  what is written. The screen remembers which was used last, and that
  decides which erases respect every mark on it: after DECSCA only the
  selective erases (DECSED `CSI ? J`, DECSEL `CSI ? K`); after SPA also
  ED, EL and ECH. Until one of them is used, and after a reset, no erase
  looks at the marks. This is xterm's `protected_mode` and nothing in it
  is BugTussle's own, except the next point.
- **A whole-screen erase that finds nothing protected does not switch
  protection off.** xterm does that, to make later erases cheaper, while
  the pen may still be protecting: the next characters are marked and yet
  erasable. Here the kind of protection changes only by DECSCA, SPA and
  the resets.
- **The mark is a field of `Style`** although SGR does not set it and
  SGR 0 keeps it, because it travels exactly as the rendition does: pen
  to cell, and into what DECSC saves (xterm's `DECSC_FLAGS`). Erasing a
  cell, by any erase that takes it, removes the mark. Printing over,
  inserting, deleting and scrolling treat protected cells like any
  others.
- **A protected erase to the end of a line still ends the line's wrap**,
  as xterm's `ClearRight` does whatever is kept.
- **DECSED 3 clears the scrollback like ED 3**; xterm sends both through
  the same code.
- **DECRQSS for DECSCA answers 1 only while the DEC kind is in use and
  the pen is protecting**, as xterm does; with the ISO marks it says 0.
- **DECRQCRA adds 4 for a protected cell**, xterm's attribute bit.

## 2026-12-13 (T2, mode reports, reverse wrap)

- **DECRQM answers as xterm does for what BugTussle has or will never
  have, and "not recognised" for what xterm has and BugTussle does not.**
  The ANSI modes of block-mode terminals (1, 5, 7, 10, 11, 13 to 19) and
  the DEC modes of DEC hardware (`?8`, `?11`, `?13`, `?14`, `?16`, `?53`,
  `?59`, `?60`, `?61`, `?64`, `?68`, `?73`) answer 4, permanently reset.
  Control representation mode (3) answers 2 and cannot be set, as in
  xterm. A printer (`?18`, `?19`), national replacement character sets
  (`?42`) and `?35` (a Hebrew keyboard on a VT520, a font-size shortcut in
  xterm) answer 0: xterm says "reset" because it has them, and saying the
  same would be claiming a feature. The four esctest2 tests that ask for
  that are on `skipped.txt` with this reason, the first entries there.
  They go in the T2 report.
- **New modes that only record what the program asked:** keyboard lock
  (KAM, 2), send/receive (SRM, 12, set at power-on), smooth scroll
  (`?4`), backarrow sends backspace (`?67`). The core stores and reports
  them. KAM, SRM and `?67` are for the input encoder to honour when it is
  built; smooth scroll is the renderer's to honour or ignore. `?66`
  (DECNKM) is the application keypad under its mode number, one switch
  with `ESC =` and `ESC >`, as in xterm. A soft reset unlocks the keyboard
  and leaves the others, as in xterm.
- **Reverse wrap follows xterm since patch 383: two modes.** `?45` goes
  back from the left of a line to the end of the line above only when
  autowrap continued that line, and so stops at the start of a wrapped
  paragraph. `?1045` goes back over any line and treats the scrolling
  region as a ring, top line to bottom line. Both need autowrap, a
  pending wrap takes the first step, the turn goes to the right margin,
  and a soft reset turns both off. With both set, `?1045` decides.
  Both are off at power-on.
- **Three places where xterm's `CursorBack` is not followed**, each a
  corner its own code does not seem to intend. On the first line of the
  screen, outside the scrolling region, with `?1045`: xterm computes a
  line above the screen; BugTussle stops at the first column. With `?45`
  and nothing above: the same. Below the scrolling region with `?45`, when
  the line above was not continued: xterm leaves the cursor one line up
  without having wrapped; BugTussle leaves it on its line. Reverse wrap
  never goes into the scrollback.
- **A line that autowrap turned at a right margin gets a mark of its
  own** (`Row::turned`), read only by reverse wrap. xterm marks every
  autowrapped line the same way; BugTussle's `wrapped` mark stays "ran to
  the edge of the screen", because reflow and copying must not join text
  laid out between margins.
- **`?41`, xterm's fix for old curses:** a tab that arrives while a wrap
  is pending takes the wrap first. The wrap goes where autowrap goes, the
  left margin; xterm starts the tab from the first column of the screen,
  which differs only when a tab stop lies at or left of the left margin.
  The line is not marked as wrapped, as in xterm.
- **DECSNLS (`CSI Ps * |`) asks the application for 1 to 255 lines**,
  from level 4, as a resize request like the others. DECRQSS answers for
  lines per page (`t`) and per screen (`*|`) with the rows there are, and
  for the status line (`$}`, `$~`) with 0: there is none, and DECSASD
  and DECSSDT are ignored.

## 2026-12-13 (T2, conformance level, 132 columns, clipboard data)

- **DECSCL (`CSI Ps ; Ps " p`) sets a conformance level from 1 to 5, and
  the terminal starts at 5**, a VT520, which is how esctest2 expects xterm
  to be set up. Changing level is a soft reset, as in xterm, which sides
  with the VT220 manual and DEC STD 070 against the later manuals' "hard
  reset". A full reset returns to level 5; a soft reset keeps the level.
- **Replies are always 7-bit.** DECSCL's second parameter asks for 7-bit
  or 8-bit controls in replies. A C1 control byte is not valid UTF-8, and
  T1 already decided C1 bytes are not controls here, so the parameter is
  accepted and DECRQSS reports 7-bit whatever was asked.
- **Three things depend on the level, the ones esctest2 checks:** mode
  requests (DECRQM) from level 3, left and right margins (DECLRMM,
  DECSLRM) and checksum reports from level 4, DECNCSM from level 5. xterm
  gates some sixty places by level; the rest are not reproduced, because
  no program lowers the level in practice and nothing tests them.
- **Device attributes are not changed yet.** esctest2's two DA tests want
  xterm's exact feature list, which includes a printer, a locator and
  national character sets that BugTussle does not have; its two DA2 tests
  want terminal type 64 and a version between 314 and 999, which is to say
  an xterm patch number. What to claim is a question about real programs
  (vim reads the DA2 number), so it is decided with the real-app scripts.
  Until then the four tests stay on the failing list. The likely outcome
  is an honest DA1 (level 65 with the features that exist), which the DA1
  tests cannot pass and which would move them to the skip list with that
  reason.
- **DECCOLM (`?3`) switches between 80 and 132 columns by asking the
  application**, with the same `WindowRequest` a resize sequence makes, so
  it needs window operations allowed. It does nothing at all unless `?40`
  allows it, which it does not at power-on, as with xterm's `c132`. The
  mode clears the screen (unless DECNCSM, `?95`, says to keep it), removes
  the margins and homes the cursor. A full reset from 132 columns asks for
  80 again.
- **`?40` survives every reset**, soft and full. xterm keeps it in a field
  no reset touches and consults it during a full reset to decide whether
  to go back to 80 columns; esctest2's RIS test depends on that.
- **OSC 52 data is decoded the way xterm decodes it:** the characters of
  the base64 alphabet count, everything else is skipped, leftover bits are
  dropped. This reverses a T1 decision to ignore anything but clean
  base64, which rested on a wrong belief about xterm. Line-wrapped base64
  and base64 with junk after it now work, as they do in xterm; esctest2
  sends the latter. One T1 protection is kept in a narrower form: data
  with no base64 character in it at all is ignored, so garbage cannot
  empty the user's clipboard, while an empty `Pd` still can.
- **esctest2 is told window operations are enabled**
  (`--options xtermWinopsEnabled`), because in the session they are.
  Without the option esctest2 expects the tests that need them to fail and
  counts a pass as an error. Seven tests that were set aside now run.
- **The session has pretend clipboards** (`Session::open_clipboards`): it
  keeps what programs write and answers reads from it, playing the
  application as it does for the window. Clipboard reads stay off by
  default in the core.

## 2026-12-13 (T2, window operations and titles)

- **What a program asks of the window becomes a request for the
  application.** The core has no window. `CSI 1 t` to `CSI 10 t` and
  DECSLPP turn into `WindowRequest` values the application collects and
  may carry out; the core changes nothing by itself. At most 64 wait; a
  flood drops the oldest.
- **Off by default.** Moving, resizing, iconifying, maximising: only when
  the application calls `Screen::set_window_ops(true)`. A program has no
  business rearranging the user's desktop unless the user said so, and
  xterm's `allowWindowOps` defaults to off as well. Whether the app offers
  the switch at all is a T6 (config) question; the harness turns it on so
  the code is tested.
- **Reports are answered from what the application says about its
  window** (`Screen::set_window_info`). Three are always answered, because
  programs use them to size images and they reveal nothing a program
  could not measure another way: the text area in cells (18), the text
  area in pixels (14) and the cell size (16). The window's state (11) and
  position (13) and the screen's size (15, 19) say something about the
  user's desktop and are answered only with window operations allowed.
  With no window described, only 18 has an answer.
- **Title and icon-name reports (20, 21) have their own switch,
  `Screen::set_title_reports`, off by default.** This is the spec's rule:
  they echo text a program chose back as if typed. Titles are stored
  without control characters, so even when allowed a report cannot carry
  an escape or a line break.
- **The title stack (22, 23) is always on.** It is state of ours and
  nothing more, and vim relies on it. Ten levels as in xterm, including
  its rule that a level holding only one of the two names takes the other
  from the nearest level below, and the third parameter that addresses a
  level directly.
- **Title modes (`CSI > Pm t`, `CSI > Pm T`): hex for setting (0) and for
  reporting (1) are implemented; 2 and 3 are accepted and change
  nothing,** because they choose UTF-8 over Latin-1 and titles here are
  always UTF-8. A title that is not valid hex while mode 0 is on is
  ignored. A full reset puts the modes back.
- **The parser now remembers whether a parameter was written out.**
  xterm reads `CSI 8 ; ; 100 t` (height left out: keep it) differently
  from `CSI 8 ; 0 ; 100 t` (zero: as tall as the screen). Both were stored
  as 0. `Params::is_given` tells them apart; it costs one bit per value.
- **The harness has a model window.** `Session::open_window` makes the
  session play the application: it carries out requests (resizing the
  core and the PTY together) and keeps the core's picture of the window
  current. It applies each request before reading on, so a size asked for
  straight after a resize is the new size. The same division of labour is
  what the app will have in T3, with a real window in place of the model.

## 2026-12-13 (T2, the soft reset)

- **DECSTR (`CSI ! p`) resets what xterm's soft reset resets** (patch 414,
  `ReallyReset` with `full` false): cursor shown, blink and shape back to
  default; both pairs of margins removed and DECLRMM off; origin mode off;
  autowrap on; insert mode off; application cursor keys and keypad off;
  the rendition cleared; both character sets back to ASCII with the first
  in use; the checksum form back to the application's; and the saved
  cursor becomes the home position with all of that reset. The cursor does
  not move and the screen is not touched. Mouse reporting, focus events,
  bracketed paste, reverse video, new-line mode, tab stops, the title and
  the choice of screen are left alone; only `ESC c` resets those.
- **Both resets put the numbered colours back; neither touches the text,
  background and cursor colours.** This reverses a T1 assumption. T1 kept
  the palette across `ESC c`, reasoning that xterm's terminfo entry would
  not send OSC 104 after it otherwise. xterm's source resets the numbered
  colours on the soft and the full reset alike (`ResetAnsiColorRequest` in
  `ReallyReset`), so the terminfo entry is belt and braces. One core test
  and one golden screen changed their expectation; both are listed in the
  status file for the T2 report.
- **A hyperlink left open stays open across a soft reset.** xterm has no
  OSC 8 to consult. A soft reset clears the rendition, and a hyperlink is
  not rendition: SGR 0 does not close one either.
- **A pending wrap survives at the last column and is dropped at a margin
  that the reset removed**, the same rule as turning DECLRMM off.
- **Still to come with their own features:** reverse-wrap mode and the
  protected attribute, which xterm's soft reset also clears.

## 2026-12-13 (esctest2 on Windows, decided by J.D.)

- **esctest2 runs live on Linux; on Windows the recorded run is replayed
  into the core and must produce identical replies and screens.** J.D.
  chose this and had the spec reworded to say it (the T2 gate, the judge
  table and a paragraph under it). It closes the open question in the
  entry below.
- **Not WSL.** WSL routes the suite's output through ConPTY, which
  interprets sequences itself; that would test ConPTY rather than
  BugTussle.
- **The real Windows path gets a live smoke test in T3**, once there is a
  window and process launching: on the Windows VM, through ConPTY, start a
  shell, resize, send a few queries. Not a required check at first, and
  kept with a list of known ConPTY differences in `docs/CONPTY.md`.

## 2026-12-13 (T2, esctest2 in the harness)

- **esctest2 runs in CI on every pull request**, in the Linux test job, at
  commit `82893b9` (pinned in `crates/bugtussle-harness/esctest2/COMMIT`).
  It is GPL-2.0: fetched and run as a program, nothing copied.
- **It is run as xterm 414 with xterm's defaults**: `--xterm-version=414
  --xterm-margin-opts=7`. esctest2 assumes margin options 0 from patch 413
  on, but xterm's source still defaults to 7 (`DEF_MARGIN_OPTS`), and 7 is
  the behaviour the T1 margin work followed.
- **A failing list that may only shrink.** `esctest2/failing.txt` names the
  tests that fail today (281 of 640). A new failure fails CI; a listed test
  that passes fails CI until it is taken off; the only automatic change is
  removal. This is the same rule as "never weaken a test", applied to a
  suite that starts out mostly red: the list is the debt, in the open, and
  the T2 gate needs it empty.
- **Skips are a separate list with a reason on every line**
  (`esctest2/skipped.txt`), for things BugTussle will not do. It is empty.
  Whether a feature outside the spec's "v1 must" rows gets implemented or
  skipped is decided feature by feature as the failing list is worked;
  the default is to implement what xterm does when it is cheap and safe.
- **A log that did not finish is an error.** The runner refuses a log with
  no closing summary, a test with no verdict, or a summary that disagrees
  with the verdicts, so a crashed run cannot pass as one with fewer
  failures.
- **Open when written, settled since (see the entry above): esctest2 on
  Windows.** The suite needs a Unix terminal, and on
  Windows its output would pass through ConPTY, which interprets sequences
  itself. The plan is record on Linux, replay into the core on Windows,
  require identical replies and screens. Recorded as an assumption for
  J.D.: the spec says "esctest2 passes on Linux and Windows, headless"
  without saying how.

## 2026-12-13 (T2, checksum reports)

- **DECRQCRA is implemented and off by default.** The checksum of a
  one-cell rectangle is that cell's character, so the report lets whatever
  is writing to the terminal read the screen back, and the answer arrives
  as if typed. xterm ships with it disallowed (`GetChecksum` is in its
  default `disallowedWindowOps`) and so do we. The application turns it on
  with `Screen::set_checksum_reports`; the only caller is the test harness,
  because esctest2 reads the screen this way. It is not in the spec's "v1
  must" list of reports and no setting for it is planned in the app.
- **The arithmetic is xterm's**, patch 414 (`xtermCheckRect` in `screen.c`,
  `xtermCharSetDec` in `charsets.c`), because DEC's manuals leave it out.
  The default form is DEC's: written cells add their character cut to 7
  bits (anything outside Latin-1 counts as ESC) plus bits for bold, blink,
  inverse, underline and hidden; cells nothing was written to add nothing;
  the sum is negated.
- **XTCHECKSUM (`CSI Ps # y`) selects the form and needs no permission**,
  as in xterm: choosing how a sum would be formed reveals nothing. A reset
  returns to the form the application configured.
- **esctest2 will run with form 23** (whole character codes, blanks as
  spaces, no attributes, not negated), the setting its README gives for
  xterm (`checksumExtension: 23` with `--xterm-checksum=334`). With DEC's
  form an erased cell reports nothing, which esctest2's own arithmetic
  cannot match to the blank it expects.
- **Known differences from xterm, all in the DEC form:** a line-drawing
  cell counts as ESC, where xterm reports the byte the program sent (it
  keeps that byte; we keep the character it became). The protected
  attribute's bit is added when DECSCA is. The VT525 colour terms are not
  done; xterm only adds them when set to be a VT525.
- **Rectangle parameters are parsed once, in `Screen::rect`,** the way
  xterm's `xtermParseRect` does: missing edges default to the screen's
  edges, origin mode counts from the margins, edges are pulled inside the
  screen. The rectangle operations still to come (DECFRA, DECCRA and the
  rest) will use the same function.

## 2026-12-13 (T2, the headless session)

- **Real programs are driven through `harness::session::Session`:** the
  program on a pseudo-terminal, its output fed to the core, the core's
  replies written back. It is the whole terminal minus the window, and it
  is what the real-app scripts and esctest2 run on.
- **No fixed sleeps.** A script waits for something it can see on the
  screen (`wait_for`, `wait_for_text`), with a deadline. A missed deadline
  and a program that ends early are different errors, and both carry the
  full snapshot of the screen, so a failure in CI can be read without
  rerunning it. `settle` (wait until output pauses) exists for redraws with
  no visible end, and is the second choice.
- **A reply the program did not wait for is not an error.** Programs ask
  for the cursor position and exit; the write of the answer then fails, and
  the session carries on.
- **The screen only changes inside the waiting calls.** The session is
  single-threaded on purpose: what a test reads between two waits cannot
  move under it.

## 2026-12-13 (release workflow and drafts)

- **A draft release is published, a published one is left alone.** When a
  tag is deleted GitHub keeps its release as a draft. The workflow used to
  find that draft, attach the new builds and leave it a draft, which is what
  happened to `v0.0.0` when its tag moved. Now a draft found for the tag is
  published and, for a milestone tag, given the milestone report as notes,
  because its old notes described the old commit. A release that is already
  published keeps its title and notes: those may have been edited by hand.
- **The logic lives in `scripts/release-create.sh`** so it can be tested.
  The workflow itself only runs on a tag push, which the agent cannot do;
  the script is run in CI against a stand-in for `gh` that records what it
  was asked.

## 2026-12-13 (T2, the Unix pseudo-terminal)

- **System calls come from `rustix`, the rest is ours.** The spec says to
  write the PTY layer ourselves. `rustix` (1.1.6) is the thin layer under
  it: each system call as a safe function. That leaves one `unsafe` block
  in the crate, the hook that runs in the child between fork and exec,
  where it starts a new session and makes the pseudo-terminal its
  controlling terminal. `thiserror` (2.0.21) for the error type, as the
  spec asks.
- **Output is read on its own thread into a bounded queue** of 64 reads.
  When the consumer falls behind, the reader stops reading, the kernel's
  buffer fills and the program's writes wait. A flood cannot grow memory
  and cannot block whoever consumes the queue. Tested with two megabytes
  read late: nothing lost, nothing reordered.
- **A write must be able to give up.** Measured on Linux 6.18: a write to a
  pseudo-terminal whose program has exited is not refused. The kernel
  accepts about 20 KiB that nobody will read and then makes the writer wait
  for ever. So our end is non-blocking, and `write_all` asks "has every
  process on the other side gone?" before writing and again each time the
  buffer is full; if so it returns an error. A write to a program that is
  alive and simply not reading still waits, as it must. The window must
  therefore never write from its own thread; T3 decides how (a writer
  thread or a queue).
- **Dropping a `Pty` stops the program at once and collects it**, so a test
  run that starts hundreds of programs leaves none behind. `hang_up` is the
  polite ending for the app: close the terminal, which is what makes the
  kernel send the hang-up signal as when a window closes, wait a grace
  period, then stop what is left.
- **`TERM=xterm-256color` and `COLORTERM=truecolor` are set by the PTY
  crate's `Command`**, so every way of starting a program gets them and a
  caller has to ask for anything else.
- **The kernel's line editor is told input is UTF-8** (`IUTF8`), as
  Alacritty and others do, so Backspace at a plain prompt removes a whole
  character.
- **Windows returns "not implemented yet" until ConPTY lands**, which is
  the next piece. macOS has one known gap, noted in the code: it cannot
  open the pseudo-terminal close-on-exec in one step. T7 deals with it.

## 2026-12-13 (T1 gate)

- **The T1 gate passed** on commit `2e70cde`: four 2-hour fuzz shards clean,
  with the golden, differential and width tests passing and no window code.
  Report in `docs/reports/T1.md`.
- **A milestone's version number and tag go with its gate report.** The pull
  request that adds `docs/reports/T<n>.md` also sets the workspace version
  to `0.<n>.0`, and the tag `v0.<n>.0` belongs on that pull request's merge
  commit. That way the released build reports the right version and the
  Release workflow finds the report to use as release notes. The fuzz gate
  runs on the commit before it; the two differ by documents and the version
  number only. T0 predates this rule: its tag belongs on `577c885`, the last
  T0 commit, at version 0.0.0.
- **Tags carry a `v`.** The Release workflow runs only for tags matching
  `v*`, as the spec's `v1.0.0` implies. A tag without it builds nothing.
- **The instruction in the status file used to say `git tag v0.0.0
  origin/main`.** That was only right on the day it was written, and it led
  to `v0.0.0` being put on T1's code. The status file now names the commit
  for each tag.

## 2026-12-13 (T1, differential tests: styles, hyperlinks, history)

- **The differential tests now compare everything both terminals keep**:
  each cell's colours and attributes, the hyperlink each cell is in, and
  the text of the lines scrolled into the history, as well as the screen
  text and cursor compared before. Blink and overline are left out, because
  `alacritty_terminal` does not keep them. History is compared only while
  the primary screen is showing, because Alacritty exposes only the showing
  screen's grid.
- **The generator now sends colours, attributes and hyperlinks**: SGR in
  both the semicolon and colon forms, 256-colour and 24-bit colours,
  underline styles and colours, the resets (22 to 29, 39, 49, 59), and
  OSC 8 links with and without an id.
- **Result: no bug of ours.** On the 71 comparable golden cases and 100,000
  streams from the widened generator (220,000 counting the runs before it
  was widened), styles, hyperlinks and history agree except for four
  differences, each triaged with its reason in
  `crates/bugtussle-harness/differential/triage.txt`:
  - Alacritty moves the screen into the history on erase display 2; xterm
    erases in place (G12, and the `app-split-panes` case).
  - Alacritty moves a line deleted at the top row into the history; in
    xterm a deleted line is gone (G13).
  - Alacritty treats SGR 21 as "not bold"; xterm and ECMA-48 have it as
    double underline (`sgr-attributes`).
  - The cell left empty when a wide character wraps: ours is erased like any
    erased cell, Alacritty's takes the whole current style and link (G14).
    This one is our choice rather than a known difference from xterm, and
    is marked to confirm at T2.
  The fifth entry, `osc-link-refused`, is the decision already recorded
  under hyperlinks: addresses must be printable ASCII.
- **A triaged golden case hides any further difference in that case.** That
  is how two planted bugs (SGR 22 and SGR 27 not resetting) first got past
  the comparison: the only golden case using them was already triaged for
  SGR 21. Widening the generator closed that gap; the lesson is that the
  generated streams, not the golden corpus, are where the differential
  comparison has its reach.
- **Checked by planting bugs in the core**: 13 planted (attributes ignored
  or not reset, erased cells keeping or losing style, history kept wrongly
  or not at all, links not applied, not saved, or closed by SGR 0), 13
  caught by the differential tests alone.

## 2026-12-13 (T1, left and right margins)

- **DECLRMM (`?69`) and DECSLRM (`CSI Pl ; Pr s`) behave as xterm's do.** The
  rules below were taken from the esctest2 cases for each sequence (read,
  not run; each test in `crates/bugtussle-core/tests/margins.rs` names the
  case it restates).
- **`CSI s` has two meanings.** With the mode on it sets the margins; with
  it off it is the old "save cursor". Turning the mode off removes the
  margins.
- **Setting margins** needs at least two columns, left before right. A
  missing or zero value is the first or last column, and a right margin
  past the edge is the edge. A valid request moves the cursor home; a
  refused one changes nothing.
- **Printing.** A line ends at the right margin for a cursor at or left of
  it, and at the edge of the screen for a cursor already past it. Wrapping
  continues at the left margin of the next line.
- **Moving.** Carriage return goes to the left margin, or to the edge of the
  screen from left of the margin (always to the margin in origin mode).
  Backspace and cursor-left stop at the left margin unless they start left
  of it; cursor-right and tab stop at the right margin unless they start
  past it. Back-tab ignores the margins.
- **Addressing.** In origin mode CUP and CHA count columns from the left
  margin and stop at the right one. HPA does not (esctest2
  `HPA_IgnoresOriginMode`). VPA changes the row only.
- **Scrolling.** A line feed at the bottom margin, or a reverse line feed at
  the top, scrolls only when the cursor is between the left and right
  margins; outside them it neither scrolls nor moves. SU and SD scroll the
  rectangle wherever the cursor is. Only the columns between the margins
  move.
- **Editing.** ICH and DCH work between the margins and do nothing with the
  cursor outside them; the top and bottom margins do not matter to them.
  IL and DL need the cursor inside both pairs of margins. ECH, EL and ED
  ignore margins.
- **Cleared by** the screen-alignment test, a full reset, a resize, and
  turning the mode off.
- **Our own choices, where no source speaks:**
  - Columns scrolled out between margins are not kept in the scrollback.
    A column of a line is not a line of history.
  - A line that wrapped at a margin is not marked as continuing on the
    next. Reflow and copying join lines that ran to the edge of the
    screen; text laid out in a column must not be joined.
  - A wide character lying across a margin is removed when the columns
    beside it scroll, by the rule that a wide character that loses a half
    goes entirely.
  - A wrap pending at the right margin is dropped when the margin goes
    away (mode off, or a saved cursor restored after the margins moved).
- **Assumption to confirm in T2:** `CSI 4 s`, with only the left margin
  given, sets the left margin and leaves the right at the edge. That is the
  DEC definition. One esctest2 case (`DECSET_DECLRMM_SetLeft`) expects
  otherwise unless the suite is run with an xterm option flag whose meaning
  its sources do not explain.
- **Alacritty has no left and right margins**, so the four golden cases that
  use them are in the differential triage list as `theirs`.
- **Scope: selection and the input encoder move from T1 to T2.** The spec
  gives T1 as "parser, screen model, scrollback, widths; golden screens,
  fuzzing, differential tests", and its gate as the fuzz run plus those
  three test layers. The status file had listed selection and the input
  encoder under T1; they are "v1 must" items, which is T2's work ("every
  v1-must sequence"), and neither is tested by T1's gate. Mouse reporting
  and the keyboard encodings go with them.

## 2026-12-13 (T1, shell integration)

- **Working directory, OSC 7.** `OSC 7 ; file://host/path`. There is no
  specification; this is the form macOS Terminal introduced and VTE,
  iTerm2 and the shells' integration scripts use. The core splits host
  from path and decodes the path's percent-escapes. It keeps the host as
  given: the shell may be at the far end of an SSH session, and comparing
  the host with the local machine's name is the application's job before
  it treats the path as local. A report that cannot be understood (no
  `file://`, a bad escape, a control character after decoding, over 4096
  bytes) changes nothing. An empty report forgets the directory.
- **Working directory, OSC 9;9, added beyond the spec's list.** The spec
  lists OSC 7. PowerShell and `cmd` do not send it: Windows Terminal's
  shell-integration guide has them send ConEmu's `OSC 9 ; 9 ; path`, the
  path plain or in double quotes. BugTussle is Windows first, so without
  this "new tab in the same directory" would not work in the two shells
  most Windows users run. Only `9;9` is handled. The other uses of OSC 9
  (notifications, progress) stay "later", as the spec has them.
- **Shell marks, OSC 133** (the FinalTerm marks every shell integration
  sends): `A` prompt start, `B` end of prompt and start of the command
  line, `C` start of output, `D` command finished, with an optional exit
  status. Options after the letter (`aid=`, kitty's `click_events=`,
  `cmdline_url=`) are ignored. Letters from the longer "semantic prompts"
  proposal (`P`, `N`, `I`, `L`) are not handled.
- **Marks are kept on the row the cursor is on** when the mark arrives, and
  travel with the row: into the scrollback, and up and down when lines are
  inserted or deleted. Clearing the screen clears them; erasing within a
  line does not, since a shell redrawing its prompt does exactly that.
  The alternate screen has its own.
- **On reflow, marks belong to the line.** When a resize joins or splits a
  wrapped line, the marks of all its rows are combined on its first row.
  If the line finished twice, the later status is kept.
- **Exit statuses are 32 bits.** Windows statuses above `i32::MAX` (such as
  `0xC000013A`, a program stopped with Ctrl+C) wrap to the negative number
  with the same bits, as PowerShell shows them.
- **This is the record only.** Jumping between prompts, selecting a
  command's output and a failed-command marker are features of the
  application, built on these marks later.
- **Icon name, OSC 1.** OSC 0 sets the title and the icon name, OSC 1 the
  icon name alone, OSC 2 the title alone, as in xterm. The icon name is
  cleaned and cut like a title.
- **One existing snapshot changed, with this reason:** `title-and-bell` sets
  both names with OSC 0 and then the title alone with OSC 2. Its snapshot
  gained the line `icon "first"`, which is the state the screen was
  already supposed to have and now records.
- **Golden snapshots gained** an `icon` line, a `cwd` line, and the shell
  marks after each row, each present only when there is something to show.

## 2026-12-13 (T1, clipboard)

- **OSC 52 is xterm's "Manipulate Selection Data"**: `OSC 52 ; Pc ; Pd`.
  The core has no clipboard, so a write is held until the application
  takes it (`Screen::take_clipboard_writes`), and a read is passed to the
  application and answered through it
  (`take_clipboard_requests`, `answer_clipboard_request`).
- **Reading is off by default and writing is on**, as the spec's security
  defaults say. With reading off a question is dropped: no reply, no
  request, and it is not mistaken for a write. Both are settings of the
  application; a program cannot change them, and a full reset leaves them
  and anything already waiting for the application alone.
- **Which clipboard the letters mean.** `c` is the clipboard and `p` the
  primary selection. `s` is xterm's "select", which there is whichever of
  the two the user configured; here it is the clipboard, as with xterm's
  `selectToClipboard` on. No letter at all means `s0` in xterm, so here
  the clipboard too. That matters: programs commonly send no letter, and
  the text has to land where the user pastes from. The secondary selection
  (`q`) and the cut buffers (`0` to `7`) do not exist and are skipped. Any
  other letter makes the sequence invalid.
- **An answer repeats the letters of the question**, with `s0` for none
  (esctest2 `ManipulateSelectionData_default` reads exactly that), and
  ends the way the question ended.
- **Deliberate difference from xterm: data that is not base64 is ignored.**
  xterm clears the selection. Garbage should not be able to empty the
  user's clipboard. Valid base64 of nothing still can; that is how a
  program clears it on purpose.
- **Nothing can pile up.** At most one write waits for each clipboard (a
  newer one replaces it) and at most one question. A write is bounded by
  the parser's 1 MiB limit on an OSC string, about 768 KiB of data. An
  answer too large for the 64 KiB reply buffer is not sent at all, rather
  than cut short; so a program can read at most about 48 KiB of clipboard.
  To revisit if that proves too small.
- **Base64 is forty lines in the core rather than a crate**, because the
  core's dependency list is an allowlist. It accepts the standard alphabet
  with or without padding. New dev-dependency in the core: `base64` 0.23.1,
  as the reference the decoder is tested against; dev-dependencies are not
  part of the shipped tree, so the allowlist is unchanged.
- **The fuzz target now plays the application** for clipboard reads on
  half its runs: it allows reading, answers each question with bytes from
  the input, and checks the replies as before.

## 2026-12-13 (T1, hyperlinks)

- **OSC 8 follows "Hyperlinks in terminal emulators"** (Egmont Koblinger),
  the description every terminal with the feature uses. `OSC 8 ; params ;
  address` opens a link for the text that follows; an empty address closes
  it. Each printed cell records the link it is part of.
- **Which cells are one link.** Cells with the same `id` and the same
  address, wherever they are. Without an id, the cells of one OSC 8 run:
  VTE's rule. Two runs to the same address with no id are two links.
- **Limits, from the same description:** an address up to 2083 bytes and an
  id up to 250 (VTE's limits). A longer address is not a link. A longer id
  is dropped and the link kept.
- **Only printable ASCII is accepted in an address.** The description
  requires bytes 32 to 126 and calls anything else undefined. Refusing the
  rest keeps control characters, invisible characters and look-alike
  letters out of what the user will be shown as the link's target.
  Programs are expected to percent-encode. To revisit if a real program's
  links fail in T2's real-app scripts.
- **An address that is refused closes the open link** rather than leaving
  it: the text after it must not look like part of the earlier link. A
  sequence without both separators is not a hyperlink command and changes
  nothing.
- **Where the description is silent.** It calls the link "an attribute like
  colour". So it is saved and restored with the cursor (DECSC, DECRC, and
  `?1049`), like the colours are. SGR 0 does not close it and a full reset
  does. `alacritty_terminal` 0.26.0 does the same in all three (read in its
  source). Erased cells are not part of any link, like they keep no other
  attribute.
- **The core does not judge an address.** It keeps what was sent, within the
  limits above. Which schemes may be opened, Ctrl+click, and showing the
  address on hover are the application's, in T4.
- **A bug in existing code, found by the new property test.** Deleting
  characters from inside one wide character to inside the next left the
  left half of the first beside the right half of the second, and the two
  passed for one whole character: the first one stayed on screen when the
  rule (2026-12-13, screen model) says a wide character that loses a half
  is removed. Nothing checked which character a half came from. The new
  consistency rule "both halves of a wide character are in the same link"
  caught it. Failing test first; the delete now removes a wide character
  cut at either end before it shifts anything. A model-based property test
  now covers every row edit (delete, insert, erase) through wide
  characters, tracking which character each cell came from.
- **Cells got smaller, not larger.** A link pointer in every cell would
  have grown the cell from 48 to 56 bytes. Instead the two things only a
  few cells have, extra cluster characters and a link, moved behind one
  pointer, and the cell is 40 bytes. A test pins the size.
- **The benchmark gate earned its keep on its second day.** The first
  version of this change failed it on five workloads (+5.5% to +13%), and
  the first attempt at the smaller cell on seven (up to +21%): the
  profile showed a helper called once per printed character that was not
  inlined. Checking for a link before calling it brought every workload
  under the limit (+0.4% to +2.8%, reflow 3.6% faster). No regression was
  accepted.
- **A fourteenth benchmark workload, `screen/hyperlinks`**: every word its
  own link, like `ls --hyperlink`. New, so it has no baseline in this
  change.
- **Golden snapshots gained a `link` line and a `--- links` section**,
  present only when there are links. No existing snapshot changed.

## 2026-12-13 (T1, OSC colours)

- **The core owns the palette.** `Screen::palette()` holds the theme and, on
  top of it, the changes programs make with OSC 4 and OSC 10 to 12. Cells
  keep the colour the program gave (default, an index, or 24-bit), so
  changing a palette entry changes every cell that uses it, as in xterm.
  The application sets the theme with `Screen::set_theme`; program changes
  survive a theme change until the program resets them.
- **Default theme: Gruvbox Dark, the spec's exact colours**, for entries 0 to
  15 and the foreground, background and cursor. Entries 16 to 231 are
  xterm's 6 by 6 by 6 cube and 232 to 255 its 24 greys.
- **Two colour forms are accepted: `rgb:R/G/B` and `#RGB`** (one to four hex
  digits a channel). They differ on short values, as X11 documents:
  `rgb:f/f/f` is white, `#fff` is `f0f0f0`. esctest2's `ChangeColor_Hash3`
  expects exactly that. Colour names, `rgbi:` and the CIE forms are not
  accepted. esctest2 has cases for `rgbi:` and CIE whose expected values
  come from one X server's colour calibration (half-intensity grey is
  `c1c1/bbbb/bbbb`); those cases will be listed as deliberate differences
  when esctest2 runs in T2.
- **A question is answered at 16 bits a channel, ending the way the question
  ended** (BEL or `ESC \`), which is what xterm does and what esctest2
  reads.
- **OSC 10 with several values sets successive colours**: foreground, then
  background, then cursor (esctest2 `ChangeDynamicColor_Multiple`). xterm
  numbers ten such colours, 10 to 19. BugTussle has the first three; the
  pointer, Tektronix and highlight colours are accepted and ignored, set or
  asked.
- **Assumption: a full reset (`ESC c`) keeps colour changes.** No document
  at hand says what xterm does. The evidence: xterm's own terminfo entry
  sends OSC 104 after `ESC c`, which it would not need if the reset did it,
  and `alacritty_terminal` 0.26.0's reset leaves colours alone (read in its
  source). To confirm on a real xterm in T2.
- **A test's expectation changed, with this reason.** The reply property
  test and the `screen` fuzz target both required replies to contain only
  ESC and printable ASCII. That was a stand-in for the real rule, that a
  reply is never text typed into the shell, and it is wrong now: an OSC
  reply to a question that ended in BEL ends in BEL. Both now parse the
  replies and require whole control sequences and nothing else, which is
  the real rule and a stricter check than before. The fuzzer found the
  stale assertion within seconds of the colour code landing; the saved
  input passes with the new check, and a planted bug (a reply with no
  terminator) fails it.
- **Golden snapshots gained a `colors` line**, present only when a program
  has changed a colour. No existing snapshot changed.
- **Not done here, needed by the renderer in T3:** a signal that the palette
  changed, so cells drawn with an indexed colour are redrawn.

## 2026-12-13 (CI)

- **`actions/cache` moved from `v4` to v6.1.0, pinned by commit SHA.** The
  benchmark job's first run carried a warning that `actions/cache@v4`
  targets Node.js 20, which GitHub's runners have deprecated and now force
  onto Node.js 24. v6.1.0 was the newest release tag in the action's
  repository on this date (read with `git ls-remote`). It is pinned by SHA
  like `actions/checkout`, so every action in the pipeline is now pinned.

## 2026-12-13 (T1, benchmarks)

- **CI gates on instruction counts, not on timings**, as the spec's
  "noise-proof benchmarks" asks. `scripts/bench.sh` runs each workload under
  callgrind twice, once doing the work and once only preparing it, and
  reports the difference. Measured here: two runs of the same binary gave
  the same count to the instruction, and the same source built in another
  directory, as CI builds the base commit, differed by at most 0.006%.
- **The harness is a script around callgrind, not a benchmarking crate.**
  `gungraun` 0.20.1 (the crate formerly called `iai-callgrind`) was the
  alternative. It needs a separately installed runner binary whose version
  must match the library's, and the gate needs its own logic anyway: measure
  the base commit beside the change, and let a regression through only when
  the change says why. The script is about 150 lines and depends on
  valgrind alone. If T5 needs per-function profiles or cache simulation,
  this is the decision to revisit.
- **Each change is measured next to its base in the same job**: the target
  branch for a pull request, the previous commit for a push to `main`. Same
  machine, same toolchain, same valgrind, so the counts are comparable
  without storing a baseline anywhere.
- **The limit is the spec's 5%, per workload.** A workload over the limit, or
  one that disappears, fails the job. To accept a regression, the same
  change adds a line to this file with the reason and the marker
  `bench-accept:` followed by the workload's name. Only lines added by that
  change count, so an acceptance cannot be reused later.
- **A slow creep of small regressions passes this gate.** Five changes of 4%
  each are 22%. The answer is the absolute numbers: every milestone report
  prints them next to the previous milestone's, and T5 sets budgets on them.
- **Thirteen workloads** in `bugtussle-harness::workload`: four for the
  parser alone, eight for parser and screen together (plain, coloured,
  Unicode and long-line scrolling; dense coloured cells; cursor motion;
  scrolling inside a region; a full-screen repaint on the alternate screen)
  and one for resize with reflow. Each is about 256 KiB generated from a
  fixed seed, on a 120 by 40 screen. The scenario names follow the ones
  terminal benchmarks commonly use; the generators are our own. A test pins
  each stream's hash, because changing a workload makes the numbers before
  and after incomparable. Changing one needs a note here.
- **Checked by planting a slowdown**: one wasted operation per input byte in
  the parser. The gate failed ten of the thirteen workloads, from +5.3% to
  +33%. The other three (+0.0% to +4.3%) spend so much per byte elsewhere
  that one operation is under the limit.
- **Wall-clock benchmarks use `criterion` 0.8.2** (dev-dependency of the
  harness, default features off: no plots, no thread pool), over the same
  workloads. CI runs them once each to prove they work and reads no number
  from them. Official timings come from the BugTussle VM, per the spec.
- **First numbers** (instructions for the whole workload, and per input
  byte), at this change:

  | Workload | Instructions | Per byte |
  | --- | ---: | ---: |
  | `parser/plain` | 5,491,250 | 20.9 |
  | `parser/sgr` | 9,701,363 | 37.0 |
  | `parser/utf8` | 8,371,913 | 31.9 |
  | `parser/osc` | 8,676,938 | 33.1 |
  | `screen/plain_scroll` | 49,157,223 | 187.5 |
  | `screen/sgr_scroll` | 29,347,989 | 111.9 |
  | `screen/unicode_scroll` | 113,535,729 | 432.9 |
  | `screen/long_lines` | 47,908,150 | 182.5 |
  | `screen/dense_cells` | 19,317,649 | 66.6 |
  | `screen/cursor_motion` | 20,087,488 | 76.6 |
  | `screen/scroll_region` | 61,212,843 | 233.5 |
  | `screen/alt_repaint` | 36,123,422 | 136.2 |
  | `screen/resize_reflow` | 356,471,868 | 1358.8 |

  Nothing has been optimised yet; that is T5. What stands out already:
  plain scrolling text costs nine times what parsing it does, Unicode text
  costs more than twice plain text again, and reflow is the most expensive thing the
  core does. The reflow cost was already an open item for T5.

## 2026-12-13 (T1, fuzzing)

- **Two fuzz targets** in `fuzz/`, a crate outside the main workspace because
  it needs a nightly toolchain: `parser` (any bytes) and `screen` (a script
  of output, resizes and reply collection against the whole headless
  terminal, with `Screen::check_invariants` after every step). A dictionary
  of escape sequences helps the fuzzer reach deep states.
- **Tools, versions checked on crates.io:** `cargo-fuzz` 0.13.2 and
  `libfuzzer-sys` 0.4.13, on `nightly-2026-12-13`. The nightly is pinned by
  date so a nightly regression cannot turn the job red; it moves by PR. Only
  the fuzz jobs use nightly. Everything that ships builds on stable.
- **Ten minutes per commit, as the spec asks:** each target runs for five
  minutes, in parallel, on every push to `main` and on pull requests that
  touch the core, the fuzz targets or the fuzz workflow. Pull requests that
  touch none of those (documentation, harness-only changes) skip it. The
  push to `main` after every merge always runs it.
- **The 8-hour gate run is four 2-hour shards**, three on `screen` (which
  drives the parser too) and one on `parser`. It starts when a branch named
  `gate/<anything>` is pushed, and its result is the conclusion of four
  check runs on that commit. A branch push is the trigger because the
  agent's environment can push branches and read check runs but cannot
  reach the Actions API to dispatch a workflow or read its logs.
- **A crash found in CI can be reproduced from the check run alone.**
  `scripts/fuzz.sh` prints every input the fuzzer saves as an error
  annotation, base64-encoded. Checked by planting a bug: the script exited
  non-zero and printed the inputs.
- **The first local run found a real bug in under five seconds.** After a
  resize to one column a wide character is dropped, and the next character
  then tried to join a cluster at the cell written before the resize: an
  out-of-bounds index, which is a panic. A failing test was written first.
  The fix replaces two fields that had to agree (a "may join" flag and a
  cell position) with one optional position that is cleared whenever it
  could go stale: on any event other than printing, on resize, and when a
  character is dropped. A debug assertion guards it, and fuzz builds keep
  debug assertions on.
- **After the fix:** 6.9 million runs of `screen` over eight minutes and
  11.6 million runs of `parser` over four minutes, no crash, hang or memory
  blow-up. These were local runs on two cores, not the gate run.

## 2026-12-13 (T1, differential tests)

- **New dependencies, dev-only, in `bugtussle-harness`:** `alacritty_terminal`
  0.26.0 (Apache-2.0), the test-only reference the spec names, and `proptest`.
  Neither ships. `alacritty_terminal` brings no windowing or GPU crate, so the
  no-window gate stays as it is.
- **What is compared:** the visible text of every row, the cursor position
  and which screen is showing. Styles and scrollback are not compared yet.
- **Two inputs.** The golden corpus (51 comparable cases; cases with a resize
  or the ambiguous-width setting have nothing to compare, since reflow is
  each terminal's own design), and generated streams (3,000 per run in CI)
  built only from sequences both terminals implement.
- **Every disagreement is triaged in
  `crates/bugtussle-harness/differential/triage.txt`** as `theirs` or
  `deliberate`, with a reason and its evidence. A bug of ours is fixed, not
  listed: the test rejects any other verdict. A listed case that starts
  agreeing fails the test too, so the list cannot go stale.
- **Result of the first run:** 7 golden cases and 11 kinds of generated
  stream disagree. 13 are Alacritty differing from xterm (among them: ED 1
  with the cursor on the second line, CBT with no tab stop, DECALN, CHA in
  origin mode, a pending wrap kept across line feed and erasing). 5 are
  deliberate differences of ours (grapheme clusters, VS16 width, never
  leaving half a wide character in two forms, the redundant `?1049` case).
- **Two bugs of ours were found and fixed:**
  1. A scroll region whose bottom is below the screen was ignored. xterm
     clamps it to the last row (esctest2, DECSTBM_MaxSizeOfRegionIsPageSize).
     The test that pinned the old behaviour was changed for this reason.
  2. With autowrap off, a combining mark printed after a character in the
     last column joined the cell to its left. A test was written first and
     failed; the fix remembers where the last character was written.
- **The generator steers around triaged disagreements by rule**, each marked
  `G1` to `G11` in both the code and the triage list; a test checks the two
  match. After the rules, 120,000 generated streams agreed.
- **esctest2 is now on hand for reading.** It is GPL-2.0, so nothing is
  copied from it; it is read for what xterm is expected to do, and will be
  run as a program at T2. Reading it confirmed several behaviours the screen
  model had pinned on documentation alone: DECRC with nothing saved goes
  home, DECRC restores origin mode, each screen has its own saved cursor,
  DECALN homes the cursor, CBT stops at the left edge, CUU and CUD stop at
  the margins. Still resting on Ghostty's xterm-audited documentation
  rather than esctest2: which operations clear a pending wrap, and IL and
  DL returning the cursor to the left margin.
- **Known limit.** A triaged golden case is not compared further, so a new
  difference inside it would go unseen by this test. The golden snapshots
  still cover those cases.

## 2026-12-13 (T1, replies to the program)

- **Replies collect in a buffer on the screen** and the host drains it with
  `Terminal::take_replies`, writing the bytes to the program's input. The
  core stays free of I/O. The buffer holds at most 64 KiB; requests that
  arrive while it is full go unanswered, so a flood cannot grow it. A reply
  is never cut in half.
- **What is answered**, with formats taken from the xterm control-sequence
  documentation (checked on this date, patch #410): DSR 5 and 6, DECXCPR,
  primary and secondary device attributes, DECID, XTVERSION, DECRQM for ANSI
  and DEC private modes, DECRQSS for SGR, DECSTBM and DECSCUSR, and the text
  area size in cells (`CSI 18 t`).
- **Nothing the program chose is ever sent back.** Title and icon reports,
  the answerback string and the other window reports get no reply, per the
  spec's security defaults. A test and a golden case feed a hostile title
  followed by every such request and expect silence.
- **Identity claimed.** Primary attributes: `CSI ? 62 ; 22 c`, a VT220 with
  ANSI colour, which is what the core implements today; features are added
  to the list as they land (selective erase, sixel, clipboard). Secondary
  attributes: `CSI > 1 ; <version> ; 0 c`, with the crate version as one
  number (1.2.3 is 10203). XTVERSION: `BugTussle <version>`.
- **Assumption, to be settled at T2: the secondary-attributes version
  number.** Some programs, vim among them, read this number to decide which
  xterm features to switch on, and compare it with xterm patch numbers. A
  small number may make them hold features back. The real-app scripts at T2
  show whether a different number is needed.
- **DECRQSS reports SGR in the colon forms** (`38:5:n`, `38:2::r:g:b`,
  `4:3`). A test feeds each reported string back to a fresh terminal and
  checks it recreates the pen exactly.
- **Cursor shape (DECSCUSR) is tracked** as its parameter, 0 to 6; other
  values are ignored. The renderer uses it from T3.
- **Known gap.** A device control string cut short by CAN still gets its
  reply, because the parser reports the end of a string the same way however
  it ended. Harmless for DECRQSS; revisit if a later string type cares.
- **Golden snapshots record pending replies and the cursor shape.** The
  cases avoid the two replies that contain the version number, so a version
  bump does not touch any snapshot; those two are covered by unit tests.

## 2026-12-13 (T1, resize with reflow)

- **The primary screen and its scrollback reflow as one document.** A resize
  joins rows that wrapped because they were too long, re-wraps them at the
  new width, and keeps every line break the program sent. The last rows of
  the result are the screen; anything above is scrollback, within its limit.
  So narrowing pushes text up into the scrollback and widening or growing
  pulls it back. Blank lines below both the text and the cursor are empty
  space and are not kept.
- **Printed spaces are text; erased or untouched cells are not.** A cell now
  records whether anything was written to it. Both kinds look the same, but
  on reflow only unwritten cells are dropped from the end of a line. This is
  what makes a resize there and back restore the screen exactly, including a
  prompt's trailing space, and a property test holds it to that. The cost: a
  program that pads lines with real spaces to the full width will see those
  spaces wrap when the window narrows. Cells with a background colour or
  other style always count as content.
- **The cursor stays on its character**, or at the same distance past the
  end of its line, clamped to the last column. If the text exactly fills a
  row and the cursor was just after it, the pending-wrap state is kept. If
  more text lies below the cursor than the new screen can hold, so that the
  cursor's own line lands in the scrollback, the cursor goes to the top left.
- **A wide character is never split.** Where one does not fit at the end of
  a row, the row gets a padding cell that is remembered as padding and
  dropped at the next reflow or copy, never turned into a space. On a
  one-column screen wide characters are dropped.
- **The alternate screen is cut or padded, not reflowed**, per the spec;
  full-screen programs repaint. The primary screen still reflows underneath
  it, and the cursor saved by `?1049` is carried through that reflow so it is
  right when the program exits.
- **A resize resets the scroll region to the whole screen**, keeps tab stops
  in the columns that remain and gives new columns the default stops. Saved
  cursors are clamped into the new size.
- **Cost.** A resize walks the whole document, scrollback included. That is
  fine for tests and wrong for the spec's budget of 100,000 lines with no
  frozen frame; making reflow lazy or incremental is T5 work, with these
  tests as its safety net.
- **Golden cases can resize mid-stream** with `\R{COLSxROWS}` in the input.

## 2026-12-13 (T1, golden screens)

- **Golden cases are pairs of plain-text files** in
  `crates/bugtussle-harness/golden/`: `<name>.in` (a screen size and the
  bytes, in a small escape notation) and `<name>.snap` (everything the screen
  model knows afterwards). The formats are documented in the README beside
  them. No snapshot crate is used: the format is ours so that a snapshot
  reads well in a diff, with one fact per line.
- **A snapshot records the whole model, not only the text:** cursor and
  pending wrap, pen, scroll region, modes that differ from power-on, tab
  stops, title, bell count, scrollback, every run of styled cells and every
  multi-character cluster as code points. A flag and two unjoined regional
  indicators look the same on screen; the clusters section tells them apart.
- **Snapshots are regenerated with `BUGTUSSLE_BLESS=1`** and never by hand.
  The rule from the spec stands: a snapshot changes only with a written
  reason in the PR.
- **Every snapshot in the first corpus was read line by line** against what
  its sequences should do before it was committed. They are still only as
  right as that reading and the xterm documentation; esctest2 at T2 is the
  independent check.
- **The corpus is tested by planting bugs.** Twelve bugs were planted in the
  core one at a time. The first 40 cases missed four of them (backspace after
  a full line, background colour on whole blanked rows, `?1049` clearing on
  entry, the wrapped mark when a wide character does not fit). Five cases
  were added and all twelve are now caught. New cases get the same treatment.

## 2026-12-13 (T1, screen model)

- **New dependency: `unicode-segmentation` 1.14.0, in `bugtussle-core`.** The
  spec names it for grapheme clusters. It has no dependencies of its own and
  implements Unicode 18.0.0, the same release as the width table. Added to
  `crates/bugtussle-core/allowed-deps.txt`; it is pure text logic, with no
  window, GPU, font or OS code.
- **Grapheme clustering is always on.** A base character with its combining
  marks, an emoji ZWJ sequence, an emoji with a skin tone and a flag each
  occupy one cluster in one cell (or one wide pair). A cluster takes its
  first character's width, with three adjustments: VS16 after a character
  with a registered variation sequence makes it two cells, VS15 makes it
  one, and two regional indicators make a two-cell flag. Programs that
  measure text one code point at a time (anything using plain `wcwidth`)
  will disagree on ZWJ sequences; the differential tests will show those as
  deliberate differences, and T2's real-app scripts decide whether mode 2027
  must gate this.
- **Clusters only form between consecutive printed characters.** A cursor
  move or style change between two regional indicators keeps them apart. A
  zero-width character always joins the cell before the cursor, as in xterm.
- **Limits.** A cell holds at most 64 bytes of combining characters after
  its base; more are dropped. Screens are clamped to 10,000 cells each way.
  The default scrollback is 10,000 lines. Titles are cut at 4,096 bytes and
  stripped of control characters.
- **Behaviour pinned by tests now, to be confirmed against esctest2 at T2.**
  Each is the xterm behaviour as understood from its documentation; none has
  been run against xterm yet, because the conformance suite arrives in T2.
  If esctest2 disagrees, the test changes with a written reason:
  - Filling the last column leaves the cursor there with a pending wrap.
    Cursor movement, CR, LF, BS, erasing and editing clear it; SGR and tab
    do not.
  - Erased cells take the current background colour and no other attribute.
  - `?1049` saves the cursor, switches and clears the alternate screen, and
    does not move the cursor; `?47` switches without clearing; `?1047`
    clears the alternate screen on the way out.
  - DECRC with nothing saved resets the cursor to home with default style.
  - A wide character that does not fit in the last column wraps whole, or
    is dropped when autowrap is off.
  - Lines leave for the scrollback only from the top of the primary screen,
    and only when the scroll region starts at the top row.
- **Not in the first screen-model PR:** resizing with reflow, left and right
  margins (DECSLRM), reports back to the program (DSR, DA, DECRQM and the
  rest, which need an output channel), OSC beyond titles, hyperlinks,
  selection and the input encoder. Scrollback stores whole rows for now;
  compact storage is T5 work.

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
  SHA to v7.0.1, and `actions/cache@v4` (since moved to v6.1.0, see the CI
  entry of 2026-12-13). No third-party actions, so there is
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
