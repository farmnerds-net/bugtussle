//! Reverse wrap: backspace and cursor-left going from the start of one
//! line to the end of the line above. xterm has two modes for it since
//! patch 383. `?45` goes back only over a line that autowrap continued,
//! which is what editing a long wrapped command line needs. `?1045` goes
//! back over any line, and from the top of the scrolling region to its
//! bottom. Both need autowrap. Checked against `CursorBack` in xterm
//! patch 414 (`cursor.c`).

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;

const COLS: usize = 10;
const LAST: usize = COLS - 1;

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(COLS, 6);
    term.advance(input.as_bytes());
    term
}

/// Where the cursor is after `input`: (row, column), counted from 0.
fn at(input: &str) -> (usize, usize) {
    let term = term(input);
    let cursor = term.screen().cursor();
    (cursor.row, cursor.col)
}

const LINE: &str = "\x1b[?45h";
const ANY: &str = "\x1b[?1045h";

// --- Off -----------------------------------------------------------------------

#[test]
fn without_reverse_wrap_backspace_stops_at_the_first_column() {
    assert_eq!(at("\x1b[3;1H\x08"), (2, 0));
    assert_eq!(at("\x1b[3;1H\x1b[5D"), (2, 0));
    // Even on a line that wrapped.
    assert_eq!(at("abcdefghijkl\x08\x08\x08"), (1, 0));
}

#[test]
fn both_modes_need_autowrap() {
    // esctest2: BS_ReverseWrapRequiresDECAWM, DECSET_ReverseWraparound_RequiresDECAWM
    assert_eq!(at(&format!("{ANY}\x1b[?7l\x1b[3;1H\x08")), (2, 0));
    assert_eq!(at(&format!("{LINE}abcdefghijkl\x1b[?7l\x1b[3D")), (1, 0));
}

#[test]
fn resetting_the_mode_turns_it_off() {
    // esctest2: DECSET_ResetReverseWraparoundDisablesIt
    assert_eq!(at(&format!("{ANY}\x1b[?1045l\x1b[3;1H\x08")), (2, 0));
    assert_eq!(at(&format!("{LINE}\x1b[?45labcdefghijkl\x1b[3D")), (1, 0));
}

// --- ?1045: over any line ----------------------------------------------------------

#[test]
fn extended_reverse_wrap_goes_to_the_end_of_the_line_above() {
    // esctest2: BS_WrapsInWraparoundMode, DECSET_ReverseWraparound_BS
    assert_eq!(at(&format!("{ANY}\x1b[3;1H\x08")), (1, LAST));
    assert_eq!(at(&format!("{ANY}\x1b[3;1H\x1b[D")), (1, LAST));
}

#[test]
fn extended_reverse_wrap_counts_the_turn_as_one_step() {
    // esctest2: DECSET_ReverseWraparound_Multi. "abcd" from the last but
    // one column puts "cd" on the next line; four steps back is where
    // "a" went.
    assert_eq!(at(&format!("\x1b[1;9Habcd{ANY}\x1b[4D")), (0, LAST - 1));
    // Three steps from column 3: 2, 1, 0; the fourth turns.
    assert_eq!(at(&format!("{ANY}\x1b[3;4H\x1b[3D")), (2, 0));
    assert_eq!(at(&format!("{ANY}\x1b[3;4H\x1b[4D")), (1, LAST));
    // A whole line more is the same column one line further up.
    assert_eq!(at(&format!("{ANY}\x1b[3;4H\x1b[14D")), (0, LAST));
}

#[test]
fn extended_reverse_wrap_goes_from_the_top_of_the_screen_to_the_bottom() {
    assert_eq!(at(&format!("{ANY}\x1b[H\x08")), (5, LAST));
}

#[test]
fn extended_reverse_wrap_stays_inside_the_scrolling_region() {
    // esctest2: BS_ReverseWrapGoesToBottom
    assert_eq!(at(&format!("{ANY}\x1b[2;5r\x1b[2;1H\x08")), (4, LAST));
    // From the line below the top: one step to the top line, nine along
    // it, and the eleventh turns to the bottom of the region.
    assert_eq!(at(&format!("{ANY}\x1b[2;5r\x1b[3;1H\x1b[10D")), (1, 0));
    assert_eq!(at(&format!("{ANY}\x1b[2;5r\x1b[3;1H\x1b[11D")), (4, LAST));
}

#[test]
fn extended_reverse_wrap_above_the_scrolling_region_stops_at_the_top_of_the_screen() {
    // xterm computes a line above the screen here. There is nothing above
    // to go to, so the cursor stays at the first column.
    assert_eq!(at(&format!("{ANY}\x1b[3;5r\x1b[1;3H\x1b[9D")), (0, 0));
    // One line down it has a line above it, outside the region or not.
    assert_eq!(at(&format!("{ANY}\x1b[3;5r\x1b[2;1H\x08")), (0, LAST));
}

#[test]
fn extended_reverse_wrap_turns_at_the_left_margin_to_the_right_margin() {
    // esctest2: BS_ReverseWrapWithLeftRight
    let margins = "\x1b[?69h\x1b[3;6s";
    assert_eq!(at(&format!("{ANY}{margins}\x1b[3;3H\x08")), (1, 5));
    // And carries on leftwards from there.
    assert_eq!(at(&format!("{ANY}{margins}\x1b[3;3H\x1b[3D")), (1, 3));
}

#[test]
fn from_left_of_the_left_margin_it_turns_at_the_edge_of_the_screen() {
    // esctest2: BS_ReversewrapFromLeftEdgeToRightMargin
    let margins = "\x1b[?69h\x1b[3;6s";
    assert_eq!(at(&format!("{ANY}{margins}\x1b[3;2H\x08")), (2, 0));
    assert_eq!(at(&format!("{ANY}{margins}\x1b[3;1H\x08")), (1, 5));
    // Having started left of the margin, it does not stop at the margin
    // on the line above either: 5, 4, 3, 2, 1, 0.
    assert_eq!(at(&format!("{ANY}{margins}\x1b[3;1H\x1b[6D")), (1, 0));
}

#[test]
fn inside_the_margins_the_left_margin_is_still_where_a_line_starts() {
    let margins = "\x1b[?69h\x1b[3;6s";
    // Two steps reach the margin and the third turns: none runs on to
    // the columns left of the margin.
    assert_eq!(at(&format!("{ANY}{margins}\x1b[3;5H\x1b[3D")), (1, 5));
    // With nothing to turn onto, the margin is where it stops.
    assert_eq!(at(&format!("{LINE}{margins}\x1b[3;5H\x1b[9D")), (2, 2));
}

// --- The pending wrap ---------------------------------------------------------------

#[test]
fn after_filling_the_last_column_one_step_back_stays_on_it() {
    // esctest2: DECSET_ReverseWraparoundLastCol_BS,
    // BS_ReverseWrapStartingInDoWrapPosition. The cursor is logically past
    // the last column; one step back is the last column.
    for mode in [LINE, ANY] {
        let mut term = term(&format!("{mode}\x1b[1;9Hab\x08"));
        assert_eq!(term.screen().cursor().col, LAST, "{mode:?}");
        term.advance(b"X");
        assert_eq!(term.screen().lines()[0], "        aX", "{mode:?}");
        assert_eq!(term.screen().lines()[1], "", "{mode:?}");
    }
}

#[test]
fn without_reverse_wrap_one_step_back_from_a_filled_line_is_the_column_before() {
    // esctest2: BS_CursorStartsInDoWrapPosition
    let mut term = term("\x1b[1;9Hab\x08");
    term.advance(b"X");
    assert_eq!(term.screen().lines()[0], "        Xb");
}

#[test]
fn the_pending_wrap_takes_one_step_of_a_longer_move() {
    for mode in [LINE, ANY] {
        assert_eq!(
            at(&format!("{mode}\x1b[1;9Hab\x1b[3D")),
            (0, LAST - 2),
            "{mode:?}"
        );
    }
}

// --- ?45: only over a wrapped line --------------------------------------------------

#[test]
fn reverse_wrap_does_not_go_back_over_a_line_break() {
    // esctest2: BS_InitialReverseWraparound
    assert_eq!(at(&format!("{LINE}\x1b[H\x1bE\x08")), (1, 0));
    assert_eq!(at(&format!("{LINE}abc\r\n\x1b[5D")), (1, 0));
}

#[test]
fn reverse_wrap_goes_back_over_a_line_autowrap_continued() {
    // 12 characters: 10 on the first line, 2 on the second.
    assert_eq!(at(&format!("{LINE}abcdefghijkl\x08\x08")), (1, 0));
    assert_eq!(at(&format!("{LINE}abcdefghijkl\x08\x08\x08")), (0, LAST));
    assert_eq!(at(&format!("{LINE}abcdefghijkl\x1b[5D")), (0, LAST - 2));
}

#[test]
fn reverse_wrap_stops_at_the_start_of_the_wrapped_text() {
    // esctest2: BS_AfterOneWrappedInline, CUB_AfterOneWrappedInline. Two
    // paragraphs of 24, each wrapped over three lines; going back from
    // the end of the second stops where the second began.
    let fill = "*".repeat(24);
    let both = format!("{LINE}\x1b[1;1H{fill}\r\n{fill}");
    assert_eq!(at(&both), (5, 4));
    assert_eq!(at(&format!("{both}\x1b[999D")), (3, 0));
    assert_eq!(at(&format!("{both}{}", "\x08".repeat(99))), (3, 0));
}

#[test]
fn reverse_wrap_at_the_top_of_the_screen_has_nowhere_to_go() {
    assert_eq!(at(&format!("{LINE}\x1b[H\x08")), (0, 0));
    assert_eq!(at(&format!("{LINE}abcdefghijkl\x1b[99D")), (0, 0));
}

#[test]
fn reverse_wrap_ignores_the_scrolling_region() {
    // The text wrapped from line 2 to line 3 before the region was set;
    // going back over it is not stopped by the region's top at line 3.
    assert_eq!(
        at(&format!(
            "{LINE}\x1b[2;1Habcdefghijkl\x1b[3;5r\x1b[3;1H\x08"
        )),
        (1, LAST)
    );
}

#[test]
fn a_failed_reverse_wrap_below_the_scrolling_region_stays_on_its_line() {
    // xterm moves up a line here without wrapping (its test for undoing
    // the step up looks at the bottom margin). Staying put is the sane
    // reading: reverse wrap either happens or does not.
    assert_eq!(at(&format!("{LINE}\x1b[1;3r\x1b[4;3H\x1b[9D")), (3, 0));
}

#[test]
fn reverse_wrap_goes_back_over_a_line_that_turned_at_the_right_margin() {
    // xterm marks every line autowrap continued, at a margin or the edge.
    let margins = "\x1b[?69h\x1b[3;6s";
    let text = format!("{LINE}{margins}\x1b[2;3Habcdef");
    assert_eq!(at(&text), (2, 4));
    assert_eq!(at(&format!("{text}\x08\x08")), (2, 2));
    assert_eq!(at(&format!("{text}\x08\x08\x08")), (1, 5));
    // The line below was not continued, so nothing goes back onto it.
    assert_eq!(at(&format!("{text}\x1b[4;3H\x08")), (3, 2));
}

#[test]
fn erasing_a_line_that_turned_at_a_margin_forgets_that_too() {
    let margins = "\x1b[?69h\x1b[3;6s";
    let text = format!("{LINE}{margins}\x1b[2;3Habcdef");
    assert_eq!(at(&format!("{text}\x1b[2;1H\x1b[2K\x1b[3;3H\x08")), (2, 2));
    assert_eq!(at(&format!("{text}\x1b[3;3H\x08")), (1, 5));
}

#[test]
fn a_line_that_turned_at_a_margin_is_still_not_joined_by_reflow() {
    // The mark reverse wrap reads is not the one reflow and copying read.
    let margins = "\x1b[?69h\x1b[3;6s";
    let term = term(&format!("{margins}\x1b[2;3Habcdef"));
    assert!(!term.screen().row(1).expect("row 1").is_wrapped());
}

#[test]
fn erasing_a_line_forgets_that_it_was_continued() {
    let text = format!("{LINE}abcdefghijkl");
    // Erase the first line, then try to go back onto it.
    assert_eq!(at(&format!("{text}\x1b[1;1H\x1b[2K\x1b[2;1H\x08")), (1, 0));
    // Without the erase the same move goes back.
    assert_eq!(at(&format!("{text}\x1b[2;1H\x08")), (0, LAST));
}

// --- Both ------------------------------------------------------------------------

#[test]
fn with_both_modes_set_the_extended_one_decides() {
    assert_eq!(at(&format!("{LINE}{ANY}\x1b[3;1H\x08")), (1, LAST));
    assert_eq!(at(&format!("{LINE}{ANY}\x1b[H\x08")), (5, LAST));
}

// --- Reports and resets ------------------------------------------------------------

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

#[test]
fn both_modes_are_reported() {
    let mut term = term("");
    assert_eq!(
        replies(&mut term, "\x1b[?45$p\x1b[?1045$p"),
        "\x1b[?45;2$y\x1b[?1045;2$y"
    );
    assert_eq!(
        replies(&mut term, "\x1b[?45h\x1b[?45$p\x1b[?1045$p"),
        "\x1b[?45;1$y\x1b[?1045;2$y"
    );
    assert_eq!(
        replies(&mut term, "\x1b[?1045h\x1b[?45l\x1b[?45$p\x1b[?1045$p"),
        "\x1b[?45;2$y\x1b[?1045;1$y"
    );
}

#[test]
fn a_soft_reset_turns_both_off() {
    // esctest2: DECSTR_ReverseWraparound
    let term = term(&format!("{LINE}{ANY}\x1b[!p"));
    assert!(!term.screen().modes().reverse_wrap);
    assert!(!term.screen().modes().reverse_wrap_extended);
    assert_eq!(at(&format!("{ANY}\x1b[!p\x1b[3;1H\x08")), (2, 0));
}

#[test]
fn a_full_reset_turns_both_off() {
    let term = term(&format!("{LINE}{ANY}\x1bc"));
    assert!(!term.screen().modes().reverse_wrap);
    assert!(!term.screen().modes().reverse_wrap_extended);
}

#[test]
fn saving_and_restoring_the_cursor_leaves_the_modes_alone() {
    // esctest2: SaveRestoreCursor_ReverseWrapNotAffected
    assert_eq!(
        at(&format!("{ANY}\x1b7\x1b[?1045l\x1b8\x1b[3;1H\x08")),
        (2, 0)
    );
    assert_eq!(at(&format!("\x1b7{ANY}\x1b8\x1b[3;1H\x08")), (1, LAST));
}
