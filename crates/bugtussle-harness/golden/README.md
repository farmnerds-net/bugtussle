# Golden screens

Each case here is a pair of files:

- `<name>.in`: a screen size and the bytes a program writes.
- `<name>.snap`: everything the screen model knows afterwards, as text.

`cargo test -p bugtussle-harness` runs every case and fails if a snapshot
differs from the stored one, if a case has no snapshot, or if a snapshot has
no case.

## Writing a case

```
# One sentence on what this case pins down.
size 20x5
---
\e[1;31mhello\e[m\r\nworld
```

Header lines, before the `---`:

| Line | Meaning |
| --- | --- |
| `# ...` | Comment. Say what the case is for |
| `size COLSxROWS` | Screen size. Required |
| `ambiguous wide` | Treat East Asian ambiguous characters as two cells |
| `scrollback LINES` | Scrollback limit |
| `checksum reports` | Answer checksum requests (DECRQCRA), refused by default |
| `window ops` | Allow window operations, refused by default, with an 800x500 pixel window of 10x20 pixel cells at 30,40 on a 1920x1080 screen |
| `title reports` | Answer title and icon-name reports, refused by default |

After the `---` comes the input. Line breaks in the file are ignored, so long
input can be split across lines; spaces are kept. Everything is literal UTF-8
except these escapes:

| Escape | Byte or character |
| --- | --- |
| `\e` | ESC |
| `\n` `\r` `\t` | LF, CR, HT |
| `\a` `\b` | BEL, BS |
| `\\` | A backslash |
| `\xHH` | One byte, in hex |
| `\u{HEX}` | One character, by code point |
| `\R{COLSxROWS}` | Not output: the window is resized at this point |

## Reading a snapshot

```
size 6x2
cursor 0,4                  row,col from 0; "pending-wrap" when set
pen default                 the style the next character would get
region 0-1                  scroll region, first and last row
region 0-1 columns 2-5      the same with left and right margins set
modes default               modes that differ from power-on: +on, -off
tabs none                   columns with a tab stop
title "t"                   only when a title is set
icon "i"                    only when an icon name is set and differs from the title
cwd host="box" path="/home" only when the shell has reported its directory
bells 1                     only when the bell has rung
level 3                     only when DECSCL set a conformance level other than 5
protection dec              only when characters have been protected: "dec" (DECSCA) or "iso" (SPA)
title-modes 1               only when XTSMTITLE set a mode: 1 set in hex, 2 report in hex
keyboard 3 over 0,1         only when the kitty keyboard flags are set or pushed: the flags in force, then the pushed ones, oldest first
window-requests Iconify     only when window operations wait for the application
checksum-extension 5        only when XTCHECKSUM selected a form other than DEC's
cursor-style 2              only when DECSCUSR set a cursor shape
link id=k http://x          only when a hyperlink is open: what the next character joins
clipboard clipboard="hi"    only when a program wrote a clipboard: which one, and the data
colors 1=#0000ff bg=#101010 only when a program changed colours: index, fg, bg, cursor, or a special colour (bold, underline, blink, reverse, italic)
replies \e[0n               only when the terminal owes the program replies
--- scrollback (1)          only when lines have scrolled off
|old   |
--- screen
|hi é  |                    each row between bars, so trailing blanks show
|      | wrapped            "wrapped": the text continues on the next row
|$ ls  | prompt input       shell marks on the row: prompt, input, output, finished[=status]
--- styles                  runs of cells with a non-default style
0: 0-1 fg=1 bold            row: columns style
--- clusters                cells holding more than one character
0,3: U+0065 U+0301          row,col: code points
--- links                   runs of cells in a hyperlink
0: 0-1 #1 id=k http://x     row: columns #number [id] address
```

Links are numbered in the order they first appear. Cells of one link share a
number wherever they are; two links to the same address with no id get two
numbers.

Colours are `default`, a palette index, or `#rrggbb`. Rows in the scrollback
are labelled `sb0`, `sb1` and so on in the styles and clusters sections. A
wide character occupies two columns; its second column is not drawn between
the bars.

## Changing a snapshot

A snapshot is the expected output of a test. The project rule is that a test
is never loosened to make it pass: a snapshot changes only when the old one
was wrong or the behaviour was changed on purpose, with the reason written in
the PR and the change listed in the milestone report.

To regenerate snapshots after such a change, or to create one for a new case:

```sh
BUGTUSSLE_BLESS=1 cargo test -p bugtussle-harness --test golden
git diff crates/bugtussle-harness/golden
```

Read the diff before committing it. A new snapshot is only as good as the
review it got: check every line against what the sequences should do.
