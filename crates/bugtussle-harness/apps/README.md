# Real-app scripts

Real programs on a real pseudo-terminal, typed at with scripted keystrokes
and compared screen by screen. The scripts are the tests in
`tests/apps.rs`; the screens they compare with are stored here, one
directory per script and one file per step.

A stored screen is the same text snapshot the golden screens use (see
`../golden/README.md`): the grid, the cursor, the pen, the modes and every
style, so a wrong colour fails a script as surely as a wrong letter.

## Running them

```sh
cargo test -p bugtussle-harness --test apps -- --ignored
```

They are ignored by default because they need the programs installed. CI
installs them and runs every script on every pull request, in a job of its
own (`real-app scripts`). A program that is missing fails its script;
nothing is skipped quietly.

## The programs

Ubuntu 24.04's own packages. The CI job names that release
(`ubuntu-24.04`) and does not follow `ubuntu-latest`: a stored screen is
only right for the version of the program it was stored from, and 24.04 is
also what the workspace the scripts are written in runs, so a failure in CI
can be reproduced and read there.

| Script | Program | What it does |
| --- | --- | --- |
| `vim` | vim 9.1 | Opens a file, turns on syntax colours, line numbers and a status line, inserts a line, splits the window |
| `nvim` | Neovim 0.9 | The same in Neovim, which turns on the kitty keyboard protocol: opens, inserts, leaves insert mode with Escape as `CSI 27 u`, splits, changes window with Control+W as `CSI 119 ; 5 u`, and leaves the shell's keyboard as it was |
| `tmux` | tmux 3.4 | One pane, a second beside it, its scrollback in copy mode, a tmux inside the pane, both closed |
| `less` | less 590 | Pages, searches with highlights, jumps to the end |
| `man` | man-db 2.12 with groff 1.23 | A page of its own with bold and underlined words, top and end |
| `git-log` | git, with less as its pager | `git log --graph --decorate` of a repository made on the spot, newest and oldest commits |
| `git-diff` | git, with less as its pager | A coloured `git diff` |
| `fzf` | fzf 0.44 | Lists, filters as it is typed at, prints the choice |
| `htop` | htop 3.3 | Draws its meters, table and function keys |

Not here yet: lazygit (Ubuntu 24.04 has no package for it), and PowerShell
with PSReadLine and cmd, which are Windows programs and wait for ConPTY.

## Keeping them the same everywhere

A script must show the same screen on every machine and every run, or it
tests the machine and not the terminal.

- Each script runs in an empty home directory of its own, with a fixed
  locale, time zone and user name, and without the environment variables
  that configure these programs (`apps::Sandbox`).
- Programs start with no configuration (`vim -u NONE`, `nvim --clean`,
  `tmux -f` a file the script writes).
- A script only shows what it made itself: files it wrote, a repository
  with fixed names and dates, a man page of its own.
- Where a program shows the machine or the clock whatever is done, the
  script looks for what is always there and stores nothing: htop's whole
  screen, and tmux's copy mode, which prints the time a line was written.
- Nothing waits for a fixed time. Every step waits for something on the
  screen, then for the program to stop writing. After Escape in vim that
  something is the mode line going: vim waits up to a second to see
  whether a key code follows.

Newer versions of the programs draw differently in ways that have nothing
to do with the terminal. The scripts' first CI run was on a newer Ubuntu
by accident, and four of the nine differed: vim 9.1.2141 shows its ruler
unasked, Neovim 0.11 has new default colours, less 668 leaves the cursor a
column further right, and fzf 0.67 turns on bracketed paste. When the
workspace moves to a newer Ubuntu, the job moves with it and every screen
is read again.

tmux drops keys typed in the same write as a key that opens its command
prompt or copy mode. It does so on a bare pseudo-terminal with no terminal
at all, so the tmux script types such a key, waits, and types the rest.

## Storing a screen

```sh
BUGTUSSLE_BLESS=1 cargo test -p bugtussle-harness --test apps -- --ignored
```

stores what each step sees. Read every screen that changed before it is
committed, as with a golden screen: is this what the program should be
showing? A stored screen that changes after it was merged is a changed
expectation, and goes in the milestone report with its reason.

A stored screen that no step checks fails its script: remove the file with
the step.
