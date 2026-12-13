//! DECCOLM (`?3`), 132-column mode, with xterm's switch that allows it
//! (`?40`) and DECNCSM (`?95`), which keeps the screen's contents. The
//! behaviour is xterm's (patch 414, `srm_DECCOLM` in `charproc.c`). Where a
//! test restates a case from the esctest2 conformance suite, it names it.

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{Dimension, WindowRequest};

const TO_132: WindowRequest = WindowRequest::ResizeCells {
    rows: Dimension::Keep,
    cols: Dimension::To(132),
};
const TO_80: WindowRequest = WindowRequest::ResizeCells {
    rows: Dimension::Keep,
    cols: Dimension::To(80),
};

/// An 80x8 terminal whose application carries out window requests.
fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(80, 8);
    term.screen_mut().set_window_ops(true);
    feed(&mut term, input);
    term
}

/// Feed output and then play the application: resize as asked. Returns the
/// requests that were made.
fn feed(term: &mut Terminal, input: &str) -> Vec<WindowRequest> {
    let mut made = Vec::new();
    for piece in input.split_inclusive(['h', 'l', 'c']) {
        term.advance(piece.as_bytes());
        for request in term.screen_mut().take_window_requests() {
            if let WindowRequest::ResizeCells {
                cols: Dimension::To(cols),
                ..
            } = request
            {
                let rows = term.screen().rows();
                term.resize(usize::from(cols), rows);
            }
            made.push(request);
        }
    }
    made
}

fn lines(term: &Terminal) -> Vec<String> {
    term.screen()
        .lines()
        .iter()
        .map(|line| line.trim_end().to_owned())
        .collect()
}

fn cursor(term: &Terminal) -> (usize, usize) {
    let cursor = term.screen().cursor();
    (cursor.col + 1, cursor.row + 1)
}

#[test]
fn switching_columns_is_not_allowed_at_power_on() {
    // esctest2: DECSET_Allow80To132. xterm's `c132` resource is off too.
    let mut term = term("");
    assert!(!term.screen().modes().allow_column_mode);
    assert_eq!(feed(&mut term, "text\x1b[?3h"), []);
    assert_eq!(term.screen().cols(), 80);
    assert!(!term.screen().modes().column_132);
    assert_eq!(lines(&term)[0], "text", "nothing was cleared either");
    assert_eq!(cursor(&term), (5, 1));
}

#[test]
fn once_allowed_the_mode_asks_for_132_columns_and_back() {
    let mut term = term("\x1b[?40h");
    assert_eq!(feed(&mut term, "\x1b[?3h"), [TO_132]);
    assert_eq!(term.screen().cols(), 132);
    assert!(term.screen().modes().column_132);
    assert_eq!(feed(&mut term, "\x1b[?3l"), [TO_80]);
    assert_eq!(term.screen().cols(), 80);
    assert!(!term.screen().modes().column_132);
    // Disallowed again, the mode does nothing.
    assert_eq!(feed(&mut term, "\x1b[?40l\x1b[?3h"), []);
    assert_eq!(term.screen().cols(), 80);
}

#[test]
fn the_switch_clears_the_screen_homes_the_cursor_and_removes_the_margins() {
    // esctest2: DECSET_DECCOLM
    // Margins that start away from the first row and column, so that
    // each of the four has to be put back.
    let set = "\x1b[?40h\x1b[5;5Hxyz\x1b[2;3r\x1b[?69h\x1b[2;3s";
    let mut term = term(set);
    feed(&mut term, "\x1b[?3h");
    assert_eq!(cursor(&term), (1, 1));
    assert_eq!(term.screen().scroll_region(), (0, 7));
    assert_eq!(term.screen().margins(), (0, 131));
    assert!(lines(&term).iter().all(String::is_empty));
    // The margin mode itself stays on; only the margins were reset.
    assert!(term.screen().modes().left_right_margins);
    feed(&mut term, "\r\nHello\r\nWorld");
    assert_eq!(lines(&term)[1..3], ["Hello", "World"]);
}

#[test]
fn setting_the_mode_it_is_already_in_still_clears_but_asks_for_nothing() {
    let mut term = term("\x1b[?40h");
    assert_eq!(feed(&mut term, "\x1b[?3h"), [TO_132]);
    assert_eq!(feed(&mut term, "again\x1b[?3h"), []);
    assert!(lines(&term).iter().all(String::is_empty));
    assert_eq!(cursor(&term), (1, 1));
}

#[test]
fn a_window_that_is_not_the_modes_width_is_asked_to_be() {
    // xterm asks when the mode changes or the width is not the mode's.
    let mut term = Terminal::new(100, 8);
    term.screen_mut().set_window_ops(true);
    assert_eq!(feed(&mut term, "\x1b[?40h\x1b[?3l"), [TO_80]);
    assert_eq!(term.screen().cols(), 80);
}

#[test]
fn with_decncsm_the_contents_stay() {
    // esctest2: DECSCL_Level5_SupportsDECNCSM
    let mut term = term("\x1b[?40h\x1b[?95h\x1b[H1");
    assert!(term.screen().modes().keep_on_column_change);
    feed(&mut term, "\x1b[?3h");
    assert_eq!(term.screen().cols(), 132);
    assert_eq!(lines(&term)[0], "1");
    // The cursor still goes home.
    assert_eq!(cursor(&term), (1, 1));
}

#[test]
fn decncsm_does_not_exist_below_level_5() {
    // esctest2: DECSCL_Level4_SupportsDECSLRMDoesntSupportDECNCSM
    let mut term = term("\x1b[64;1\"p\x1b[?40h\x1b[?3l\x1b[?95h\x1b[H1");
    assert!(!term.screen().modes().keep_on_column_change);
    feed(&mut term, "\x1b[?3h");
    assert!(lines(&term).iter().all(String::is_empty));
}

#[test]
fn without_window_operations_the_mode_changes_but_the_width_does_not() {
    // The clearing and the mode are the terminal's; the window is the
    // application's, and it has not agreed to be resized.
    let mut term = Terminal::new(80, 8);
    let set = "\x1b[?40htext\x1b[2;3r\x1b[?69h\x1b[2;3s\x1b[5;5H";
    assert_eq!(feed(&mut term, &format!("{set}\x1b[?3h")), []);
    assert_eq!(term.screen().cols(), 80);
    assert!(term.screen().modes().column_132);
    assert!(lines(&term).iter().all(String::is_empty));
    // With no resize to do it for them, the margins and the cursor are
    // still put back by the mode itself.
    assert_eq!(term.screen().scroll_region(), (0, 7));
    assert_eq!(term.screen().margins(), (0, 79));
    assert_eq!(cursor(&term), (1, 1));
}

#[test]
fn a_full_reset_goes_back_to_80_columns_and_stays_allowed() {
    // esctest2: RIS_ResetDECCOLM. xterm keeps `?40` across resets, like a
    // setting, and uses it to decide whether to go back to 80 columns.
    let mut term = term("\x1b[?40h");
    feed(&mut term, "\x1b[?3h");
    assert_eq!(feed(&mut term, "\x1bc"), [TO_80]);
    assert_eq!(term.screen().cols(), 80);
    assert!(!term.screen().modes().column_132);
    assert!(term.screen().modes().allow_column_mode);
    // A reset from 80 columns asks for nothing.
    assert_eq!(feed(&mut term, "\x1bc"), []);
}

#[test]
fn a_full_reset_in_132_columns_that_are_no_longer_allowed_asks_for_nothing() {
    let mut term = term("\x1b[?40h");
    feed(&mut term, "\x1b[?3h\x1b[?40l");
    assert_eq!(feed(&mut term, "\x1bc"), []);
    assert_eq!(term.screen().cols(), 132);
}

#[test]
fn a_soft_reset_leaves_the_columns_and_the_permission() {
    let mut term = term("\x1b[?40h");
    feed(&mut term, "\x1b[?3h");
    term.advance(b"\x1b[!p");
    assert_eq!(term.screen_mut().take_window_requests(), []);
    assert_eq!(term.screen().cols(), 132);
    let modes = term.screen().modes();
    assert!(modes.allow_column_mode && modes.column_132);
}

#[test]
fn the_three_modes_can_be_asked_about() {
    let mut term = term("\x1b[?40h\x1b[?95h");
    feed(&mut term, "\x1b[?3h");
    term.advance(b"\x1b[?3$p\x1b[?40$p\x1b[?95$p");
    let replies = String::from_utf8(term.take_replies()).expect("ASCII");
    assert_eq!(replies, "\x1b[?3;1$y\x1b[?40;1$y\x1b[?95;1$y");
    // One at a time, so that no two can be mistaken for each other.
    feed(&mut term, "\x1b[?3l");
    term.advance(b"\x1b[?3$p\x1b[?40$p\x1b[?95$p");
    let replies = String::from_utf8(term.take_replies()).expect("ASCII");
    assert_eq!(replies, "\x1b[?3;2$y\x1b[?40;1$y\x1b[?95;1$y");
    feed(&mut term, "\x1b[?95l");
    term.advance(b"\x1b[?3$p\x1b[?40$p\x1b[?95$p");
    let replies = String::from_utf8(term.take_replies()).expect("ASCII");
    assert_eq!(replies, "\x1b[?3;2$y\x1b[?40;1$y\x1b[?95;2$y");
    feed(&mut term, "\x1b[?40l");
    term.advance(b"\x1b[?3$p\x1b[?40$p\x1b[?95$p");
    let replies = String::from_utf8(term.take_replies()).expect("ASCII");
    assert_eq!(replies, "\x1b[?3;2$y\x1b[?40;2$y\x1b[?95;2$y");
}
