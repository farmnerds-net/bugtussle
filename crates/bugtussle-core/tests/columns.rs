//! Working on columns: DECIC (`CSI Pn ' }`) and DECDC (`CSI Pn ' ~`)
//! insert and delete columns at the cursor through the whole scrolling
//! region, and DECBI (`ESC 6`) and DECFI (`ESC 9`), the back and forward
//! index, move the cursor sideways and at a margin shift the region
//! instead. All four came with the VT400 series and need level 4.
//! Checked against xterm patch 414 (`xtermColScroll` and `xtermColIndex`
//! in `util.c`).

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::Color;

/// Four lines of eight letters on a screen of 10 by 5.
const TEXT: &str = "abcdefgh\r\nijklmnop\r\nqrstuvwx\r\nyz012345";

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(10, 5);
    term.advance(TEXT.as_bytes());
    term.advance(input.as_bytes());
    term
}

fn lines(input: &str) -> Vec<String> {
    term(input).screen().lines()
}

fn at(input: &str) -> (usize, usize) {
    let term = term(input);
    let cursor = term.screen().cursor();
    (cursor.row, cursor.col)
}

fn unchanged() -> Vec<String> {
    lines("")
}

/// Left and right margins at columns 2 to 5.
const SIDES: &str = "\x1b[?69h\x1b[2;5s";

// --- DECIC ----------------------------------------------------------------------

#[test]
fn insert_column_opens_one_at_the_cursor_on_every_line() {
    // esctest2: DECIC_DefaultParam
    assert_eq!(
        lines("\x1b[1;2H\x1b['}"),
        ["a bcdefgh", "i jklmnop", "q rstuvwx", "y z012345", ""]
    );
    // 0 is 1 as well.
    assert_eq!(lines("\x1b[1;2H\x1b[0'}")[0], "a bcdefgh");
}

#[test]
fn insert_column_takes_a_count_and_works_from_any_line() {
    // esctest2: DECIC_ExplicitParam
    assert_eq!(
        lines("\x1b[3;2H\x1b[2'}"),
        ["a  bcdefgh", "i  jklmnop", "q  rstuvwx", "y  z012345", ""]
    );
}

#[test]
fn insert_column_pushes_text_off_the_right_edge() {
    // esctest2: DECIC_ScrollOffRightEdge, DECIC_ScrollEntirelyOffRightEdge
    assert_eq!(lines("\x1b[1;2H\x1b[4'}")[0], "a    bcdef");
    assert_eq!(lines("\x1b[1;1H\x1b[99'}"), ["", "", "", "", ""]);
}

#[test]
fn insert_column_works_only_on_the_lines_of_the_scrolling_region() {
    // esctest2: DECIC_CursorWithinTopBottom
    assert_eq!(
        lines("\x1b[2;3r\x1b[2;2H\x1b['}"),
        ["abcdefgh", "i jklmnop", "q rstuvwx", "yz012345", ""]
    );
    // And not at all when the cursor is on another line.
    assert_eq!(lines("\x1b[2;3r\x1b[4;2H\x1b['}"), unchanged());
    assert_eq!(lines("\x1b[2;3r\x1b[1;2H\x1b['}"), unchanged());
}

#[test]
fn insert_column_stays_between_the_left_and_right_margins() {
    // esctest2: DECIC_ScrollOffRightMarginInScrollRegion. From column 3,
    // "c" and "d" move right, "e" at the right margin is lost and "fgh"
    // outside does not move.
    assert_eq!(
        lines(&format!("{SIDES}\x1b[1;3H\x1b['}}")),
        ["ab cdfgh", "ij klnop", "qr stvwx", "yz 01345", ""]
    );
}

#[test]
fn insert_column_does_nothing_with_the_cursor_outside_the_side_margins() {
    // esctest2: DECIC_IsNoOpWhenCursorBeginsOutsideScrollRegion
    assert_eq!(lines(&format!("{SIDES}\x1b[1;1H\x1b[10'}}")), unchanged());
    assert_eq!(lines(&format!("{SIDES}\x1b[1;6H\x1b[10'}}")), unchanged());
}

#[test]
fn inserted_columns_are_erased_cells_in_the_pens_background() {
    let term = term("\x1b[1;2H\x1b[1;41m\x1b['}");
    for row in 0..5 {
        let cell = &term.screen().row(row).expect("row").cells()[1];
        assert!(cell.is_unwritten(), "row {row}");
        assert_eq!(cell.style.bg, Color::Indexed(1), "row {row}");
        assert!(!cell.style.bold, "row {row}");
    }
}

// --- DECDC ----------------------------------------------------------------------

#[test]
fn delete_column_closes_the_one_at_the_cursor_on_every_line() {
    // esctest2: DECDC_DefaultParam
    assert_eq!(
        lines("\x1b[1;2H\x1b['~"),
        ["acdefgh", "iklmnop", "qstuvwx", "y012345", ""]
    );
    assert_eq!(lines("\x1b[1;2H\x1b[0'~")[0], "acdefgh");
}

#[test]
fn delete_column_takes_a_count_and_works_from_any_line() {
    // esctest2: DECDC_ExplicitParam, DECDC_DeleteAll
    assert_eq!(
        lines("\x1b[3;2H\x1b[2'~"),
        ["adefgh", "ilmnop", "qtuvwx", "y12345", ""]
    );
    assert_eq!(lines("\x1b[1;2H\x1b[99'~"), ["a", "i", "q", "y", ""]);
}

#[test]
fn delete_column_works_only_on_the_lines_of_the_scrolling_region() {
    // esctest2: DECDC_CursorWithinTopBottom
    assert_eq!(
        lines("\x1b[2;3r\x1b[2;2H\x1b['~"),
        ["abcdefgh", "iklmnop", "qstuvwx", "yz012345", ""]
    );
    assert_eq!(lines("\x1b[2;3r\x1b[4;2H\x1b['~"), unchanged());
}

#[test]
fn delete_column_stays_between_the_left_and_right_margins() {
    // esctest2: DECDC_DeleteWithLeftRightMargins,
    // DECDC_DeleteAllWithLeftRightMargins
    assert_eq!(
        lines(&format!("{SIDES}\x1b[1;3H\x1b['~")),
        ["abde fgh", "ijlm nop", "qrtu vwx", "yz12 345", ""]
    );
    assert_eq!(
        lines(&format!("{SIDES}\x1b[1;3H\x1b[99'~")),
        ["ab   fgh", "ij   nop", "qr   vwx", "yz   345", ""]
    );
}

#[test]
fn delete_column_does_nothing_with_the_cursor_outside_the_side_margins() {
    // esctest2: DECDC_IsNoOpWhenCursorBeginsOutsideScrollRegion
    assert_eq!(lines(&format!("{SIDES}\x1b[1;1H\x1b[10'~")), unchanged());
    assert_eq!(lines(&format!("{SIDES}\x1b[1;6H\x1b[10'~")), unchanged());
}

// --- Both ------------------------------------------------------------------------

#[test]
fn neither_moves_the_cursor_or_takes_a_pending_wrap() {
    for operation in ["\x1b['}", "\x1b['~"] {
        assert_eq!(
            at(&format!("\x1b[3;4H{operation}")),
            (2, 3),
            "{operation:?}"
        );
        // The last line filled to the edge: the wrap that is pending is
        // still taken by the next character.
        let mut term = term(&format!("\x1b[5;1H0123456789{operation}"));
        assert!(term.screen().cursor().pending_wrap, "{operation:?}");
        term.advance(b"Z");
        assert_eq!(term.screen().lines()[4], "Z", "{operation:?}");
    }
}

#[test]
fn both_need_level_4() {
    assert_eq!(lines("\x1b[63\"p\x1b[1;2H\x1b['}"), unchanged());
    assert_eq!(lines("\x1b[63\"p\x1b[1;2H\x1b['~"), unchanged());
    assert_eq!(lines("\x1b[64\"p\x1b[1;2H\x1b['~")[0], "acdefgh");
}

#[test]
fn a_wide_character_cut_by_the_column_goes_whole() {
    // "世" in columns 2-3 of the second line; the cursor is on the first.
    let wide = "\x1b[2;1H\x1b[2Ki\u{4e16}lmnop";
    assert_eq!(lines(wide)[1], "i\u{4e16}lmnop");
    // A column opened between its halves, or one half deleted.
    assert_eq!(lines(&format!("{wide}\x1b[1;3H\x1b['}}"))[1], "i   lmnop");
    assert_eq!(lines(&format!("{wide}\x1b[1;3H\x1b['~"))[1], "i lmnop");
    assert_eq!(lines(&format!("{wide}\x1b[1;2H\x1b['~"))[1], "i lmnop");
    // Opened before it, it moves whole.
    assert_eq!(
        lines(&format!("{wide}\x1b[1;2H\x1b['}}"))[1],
        "i \u{4e16}lmnop"
    );
}

// --- DECBI ----------------------------------------------------------------------

#[test]
fn back_index_moves_the_cursor_left() {
    // esctest2: DECBI_Basic
    assert_eq!(at("\x1b[3;5H\x1b6"), (2, 3));
    assert_eq!(lines("\x1b[3;5H\x1b6"), unchanged());
}

#[test]
fn back_index_at_the_left_margin_shifts_the_region_right() {
    // esctest2: DECBI_Scrolls. Margins at columns 3-5 and lines 2-3; the
    // cursor at the left margin stays there.
    let margins = "\x1b[?69h\x1b[3;5s\x1b[2;3r\x1b[2;3H";
    assert_eq!(
        lines(&format!("{margins}\x1b6")),
        ["abcdefgh", "ij klnop", "qr stvwx", "yz012345", ""]
    );
    assert_eq!(at(&format!("{margins}\x1b6")), (1, 2));
}

#[test]
fn back_index_at_the_left_edge_of_a_screen_without_margins_shifts_it_all() {
    // esctest2: DECBI_WholeScreenScrolls, DECBI_NoWrapOnLeftEdge
    assert_eq!(
        lines("\x1b[2;1H\x1b6"),
        [" abcdefgh", " ijklmnop", " qrstuvwx", " yz012345", ""]
    );
    assert_eq!(at("\x1b[2;1H\x1b6"), (1, 0));
}

#[test]
fn back_index_at_the_left_margin_does_not_reverse_wrap() {
    // With reverse wrap on, cursor-left from here would go to the line
    // above. The back index shifts instead and the cursor stays.
    assert_eq!(at("\x1b[?1045h\x1b[2;1H\x1b6"), (1, 0));
    assert_eq!(lines("\x1b[?1045h\x1b[2;1H\x1b6")[0], " abcdefgh");
    // Away from the margin it is cursor-left, reverse wrap and all:
    // outside the side margins, at the edge of the screen.
    assert_eq!(at(&format!("{SIDES}\x1b[?1045h\x1b[2;1H\x1b6")), (0, 4));
}

#[test]
fn back_index_outside_the_side_margins_only_moves() {
    // esctest2: DECBI_LeftOfMargin
    assert_eq!(at("\x1b[?69h\x1b[3;5s\x1b[1;2H\x1b6"), (0, 0));
    assert_eq!(at(&format!("{SIDES}\x1b[2;8H\x1b6")), (1, 6));
    // At the left edge of the screen there is nowhere to go and nothing
    // to shift.
    assert_eq!(lines(&format!("{SIDES}\x1b[1;1H\x1b6")), unchanged());
    assert_eq!(at(&format!("{SIDES}\x1b[1;1H\x1b6")), (0, 0));
}

#[test]
fn back_index_at_the_left_margin_on_a_line_outside_the_region_does_nothing() {
    // xterm sends it to the column scroll, which wants the cursor in the
    // region both ways.
    let margins = "\x1b[?69h\x1b[3;5s\x1b[2;3r\x1b[4;3H";
    assert_eq!(lines(&format!("{margins}\x1b6")), unchanged());
    assert_eq!(at(&format!("{margins}\x1b6")), (3, 2));
}

// --- DECFI ----------------------------------------------------------------------

#[test]
fn forward_index_moves_the_cursor_right() {
    // esctest2: DECFI_Basic
    assert_eq!(at("\x1b[3;5H\x1b9"), (2, 5));
    assert_eq!(lines("\x1b[3;5H\x1b9"), unchanged());
}

#[test]
fn forward_index_at_the_right_margin_shifts_the_region_left() {
    // esctest2: DECFI_Scrolls. The column at the left margin goes, a blank
    // one comes in at the right margin, and the cursor stays.
    let margins = "\x1b[?69h\x1b[3;5s\x1b[2;3r\x1b[2;5H";
    assert_eq!(
        lines(&format!("{margins}\x1b9")),
        ["abcdefgh", "ijlm nop", "qrtu vwx", "yz012345", ""]
    );
    assert_eq!(at(&format!("{margins}\x1b9")), (1, 4));
}

#[test]
fn forward_index_at_the_right_edge_of_a_screen_without_margins_shifts_it_all() {
    // esctest2: DECFI_WholeScreenScrolls, DECFI_NoWrapOnRightEdge
    assert_eq!(
        lines("\x1b[2;10H\x1b9"),
        ["bcdefgh", "jklmnop", "rstuvwx", "z012345", ""]
    );
    assert_eq!(at("\x1b[2;10H\x1b9"), (1, 9));
}

#[test]
fn forward_index_outside_the_side_margins_only_moves() {
    // esctest2: DECFI_RightOfMargin
    assert_eq!(at(&format!("{SIDES}\x1b[1;7H\x1b9")), (0, 7));
    assert_eq!(at(&format!("{SIDES}\x1b[1;1H\x1b9")), (0, 1));
    // At the right edge of the screen there is nowhere to go.
    assert_eq!(lines(&format!("{SIDES}\x1b[1;10H\x1b9")), unchanged());
    assert_eq!(at(&format!("{SIDES}\x1b[1;10H\x1b9")), (0, 9));
}

#[test]
fn forward_index_at_the_right_margin_on_a_line_outside_the_region_does_nothing() {
    let margins = "\x1b[?69h\x1b[3;5s\x1b[2;3r\x1b[4;5H";
    assert_eq!(lines(&format!("{margins}\x1b9")), unchanged());
    assert_eq!(at(&format!("{margins}\x1b9")), (3, 4));
}

#[test]
fn an_index_that_moves_the_cursor_drops_a_pending_wrap_and_one_that_shifts_keeps_it() {
    // Moving: back from the filled last column, as cursor-left does.
    let mut moved = term("\x1b[5;1H0123456789\x1b6X");
    assert_eq!(moved.screen().lines()[4], "01234567X9");
    // Shifting: the column scroll does not touch the cursor at all.
    moved = term("\x1b[5;1H0123456789\x1b9");
    assert!(moved.screen().cursor().pending_wrap);
    assert_eq!(moved.screen().lines()[4], "123456789");
}

#[test]
fn the_indexes_need_level_4() {
    assert_eq!(at("\x1b[63\"p\x1b[3;5H\x1b6"), (2, 4));
    assert_eq!(at("\x1b[63\"p\x1b[3;5H\x1b9"), (2, 4));
    assert_eq!(lines("\x1b[63\"p\x1b[2;1H\x1b6"), unchanged());
}
