# Unicode data files

Unmodified copies of Unicode Character Database files, version 18.0.0,
downloaded on 2026-12-12 from <https://www.unicode.org/Public/UCD/latest/ucd/>:

| File | Used for |
| --- | --- |
| `EastAsianWidth.txt` | Wide, fullwidth and ambiguous characters |
| `UnicodeData.txt` | General categories (combining marks, format characters) |
| `emoji-data.txt` | The `Emoji_Presentation` property |
| `emoji-variation-sequences.txt` | Characters that VS15 and VS16 can restyle |
| `PropList.txt` | The `Prepended_Concatenation_Mark` property |
| `HangulSyllableType.txt` | Hangul medial vowels and final consonants |

`build.rs` turns them into the lookup tables in `src/width.rs` at build time.
`tests/width.rs` re-reads them and checks every code point against the table.

To move to a newer Unicode version, replace all six files together from the
same release, rebuild, run the tests, and record the change in
`docs/DECISIONS.md`. Do not edit the files by hand.

The files are © Unicode, Inc. and are distributed under the Unicode License
v3; see `LICENSE-UNICODE.txt`.
