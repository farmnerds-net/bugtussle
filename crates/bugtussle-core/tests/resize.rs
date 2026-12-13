//! Tests for resizing the screen with reflow.

use bugtussle_core::Terminal;
use bugtussle_core::screen::{CellKind, Color, Cursor};
use proptest::prelude::*;

fn term(cols: usize, rows: usize, input: &str) -> Terminal {
    let mut term = Terminal::new(cols, rows);
    term.advance(input.as_bytes());
    term
}

fn resized(mut term: Terminal, cols: usize, rows: usize) -> Terminal {
    term.resize(cols, rows);
    term.screen()
        .check_invariants()
        .unwrap_or_else(|problem| panic!("invariant broken after resize: {problem}"));
    assert_eq!((term.screen().cols(), term.screen().rows()), (cols, rows));
    term
}

fn lines(term: &Terminal) -> Vec<String> {
    term.screen().lines()
}

fn history(term: &Terminal) -> Vec<String> {
    term.screen().scrollback().map(|row| row.text()).collect()
}

fn at(term: &Terminal) -> (usize, usize) {
    let cursor = term.screen().cursor();
    (cursor.row, cursor.col)
}

/// The text as the program wrote it: scrollback and screen joined, with
/// soft-wrapped rows glued back together and trailing blank lines dropped.
fn document(term: &Terminal) -> Vec<String> {
    let screen = term.screen();
    let rows = screen
        .scrollback()
        .chain((0..screen.rows()).filter_map(|row| screen.row(row)));
    let mut out = Vec::new();
    let mut line = String::new();
    for row in rows {
        let cells = row.cells();
        let text = if row.has_wrap_padding() {
            &cells[..cells.len() - 1]
        } else {
            cells
        };
        for cell in text {
            cell.push_text(&mut line);
        }
        if !row.is_wrapped() {
            out.push(line.trim_end_matches(' ').to_owned());
            line.clear();
        }
    }
    if !line.is_empty() {
        out.push(line.trim_end_matches(' ').to_owned());
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

// --- Width ----------------------------------------------------------------

#[test]
fn narrowing_wraps_long_lines() {
    let t = resized(term(20, 4, "hello world"), 5, 4);
    assert_eq!(lines(&t), ["hello", " worl", "d", ""]);
    assert!(t.screen().row(0).unwrap().is_wrapped());
    assert!(t.screen().row(1).unwrap().is_wrapped());
    assert!(!t.screen().row(2).unwrap().is_wrapped());
    assert_eq!(at(&t), (2, 1));
}

#[test]
fn widening_joins_soft_wrapped_lines() {
    let t = resized(term(5, 4, "hello world"), 20, 4);
    assert_eq!(lines(&t), ["hello world", "", "", ""]);
    assert_eq!(at(&t), (0, 11));
    assert!(!t.screen().row(0).unwrap().is_wrapped());
}

#[test]
fn hard_line_breaks_never_join() {
    let t = resized(term(5, 4, "ab\r\ncd\r\nef"), 40, 4);
    assert_eq!(lines(&t), ["ab", "cd", "ef", ""]);
    assert_eq!(at(&t), (2, 2));
    // A full line followed by a line break is still two lines.
    let t = resized(term(5, 4, "abcde\r\nfg"), 40, 4);
    assert_eq!(lines(&t), ["abcde", "fg", "", ""]);
}

#[test]
fn there_and_back_restores_the_screen() {
    let original = term(
        20,
        5,
        "the quick brown fox\r\njumps\r\n\r\nover the lazy dog!",
    );
    let before = (lines(&original), at(&original));
    let t = resized(resized(original, 7, 5), 20, 5);
    assert_eq!((lines(&t), at(&t)), before);
    assert!(history(&t).is_empty());
}

#[test]
fn the_cursor_stays_on_its_character() {
    // Put the cursor on the 'w' of "world".
    let t = term(20, 4, "hello world\x1b[1;7H");
    assert_eq!(at(&t), (0, 6));
    let t = resized(t, 5, 4);
    assert_eq!(at(&t), (1, 1));
    assert_eq!(t.screen().cell(1, 1).unwrap().base(), 'w');
    let t = resized(t, 4, 4);
    assert_eq!(at(&t), (1, 2));
    assert_eq!(t.screen().cell(1, 2).unwrap().base(), 'w');
    let t = resized(t, 20, 4);
    assert_eq!(at(&t), (0, 6));
}

#[test]
fn a_pending_wrap_survives_when_the_line_still_fills_the_row() {
    let t = resized(term(5, 3, "abcde"), 5, 6);
    assert_eq!(
        t.screen().cursor(),
        Cursor {
            row: 0,
            col: 4,
            pending_wrap: true
        }
    );
    // Wider: the cursor is simply after the text.
    let t = resized(t, 8, 6);
    assert_eq!(
        t.screen().cursor(),
        Cursor {
            row: 0,
            col: 5,
            pending_wrap: false
        }
    );
    // Narrower: the text ends exactly at the edge of the second row.
    let t = resized(term(6, 3, "abcdef"), 3, 3);
    assert_eq!(lines(&t), ["abc", "def", ""]);
    assert_eq!(
        t.screen().cursor(),
        Cursor {
            row: 1,
            col: 2,
            pending_wrap: true
        }
    );
    let mut t = t;
    t.advance(b"g");
    assert_eq!(lines(&t), ["abc", "def", "g"]);
}

#[test]
fn a_cursor_beyond_the_text_is_clamped_not_wrapped() {
    let t = resized(term(20, 3, "ab\x1b[1;15H"), 6, 3);
    assert_eq!(lines(&t), ["ab", "", ""]);
    assert_eq!(at(&t), (0, 5));
    let t = resized(term(20, 3, "\x1b[2;15H"), 6, 3);
    assert_eq!(at(&t), (1, 5));
}

#[test]
fn styles_travel_with_their_text() {
    let t = resized(term(10, 3, "ab\x1b[31mcdef\x1b[mgh"), 4, 3);
    assert_eq!(lines(&t), ["abcd", "efgh", ""]);
    assert_eq!(t.screen().cell(0, 2).unwrap().style.fg, Color::Indexed(1));
    assert_eq!(t.screen().cell(1, 1).unwrap().style.fg, Color::Indexed(1));
    assert_eq!(t.screen().cell(1, 2).unwrap().style.fg, Color::Default);
}

#[test]
fn coloured_blanks_are_content() {
    // A bar drawn with a background colour wraps like text.
    let t = resized(term(6, 3, "\x1b[44m\x1b[K\x1b[m"), 4, 3);
    assert_eq!(t.screen().cell(1, 1).unwrap().style.bg, Color::Indexed(4));
    assert_eq!(t.screen().cell(1, 2).unwrap().style.bg, Color::Default);
}

#[test]
fn erased_and_untouched_cells_at_the_end_of_a_line_are_not_text() {
    // The line was full, then erased from the third column on.
    let t = resized(term(10, 3, "abcdefghij\x1b[1;3H\x1b[K\r\ncd"), 4, 3);
    assert_eq!(lines(&t), ["ab", "cd", ""]);
    assert!(!t.screen().row(0).unwrap().is_wrapped());
}

#[test]
fn printed_trailing_spaces_are_text() {
    // Eight spaces the program printed are part of the line, so they wrap
    // with it. They look the same as erased cells but are not the same.
    let t = resized(term(10, 4, "ab        \r\ncd"), 4, 4);
    assert_eq!(lines(&t), ["ab", "", "", "cd"]);
    assert!(t.screen().row(0).unwrap().is_wrapped());
    assert!(t.screen().row(1).unwrap().is_wrapped());
    assert!(!t.screen().row(2).unwrap().is_wrapped());
    assert!(!t.screen().cell(1, 0).unwrap().is_unwritten());
    assert!(t.screen().cell(2, 2).unwrap().is_unwritten());
    // A prompt's trailing space keeps the cursor where the shell left it.
    let prompt = term(9, 2, "prompt$ ");
    assert_eq!(at(&prompt), (0, 8));
    let narrow = resized(prompt, 4, 4);
    assert_eq!(lines(&narrow), ["prom", "pt$", "", ""]);
    assert_eq!(at(&narrow), (1, 3));
    assert!(narrow.screen().cursor().pending_wrap);
    let t = resized(narrow, 9, 2);
    assert_eq!(at(&t), (0, 8));
    assert!(history(&t).is_empty());
}

// --- Wide characters -------------------------------------------------------

#[test]
fn wide_characters_are_never_split() {
    let t = resized(term(8, 3, "a日本語"), 4, 3);
    assert_eq!(lines(&t), ["a日", "本語", ""]);
    let t = resized(t, 3, 3);
    assert_eq!(lines(&t), ["a日", "本", "語"]);
    assert_eq!(t.screen().cell(1, 0).unwrap().kind, CellKind::Wide);
}

#[test]
fn padding_before_a_wrapped_wide_character_is_not_text() {
    // "ab" then a wide character that does not fit in the third column.
    let t = resized(term(3, 3, "ab日c"), 10, 3);
    assert_eq!(lines(&t), ["ab日c", "", ""]);
    // The same through a reflow that creates the padding itself.
    let t = resized(resized(term(10, 3, "ab日c"), 3, 3), 10, 3);
    assert_eq!(lines(&t), ["ab日c", "", ""]);
}

#[test]
fn one_column_drops_wide_characters() {
    let t = resized(term(6, 4, "a日b"), 1, 4);
    assert_eq!(lines(&t), ["a", "b", "", ""]);
}

// --- Height and scrollback ---------------------------------------------------

#[test]
fn shrinking_height_moves_the_top_into_scrollback() {
    let t = resized(term(5, 4, "1\r\n2\r\n3\r\n4"), 5, 2);
    assert_eq!(history(&t), ["1", "2"]);
    assert_eq!(lines(&t), ["3", "4"]);
    assert_eq!(at(&t), (1, 1));
}

#[test]
fn growing_height_pulls_scrollback_back() {
    let t = resized(term(5, 2, "1\r\n2\r\n3\r\n4"), 5, 3);
    assert_eq!(history(&t), ["1"]);
    assert_eq!(lines(&t), ["2", "3", "4"]);
    assert_eq!(at(&t), (2, 1));
    let t = resized(t, 5, 6);
    assert!(history(&t).is_empty());
    assert_eq!(lines(&t), ["1", "2", "3", "4", "", ""]);
    assert_eq!(at(&t), (3, 1));
}

#[test]
fn blank_lines_below_the_cursor_are_not_kept() {
    let t = resized(term(5, 6, "1\r\n2"), 5, 3);
    assert!(history(&t).is_empty());
    assert_eq!(lines(&t), ["1", "2", ""]);
    assert_eq!(at(&t), (1, 1));
}

#[test]
fn blank_lines_above_the_cursor_are_kept() {
    let t = resized(term(5, 4, "1\r\n\r\n\r\n"), 5, 2);
    assert_eq!(history(&t), ["1", ""]);
    assert_eq!(at(&t), (1, 0));
}

#[test]
fn scrollback_reflows_with_the_screen() {
    let t = term(4, 2, "abcdefgh\r\nxy\r\nz");
    assert_eq!(history(&t), ["abcd", "efgh"]);
    let t = resized(t, 8, 2);
    assert_eq!(history(&t), ["abcdefgh"]);
    assert_eq!(lines(&t), ["xy", "z"]);
    let t = resized(t, 2, 2);
    assert_eq!(history(&t), ["ab", "cd", "ef", "gh"]);
    assert_eq!(lines(&t), ["xy", "z"]);
}

#[test]
fn scrollback_limit_holds_after_a_reflow() {
    let mut t = term(8, 2, "abcdefgh\r\nxy\r\nz");
    t.screen_mut().set_scrollback_limit(2);
    let t = resized(t, 2, 2);
    assert_eq!(history(&t), ["ef", "gh"]);
}

#[test]
fn narrowing_a_full_screen_scrolls_the_overflow_away() {
    let t = resized(term(6, 2, "abcdef\r\nghijkl"), 3, 2);
    assert_eq!(history(&t), ["abc", "def"]);
    assert_eq!(lines(&t), ["ghi", "jkl"]);
    assert_eq!(
        t.screen().cursor(),
        Cursor {
            row: 1,
            col: 2,
            pending_wrap: true
        }
    );
}

// --- The rest of the state -----------------------------------------------

#[test]
fn the_alternate_screen_is_cut_not_reflowed() {
    let t = resized(
        term(8, 3, "primary text\x1b[?1049h\x1b[Habcdefgh\r\nsecond"),
        4,
        2,
    );
    assert!(t.screen().is_alternate());
    assert_eq!(lines(&t), ["abcd", "seco"]);
    assert_eq!(at(&t), (1, 3));
    assert!(!t.screen().row(0).unwrap().is_wrapped());
}

#[test]
fn the_primary_screen_reflows_underneath_the_alternate() {
    let mut t = term(8, 3, "primary!\x1b[?1049h\x1b[Hfull screen app");
    t.resize(4, 3);
    t.advance(b"\x1b[?1049l");
    t.screen().check_invariants().unwrap();
    assert_eq!(lines(&t), ["prim", "ary!", ""]);
    // The cursor saved on the way in came through the reflow too.
    assert_eq!(
        t.screen().cursor(),
        Cursor {
            row: 1,
            col: 3,
            pending_wrap: true
        }
    );
    t.advance(b"?");
    assert_eq!(lines(&t), ["prim", "ary!", "?"]);
}

#[test]
fn resizing_resets_the_scroll_region() {
    let t = resized(term(8, 6, "\x1b[2;4r"), 8, 4);
    assert_eq!(t.screen().scroll_region(), (0, 3));
    let t = resized(term(8, 6, "\x1b[2;4r"), 8, 9);
    assert_eq!(t.screen().scroll_region(), (0, 8));
}

#[test]
fn tab_stops_are_kept_and_extended() {
    // A custom stop at column 3; default stops otherwise.
    let t = resized(term(12, 2, "abc\x1bH"), 20, 2);
    let stops: Vec<usize> = t.screen().tab_stops().collect();
    assert_eq!(stops, [3, 8, 16]);
    let t = resized(t, 6, 2);
    assert_eq!(t.screen().tab_stops().collect::<Vec<_>>(), [3]);
}

#[test]
fn same_size_changes_nothing_and_sizes_are_clamped() {
    let original = term(8, 4, "abcdefghij\x1b[2;3r");
    let t = resized(original.clone(), 8, 4);
    assert_eq!(lines(&t), lines(&original));
    // Not a resize at all, so even the scroll region is untouched.
    assert_eq!(t.screen().scroll_region(), (1, 2));
    let mut t = t;
    t.resize(0, 0);
    assert_eq!((t.screen().cols(), t.screen().rows()), (1, 1));
    t.screen().check_invariants().unwrap();
}

#[test]
fn text_printed_after_a_resize_lands_where_the_cursor_is() {
    let mut t = resized(term(10, 3, "hello "), 4, 3);
    t.advance(b"world");
    assert_eq!(lines(&t), ["hell", "o wo", "rld"]);
    let t = resized(t, 20, 3);
    assert_eq!(lines(&t), ["hello world", "", ""]);
}

#[test]
fn a_dropped_character_is_not_a_cluster_to_join() {
    // Found by the screen fuzzer. After a resize to one column, a wide
    // character is dropped; the next character must not try to join a
    // cluster at the place the last character was written before the resize.
    let mut t = term(9, 14, "ab");
    t.resize(1, 1);
    t.advance("日\u{FFFD}".as_bytes());
    t.screen().check_invariants().unwrap();
    assert_eq!(lines(&t), ["\u{FFFD}"]);

    // The same without a resize: autowrap off, a wide character that does
    // not fit is dropped, and a joiner after it has nothing new to join.
    let mut t = term(3, 1, "\x1b[?7lab🇺");
    t.advance("日🇸".as_bytes());
    t.screen().check_invariants().unwrap();
    assert_eq!(t.screen().cell(0, 2).unwrap().text(), "🇸");
}

// --- Properties ---------------------------------------------------------------

/// Text a shell session might produce: words, wide characters, line breaks.
fn session() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        6 => "[a-z]{1,9}",
        2 => Just(" ".to_owned()),
        2 => Just("\r\n".to_owned()),
        1 => Just("日本".to_owned()),
        1 => Just("🙂".to_owned()),
        1 => Just("e\u{301}".to_owned()),
    ];
    prop::collection::vec(piece, 0..60).prop_map(|pieces| pieces.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// Resizing never loses, duplicates or reorders text: the document read
    /// back is the same at any size, as long as wide characters fit.
    #[test]
    fn resizing_preserves_the_document(
        text in session(),
        start in (2usize..30, 1usize..8),
        sizes in prop::collection::vec((2usize..30, 1usize..8), 1..5),
    ) {
        let mut term = Terminal::new(start.0, start.1);
        term.screen_mut().set_scrollback_limit(100_000);
        term.advance(text.as_bytes());
        let before = document(&term);
        for (cols, rows) in sizes {
            term.resize(cols, rows);
            if let Err(problem) = term.screen().check_invariants() {
                return Err(TestCaseError::fail(problem));
            }
            prop_assert_eq!(document(&term), before.clone(), "at {}x{}", cols, rows);
        }
    }

    /// Going to another size and back restores the visible screen and the
    /// cursor exactly, as long as nothing fell off the scrollback.
    #[test]
    fn there_and_back_is_the_identity(
        text in session(),
        start in (2usize..30, 1usize..8),
        other in (2usize..30, 1usize..8),
    ) {
        let mut term = Terminal::new(start.0, start.1);
        term.screen_mut().set_scrollback_limit(100_000);
        term.advance(text.as_bytes());
        let before = (term.screen().lines(), term.screen().cursor());
        let history: Vec<String> = term.screen().scrollback().map(|row| row.text()).collect();
        term.resize(other.0, other.1);
        term.resize(start.0, start.1);
        prop_assert_eq!((term.screen().lines(), term.screen().cursor()), before);
        let after: Vec<String> = term.screen().scrollback().map(|row| row.text()).collect();
        prop_assert_eq!(after, history);
    }

    /// After arbitrary output, a resize to any size, including one column or
    /// one row, leaves a consistent screen that still accepts output.
    #[test]
    fn resize_is_safe_after_any_output(
        bytes in prop::collection::vec(
            prop_oneof![
                4 => prop::sample::select(b"abc \n\r\t\x08".to_vec()),
                2 => prop::sample::select(b"\x1b[;?0123456789HJKLMPr@hlm".to_vec()),
                1 => any::<u8>(),
            ],
            0..300,
        ),
        wide in prop::collection::vec(prop::sample::select(vec!["日", "🙂", "\u{301}", "🇺"]), 0..6),
        start in (1usize..12, 1usize..6),
        sizes in prop::collection::vec((1usize..12, 1usize..6), 1..4),
        limit in 0usize..6,
    ) {
        let mut term = Terminal::new(start.0, start.1);
        term.screen_mut().set_scrollback_limit(limit);
        term.advance(wide.concat().as_bytes());
        term.advance(&bytes);
        for (cols, rows) in sizes {
            term.resize(cols, rows);
            if let Err(problem) = term.screen().check_invariants() {
                return Err(TestCaseError::fail(format!("after resize to {cols}x{rows}: {problem}")));
            }
            term.advance(&bytes);
            if let Err(problem) = term.screen().check_invariants() {
                return Err(TestCaseError::fail(format!("after output at {cols}x{rows}: {problem}")));
            }
        }
    }
}
