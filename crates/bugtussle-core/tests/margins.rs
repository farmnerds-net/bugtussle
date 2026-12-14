//! Tests for the left and right margins: DECLRMM (`?69`) and DECSLRM
//! (`CSI Pl ; Pr s`). The behaviour is xterm's. Where a test restates a case
//! from the esctest2 conformance suite, it names it.

// Helper functions in an integration test are test code, but clippy's
// allow-expect-in-tests setting only covers `#[test]` functions themselves.
#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use proptest::prelude::*;

fn term(cols: usize, rows: usize, input: &str) -> Terminal {
    let mut term = Terminal::new(cols, rows);
    term.advance(input.as_bytes());
    term
}

fn lines(term: &Terminal) -> Vec<String> {
    term.screen()
        .lines()
        .iter()
        .map(|line| line.trim_end().to_owned())
        .collect()
}

/// The cursor as (column, row), both counted from 1 as sequences count.
fn cursor(term: &Terminal) -> (usize, usize) {
    let cursor = term.screen().cursor();
    (cursor.col + 1, cursor.row + 1)
}

/// A 6 by 6 screen whose top-left 5 by 5 holds the alphabet, a row at a
/// time, with the mode on. esctest2's `prepareForRegion`.
const LETTERS: &str = "abcde\r\nfghij\r\nklmno\r\npqrst\r\nuvwxy\x1b[?69h";

fn letters(then: &str) -> Vec<String> {
    let mut all = lines(&term(6, 6, &format!("{LETTERS}{then}")));
    all.truncate(5);
    all
}

// --- Setting margins -------------------------------------------------------------

#[test]
fn text_turns_at_the_right_margin_and_continues_at_the_left() {
    // esctest2 DECSET_DECLRMM. Setting the margins homes the cursor, which
    // is left of the left margin; the text runs into the margins and then
    // stays between them.
    let mut t = term(8, 4, "\x1b[?69h\x1b[2;4sabcdefgh");
    assert_eq!(lines(&t), ["abcd", " efg", " h", ""]);
    // With the mode off the margins are gone.
    t.advance(b"\x1b[?69l\x1b[1;1HABCDEFGH");
    assert_eq!(lines(&t)[0], "ABCDEFGH");
    assert_eq!(t.screen().margins(), (0, 7));
}

#[test]
fn without_the_mode_the_same_sequence_saves_the_cursor() {
    let t = term(8, 2, "ab\x1b[sxy\x1b[uZ");
    assert_eq!(lines(&t)[0], "abZy");
    let t = term(8, 2, "\x1b[2;4s");
    assert_eq!(t.screen().margins(), (0, 7));
    // With the mode on it is DECSLRM with both margins defaulted, which
    // moves the cursor home: `xy` lands on top of `ab`. Nothing was saved,
    // so the restore goes home as well.
    let t = term(8, 2, "\x1b[?69hab\x1b[sxy\x1b[uZ");
    assert_eq!(lines(&t)[0], "Zy");
}

#[test]
fn margins_take_defaults_and_refuse_nonsense() {
    let margins = |sequence: &str| {
        term(10, 3, &format!("\x1b[?69h{sequence}"))
            .screen()
            .margins()
    };
    assert_eq!(margins("\x1b[3;7s"), (2, 6));
    assert_eq!(margins("\x1b[4s"), (3, 9));
    assert_eq!(margins("\x1b[;5s"), (0, 4));
    assert_eq!(margins("\x1b[s"), (0, 9));
    assert_eq!(margins("\x1b[0;0s"), (0, 9));
    // A right margin past the edge is the edge.
    assert_eq!(margins("\x1b[3;99s"), (2, 9));
    // Margins need two columns, left before right, both on the screen.
    assert_eq!(margins("\x1b[5;5s"), (0, 9));
    assert_eq!(margins("\x1b[6;3s"), (0, 9));
    assert_eq!(margins("\x1b[10;10s"), (0, 9));
    assert_eq!(margins("\x1b[11;12s"), (0, 9));
    // A refused request leaves earlier margins alone.
    assert_eq!(margins("\x1b[3;7s\x1b[6;3s"), (2, 6));
}

#[test]
fn setting_margins_moves_the_cursor_home() {
    assert_eq!(cursor(&term(10, 5, "\x1b[?69h\x1b[3;4Hx\x1b[3;7s")), (1, 1));
    // In origin mode, home is the corner of the margins.
    assert_eq!(
        cursor(&term(10, 5, "\x1b[?69h\x1b[2;4r\x1b[?6h\x1b[3;7s")),
        (3, 2)
    );
    // A refused request does not move it.
    assert_eq!(cursor(&term(10, 5, "\x1b[?69h\x1b[3;4H\x1b[7;3s")), (4, 3));
}

#[test]
fn margins_are_reported() {
    let mut t = term(
        10,
        3,
        "\x1b[?69$p\x1b[?69h\x1b[?69$p\x1b[3;7s\x1bP$qs\x1b\\",
    );
    assert_eq!(
        String::from_utf8(t.take_replies()).expect("ASCII"),
        "\x1b[?69;2$y\x1b[?69;1$y\x1bP1$r3;7s\x1b\\"
    );
}

#[test]
fn margins_do_not_outlive_what_they_were_set_for() {
    // The screen-alignment test, a full reset and a resize all clear them.
    let t = term(10, 3, "\x1b[?69h\x1b[3;7s\x1b#8");
    assert_eq!(t.screen().margins(), (0, 9));
    let t = term(10, 3, "\x1b[?69h\x1b[3;7s\x1bc");
    assert_eq!(t.screen().margins(), (0, 9));
    assert!(!t.screen().modes().left_right_margins);
    let mut t = term(10, 3, "\x1b[?69h\x1b[3;7s");
    t.resize(6, 3);
    assert_eq!(t.screen().margins(), (0, 5));
    assert_eq!(t.screen().check_invariants(), Ok(()));
}

#[test]
fn a_wrap_pending_at_a_margin_is_dropped_when_the_margin_goes() {
    // `abc` fills the margins and leaves a wrap pending at the right one.
    // Turning the mode off removes the margin, so the next character
    // replaces the `c` instead of starting a new line.
    let t = term(8, 3, "\x1b[?69h\x1b[2;4s\x1b[1;2Habc\x1b[?69lZ");
    assert_eq!(lines(&t), [" abZ", "", ""]);
    assert_eq!(t.screen().check_invariants(), Ok(()));
    // The same when the cursor was saved with the wrap pending and is
    // restored after the margin has gone.
    let t = term(8, 3, "\x1b[?69h\x1b[2;4s\x1b[1;2Habc\x1b7\x1b[?69l\x1b8Z");
    assert_eq!(lines(&t), [" abZ", "", ""]);
    assert_eq!(t.screen().check_invariants(), Ok(()));
    // With the margin still there, the wrap happens.
    let t = term(8, 3, "\x1b[?69h\x1b[2;4s\x1b[1;2Habc\x1b7\x1b8Z");
    assert_eq!(lines(&t), [" abc", " Z", ""]);
}

// --- Moving the cursor -------------------------------------------------------------

#[test]
fn carriage_return_goes_to_the_left_margin_from_inside() {
    // esctest2 CR_MovesToLeftMarginWhenRightOfLeftMargin, CR_StaysPutWhenAtLeftMargin.
    assert_eq!(
        cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[1;7H\r")),
        (5, 1)
    );
    assert_eq!(
        cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[1;5H\r")),
        (5, 1)
    );
    // From on the right margin too.
    assert_eq!(
        cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[1;10H\r")),
        (5, 1)
    );
}

#[test]
fn carriage_return_goes_to_the_screen_edge_from_right_of_the_right_margin() {
    // xterm's `CarriageReturn` with its default `marginOptions` (7): past
    // the right margin the cursor is outside the margins as much as it is
    // left of the left one, and returns to the first column. esctest2
    // SM_LNM_LR. This used to expect the left margin.
    assert_eq!(
        cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[1;15H\r")),
        (1, 1)
    );
    assert_eq!(
        cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[1;11H\r")),
        (1, 1)
    );
    // Whatever the top and bottom margins are, and wherever the row is.
    assert_eq!(
        cursor(&term(20, 6, "\x1b[?69h\x1b[5;10s\x1b[2;3r\x1b[5;15H\r")),
        (1, 5)
    );
    assert_eq!(
        cursor(&term(20, 6, "\x1b[?69h\x1b[5;10s\x1b[2;3r\x1b[5;7H\r")),
        (5, 5)
    );
}

#[test]
fn carriage_return_goes_to_the_screen_edge_from_left_of_the_margin() {
    // esctest2 CR_MovesToLeftOfScreenWhenLeftOfLeftMargin.
    assert_eq!(
        cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[1;4H\r")),
        (1, 1)
    );
    // esctest2 CR_MovesToLeftMarginWhenLeftOfLeftMarginInOriginMode: origin
    // mode cannot address a column left of the margin at all, so the
    // cursor is already at the margin and stays there.
    let t = term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[?6h\x1b[1;4H\rx");
    assert_eq!(lines(&t)[0], "    x");
    // HPA cannot either, since it is addressed as CHA is.
    assert_eq!(
        cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[?6h\x1b[2`\r")),
        (5, 1)
    );
    assert_eq!(cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[2`\r")), (1, 1));
    // A restored cursor can be left of the margin with origin mode on: it
    // was saved in origin mode before the margins were set. That is the
    // case the esctest2 test is named for: carriage return goes to the
    // margin, not the screen edge.
    let saved_at_2 = "\x1b[?6h\x1b[1;2H\x1b7\x1b[?6l\x1b[?69h\x1b[5;10s\x1b8";
    assert_eq!(cursor(&term(20, 3, saved_at_2)), (2, 1));
    assert_eq!(cursor(&term(20, 3, &format!("{saved_at_2}\r"))), (5, 1));
}

#[test]
fn a_cursor_restored_in_origin_mode_stays_inside_the_right_and_bottom_margins() {
    // xterm's `CursorRestoreFlags`: with origin mode restored, the saved
    // position goes through the same addressing as CUP, which stops at
    // the right and bottom margins. The margins here were set after the
    // cursor was saved.
    let saved = "\x1b[?6h\x1b[6;15H\x1b7\x1b[?6l";
    assert_eq!(
        cursor(&term(20, 8, &format!("{saved}\x1b[?69h\x1b[5;10s\x1b8"))),
        (10, 6)
    );
    assert_eq!(
        cursor(&term(20, 8, &format!("{saved}\x1b[2;4r\x1b8"))),
        (15, 4)
    );
    assert_eq!(
        cursor(&term(
            20,
            8,
            &format!("{saved}\x1b[?69h\x1b[5;10s\x1b[2;4r\x1b8")
        )),
        (10, 4)
    );
    // Origin mode is back on with it.
    assert_eq!(
        cursor(&term(
            20,
            8,
            &format!("{saved}\x1b[?69h\x1b[5;10s\x1b[2;4r\x1b8\x1b[H")
        )),
        (5, 2)
    );
    // Saved out of origin mode, the cursor goes back exactly where it was.
    assert_eq!(
        cursor(&term(
            20,
            8,
            "\x1b[6;15H\x1b7\x1b[?69h\x1b[5;10s\x1b[2;4r\x1b8"
        )),
        (15, 6)
    );
}

#[test]
fn backspace_stops_at_the_left_margin() {
    // esctest2 BS_StopsAtLeftMargin, BS_MovesLeftWhenLeftOfLeftMargin.
    assert_eq!(
        cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[1;5H\x08")),
        (5, 1)
    );
    assert_eq!(
        cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[1;4H\x08")),
        (3, 1)
    );
    assert_eq!(
        cursor(&term(20, 3, "\x1b[?69h\x1b[5;10s\x1b[1;1H\x08")),
        (1, 1)
    );
}

#[test]
fn cursor_right_stops_at_the_right_margin_unless_already_past_it() {
    // esctest2 CUF_StopsAtRightMarginInScrollRegion,
    // CUF_StopsAtRightEdgeWhenBegunRightOfScrollRegion.
    assert_eq!(
        cursor(&term(20, 4, "\x1b[?69h\x1b[5;10s\x1b[3;7H\x1b[99C")),
        (10, 3)
    );
    assert_eq!(
        cursor(&term(20, 4, "\x1b[?69h\x1b[5;10s\x1b[3;12H\x1b[99C")),
        (20, 3)
    );
    // From left of the margins the right margin still stops it.
    assert_eq!(
        cursor(&term(20, 4, "\x1b[?69h\x1b[5;10s\x1b[3;2H\x1b[99C")),
        (10, 3)
    );
}

#[test]
fn cursor_left_stops_at_the_left_margin_unless_already_past_it() {
    // esctest2 CUB_StopsAtLeftMarginInScrollRegion,
    // CUB_StopsAtLeftEdgeWhenBegunLeftOfScrollRegion.
    assert_eq!(
        cursor(&term(20, 4, "\x1b[?69h\x1b[5;10s\x1b[3;7H\x1b[99D")),
        (5, 3)
    );
    assert_eq!(
        cursor(&term(20, 4, "\x1b[?69h\x1b[5;10s\x1b[3;4H\x1b[99D")),
        (1, 3)
    );
    assert_eq!(
        cursor(&term(20, 4, "\x1b[?69h\x1b[5;10s\x1b[3;15H\x1b[99D")),
        (5, 3)
    );
}

#[test]
fn absolute_columns_count_from_the_left_margin_only_in_origin_mode() {
    let setup = "\x1b[?69h\x1b[6;11r\x1b[5;10s";
    // esctest2 CHA_IgnoresScrollRegion.
    assert_eq!(
        cursor(&term(20, 12, &format!("{setup}\x1b[3;5H\x1b[1G"))),
        (1, 3)
    );
    // esctest2 CUP_RespectsOriginMode, CHA_RespectsOriginMode.
    assert_eq!(
        cursor(&term(20, 12, &format!("{setup}\x1b[?6h\x1b[1;1H"))),
        (5, 6)
    );
    assert_eq!(
        cursor(&term(20, 12, &format!("{setup}\x1b[?6h\x1b[2;2H\x1b[1G"))),
        (5, 7)
    );
    // And stop at the right margin.
    assert_eq!(
        cursor(&term(20, 12, &format!("{setup}\x1b[?6h\x1b[1;99H"))),
        (10, 6)
    );
    assert_eq!(
        cursor(&term(20, 12, &format!("{setup}\x1b[?6h\x1b[99G"))),
        (10, 6)
    );
    // HPA is addressed the same way (xterm's CursorSet). This used to
    // expect the screen's column 2: esctest2 HPA_IgnoresOriginMode reads
    // the column back with CPR, which counts from the left margin in
    // origin mode, and so does HPA.
    assert_eq!(
        cursor(&term(20, 12, &format!("{setup}\x1b[?6h\x1b[2`"))),
        (6, 6)
    );
    // VPA changes the row and nothing else.
    assert_eq!(
        cursor(&term(20, 12, &format!("{setup}\x1b[?6h\x1b[1;3H\x1b[2d"))),
        (7, 7)
    );
}

#[test]
fn tabs_stop_at_the_right_margin_and_back_tabs_ignore_the_margins() {
    // esctest2 CHT_IgnoresScrollingRegion: despite the name, it checks that
    // forward tabs stop at the right margin.
    let mut t = term(80, 10, "\x1b[?69h\x1b[5;30s\x1b[9;7H\x1b[2I");
    assert_eq!(cursor(&t), (17, 9));
    t.advance(b"\x1b[2I");
    assert_eq!(cursor(&t), (30, 9));
    // esctest2 CBT_IgnoresRegion.
    assert_eq!(
        cursor(&term(80, 10, "\x1b[?69h\x1b[5;30s\x1b[9;7H\x1b[2Z")),
        (1, 9)
    );
    // esctest2 DECSET_DECAWM_NoLineWrapOnTabWithLeftRightMargin: a tab at
    // the right margin stays there, on the same line.
    let t = term(80, 10, "\x1b[?69h\x1b[10;20s\t\t\t\t\t");
    assert_eq!(cursor(&t), (20, 1));
}

// --- Printing ------------------------------------------------------------------------

#[test]
fn autowrap_scrolls_only_the_columns_between_the_margins() {
    // esctest2 DECSET_DECAWM_OnRespectsLeftRightMargin.
    let t = term(12, 10, "\x1b[?69h\x1b[5;9s\x1b[5;9r\x1b[9;8H\x1b[?7habcdef");
    let all = lines(&t);
    assert_eq!(all[7], "       ab");
    assert_eq!(all[8], "    cdef");
}

#[test]
fn without_autowrap_text_piles_up_at_the_right_margin() {
    // esctest2 DECSET_DECAWM_OffRespectsLeftRightMargin.
    let t = term(12, 10, "\x1b[?69h\x1b[5;9s\x1b[5;9r\x1b[9;8H\x1b[?7labcdef");
    let all = lines(&t);
    assert_eq!(all[7], "");
    assert_eq!(all[8], "       af");
    assert_eq!(cursor(&t), (9, 9));
}

#[test]
fn text_begun_right_of_the_margins_turns_at_the_screen_edge() {
    // It wraps at the edge, then carriage return takes it to the left
    // margin, where it stays between the margins from then on.
    let t = term(8, 4, "\x1b[?69h\x1b[2;4s\x1b[1;7Habcdef");
    assert_eq!(lines(&t), ["      ab", " cde", " f", ""]);
}

#[test]
fn repeat_respects_the_margins() {
    // esctest2 REP_RespectsLeftRightMargins.
    let t = term(6, 3, "\x1b[?69h\x1b[2;4s\x1b[1;2Ha\x1b[3b");
    assert_eq!(lines(&t), [" aaa", " a", ""]);
}

#[test]
fn a_wide_character_that_does_not_fit_before_the_margin_goes_to_the_next_line() {
    let t = term(8, 3, "\x1b[?69h\x1b[2;4s\x1b[1;2Hab\u{65E5}");
    assert_eq!(lines(&t), [" ab", " \u{65E5}", ""]);
    assert_eq!(t.screen().check_invariants(), Ok(()));
    // Without autowrap it is dropped, as at the edge of the screen.
    let t = term(8, 3, "\x1b[?69h\x1b[2;4s\x1b[?7l\x1b[1;2Hab\u{65E5}");
    assert_eq!(lines(&t), [" ab", "", ""]);
}

#[test]
fn a_line_that_turned_at_a_margin_is_not_marked_as_continuing() {
    // Reflow and copying join lines that ran to the edge of the screen.
    // Text laid out in a column between margins must not be joined.
    let t = term(8, 4, "\x1b[?69h\x1b[2;4s\x1b[1;2Habcdef");
    assert!(!t.screen().row(0).expect("row").is_wrapped());
    let t = term(8, 4, "\x1b[?69habcdefghij");
    assert!(t.screen().row(0).expect("row").is_wrapped());
}

#[test]
fn insert_mode_pushes_text_only_as_far_as_the_right_margin() {
    let t = term(8, 2, "abcdefgh\x1b[?69h\x1b[2;5s\x1b[1;3H\x1b[4hXY");
    assert_eq!(lines(&t)[0], "abXYcfgh");
}

// --- Line feeds and scrolling ---------------------------------------------------------

#[test]
fn a_line_feed_outside_the_margins_neither_scrolls_nor_leaves_the_region() {
    // esctest2 LF_MovesDoesNotScrollOutsideLeftRight.
    let setup = "\x1b[2;5r\x1b[?69h\x1b[2;5s\x1b[5;3Hx";
    // Right of the margins, at the bottom margin: nothing happens.
    let t = term(10, 8, &format!("{setup}\x1b[5;6H\n"));
    assert_eq!(cursor(&t), (6, 5));
    assert_eq!(lines(&t)[4], "  x");
    // Above the bottom margin it moves down.
    assert_eq!(cursor(&term(10, 8, &format!("{setup}\x1b[4;6H\n"))), (6, 5));
    // At the bottom of the screen it stays.
    assert_eq!(cursor(&term(10, 8, &format!("{setup}\x1b[8;6H\n"))), (6, 8));
    // Left of the margins, the same.
    let t = term(10, 8, &format!("{setup}\x1b[5;1H\n"));
    assert_eq!(cursor(&t), (1, 5));
    assert_eq!(lines(&t)[4], "  x");
    // Inside the margins it scrolls, and only between them.
    let t = term(10, 8, &format!("{setup}\x1b[5;1HL\x1b[5;7HR\x1b[5;3H\n"));
    assert_eq!(cursor(&t), (3, 5));
    assert_eq!(lines(&t)[3], "  x");
    assert_eq!(lines(&t)[4], "L     R");
}

#[test]
fn a_reverse_line_feed_outside_the_margins_does_the_same_at_the_top() {
    // esctest2 RI_MovesDoesNotScrollOutsideLeftRight.
    let setup = "\x1b[2;5r\x1b[?69h\x1b[2;5s\x1b[2;3Hx";
    let t = term(10, 8, &format!("{setup}\x1b[2;6H\x1bM"));
    assert_eq!(cursor(&t), (6, 2));
    assert_eq!(lines(&t)[1], "  x");
    assert_eq!(
        cursor(&term(10, 8, &format!("{setup}\x1b[3;6H\x1bM"))),
        (6, 2)
    );
    assert_eq!(
        cursor(&term(10, 8, &format!("{setup}\x1b[1;6H\x1bM"))),
        (6, 1)
    );
    let t = term(10, 8, &format!("{setup}\x1b[2;3H\x1bM"));
    assert_eq!(lines(&t)[1], "");
    assert_eq!(lines(&t)[2], "  x");
}

#[test]
fn scroll_up_and_down_move_only_the_columns_between_the_margins() {
    // esctest2 SU_RespectsLeftRightScrollRegion and
    // SU_OutsideLeftRightScrollRegion: the cursor's place does not matter.
    let up = ["almne", "fqrsj", "kvwxo", "p   t", "u   y"];
    assert_eq!(letters("\x1b[2;4s\x1b[2;3H\x1b[2S"), up);
    assert_eq!(letters("\x1b[2;4s\x1b[2;1H\x1b[2S"), up);
    // esctest2 SD_RespectsLeftRightScrollRegion.
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;3H\x1b[2T"),
        ["a   e", "f   j", "kbcdo", "pghit", "ulmny"]
    );
    // esctest2 SU_LeftRightAndTopBottomScrollRegion.
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;4r\x1b[2S"),
        ["abcde", "fqrsj", "k   o", "p   t", "uvwxy"]
    );
    // esctest2 SU_BigScrollLeftRightAndTopBottomScrollRegion.
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;4r\x1b[99S"),
        ["abcde", "f   j", "k   o", "p   t", "uvwxy"]
    );
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;4r\x1b[99T"),
        ["abcde", "f   j", "k   o", "p   t", "uvwxy"]
    );
}

#[test]
fn scrolling_between_margins_puts_nothing_in_the_history() {
    let t = term(6, 3, "\x1b[?69h\x1b[2;4s\x1b[3;2H\n\n\n\x1b[5S");
    assert_eq!(t.screen().scrollback().len(), 0);
    // With the margins at the edges, lines do go to the history.
    let t = term(6, 3, "\x1b[?69h\x1b[3;2H\n\n\n");
    assert_eq!(t.screen().scrollback().len(), 3);
}

#[test]
fn a_wide_character_across_a_margin_is_removed_when_the_columns_scroll() {
    // The character sits on columns 4 and 5; the margins end at column 4.
    let t = term(8, 3, "abc\u{65E5}z\x1b[?69h\x1b[2;4s\x1b[1S");
    assert_eq!(lines(&t)[0], "a    z");
    assert_eq!(t.screen().check_invariants(), Ok(()));
    // And one across the left margin. The `d` is past the right margin and
    // stays where it is.
    let t = term(8, 3, "\u{65E5}bcd\x1b[?69h\x1b[2;4s\x1b[1T");
    assert_eq!(lines(&t), ["    d", "  bc", ""]);
    assert_eq!(t.screen().check_invariants(), Ok(()));
}

// --- Inserting and deleting -------------------------------------------------------------

#[test]
fn insert_characters_works_between_the_margins_only() {
    // esctest2 ICH_IsNoOpWhenCursorBeginsOutsideScrollRegion.
    let t = term(10, 2, "abcdefg\x1b[?69h\x1b[2;5s\x1b[1;1H\x1b[10@");
    assert_eq!(lines(&t)[0], "abcdefg");
    // esctest2 ICH_ScrollOffRightMarginInScrollRegion.
    let t = term(10, 2, "abcdefg\x1b[?69h\x1b[2;5s\x1b[1;3H\x1b[@");
    assert_eq!(lines(&t)[0], "ab cdfg");
    // More than fit: everything up to the margin goes, nothing past it.
    let t = term(10, 2, "abcdefg\x1b[?69h\x1b[2;5s\x1b[1;3H\x1b[99@");
    assert_eq!(lines(&t)[0], "ab   fg");
}

#[test]
fn delete_characters_works_between_the_margins_only() {
    // esctest2 DCH_RespectsMargins.
    let t = term(10, 2, "abcde\x1b[?69h\x1b[2;4s\x1b[1;3H\x1b[P");
    assert_eq!(lines(&t)[0], "abd e");
    // esctest2 DCH_DeleteAllWithMargins.
    let t = term(10, 2, "abcde\x1b[?69h\x1b[2;4s\x1b[1;3H\x1b[99P");
    assert_eq!(lines(&t)[0], "ab  e");
    // esctest2 DCH_DoesNothingOutsideLeftRightMargin.
    let t = term(10, 2, "abcde\x1b[?69h\x1b[2;4s\x1b[1;1H\x1b[99P");
    assert_eq!(lines(&t)[0], "abcde");
    let t = term(10, 2, "abcde\x1b[?69h\x1b[2;4s\x1b[1;5H\x1b[99P");
    assert_eq!(lines(&t)[0], "abcde");
    // esctest2 DCH_WorksOutsideTopBottomMargin: the other margins do not
    // matter.
    let t = term(10, 4, "abcde\x1b[2;3r\x1b[1;1H\x1b[99P");
    assert_eq!(lines(&t)[0], "");
}

#[test]
fn erasing_ignores_the_margins() {
    // esctest2 ECH_IgnoresScrollRegion, EL_IgnoresScrollRegion.
    let t = term(10, 2, "abcdefg\x1b[?69h\x1b[2;4s\x1b[1;3H\x1b[4X");
    assert_eq!(lines(&t)[0], "ab    g");
    let t = term(10, 2, "abcdefg\x1b[?69h\x1b[2;4s\x1b[1;3H\x1b[K");
    assert_eq!(lines(&t)[0], "ab");
    let t = term(10, 2, "abcdefg\x1b[?69h\x1b[2;4s\x1b[1;3H\x1b[1K");
    assert_eq!(lines(&t)[0], "   defg");
}

#[test]
fn delete_lines_works_inside_the_margins_only() {
    // esctest2 DL_InLeftRightScrollRegion.
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;3H\x1b[M"),
        ["abcde", "flmnj", "kqrso", "pvwxt", "u   y"]
    );
    // esctest2 DL_OutsideLeftRightScrollRegion.
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;1H\x1b[M"),
        ["abcde", "fghij", "klmno", "pqrst", "uvwxy"]
    );
    // esctest2 DL_InLeftRightAndTopBottomScrollRegion.
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;4r\x1b[2;3H\x1b[M"),
        ["abcde", "flmnj", "kqrso", "p   t", "uvwxy"]
    );
    // esctest2 DL_ClearOutLeftRightAndTopBottomScrollRegion.
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;4r\x1b[2;3H\x1b[99M"),
        ["abcde", "f   j", "k   o", "p   t", "uvwxy"]
    );
    // esctest2 DL_OutsideLeftRightAndTopBottomScrollRegion.
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;4r\x1b[1;1H\x1b[M"),
        ["abcde", "fghij", "klmno", "pqrst", "uvwxy"]
    );
}

#[test]
fn insert_lines_works_inside_the_margins_only() {
    // esctest2 IL_RespectsScrollRegion.
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;4r\x1b[2;3H\x1b[L"),
        ["abcde", "f   j", "kghio", "plmnt", "uvwxy"]
    );
    // esctest2 IL_RespectsScrollRegion_Over.
    assert_eq!(
        letters("\x1b[2;4s\x1b[2;4r\x1b[2;3H\x1b[99L"),
        ["abcde", "f   j", "k   o", "p   t", "uvwxy"]
    );
    // Outside either pair of margins nothing happens.
    let untouched = ["abcde", "fghij", "klmno", "pqrst", "uvwxy"];
    assert_eq!(letters("\x1b[2;4s\x1b[2;4r\x1b[2;1H\x1b[L"), untouched);
    assert_eq!(letters("\x1b[2;4s\x1b[2;4r\x1b[1;3H\x1b[L"), untouched);
    // Afterwards the cursor is at the left margin.
    let t = term(6, 6, &format!("{LETTERS}\x1b[2;4s\x1b[2;3H\x1b[L"));
    assert_eq!(cursor(&t), (2, 2));
}

// --- Properties ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// With the cursor starting inside the margins, nothing a program does
    /// short of erasing or addressing the cursor outright changes a cell
    /// outside them, or takes the cursor out.
    #[test]
    fn work_inside_the_margins_stays_inside(
        margins in (1usize..5, 6usize..11),
        region in (1usize..3, 4usize..7),
        steps in prop::collection::vec(
            prop_oneof![
                6 => "[a-z\u{65E5}]{1,4}".prop_map(|text| text),
                8 => prop::sample::select(vec![
                    "\r", "\n", "\x08", "\t", "\x1bM", "\x1bD", "\x1bE", "\x1b[A", "\x1b[3B", "\x1b[2C",
                    "\x1b[9D", "\x1b[2@", "\x1b[3P", "\x1b[L", "\x1b[2M", "\x1b[S", "\x1b[2T",
                    "\x1b[4b", "\x1b[4h", "\x1b[4l", "\x1b[?7l", "\x1b[?7h", "\x1b[2I", "\x1b[G",
                    "\x1b[E", "\x1b[F",
                ]).prop_map(str::to_owned),
            ],
            1..40,
        ),
    ) {
        const COLS: usize = 12;
        const ROWS: usize = 8;
        let (left, right) = margins;
        let (top, bottom) = region;
        let mut t = Terminal::new(COLS, ROWS);
        // Fill the screen so that any stray write or scroll shows.
        for row in 0..ROWS {
            t.advance(format!("\x1b[{};1H", row + 1).as_bytes());
            let fill: String = (0..COLS).map(|col| char::from(b'A' + ((row * 5 + col) % 26) as u8)).collect();
            t.advance(fill.as_bytes());
        }
        let cells = |t: &Terminal| -> Vec<Vec<String>> {
            (0..ROWS)
                .map(|row| (0..COLS).map(|col| t.screen().cell(row, col).map(|c| c.text()).unwrap_or_default()).collect())
                .collect()
        };
        let before = cells(&t);
        t.advance(format!("\x1b[?69h\x1b[{};{}s\x1b[{};{}r\x1b[?6h\x1b[1;1H", left + 1, right + 1, top + 1, bottom + 1).as_bytes());
        for step in &steps {
            t.advance(step.as_bytes());
            prop_assert_eq!(t.screen().check_invariants(), Ok(()));
            let cursor = t.screen().cursor();
            prop_assert!((left..=right).contains(&cursor.col), "column {} after {:?}", cursor.col, step);
            prop_assert!((top..=bottom).contains(&cursor.row), "row {} after {:?}", cursor.row, step);
        }
        let after = cells(&t);
        for row in 0..ROWS {
            for col in 0..COLS {
                let inside = (top..=bottom).contains(&row) && (left..=right).contains(&col);
                if !inside {
                    prop_assert_eq!(&after[row][col], &before[row][col], "row {} column {} changed", row, col);
                }
            }
        }
        prop_assert_eq!(t.screen().scrollback().len(), 0);
    }

    /// With the mode on but the margins at the edges of the screen, every
    /// stream gives the same screen as with the mode off.
    #[test]
    fn full_width_margins_change_nothing(
        steps in prop::collection::vec(
            prop_oneof![
                4 => "[a-z \u{65E5}]{1,6}".prop_map(|text| text),
                6 => prop::sample::select(vec![
                    "\r", "\n", "\x08", "\t", "\x1bM", "\x1b[A", "\x1b[3B", "\x1b[2C", "\x1b[9D",
                    "\x1b[2@", "\x1b[3P", "\x1b[L", "\x1b[2M", "\x1b[S", "\x1b[2T", "\x1b[4b",
                    "\x1b[2;4r", "\x1b[r", "\x1b[?6h", "\x1b[?6l", "\x1b[2;3H", "\x1b[5G", "\x1b[K",
                    "\x1b[2X", "\x1b[?7l", "\x1b[?7h", "\x1b[2I", "\x1b[Z", "\x1b#8",
                ]).prop_map(str::to_owned),
            ],
            1..50,
        ),
    ) {
        let mut plain = Terminal::new(9, 5);
        let mut with_mode = Terminal::new(9, 5);
        with_mode.advance(b"\x1b[?69h");
        for step in &steps {
            plain.advance(step.as_bytes());
            with_mode.advance(step.as_bytes());
        }
        prop_assert_eq!(plain.screen().lines(), with_mode.screen().lines());
        prop_assert_eq!(plain.screen().cursor(), with_mode.screen().cursor());
        prop_assert_eq!(plain.screen().scrollback().len(), with_mode.screen().scrollback().len());
    }
}
