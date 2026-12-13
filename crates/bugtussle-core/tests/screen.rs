//! Example-based tests for the screen model. The reference for behaviour is
//! xterm; each test names what it pins down.

use bugtussle_core::Terminal;
use bugtussle_core::screen::{CellKind, Color, Cursor, MAX_CLUSTER_EXTRA_BYTES, Style, Underline};

fn term(cols: usize, rows: usize, input: &str) -> Terminal {
    let mut term = Terminal::new(cols, rows);
    term.advance(input.as_bytes());
    term.screen()
        .check_invariants()
        .unwrap_or_else(|problem| panic!("invariant broken after {input:?}: {problem}"));
    term
}

fn lines(term: &Terminal) -> Vec<String> {
    term.screen().lines()
}

fn at(term: &Terminal) -> (usize, usize) {
    let cursor = term.screen().cursor();
    (cursor.row, cursor.col)
}

fn pen(input: &str) -> Style {
    term(10, 2, input).screen().pen()
}

// --- Printing and wrapping ---------------------------------------------

#[test]
fn text_prints_and_advances_the_cursor() {
    let t = term(10, 2, "hi");
    assert_eq!(lines(&t), ["hi", ""]);
    assert_eq!(at(&t), (0, 2));
}

#[test]
fn text_wraps_at_the_last_column() {
    let t = term(5, 3, "abcdefg");
    assert_eq!(lines(&t), ["abcde", "fg", ""]);
    assert_eq!(at(&t), (1, 2));
    assert!(t.screen().row(0).unwrap().is_wrapped());
    assert!(!t.screen().row(1).unwrap().is_wrapped());
}

#[test]
fn filling_the_last_column_leaves_the_cursor_on_it() {
    let t = term(5, 3, "abcde");
    assert_eq!(
        t.screen().cursor(),
        Cursor {
            row: 0,
            col: 4,
            pending_wrap: true
        }
    );
    // A line break now does not leave a blank line behind.
    let t = term(5, 3, "abcde\r\nx");
    assert_eq!(lines(&t), ["abcde", "x", ""]);
    assert!(!t.screen().row(0).unwrap().is_wrapped());
}

#[test]
fn backspace_from_a_full_line_moves_onto_the_second_to_last_column() {
    assert_eq!(lines(&term(5, 2, "abcde\x08X")), ["abcXe", ""]);
}

#[test]
fn without_autowrap_the_last_column_is_overwritten() {
    let t = term(5, 2, "\x1b[?7labcdefg");
    assert_eq!(lines(&t), ["abcdg", ""]);
    assert_eq!(at(&t), (0, 4));
    assert!(!t.screen().cursor().pending_wrap);
}

#[test]
fn wrapping_at_the_bottom_scrolls() {
    let t = term(3, 2, "abcdefg");
    assert_eq!(lines(&t), ["def", "g"]);
    assert_eq!(t.screen().scrollback().len(), 1);
}

#[test]
fn insert_mode_shifts_text_right() {
    assert_eq!(lines(&term(6, 1, "abcd\r\x1b[4hXY")), ["XYabcd"]);
    assert_eq!(lines(&term(6, 1, "abcdef\r\x1b[4hXY")), ["XYabcd"]);
    assert_eq!(lines(&term(6, 1, "abcd\r\x1b[4h\x1b[4lXY")), ["XYcd"]);
}

#[test]
fn repeat_repeats_the_last_printed_character() {
    assert_eq!(lines(&term(10, 1, "a\x1b[3b")), ["aaaa"]);
    assert_eq!(lines(&term(10, 1, "\x1b[3b")), [""]);
}

// --- C0 controls ----------------------------------------------------------

#[test]
fn line_feed_keeps_the_column_and_carriage_return_resets_it() {
    let t = term(10, 3, "ab\ncd\rX");
    assert_eq!(lines(&t), ["ab", "X cd", ""]);
}

#[test]
fn line_feed_at_the_bottom_scrolls_into_scrollback() {
    let t = term(5, 3, "1\r\n2\r\n3\r\n4");
    assert_eq!(lines(&t), ["2", "3", "4"]);
    let scrollback: Vec<String> = t.screen().scrollback().map(|row| row.text()).collect();
    assert_eq!(scrollback, ["1"]);
}

#[test]
fn vertical_tab_and_form_feed_act_as_line_feed() {
    assert_eq!(at(&term(5, 5, "a\x0bb\x0cc")), (2, 3));
}

#[test]
fn linefeed_newline_mode_adds_a_carriage_return() {
    assert_eq!(lines(&term(5, 2, "\x1b[20hab\ncd")), ["ab", "cd"]);
}

#[test]
fn backspace_stops_at_the_first_column() {
    assert_eq!(at(&term(5, 1, "ab\x08\x08\x08\x08")), (0, 0));
}

#[test]
fn bell_is_counted() {
    assert_eq!(term(5, 1, "\x07\x07").screen().bell_count(), 2);
}

#[test]
fn tabs_move_to_the_next_stop() {
    assert_eq!(at(&term(20, 1, "\t")), (0, 8));
    assert_eq!(at(&term(20, 1, "ab\t\t")), (0, 16));
    assert_eq!(at(&term(20, 1, "\t\t\t\t")), (0, 19));
    assert_eq!(at(&term(20, 1, "\x1b[2I")), (0, 16));
    assert_eq!(at(&term(20, 1, "\x1b[18G\x1b[Z")), (0, 16));
    assert_eq!(at(&term(20, 1, "\x1b[18G\x1b[9Z")), (0, 0));
}

#[test]
fn tab_stops_can_be_set_and_cleared() {
    // Set a stop at column 3 (0-based), then tab to it.
    assert_eq!(at(&term(20, 1, "abc\x1bH\r\t")), (0, 3));
    // Clear it again.
    assert_eq!(at(&term(20, 1, "abc\x1bH\x1b[g\r\t")), (0, 8));
    // Clear all: tab goes to the last column.
    assert_eq!(at(&term(20, 1, "\x1b[3g\t")), (0, 19));
}

// --- Cursor movement ----------------------------------------------------

#[test]
fn cursor_position_is_one_based_and_clamped() {
    assert_eq!(at(&term(10, 5, "\x1b[3;4H")), (2, 3));
    assert_eq!(at(&term(10, 5, "\x1b[H")), (0, 0));
    assert_eq!(at(&term(10, 5, "\x1b[;4H")), (0, 3));
    assert_eq!(at(&term(10, 5, "\x1b[99;99H")), (4, 9));
    assert_eq!(at(&term(10, 5, "\x1b[2;2f")), (1, 1));
}

#[test]
fn relative_moves_default_to_one_and_clamp() {
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[A")), (1, 2));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[B")), (3, 2));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[C")), (2, 3));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[D")), (2, 1));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[0A")), (1, 2));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[99A")), (0, 2));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[99B")), (4, 2));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[99C")), (2, 9));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[99D")), (2, 0));
}

#[test]
fn next_and_previous_line_return_to_the_first_column() {
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[E")), (3, 0));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[2F")), (0, 0));
}

#[test]
fn column_and_row_absolute() {
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[7G")), (2, 6));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[7`")), (2, 6));
    assert_eq!(at(&term(10, 5, "\x1b[3;3H\x1b[5d")), (4, 2));
}

#[test]
fn moving_the_cursor_cancels_a_pending_wrap() {
    assert_eq!(lines(&term(5, 2, "abcde\x1b[DX")), ["abcXe", ""]);
    assert_eq!(lines(&term(5, 2, "abcde\x1b[1;5HX")), ["abcdX", ""]);
}

#[test]
fn index_and_reverse_index_scroll_at_the_edges() {
    assert_eq!(lines(&term(3, 3, "a\r\nb\r\nc\x1bD")), ["b", "c", ""]);
    assert_eq!(lines(&term(3, 3, "a\r\nb\r\nc\x1b[H\x1bM")), ["", "a", "b"]);
    assert_eq!(at(&term(3, 3, "ab\x1bE")), (1, 0));
}

// --- Scroll regions -----------------------------------------------------

#[test]
fn setting_a_scroll_region_homes_the_cursor() {
    let t = term(5, 5, "abc\x1b[2;4r");
    assert_eq!(t.screen().scroll_region(), (1, 3));
    assert_eq!(at(&t), (0, 0));
}

#[test]
fn invalid_scroll_regions_are_ignored() {
    for region in ["\x1b[4;2r", "\x1b[3;3r", "\x1b[9;12r", "\x1b[5;9r"] {
        let t = term(5, 5, &format!("abc{region}"));
        assert_eq!(t.screen().scroll_region(), (0, 4), "{region:?}");
        assert_eq!(at(&t), (0, 3), "{region:?}");
    }
    assert_eq!(
        term(5, 5, "\x1b[2;4r\x1b[r").screen().scroll_region(),
        (0, 4)
    );
}

#[test]
fn a_bottom_margin_below_the_screen_means_the_last_row() {
    // xterm clamps rather than ignores (esctest2,
    // DECSTBM_MaxSizeOfRegionIsPageSize).
    let t = term(5, 5, "abc\x1b[2;9r");
    assert_eq!(t.screen().scroll_region(), (1, 4));
    assert_eq!(at(&t), (0, 0));
    assert_eq!(term(5, 5, "\x1b[2;65535r").screen().scroll_region(), (1, 4));
}

#[test]
fn line_feed_scrolls_only_the_region() {
    let t = term(3, 5, "1\r\n2\r\n3\r\n4\r\n5\x1b[2;4r\x1b[4;1H\nX");
    assert_eq!(lines(&t), ["1", "3", "4", "X", "5"]);
    // Lines scrolled out of a region that does not start at the top are not
    // kept.
    assert_eq!(t.screen().scrollback().len(), 0);
}

#[test]
fn cursor_up_and_down_stop_at_the_region_edges() {
    assert_eq!(at(&term(5, 6, "\x1b[2;4r\x1b[3;1H\x1b[9A")), (1, 0));
    assert_eq!(at(&term(5, 6, "\x1b[2;4r\x1b[3;1H\x1b[9B")), (3, 0));
    // Starting outside the region, the screen edge is the limit.
    assert_eq!(at(&term(5, 6, "\x1b[2;4r\x1b[6;1H\x1b[9B")), (5, 0));
    assert_eq!(at(&term(5, 6, "\x1b[3;4r\x1b[1;1H\x1b[9A")), (0, 0));
}

#[test]
fn origin_mode_addresses_relative_to_the_region() {
    let t = term(5, 6, "\x1b[2;4r\x1b[?6h");
    assert_eq!(at(&t), (1, 0));
    assert_eq!(at(&term(5, 6, "\x1b[2;4r\x1b[?6h\x1b[2;2H")), (2, 1));
    assert_eq!(at(&term(5, 6, "\x1b[2;4r\x1b[?6h\x1b[9;1H")), (3, 0));
    assert_eq!(at(&term(5, 6, "\x1b[2;4r\x1b[?6h\x1b[?6l")), (0, 0));
}

#[test]
fn insert_and_delete_lines_work_inside_the_region() {
    let fill = "1\r\n2\r\n3\r\n4\r\n5";
    let t = term(3, 5, &format!("{fill}\x1b[2;4r\x1b[2;2H\x1b[L"));
    assert_eq!(lines(&t), ["1", "", "2", "3", "5"]);
    assert_eq!(at(&t), (1, 0));
    let t = term(3, 5, &format!("{fill}\x1b[2;4r\x1b[2;2H\x1b[M"));
    assert_eq!(lines(&t), ["1", "3", "4", "", "5"]);
    // Outside the region they do nothing.
    let t = term(3, 5, &format!("{fill}\x1b[2;4r\x1b[5;2H\x1b[L\x1b[M"));
    assert_eq!(lines(&t), ["1", "2", "3", "4", "5"]);
    assert_eq!(at(&t), (4, 1));
}

#[test]
fn scroll_up_and_down() {
    let fill = "1\r\n2\r\n3";
    assert_eq!(lines(&term(3, 3, &format!("{fill}\x1b[S"))), ["2", "3", ""]);
    assert_eq!(lines(&term(3, 3, &format!("{fill}\x1b[2T"))), ["", "", "1"]);
    assert_eq!(lines(&term(3, 3, &format!("{fill}\x1b[99S"))), ["", "", ""]);
}

// --- Erasing and editing ------------------------------------------------

#[test]
fn erase_in_line() {
    assert_eq!(lines(&term(6, 1, "abcdef\x1b[3G\x1b[K")), ["ab"]);
    assert_eq!(lines(&term(6, 1, "abcdef\x1b[3G\x1b[1K")), ["   def"]);
    assert_eq!(lines(&term(6, 1, "abcdef\x1b[3G\x1b[2K")), [""]);
}

#[test]
fn erase_in_display() {
    let fill = "aaa\r\nbbb\r\nccc\x1b[2;2H";
    assert_eq!(
        lines(&term(3, 3, &format!("{fill}\x1b[J"))),
        ["aaa", "b", ""]
    );
    assert_eq!(
        lines(&term(3, 3, &format!("{fill}\x1b[1J"))),
        ["", "  b", "ccc"]
    );
    assert_eq!(lines(&term(3, 3, &format!("{fill}\x1b[2J"))), ["", "", ""]);
    assert_eq!(at(&term(3, 3, &format!("{fill}\x1b[2J"))), (1, 1));
}

#[test]
fn erase_scrollback() {
    let t = term(3, 2, "1\r\n2\r\n3\r\n4\x1b[3J");
    assert_eq!(t.screen().scrollback().len(), 0);
    assert_eq!(lines(&t), ["3", "4"]);
}

#[test]
fn erased_cells_keep_only_the_background_colour() {
    let t = term(4, 1, "\x1b[1;4;31;44mab\x1b[2K");
    let cell = t.screen().cell(0, 0).unwrap();
    assert!(cell.is_blank());
    assert_eq!(
        cell.style,
        Style {
            bg: Color::Indexed(4),
            ..Style::default()
        }
    );
}

#[test]
fn erase_insert_and_delete_characters() {
    assert_eq!(lines(&term(6, 1, "abcdef\x1b[2G\x1b[2X")), ["a  def"]);
    assert_eq!(lines(&term(6, 1, "abcdef\x1b[2G\x1b[99X")), ["a"]);
    assert_eq!(lines(&term(6, 1, "abcdef\x1b[2G\x1b[2@")), ["a  bcd"]);
    assert_eq!(lines(&term(6, 1, "abcdef\x1b[2G\x1b[99@")), ["a"]);
    assert_eq!(lines(&term(6, 1, "abcdef\x1b[2G\x1b[2P")), ["adef"]);
    assert_eq!(lines(&term(6, 1, "abcdef\x1b[2G\x1b[99P")), ["a"]);
}

#[test]
fn alignment_test_fills_the_screen() {
    let t = term(3, 2, "\x1b[2;2r\x1b[31mxy\x1b#8");
    assert_eq!(lines(&t), ["EEE", "EEE"]);
    assert_eq!(at(&t), (0, 0));
    assert_eq!(t.screen().cell(0, 0).unwrap().style, Style::default());
}

// --- SGR ------------------------------------------------------------------

#[test]
fn sgr_attributes_set_and_reset() {
    let style = pen("\x1b[1;2;3;4;5;7;8;9;53m");
    assert!(style.bold && style.dim && style.italic && style.blink);
    assert!(style.inverse && style.hidden && style.strikethrough && style.overline);
    assert_eq!(style.underline, Underline::Single);

    let style = pen("\x1b[1;2;3;4;5;7;8;9;53m\x1b[22;23;24;25;27;28;29;55m");
    assert_eq!(style, Style::default());

    assert_eq!(pen("\x1b[1;31m\x1b[m"), Style::default());
    assert_eq!(pen("\x1b[1;31m\x1b[0m"), Style::default());
}

#[test]
fn sgr_underline_styles() {
    assert_eq!(pen("\x1b[21m").underline, Underline::Double);
    assert_eq!(pen("\x1b[4:0m").underline, Underline::None);
    assert_eq!(pen("\x1b[4:1m").underline, Underline::Single);
    assert_eq!(pen("\x1b[4:2m").underline, Underline::Double);
    assert_eq!(pen("\x1b[4:3m").underline, Underline::Curly);
    assert_eq!(pen("\x1b[4:4m").underline, Underline::Dotted);
    assert_eq!(pen("\x1b[4:5m").underline, Underline::Dashed);
}

#[test]
fn sgr_sixteen_colours() {
    assert_eq!(pen("\x1b[31m").fg, Color::Indexed(1));
    assert_eq!(pen("\x1b[42m").bg, Color::Indexed(2));
    assert_eq!(pen("\x1b[97m").fg, Color::Indexed(15));
    assert_eq!(pen("\x1b[100m").bg, Color::Indexed(8));
    assert_eq!(pen("\x1b[31;42m\x1b[39m").fg, Color::Default);
    assert_eq!(pen("\x1b[31;42m\x1b[39m").bg, Color::Indexed(2));
    assert_eq!(pen("\x1b[31;42m\x1b[49m").bg, Color::Default);
}

#[test]
fn sgr_256_and_true_colour_in_both_forms() {
    assert_eq!(pen("\x1b[38;5;200m").fg, Color::Indexed(200));
    assert_eq!(pen("\x1b[48;5;17m").bg, Color::Indexed(17));
    assert_eq!(pen("\x1b[38:5:200m").fg, Color::Indexed(200));
    assert_eq!(pen("\x1b[38;2;1;2;3m").fg, Color::Rgb(1, 2, 3));
    assert_eq!(pen("\x1b[48;2;1;2;3m").bg, Color::Rgb(1, 2, 3));
    assert_eq!(pen("\x1b[38:2::1:2:3m").fg, Color::Rgb(1, 2, 3));
    assert_eq!(pen("\x1b[38:2:1:2:3m").fg, Color::Rgb(1, 2, 3));
    assert_eq!(
        pen("\x1b[58:2::1:2:3m").underline_color,
        Color::Rgb(1, 2, 3)
    );
    assert_eq!(pen("\x1b[58;5;9m").underline_color, Color::Indexed(9));
    assert_eq!(pen("\x1b[58;5;9m\x1b[59m").underline_color, Color::Default);
    // Out-of-range components clamp.
    assert_eq!(pen("\x1b[38;2;999;0;0m").fg, Color::Rgb(255, 0, 0));
}

#[test]
fn sgr_colour_followed_by_more_attributes() {
    let style = pen("\x1b[38;5;200;1m");
    assert_eq!(style.fg, Color::Indexed(200));
    assert!(style.bold);
    let style = pen("\x1b[38:2::1:2:3;4m");
    assert_eq!(style.fg, Color::Rgb(1, 2, 3));
    assert_eq!(style.underline, Underline::Single);
}

#[test]
fn sgr_truncated_colour_is_ignored() {
    assert_eq!(pen("\x1b[38;2;1;2m"), Style::default());
    assert_eq!(pen("\x1b[38m"), Style::default());
    assert_eq!(pen("\x1b[38:2:1m"), Style::default());
}

#[test]
fn printed_cells_carry_the_pen() {
    let t = term(4, 1, "\x1b[31ma\x1b[mb");
    assert_eq!(t.screen().cell(0, 0).unwrap().style.fg, Color::Indexed(1));
    assert_eq!(t.screen().cell(0, 1).unwrap().style, Style::default());
}

// --- Wide characters and grapheme clusters --------------------------------

#[test]
fn wide_characters_take_two_cells() {
    let t = term(6, 1, "日本");
    assert_eq!(lines(&t), ["日本"]);
    assert_eq!(at(&t), (0, 4));
    let kinds: Vec<CellKind> = t
        .screen()
        .row(0)
        .unwrap()
        .cells()
        .iter()
        .map(|c| c.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            CellKind::Wide,
            CellKind::WideSpacer,
            CellKind::Wide,
            CellKind::WideSpacer,
            CellKind::Normal,
            CellKind::Normal
        ]
    );
}

#[test]
fn a_wide_character_that_does_not_fit_wraps_whole() {
    let t = term(5, 2, "abcd日");
    assert_eq!(lines(&t), ["abcd", "日"]);
    assert!(t.screen().row(0).unwrap().is_wrapped());
    // Without autowrap it is dropped.
    let t = term(5, 2, "\x1b[?7labcd日");
    assert_eq!(lines(&t), ["abcd", ""]);
}

#[test]
fn a_wide_character_ending_on_the_last_column_sets_pending_wrap() {
    let t = term(4, 2, "ab日");
    assert_eq!(
        t.screen().cursor(),
        Cursor {
            row: 0,
            col: 3,
            pending_wrap: true
        }
    );
    assert_eq!(lines(&term(4, 2, "ab日c")), ["ab日", "c"]);
}

#[test]
fn overwriting_half_of_a_wide_character_blanks_the_other_half() {
    assert_eq!(lines(&term(4, 1, "日\x1b[1;2Hx")), [" x"]);
    assert_eq!(lines(&term(4, 1, "日\x1b[1;1Hx")), ["x"]);
    assert_eq!(lines(&term(4, 1, "日本\x1b[1;2H字")), [" 字"]);
}

#[test]
fn editing_through_a_wide_character_never_leaves_half_of_one() {
    assert_eq!(lines(&term(6, 1, "a日b\x1b[1;3H\x1b[K")), ["a"]);
    assert_eq!(lines(&term(6, 1, "a日b\x1b[1;3H\x1b[P")), ["a b"]);
    assert_eq!(lines(&term(6, 1, "a日b\x1b[1;3H\x1b[@")), ["a   b"]);
    assert_eq!(lines(&term(4, 1, "ab日\x1b[1;1H\x1b[@")), [" ab"]);
}

#[test]
fn deleting_from_inside_one_wide_character_to_inside_the_next_leaves_neither() {
    // The delete takes the right half of the first character and the left
    // half of the second. The two halves left over end up side by side, and
    // must not be mistaken for one whole character.
    let t = term(8, 1, "a日本b\x1b[1;3H\x1b[2P");
    assert_eq!(lines(&t), ["a  b"]);
    assert_eq!(t.screen().check_invariants(), Ok(()));
    // The same with more between them.
    assert_eq!(lines(&term(10, 1, "a日xy本b\x1b[1;3H\x1b[4P")), ["a  b"]);
}

#[test]
fn a_deleted_line_does_not_go_to_the_history() {
    // Only scrolling saves lines. A line deleted at the top row is gone,
    // unlike one scrolled off it.
    let t = term(6, 2, "one\r\ntwo\x1b[1;1H\x1b[M");
    assert_eq!(lines(&t), ["two", ""]);
    assert_eq!(t.screen().scrollback().len(), 0);
    let t = term(6, 2, "one\r\ntwo\x1b[S");
    assert_eq!(lines(&t), ["two", ""]);
    assert_eq!(t.screen().scrollback().len(), 1);
}

#[test]
fn one_column_screen_drops_wide_characters() {
    let t = term(1, 2, "日a");
    assert_eq!(lines(&t), ["a", ""]);
}

#[test]
fn combining_marks_join_the_previous_cell() {
    let t = term(5, 1, "e\u{301}x");
    assert_eq!(lines(&t), ["e\u{301}x"]);
    assert_eq!(t.screen().cell(0, 0).unwrap().text(), "e\u{301}");
    assert_eq!(at(&t), (0, 2));
}

#[test]
fn combining_mark_after_a_full_line_joins_the_last_cell() {
    let t = term(3, 2, "abe\u{301}");
    assert_eq!(t.screen().cell(0, 2).unwrap().text(), "e\u{301}");
    assert_eq!(lines(&t), ["abe\u{301}", ""]);
}

#[test]
fn combining_mark_joins_the_last_column_when_autowrap_is_off() {
    // Found by the differential tests: with autowrap off the cursor stays
    // on the last column after printing there, so the character just
    // printed is under the cursor, not to its left.
    let t = term(5, 1, "aaxy\x1b[?7le\u{301}");
    assert_eq!(t.screen().cell(0, 4).unwrap().text(), "e\u{301}");
    assert_eq!(t.screen().cell(0, 3).unwrap().text(), "y");
    assert_eq!(lines(&t), ["aaxye\u{301}"]);
    // The same for a visible joiner: the second half of a flag.
    let t = term(4, 1, "ab\x1b[?7l\u{1F1FA}\u{1F1F8}");
    assert_eq!(t.screen().cell(0, 2).unwrap().text(), "\u{1F1FA}\u{1F1F8}");
}

#[test]
fn combining_mark_with_nothing_before_it_is_dropped() {
    let t = term(5, 1, "\u{301}a");
    assert_eq!(lines(&t), ["a"]);
    assert_eq!(at(&t), (0, 1));
}

#[test]
fn clusters_are_capped_in_size() {
    let mut input = String::from("a");
    input.extend(std::iter::repeat_n('\u{301}', 500));
    let t = term(5, 1, &input);
    let cell = t.screen().cell(0, 0).unwrap();
    assert!(cell.extra().len() <= MAX_CLUSTER_EXTRA_BYTES);
    assert_eq!(cell.extra().chars().count(), MAX_CLUSTER_EXTRA_BYTES / 2);
    assert_eq!(at(&t), (0, 1));
}

#[test]
fn emoji_variation_selector_widens_a_text_character() {
    let t = term(6, 1, "\u{263A}\u{FE0F}x");
    assert_eq!(t.screen().cell(0, 0).unwrap().kind, CellKind::Wide);
    assert_eq!(t.screen().cell(0, 2).unwrap().base(), 'x');
    assert_eq!(at(&t), (0, 3));
    // Without the selector it is one cell.
    assert_eq!(at(&term(6, 1, "\u{263A}x")), (0, 2));
    // A character with no registered variation sequence is unaffected.
    assert_eq!(at(&term(6, 1, "a\u{FE0F}x")), (0, 2));
}

#[test]
fn text_variation_selector_narrows_an_emoji() {
    let t = term(6, 1, "\u{231A}\u{FE0E}x");
    assert_eq!(t.screen().cell(0, 0).unwrap().kind, CellKind::Normal);
    assert_eq!(t.screen().cell(0, 1).unwrap().base(), 'x');
    assert_eq!(at(&t), (0, 2));
    assert_eq!(at(&term(6, 1, "\u{231A}x")), (0, 3));
}

#[test]
fn a_flag_is_one_two_cell_cluster() {
    let t = term(8, 1, "🇺🇸x");
    assert_eq!(t.screen().cell(0, 0).unwrap().text(), "🇺🇸");
    assert_eq!(t.screen().cell(0, 0).unwrap().kind, CellKind::Wide);
    assert_eq!(at(&t), (0, 3));
    // A third regional indicator starts a new cluster.
    let t = term(8, 1, "🇺🇸🇬");
    assert_eq!(t.screen().cell(0, 2).unwrap().text(), "🇬");
    assert_eq!(at(&t), (0, 3));
    // Two flags.
    assert_eq!(at(&term(8, 1, "🇺🇸🇬🇧")), (0, 4));
}

#[test]
fn zwj_sequences_and_skin_tones_are_one_cluster() {
    let family = "👨\u{200D}👩\u{200D}👧";
    let t = term(8, 1, &format!("{family}x"));
    assert_eq!(t.screen().cell(0, 0).unwrap().text(), family);
    assert_eq!(at(&t), (0, 3));

    let thumbs = "👍🏽";
    let t = term(8, 1, &format!("{thumbs}x"));
    assert_eq!(t.screen().cell(0, 0).unwrap().text(), thumbs);
    assert_eq!(at(&t), (0, 3));
}

#[test]
fn clusters_do_not_join_across_other_events() {
    // A cursor move between two regional indicators keeps them apart.
    let t = term(8, 1, "🇺\x1b[C🇸");
    assert_eq!(t.screen().cell(0, 0).unwrap().text(), "🇺");
    assert_eq!(t.screen().cell(0, 2).unwrap().text(), "🇸");
    // So does a style change.
    let t = term(8, 1, "🇺\x1b[m🇸");
    assert_eq!(t.screen().cell(0, 1).unwrap().text(), "🇸");
}

#[test]
fn ambiguous_characters_follow_the_setting() {
    assert_eq!(at(&term(6, 1, "─x")), (0, 2));
    let mut t = Terminal::new(6, 1);
    t.screen_mut().set_ambiguous_wide(true);
    t.advance("─x".as_bytes());
    assert_eq!(at(&t), (0, 3));
}

// --- Character sets -------------------------------------------------------

#[test]
fn dec_line_drawing() {
    assert_eq!(lines(&term(8, 1, "\x1b(0lqk\x1b(Blqk")), ["┌─┐lqk"]);
    // G1 through shift-out and shift-in.
    assert_eq!(lines(&term(8, 1, "\x1b)0x\x0ex\x0fx")), ["x│x"]);
}

// --- Save and restore, alternate screen, reset ---------------------------

#[test]
fn save_and_restore_cursor() {
    let t = term(10, 5, "\x1b[2;3H\x1b[31m\x1b7\x1b[5;5H\x1b[m\x1b8");
    assert_eq!(at(&t), (1, 2));
    assert_eq!(t.screen().pen().fg, Color::Indexed(1));
    // The CSI forms do the same.
    assert_eq!(at(&term(10, 5, "\x1b[2;3H\x1b[s\x1b[5;5H\x1b[u")), (1, 2));
    // Restoring with nothing saved goes home.
    assert_eq!(at(&term(10, 5, "\x1b[2;3H\x1b8")), (0, 0));
}

#[test]
fn alternate_screen_1049_preserves_the_primary() {
    // Switching screens does not move the cursor, so programs home it.
    let t = term(5, 2, "main\x1b[?1049h\x1b[Halt");
    assert!(t.screen().is_alternate());
    assert_eq!(lines(&t), ["alt", ""]);
    assert_eq!(at(&term(5, 2, "main\x1b[?1049h")), (0, 4));

    let t = term(5, 2, "main\x1b[?1049h\x1b[Halt\x1b[?1049l");
    assert!(!t.screen().is_alternate());
    assert_eq!(lines(&t), ["main", ""]);
    assert_eq!(at(&t), (0, 4));

    // Entering again finds the alternate screen cleared.
    let t = term(5, 2, "\x1b[?1049hold\x1b[?1049l\x1b[?1049h");
    assert_eq!(lines(&t), ["", ""]);
}

#[test]
fn alternate_screen_does_not_feed_scrollback() {
    let t = term(3, 2, "\x1b[?1049h1\r\n2\r\n3\r\n4");
    assert_eq!(t.screen().scrollback().len(), 0);
}

#[test]
fn alternate_screen_47_keeps_its_contents_and_1047_clears_on_exit() {
    let t = term(5, 2, "main\x1b[?47h\x1b[Halt\x1b[?47l");
    assert_eq!(lines(&t), ["main", ""]);
    let t = term(5, 2, "main\x1b[?47h\x1b[Halt\x1b[?47l\x1b[?47h");
    assert_eq!(lines(&t), ["alt", ""]);
    let t = term(5, 2, "\x1b[?1047hx\x1b[?1047l\x1b[?1047h");
    assert_eq!(lines(&t), ["", ""]);
}

#[test]
fn full_reset() {
    let t = term(
        5,
        3,
        "abc\r\n\r\n\r\n\x1b[31m\x1b[2;3r\x1b[?6h\x1b[?7l\x1b(0\x1b]2;t\x07\x1bc",
    );
    assert_eq!(lines(&t), ["", "", ""]);
    assert_eq!(at(&t), (0, 0));
    assert_eq!(t.screen().pen(), Style::default());
    assert_eq!(t.screen().scroll_region(), (0, 2));
    assert!(t.screen().modes().autowrap);
    assert!(!t.screen().modes().origin);
    assert_eq!(t.screen().title(), "");
    assert_eq!(t.screen().scrollback().len(), 0);
    assert_eq!(lines(&term(5, 1, "\x1b(0\x1bcq")), ["q"]);
}

// --- Modes, title, limits -------------------------------------------------

#[test]
fn modes_are_tracked() {
    let t = term(
        5,
        1,
        "\x1b[?1;5;12;1004;2004;2026;1000;1002;1003;1006;1007;9h\x1b[?25l\x1b=",
    );
    let modes = t.screen().modes();
    assert!(modes.application_cursor_keys && modes.reverse_video && modes.cursor_blink);
    assert!(modes.focus_events && modes.bracketed_paste && modes.synchronized_output);
    assert!(modes.mouse_normal && modes.mouse_button_event && modes.mouse_any_event);
    assert!(modes.mouse_sgr && modes.alternate_scroll && modes.mouse_x10);
    assert!(!modes.cursor_visible && modes.application_keypad);

    let t = term(5, 1, "\x1b[?2004h\x1b[?2004l\x1b=\x1b>");
    assert!(!t.screen().modes().bracketed_paste);
    assert!(!t.screen().modes().application_keypad);
}

#[test]
fn title_is_set_cleaned_and_capped() {
    assert_eq!(term(5, 1, "\x1b]0;hello\x07").screen().title(), "hello");
    assert_eq!(term(5, 1, "\x1b]2;a;b\x1b\\").screen().title(), "a;b");
    assert_eq!(term(5, 1, "\x1b]2;caf\u{e9}\x07").screen().title(), "café");
    assert_eq!(term(5, 1, "\x1b]1;icon\x07").screen().title(), "");
    let long = format!("\x1b]2;{}\x07", "é".repeat(5000));
    let t = term(5, 1, &long);
    assert_eq!(t.screen().title().len(), 4096);
    assert!(t.screen().title().chars().all(|c| c == 'é'));
}

#[test]
fn scrollback_is_bounded() {
    let mut t = Terminal::new(3, 2);
    t.screen_mut().set_scrollback_limit(3);
    for n in 0..10 {
        t.advance(format!("{n}\r\n").as_bytes());
    }
    let kept: Vec<String> = t.screen().scrollback().map(|row| row.text()).collect();
    assert_eq!(kept, ["6", "7", "8"]);
    t.screen_mut().set_scrollback_limit(1);
    assert_eq!(t.screen().scrollback().len(), 1);
    t.screen_mut().set_scrollback_limit(0);
    t.advance(b"x\r\ny\r\n");
    assert_eq!(t.screen().scrollback().len(), 0);
    t.screen().check_invariants().unwrap();
}

#[test]
fn huge_counts_are_harmless() {
    let t = term(
        4,
        3,
        "ab\x1b[65535@\x1b[65535P\x1b[65535X\x1b[65535L\x1b[65535M\x1b[65535S\x1b[65535T\
         \x1b[65535A\x1b[65535B\x1b[65535C\x1b[65535D\x1b[65535;65535H\x1b[65535I\x1b[65535Z\
         x\x1b[65535b",
    );
    assert_eq!(t.screen().rows(), 3);
    assert_eq!(t.screen().cols(), 4);
}

#[test]
fn dimensions_are_clamped() {
    let t = Terminal::new(0, 0);
    assert_eq!((t.screen().cols(), t.screen().rows()), (1, 1));
    t.screen().check_invariants().unwrap();
}
