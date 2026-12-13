//! XTREPORTSGR, `CSI Pt ; Pl ; Pb ; Pr # |`: xterm's report of the
//! rendition every cell of a rectangle has in common, as the SGR sequence
//! that would set it. Checked against xterm patch 414 (`xtermReportSGR`
//! and `xtermFormatSGR` in `misc.c`).

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;

fn report(input: &str, rectangle: &str) -> String {
    let mut term = Terminal::new(10, 4);
    term.advance(input.as_bytes());
    term.take_replies();
    term.advance(format!("\x1b[{rectangle}#|").as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

/// The report for the first cell after `input`.
fn first(input: &str) -> String {
    report(input, "1;1;1;1")
}

#[test]
fn a_plain_cell_reports_a_reset() {
    assert_eq!(first("x"), "\x1b[0m");
    // So does a cell nothing was written to.
    assert_eq!(first(""), "\x1b[0m");
}

#[test]
fn each_attribute_is_reported_by_its_sgr_number() {
    // esctest2: SGR_Bold, _Dim, _Italics, _Underline, _Blink, _Inverse,
    // _Concealed, _CrossedOut
    for code in [1, 2, 3, 4, 5, 7, 8, 9, 53] {
        assert_eq!(first(&format!("\x1b[{code}mx")), format!("\x1b[0;{code}m"));
    }
}

#[test]
fn double_underline_is_21_as_in_xterm() {
    // esctest2: SGR_DoublyUnderlined
    assert_eq!(first("\x1b[21mx"), "\x1b[0;21m");
    assert_eq!(first("\x1b[4:2mx"), "\x1b[0;21m");
    // The kinds xterm does not have keep the only form they have.
    assert_eq!(first("\x1b[4:3mx"), "\x1b[0;4:3m");
}

#[test]
fn the_status_string_for_sgr_says_the_same() {
    let mut term = Terminal::new(10, 4);
    term.advance(b"\x1b[1;21m\x1bP$qm\x1b\\");
    assert_eq!(term.take_replies(), b"\x1bP1$r0;1;21m\x1b\\");
}

#[test]
fn colours_are_reported_in_the_form_that_set_them() {
    // esctest2: SGR_IndexedForeground, SGR_IndexedBackground
    for (set, reported) in [
        ("31", "31"),
        ("38:5:7", "37"),
        ("38:5:8", "90"),
        ("97", "97"),
        ("38:5:16", "38:5:16"),
        ("38;5;255", "38:5:255"),
        ("42", "42"),
        ("48:5:15", "107"),
        ("48:5:88", "48:5:88"),
    ] {
        assert_eq!(
            first(&format!("\x1b[{set}mx")),
            format!("\x1b[0;{reported}m"),
            "{set}"
        );
    }
    // esctest2: SGR_DirectForeground_*, SGR_DirectBackground_*
    assert_eq!(first("\x1b[38:2::127:0:255mx"), "\x1b[0;38:2::127:0:255m");
    assert_eq!(first("\x1b[38:2:0:127:0:255mx"), "\x1b[0;38:2::127:0:255m");
    assert_eq!(first("\x1b[48;2;1;2;3mx"), "\x1b[0;48:2::1:2:3m");
}

#[test]
fn attributes_and_colours_come_in_one_list() {
    assert_eq!(first("\x1b[1;4;7;33;44mx"), "\x1b[0;1;4;7;33;44m");
}

#[test]
fn a_rectangle_reports_what_all_its_cells_share() {
    // Bold and underlined, bold, bold and red.
    let text = "\x1b[1;4ma\x1b[0;1mb\x1b[31mc\x1b[m";
    assert_eq!(report(text, "1;1;1;1"), "\x1b[0;1;4m");
    assert_eq!(report(text, "1;1;1;2"), "\x1b[0;1m");
    assert_eq!(report(text, "1;1;1;3"), "\x1b[0;1m");
    assert_eq!(report(text, "1;3;1;3"), "\x1b[0;1;31m");
    // The fourth cell was never written: nothing is shared with it.
    assert_eq!(report(text, "1;1;1;4"), "\x1b[0m");
}

#[test]
fn every_attribute_must_be_on_every_cell_to_be_reported() {
    for code in [1, 2, 3, 4, 5, 7, 8, 9, 53] {
        let both = format!("\x1b[{code}mab");
        assert_eq!(report(&both, "1;1;1;2"), format!("\x1b[0;{code}m"));
        let first = format!("\x1b[{code}ma\x1b[mb");
        assert_eq!(
            report(&first, "1;1;1;2"),
            "\x1b[0m",
            "{code} on the first only"
        );
        let second = format!("a\x1b[{code}mb");
        assert_eq!(
            report(&second, "1;1;1;2"),
            "\x1b[0m",
            "{code} on the second only"
        );
    }
    // The same for the colour of an underline.
    assert_eq!(report("\x1b[4;58:5:9mab", "1;1;1;2"), "\x1b[0;4;58:5:9m");
    assert_eq!(report("\x1b[4;58:5:9ma\x1b[59mb", "1;1;1;2"), "\x1b[0;4m");
}

#[test]
fn a_colour_is_shared_only_when_it_is_the_same_colour() {
    let text = "\x1b[31;42ma\x1b[31;43mb\x1b[32;43mc";
    assert_eq!(report(text, "1;1;1;2"), "\x1b[0;31m");
    assert_eq!(report(text, "1;2;1;3"), "\x1b[0;43m");
    assert_eq!(report(text, "1;1;1;3"), "\x1b[0m");
}

#[test]
fn an_underline_is_shared_only_when_it_is_the_same_kind() {
    assert_eq!(report("\x1b[4ma\x1b[4:3mb", "1;1;1;2"), "\x1b[0m");
    assert_eq!(report("\x1b[4:3ma\x1b[1mb", "1;1;1;2"), "\x1b[0;4:3m");
}

#[test]
fn rows_count_too() {
    let text = "\x1b[1;3mab\r\n\x1b[0;1mcd";
    assert_eq!(report(text, "1;1;1;2"), "\x1b[0;1;3m");
    assert_eq!(report(text, "1;1;2;2"), "\x1b[0;1m");
    assert_eq!(report(text, "2;1;2;2"), "\x1b[0;1m");
}

#[test]
fn with_no_rectangle_it_is_the_whole_screen() {
    // The first line erased on blue, the rest filled with bold spaces on
    // blue: blue is all they share.
    let mixed = "\x1b[1;44m\x1b[2J\x1b[32;2;;;$x";
    assert_eq!(report(mixed, ""), "\x1b[0;44m");
    // Every cell bold on blue.
    let filled = "\x1b[1;44m\x1b[32$x";
    assert_eq!(report(filled, ""), "\x1b[0;1;44m");
    assert_eq!(report(filled, ";;;"), "\x1b[0;1;44m");
}

#[test]
fn an_erased_cell_reports_the_background_it_was_erased_with() {
    assert_eq!(first("\x1b[1;45m\x1b[2J"), "\x1b[0;45m");
}

#[test]
fn a_rectangle_that_ends_before_it_starts_reports_a_reset() {
    // xterm looks at no cells and formats nothing.
    assert_eq!(report("\x1b[1mxxxx", "1;3;1;2"), "\x1b[0m");
    assert_eq!(report("\x1b[1mxxxx", "3;1;1;4"), "\x1b[0m");
}

#[test]
fn edges_past_the_screen_are_pulled_in() {
    assert_eq!(report("\x1b[1m\x1b[4;10Hx", "4;10;99;99"), "\x1b[0;1m");
}

#[test]
fn in_origin_mode_the_rectangle_counts_from_the_margins() {
    // Bold in the second row, third column: row 1, column 1 of margins
    // that start there.
    let text = "\x1b[2;3H\x1b[1mx\x1b[m\x1b[?69h\x1b[3;8s\x1b[2;4r\x1b[?6h";
    assert_eq!(report(text, "1;1;1;1"), "\x1b[0;1m");
    assert_eq!(report(text, "1;2;1;2"), "\x1b[0m");
}

#[test]
fn it_answers_at_every_level() {
    // xterm does not tie it to a VT model: it is xterm's own.
    assert_eq!(first("\x1b[61\"p\x1b[1mx"), "\x1b[0;1m");
}

#[test]
fn it_changes_nothing() {
    let mut term = Terminal::new(10, 4);
    term.advance(b"\x1b[1mab\x1b[2;2H");
    let before = format!("{:?}", term.screen());
    term.advance(b"\x1b[1;1;2;2#|");
    term.take_replies();
    assert_eq!(before, format!("{:?}", term.screen()));
}
