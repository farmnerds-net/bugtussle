# Character widths

How BugTussle decides how many cells a character takes, and where that
differs from what programs may assume. Width disagreements are the classic way
a terminal screen drifts into garbage (see "Traps" in the spec), so every
known one is written down here.

## The rules

The table is generated at build time from the Unicode 18.0.0 data files in
`crates/bugtussle-core/unicode/`. Later rules win over earlier ones.

1. Every character is one cell unless a rule below says otherwise. That
   includes unassigned code points.
2. East Asian Width `A` (ambiguous) is one cell by default; a config option
   will make it two.
3. East Asian Width `W` or `F` is two cells.
4. `Emoji_Presentation` is two cells, except the regional indicators, which
   are one cell alone. A pair of them (a flag) is two cells; that is the
   screen model's job.
5. General categories `Mn`, `Me` and `Cc` take no cell. Neither does `Cf`,
   except the soft hyphen and the prepended concatenation marks, which are
   visible.
6. Hangul medial vowels and final consonants take no cell.

`tests/width.rs` re-reads the data files, derives every code point's class a
second way and compares all 1,112,064 of them on every commit.

## Known disagreements with `unicode-width`

`unicode-width` is the Rust crate most terminal programs written in Rust use
(through ratatui, crossterm and others), and Alacritty uses it too. The
complete, machine-checked list is
`crates/bugtussle-core/tests/data/width-vs-unicode-width.txt` (76 ranges
against version 0.2.3). The test fails if the list changes, so a new
disagreement cannot appear unnoticed. They fall into these groups:

| Group | Example | Ours | Theirs | Why ours |
| --- | --- | --- | --- | --- |
| Spacing marks that extend the previous character (`Mc` with `Grapheme_Extend`) | U+09BE BENGALI VOWEL SIGN AA | 1 | 0 | Matches the `wcwidth` family (Markus Kuhn's table, which xterm uses), where only `Mn`, `Me` and `Cf` are zero. Inside a grapheme cluster the difference disappears, because the cluster takes its base character's width |
| Wide spacing marks | U+302E HANGUL SINGLE DOT TONE MARK | 2 | 0 | Same reasoning; East Asian Width says `W` |
| Soft hyphen | U+00AD | 1 | 0 | Terminals have always drawn it as a hyphen |
| Hangul fillers | U+3164, U+FFA0 | 2, 1 | 0 | Their East Asian Width; they are not format characters |
| Unassigned default-ignorable code points | U+2065, U+FFF0 to U+FFF8, U+E0080 to U+E00FF | 1 | 0 | Rule 1: unassigned is one cell, so nothing unassigned can hide |
| Format characters `unicode-width` draws | U+FFF9 to U+FFFB, U+13430 to U+1343F | 0 | 1 | Rule 5: `Cf` takes no cell |
| `unicode-width` special cases | U+17A4 (2), U+17D8 (3), U+2D7F (1) | 1, 1, 0 | | Its own decomposition-based exceptions; no terminal reference does this |

None of these appear in ordinary Latin, CJK or emoji text. Whether any of them
matters for the real-app list (vim, tmux, htop and the rest) is checked at T2,
when those programs run against the core.

## Not yet compared

- **glibc `wcwidth`**, which C programs such as vim and tmux use. Its table
  depends on the glibc version installed, so the comparison belongs in the
  harness, on the machines the real-app scripts run on. Planned for T2.
- **Grapheme clusters**: emoji ZWJ sequences, flags, VS15/VS16. These are
  measured by the screen model, which is the next piece of T1.
