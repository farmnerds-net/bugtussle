//! The DEC device status reports (`CSI ? Ps n`) beyond the cursor
//! position, and xterm's saving and restoring of private modes (`CSI ? Pm
//! s`, `CSI ? Pm r`). The answers are xterm's (patch 414, `CASE_CPR` in
//! `charproc.c`), each of them true of BugTussle: there is no printer and
//! no locator, and nothing is in the way.

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;

fn replies(input: &str) -> String {
    let mut term = Terminal::new(20, 6);
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

// --- Status reports ---------------------------------------------------------------

#[test]
fn there_is_no_printer() {
    // esctest2: DECDSR_DSRPrinterPort
    assert_eq!(replies("\x1b[?15n"), "\x1b[?13n");
}

#[test]
fn user_defined_keys_are_not_locked() {
    // esctest2: DECDSR_DSRUDKLocked. xterm always says unlocked.
    assert_eq!(replies("\x1b[?25n"), "\x1b[?20n");
}

#[test]
fn the_keyboard_is_north_american_ready_and_an_lk201() {
    // esctest2: DECDSR_DSRKeyboard. The status came with the VT300s and
    // the type with the VT400s.
    assert_eq!(replies("\x1b[?26n"), "\x1b[?27;1;0;0n");
    assert_eq!(replies("\x1b[63\"p\x1b[?26n"), "\x1b[?27;1;0n");
    assert_eq!(replies("\x1b[62\"p\x1b[?26n"), "\x1b[?27;1n");
}

#[test]
fn there_is_no_locator() {
    // esctest2: DECDSR_DSRDECLocatorStatus, DECDSR_LocatorType
    assert_eq!(replies("\x1b[?55n"), "\x1b[?53n");
    assert_eq!(replies("\x1b[?56n"), "\x1b[?57;0n");
}

#[test]
fn there_is_no_room_for_macros_and_their_checksum_is_zero() {
    // esctest2: DECDSR_DECMSR, DECDSR_DECCKSR. xterm writes both zeros as
    // four hexadecimal digits; the checksum carries the request's number.
    assert_eq!(replies("\x1b[?62n"), "\x1b[0000*{");
    assert_eq!(replies("\x1b[?63;123n"), "\x1bP123!~0000\x1b\\");
    assert_eq!(replies("\x1b[?63n"), "\x1bP0!~0000\x1b\\");
}

#[test]
fn the_line_has_no_errors_and_there_are_no_sessions() {
    // esctest2: DECDSR_DSRDataIntegrity, DECDSR_DSRMultipleSessionStatus
    assert_eq!(replies("\x1b[?75n"), "\x1b[?70n");
    assert_eq!(replies("\x1b[?85n"), "\x1b[?83n");
}

#[test]
fn each_report_needs_the_level_it_came_with() {
    // Level 1 has none of them.
    let at = |level: u8, request: &str| replies(&format!("\x1b[6{level}\"p{request}"));
    for request in ["\x1b[?15n", "\x1b[?25n", "\x1b[?26n"] {
        assert_eq!(at(1, request), "", "{request:?}");
        assert_ne!(at(2, request), "", "{request:?}");
    }
    for request in ["\x1b[?55n", "\x1b[?56n"] {
        assert_eq!(at(2, request), "", "{request:?}");
        assert_ne!(at(3, request), "", "{request:?}");
    }
    for request in ["\x1b[?62n", "\x1b[?63;1n", "\x1b[?75n", "\x1b[?85n"] {
        assert_eq!(at(3, request), "", "{request:?}");
        assert_ne!(at(4, request), "", "{request:?}");
    }
}

#[test]
fn they_are_dec_reports_and_need_the_question_mark() {
    for code in [15, 25, 26, 55, 56, 62, 63, 75, 85] {
        assert_eq!(replies(&format!("\x1b[{code}n")), "", "{code}");
    }
    // And numbers that are no report get no answer either way.
    for code in [0, 1, 7, 16, 53, 64, 99] {
        assert_eq!(replies(&format!("\x1b[?{code}n")), "", "{code}");
    }
}

#[test]
fn in_origin_mode_the_cursor_position_counts_from_both_margins() {
    // esctest2: CHA_RespectsOriginMode, CUP_RespectsOriginMode,
    // HVP_RespectsOriginMode. Margins from row 2 and column 5.
    let margins = "\x1b[?69h\x1b[5;10s\x1b[2;4r\x1b[?6h";
    assert_eq!(replies(&format!("{margins}\x1b[6n")), "\x1b[1;1R");
    assert_eq!(replies(&format!("{margins}\x1b[2;3H\x1b[6n")), "\x1b[2;3R");
    assert_eq!(
        replies(&format!("{margins}\x1b[2;3H\x1b[?6n")),
        "\x1b[?2;3;1R"
    );
    // Out of origin mode it counts from the screen's corner.
    assert_eq!(
        replies(&format!("{margins}\x1b[2;3H\x1b[?6l\x1b[3;7H\x1b[6n")),
        "\x1b[3;7R"
    );
}

#[test]
fn in_origin_mode_hpa_counts_from_the_left_margin_as_cha_does() {
    // esctest2: HPA_IgnoresOriginMode, whose name notwithstanding expects
    // column 2 of the margins to be reported as column 2. xterm sends HPA
    // through the same addressing as CUP.
    let margins = "\x1b[?69h\x1b[5;10s\x1b[2;4r\x1b[?6h";
    assert_eq!(replies(&format!("{margins}\x1b[2`\x1b[6n")), "\x1b[1;2R");
    assert_eq!(replies(&format!("{margins}\x1b[2G\x1b[6n")), "\x1b[1;2R");
    // And cannot leave the margins.
    assert_eq!(replies(&format!("{margins}\x1b[99`\x1b[6n")), "\x1b[1;6R");
    // Out of origin mode it counts from the screen's edge and goes anywhere.
    assert_eq!(replies("\x1b[?69h\x1b[5;10s\x1b[2`\x1b[6n"), "\x1b[1;2R");
    assert_eq!(replies("\x1b[?69h\x1b[5;10s\x1b[15`\x1b[6n"), "\x1b[1;15R");
}

// --- Carriage return and the margins ------------------------------------------------

fn at(input: &str) -> (usize, usize) {
    let mut term = Terminal::new(20, 6);
    term.advance(input.as_bytes());
    let cursor = term.screen().cursor();
    (cursor.row, cursor.col)
}

#[test]
fn line_feeds_in_new_line_mode_and_next_line_return_as_a_carriage_return_does() {
    // LF, VT and FF with LNM set, and NEL, are a line feed and then a
    // carriage return: to the left margin from between the margins, to
    // the first column from either side of them (esctest2 SM_LNM_LR;
    // xterm's `CASE_VMOT` and `CASE_NEL`).
    let margins = "\x1b[?69h\x1b[5;10s";
    for feed in ["\n", "\x0b", "\x0c"] {
        let lnm = format!("{margins}\x1b[20h");
        assert_eq!(at(&format!("{lnm}\x1b[2;7H{feed}")), (2, 4), "{feed:?}");
        assert_eq!(at(&format!("{lnm}\x1b[2;3H{feed}")), (2, 0), "{feed:?}");
        assert_eq!(at(&format!("{lnm}\x1b[2;15H{feed}")), (2, 0), "{feed:?}");
        // Without LNM the column stays.
        assert_eq!(at(&format!("{margins}\x1b[2;7H{feed}")), (2, 6), "{feed:?}");
    }
    assert_eq!(at(&format!("{margins}\x1b[2;7H\x1bE")), (2, 4));
    assert_eq!(at(&format!("{margins}\x1b[2;3H\x1bE")), (2, 0));
    assert_eq!(at(&format!("{margins}\x1b[2;15H\x1bE")), (2, 0));
}

#[test]
fn text_that_wraps_right_of_the_right_margin_starts_at_the_left_margin() {
    // Autowrap is not a carriage return: xterm's `WrapLine` puts the
    // cursor on the left margin wherever the line was.
    let mut term = Terminal::new(20, 6);
    term.advance(b"\x1b[?69h\x1b[5;10s\x1b[2;19Hab");
    assert!(term.screen().cursor().pending_wrap);
    term.advance(b"c");
    let cursor = term.screen().cursor();
    assert_eq!((cursor.row, cursor.col), (2, 5));
    assert_eq!(term.screen().lines()[2], "    c");
}

#[test]
fn the_tab_fix_wraps_to_the_left_margin_too() {
    // `?41`: a tab while a wrap is pending takes the wrap first, and the
    // wrap is autowrap's. One tab stop, at column 3: from the left margin
    // the tab passes no stop and runs to the right margin; from the first
    // column it would have stopped at 3.
    let mut term = Terminal::new(20, 6);
    term.advance(b"\x1b[3g\x1b[1;3H\x1bH\x1b[?69h\x1b[5;10s\x1b[?41h\x1b[2;19Hab\tz");
    assert_eq!(term.screen().lines()[2], "         z");
}

#[test]
fn in_origin_mode_carriage_return_goes_to_the_left_margin() {
    let margins = "\x1b[?69h\x1b[5;10s\x1b[?6h";
    assert_eq!(at(&format!("{margins}\x1b[2;3H\r")), (1, 4));
}

// --- Saving and restoring private modes ------------------------------------------------

/// Whether autowrap is on after `input`, asked with DECRQM.
fn mode(input: &str, number: u16) -> u8 {
    let reply = replies(&format!("{input}\x1b[?{number}$p"));
    let digit = reply
        .strip_prefix(&format!("\x1b[?{number};"))
        .and_then(|rest| rest.strip_suffix("$y"))
        .expect("a mode report");
    digit.parse().expect("a digit")
}

const SET: u8 = 1;
const RESET: u8 = 2;

#[test]
fn a_saved_mode_comes_back_as_it_was_saved() {
    // esctest2: XtermSave_SaveSetState, XtermSave_SaveResetState
    assert_eq!(mode("\x1b[?7h\x1b[?7s\x1b[?7l\x1b[?7r", 7), SET);
    assert_eq!(mode("\x1b[?7l\x1b[?7s\x1b[?7h\x1b[?7r", 7), RESET);
}

#[test]
fn several_modes_are_saved_and_restored_at_once_and_each_on_its_own() {
    let saved = "\x1b[?7;25;2004s\x1b[?7l\x1b[?25l\x1b[?2004h";
    assert_eq!(mode(&format!("{saved}\x1b[?7;25;2004r"), 7), SET);
    assert_eq!(mode(&format!("{saved}\x1b[?7;25;2004r"), 25), SET);
    assert_eq!(mode(&format!("{saved}\x1b[?7;25;2004r"), 2004), RESET);
    // Only the ones named come back.
    assert_eq!(mode(&format!("{saved}\x1b[?25r"), 7), RESET);
    assert_eq!(mode(&format!("{saved}\x1b[?25r"), 25), SET);
    assert_eq!(mode(&format!("{saved}\x1b[?25r"), 2004), SET);
}

#[test]
fn a_mode_can_be_restored_more_than_once_and_saved_again() {
    let twice = "\x1b[?7s\x1b[?7l\x1b[?7r\x1b[?7l\x1b[?7r";
    assert_eq!(mode(twice, 7), SET);
    assert_eq!(mode("\x1b[?7s\x1b[?7l\x1b[?7s\x1b[?7h\x1b[?7r", 7), RESET);
}

#[test]
fn restoring_a_mode_that_was_never_saved_changes_nothing() {
    // xterm restores it to "reset", the value its table starts with,
    // which would turn autowrap off and hide the cursor. Here there is
    // nothing to put back.
    assert_eq!(mode("\x1b[?7r", 7), SET);
    assert_eq!(mode("\x1b[?25r", 25), SET);
    assert_eq!(mode("\x1b[?2004h\x1b[?2004r", 2004), SET);
}

#[test]
fn restoring_does_what_setting_the_mode_does() {
    // The alternate screen is switched to, not just noted.
    let mut term = Terminal::new(20, 6);
    term.advance(b"main\x1b[?1049s\x1b[?1049h");
    assert_eq!(term.screen().lines()[0], "");
    term.advance(b"\x1b[?1049r");
    assert_eq!(term.screen().lines()[0], "main");
}

#[test]
fn modes_bugtussle_does_not_have_are_not_saved() {
    // Nothing to see either way; it must not disturb the ones it has.
    assert_eq!(mode("\x1b[?7s\x1b[?18;999s\x1b[?7l\x1b[?18;999;7r", 7), SET);
    // Nor remembered at all: what is kept is bounded by the modes there
    // are, whatever numbers a program sends.
    let mut term = Terminal::new(20, 6);
    let before = format!("{:?}", term.screen());
    term.advance(b"\x1b[?18;999;0;65535s");
    assert_eq!(before, format!("{:?}", term.screen()));
}

#[test]
fn a_full_reset_forgets_what_was_saved_and_a_soft_reset_does_not() {
    assert_eq!(
        mode("\x1b[?2004h\x1b[?2004s\x1bc\x1b[?2004h\x1b[?2004r", 2004),
        SET
    );
    assert_eq!(
        mode("\x1b[?2004h\x1b[?2004s\x1b[?2004l\x1b[!p\x1b[?2004r", 2004),
        SET
    );
}

#[test]
fn saving_modes_is_not_setting_margins_or_saving_the_cursor() {
    // `CSI ? Pm s` beside `CSI Pl ; Pr s` (DECSLRM) and `CSI s`.
    let mut term = Terminal::new(20, 6);
    term.advance(b"\x1b[?69h\x1b[3;8s\x1b[2;5H\x1b[?7s");
    let cursor = term.screen().cursor();
    assert_eq!(
        (cursor.row, cursor.col),
        (1, 4),
        "DECSLRM would have homed it"
    );
    // And `CSI ? Pm r` beside DECSTBM.
    term.advance(b"\x1b[?7r");
    let cursor = term.screen().cursor();
    assert_eq!((cursor.row, cursor.col), (1, 4));
}
