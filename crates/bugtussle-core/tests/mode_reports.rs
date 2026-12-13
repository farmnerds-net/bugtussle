//! DECRQM answers for modes beyond the ones a program can simply toggle,
//! the modes added for them, and the DECRQSS strings that report sizes and
//! the status line. The answers are xterm's (patch 414, `do_ansi_rqm` and
//! `do_dec_rqm` in `misc.c`) wherever BugTussle has the thing asked about.

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{Dimension, WindowRequest};

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(20, 6);
    term.advance(input.as_bytes());
    term
}

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

/// The value DECRQM reports for an ANSI mode after `setup`.
fn ansi(setup: &str, mode: u16) -> u8 {
    value(setup, "", mode)
}

/// The value DECRQM reports for a DEC private mode after `setup`.
fn dec(setup: &str, mode: u16) -> u8 {
    value(setup, "?", mode)
}

fn value(setup: &str, marker: &str, mode: u16) -> u8 {
    let mut term = term(setup);
    let reply = replies(&mut term, &format!("\x1b[{marker}{mode}$p"));
    let prefix = format!("\x1b[{marker}{mode};");
    reply
        .strip_prefix(&prefix)
        .and_then(|rest| rest.strip_suffix("$y"))
        .and_then(|digit| digit.parse().ok())
        .unwrap_or_else(|| panic!("not a mode report for {marker}{mode}: {reply:?}"))
}

const SET: u8 = 1;
const RESET: u8 = 2;
const ALWAYS_RESET: u8 = 4;
const UNKNOWN: u8 = 0;

// --- ANSI modes ---------------------------------------------------------------

#[test]
fn ansi_modes_no_terminal_like_this_has_are_permanently_reset() {
    // esctest2: DECRQM_ANSI_GATM, _SRTM, _VEM, _HEM, _PUM, _FEAM, _FETM,
    // _MATM, _TTM, _SATM, _TSM, _EBM
    for mode in [1, 5, 7, 10, 11, 13, 14, 15, 16, 17, 18, 19] {
        assert_eq!(ansi("", mode), ALWAYS_RESET, "mode {mode}");
        // And trying to set one changes nothing.
        assert_eq!(
            ansi(&format!("\x1b[{mode}h"), mode),
            ALWAYS_RESET,
            "mode {mode}"
        );
    }
}

#[test]
fn control_representation_mode_is_reset_and_stays_reset() {
    // xterm reports CRM as "reset" rather than "permanently reset".
    assert_eq!(ansi("", 3), RESET);
    assert_eq!(ansi("\x1b[3h", 3), RESET);
}

#[test]
fn the_keyboard_lock_can_be_set_and_reset() {
    // esctest2: DECRQM_ANSI_KAM
    assert_eq!(ansi("", 2), RESET);
    assert_eq!(ansi("\x1b[2h", 2), SET);
    assert_eq!(ansi("\x1b[2h\x1b[2l", 2), RESET);
    assert!(term("\x1b[2h").screen().modes().keyboard_locked);
}

#[test]
fn send_receive_mode_starts_set_and_can_be_reset() {
    // esctest2: DECRQM_ANSI_SRM. Set means no local echo, the normal state.
    assert_eq!(ansi("", 12), SET);
    assert_eq!(ansi("\x1b[12l", 12), RESET);
    assert_eq!(ansi("\x1b[12l\x1b[12h", 12), SET);
    assert!(!term("\x1b[12l").screen().modes().send_receive);
}

#[test]
fn ansi_modes_nobody_defined_are_not_recognised() {
    for mode in [0, 6, 8, 9, 21, 22, 99] {
        assert_eq!(ansi("", mode), UNKNOWN, "mode {mode}");
    }
}

// --- DEC private modes --------------------------------------------------------

#[test]
fn smooth_scroll_and_the_backarrow_key_can_be_set_and_reset() {
    // esctest2: DECRQM_DEC_DECSCLM, DECRQM_DEC_DECBKM
    for mode in [4, 67] {
        assert_eq!(dec("", mode), RESET, "mode {mode}");
        assert_eq!(dec(&format!("\x1b[?{mode}h"), mode), SET, "mode {mode}");
        assert_eq!(
            dec(&format!("\x1b[?{mode}h\x1b[?{mode}l"), mode),
            RESET,
            "mode {mode}"
        );
    }
    assert!(term("\x1b[?4h").screen().modes().smooth_scroll);
    assert!(term("\x1b[?67h").screen().modes().backarrow_sends_backspace);
}

#[test]
fn the_numeric_keypad_mode_is_the_application_keypad_under_another_name() {
    // esctest2: DECRQM_DEC_DECNKM. DECNKM (?66) and DECKPAM (ESC =) are one
    // switch in xterm.
    assert_eq!(dec("", 66), RESET);
    assert_eq!(dec("\x1b[?66h", 66), SET);
    assert!(term("\x1b[?66h").screen().modes().application_keypad);
    assert_eq!(dec("\x1b=", 66), SET);
    assert_eq!(dec("\x1b=\x1b>", 66), RESET);
    assert!(!term("\x1b=\x1b[?66l").screen().modes().application_keypad);
}

#[test]
fn the_tab_fix_for_old_curses_can_be_set_and_reset() {
    assert_eq!(dec("", 41), RESET);
    assert_eq!(dec("\x1b[?41h", 41), SET);
    assert_eq!(dec("\x1b[?41h\x1b[?41l", 41), RESET);
}

#[test]
fn dec_modes_for_hardware_this_is_not_are_permanently_reset() {
    // esctest2: DECRQM_DEC_DECHCCM, and the rest of the family xterm
    // answers the same way: autorepeat, line transmit, edit keys, page and
    // cursor coupling, keyboard usage, rate limiting.
    for mode in [8, 11, 13, 14, 16, 53, 59, 60, 61, 64, 68, 73] {
        assert_eq!(dec("", mode), ALWAYS_RESET, "mode {mode}");
        assert_eq!(
            dec(&format!("\x1b[?{mode}h"), mode),
            ALWAYS_RESET,
            "mode {mode}"
        );
    }
}

#[test]
fn modes_for_things_bugtussle_does_not_have_are_not_recognised() {
    // A printer (?18, ?19), national replacement character sets (?42) and
    // a Hebrew keyboard (?35). xterm has them and lets them be toggled;
    // saying "not recognised" is the true answer here.
    for mode in [18, 19, 35, 42] {
        assert_eq!(dec("", mode), UNKNOWN, "mode {mode}");
        assert_eq!(dec(&format!("\x1b[?{mode}h"), mode), UNKNOWN, "mode {mode}");
    }
}

// --- What the new modes do --------------------------------------------------------

#[test]
fn with_the_tab_fix_a_tab_after_the_last_column_wraps_first() {
    // esctest2: DECSET_MoreFix. Old curses wrote to the last column and
    // then sent a tab, expecting to be at the first stop of the next line.
    let filled = "x".repeat(20);
    let term = term(&format!("\x1b[?41h{filled}\t1"));
    let cursor = term.screen().cursor();
    assert_eq!((cursor.row, cursor.col), (1, 9));
    assert_eq!(term.screen().lines()[1], "        1");
}

#[test]
fn without_the_tab_fix_a_tab_after_the_last_column_stays_and_the_wrap_waits() {
    let filled = "x".repeat(20);
    let term = term(&format!("{filled}\t"));
    let cursor = term.screen().cursor();
    assert_eq!((cursor.row, cursor.col), (0, 19));
    // The wrap that was pending is still pending.
    let mut term = term;
    term.advance(b"2");
    assert_eq!(term.screen().lines()[1], "2");
}

#[test]
fn the_tab_fix_only_acts_when_a_wrap_is_pending_and_autowrap_is_on() {
    // An ordinary tab is an ordinary tab.
    let plain = term("\x1b[?41hab\tc");
    assert_eq!(plain.screen().lines()[0], "ab      c");
    // With autowrap off there is no wrap to take.
    let filled = "x".repeat(20);
    let unwrapped = term(&format!("\x1b[?41h\x1b[?7l{filled}\t"));
    let cursor = unwrapped.screen().cursor();
    assert_eq!((cursor.row, cursor.col), (0, 19));
}

#[test]
fn the_tab_fix_wraps_to_where_autowrap_would() {
    // Between left and right margins the wrap goes to the left margin, and
    // the tab starts from there: past the stop set at column 2, to the
    // right margin. (xterm starts the tab from the first column of the
    // screen here, which is not where its own autowrap goes.)
    let margins = "\x1b[2G\x1bH\x1b[?69h\x1b[3;8s";
    let term = term(&format!("\x1b[?41h{margins}\x1b[1;3Habcdef\tz"));
    assert_eq!(term.screen().lines()[0], "  abcdef");
    assert_eq!(term.screen().lines()[1], "       z");
}

#[test]
fn the_tab_fix_scrolls_at_the_bottom_of_the_screen() {
    let filled = "x".repeat(20);
    let term = term(&format!("\x1b[?41h\x1b[6;1H{filled}\tz"));
    assert_eq!(term.screen().lines()[5], "        z");
    assert_eq!(term.screen().scrollback().len(), 1);
}

// --- Resets ---------------------------------------------------------------------

#[test]
fn a_soft_reset_unlocks_the_keyboard_and_leaves_the_rest() {
    // xterm's soft reset clears KAM with the cursor-key and keypad modes.
    let set = "\x1b[2h\x1b[12l\x1b[?4h\x1b[?67h\x1b[?41h";
    let term = term(&format!("{set}\x1b[!p"));
    let modes = term.screen().modes();
    assert!(!modes.keyboard_locked);
    assert!(!modes.send_receive && modes.smooth_scroll);
    assert!(modes.backarrow_sends_backspace && modes.tab_wraps_first);
}

#[test]
fn a_full_reset_puts_them_all_back() {
    let set = "\x1b[2h\x1b[12l\x1b[?4h\x1b[?67h\x1b[?41h";
    let term = term(&format!("{set}\x1bc"));
    let modes = term.screen().modes();
    assert!(!modes.keyboard_locked && modes.send_receive);
    assert!(!modes.smooth_scroll && !modes.backarrow_sends_backspace && !modes.tab_wraps_first);
}

// --- DECRQSS: sizes and the status line -------------------------------------------

#[test]
fn lines_per_page_and_per_screen_report_the_rows() {
    // esctest2: DECRQSS_DECSLPP, DECRQSS_DECSNLS
    let mut term = term("");
    assert_eq!(replies(&mut term, "\x1bP$qt\x1b\\"), "\x1bP1$r6t\x1b\\");
    assert_eq!(replies(&mut term, "\x1bP$q*|\x1b\\"), "\x1bP1$r6*|\x1b\\");
    term.resize(20, 27);
    assert_eq!(replies(&mut term, "\x1bP$qt\x1b\\"), "\x1bP1$r27t\x1b\\");
    assert_eq!(replies(&mut term, "\x1bP$q*|\x1b\\"), "\x1bP1$r27*|\x1b\\");
}

#[test]
fn there_is_no_status_line_and_the_reports_say_so() {
    // esctest2: DECRQSS_DECSASD, DECRQSS_DECSSDT. 0 is "the main display"
    // and "no status line". Asking for a status line changes nothing.
    let mut term = term("\x1b[1$}\x1b[2$~");
    assert_eq!(replies(&mut term, "\x1bP$q$}\x1b\\"), "\x1bP1$r0$}\x1b\\");
    assert_eq!(replies(&mut term, "\x1bP$q$~\x1b\\"), "\x1bP1$r0$~\x1b\\");
    // And the sequences that would select one print nothing.
    assert!(term.screen().lines().iter().all(String::is_empty));
}

#[test]
fn decsnls_asks_the_application_for_that_many_rows() {
    let mut term = term("");
    term.screen_mut().set_window_ops(true);
    term.advance(b"\x1b[30*|");
    assert_eq!(
        term.screen_mut().take_window_requests(),
        [WindowRequest::ResizeCells {
            rows: Dimension::To(30),
            cols: Dimension::Keep
        }]
    );
    // xterm takes 1 to 255 lines.
    term.advance(b"\x1b[0*|\x1b[*|\x1b[256*|");
    assert_eq!(term.screen_mut().take_window_requests(), []);
    term.advance(b"\x1b[1*|\x1b[255*|");
    assert_eq!(term.screen_mut().take_window_requests().len(), 2);
}

#[test]
fn decsnls_needs_level_4_and_permission() {
    let mut term = term("");
    term.advance(b"\x1b[30*|");
    assert_eq!(term.screen_mut().take_window_requests(), [], "not allowed");
    term.screen_mut().set_window_ops(true);
    term.advance(b"\x1b[63\"p\x1b[30*|");
    assert_eq!(term.screen_mut().take_window_requests(), [], "level 3");
}
