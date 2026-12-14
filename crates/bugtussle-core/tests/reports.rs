//! Tests for the replies the terminal sends back to the program. The
//! formats are those of the xterm control-sequence documentation.

// Helper functions in an integration test are test code, but clippy's
// allow-expect-in-tests setting only covers `#[test]` functions themselves.
#![allow(clippy::expect_used)]

mod common;

use bugtussle_core::Terminal;
use bugtussle_core::screen::MAX_PENDING_REPLY_BYTES;
use common::{Event, parse};
use proptest::prelude::*;

/// Feed `input` to a 20x6 terminal and return its replies as text.
fn replies(input: &str) -> String {
    replies_at(20, 6, input)
}

fn replies_at(cols: usize, rows: usize, input: &str) -> String {
    let mut term = Terminal::new(cols, rows);
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

// --- Device status ----------------------------------------------------------

#[test]
fn status_report_says_ok() {
    assert_eq!(replies("\x1b[5n"), "\x1b[0n");
}

#[test]
fn cursor_position_report_is_one_based() {
    assert_eq!(replies("\x1b[6n"), "\x1b[1;1R");
    assert_eq!(replies("\x1b[3;7H\x1b[6n"), "\x1b[3;7R");
    assert_eq!(replies("ab\r\ncd\x1b[6n"), "\x1b[2;3R");
}

#[test]
fn cursor_position_report_with_a_pending_wrap_is_the_last_column() {
    assert_eq!(replies_at(5, 2, "abcde\x1b[6n"), "\x1b[1;5R");
}

#[test]
fn cursor_position_report_is_relative_in_origin_mode() {
    assert_eq!(replies("\x1b[3;5r\x1b[?6h\x1b[2;4H\x1b[6n"), "\x1b[2;4R");
    // Without origin mode the same cell is reported in screen coordinates.
    assert_eq!(replies("\x1b[3;5r\x1b[4;4H\x1b[6n"), "\x1b[4;4R");
}

#[test]
fn dec_cursor_position_report_carries_the_private_marker() {
    // DECXCPR adds the page, always 1, as a VT330 or later does.
    assert_eq!(replies("\x1b[3;7H\x1b[?6n"), "\x1b[?3;7;1R");
    assert_eq!(replies("\x1b[63\"p\x1b[3;7H\x1b[?6n"), "\x1b[?3;7;1R");
    assert_eq!(replies("\x1b[62\"p\x1b[3;7H\x1b[?6n"), "\x1b[?3;7R");
    assert_eq!(replies("\x1b[61\"p\x1b[3;7H\x1b[?6n"), "\x1b[?3;7R");
    // The plain report never has one.
    assert_eq!(replies("\x1b[3;7H\x1b[6n"), "\x1b[3;7R");
}

#[test]
fn unknown_status_requests_get_no_reply() {
    // (`?15n`, the printer's status, was here until it was given its
    // answer, "no printer".)
    assert_eq!(replies("\x1b[n\x1b[0n\x1b[7n\x1b[?5n\x1b[?16n"), "");
}

// --- Device attributes and version -----------------------------------------

#[test]
fn primary_device_attributes() {
    // A level-5 terminal with what BugTussle has of xterm's list: 132
    // columns (1), selective erase (6), horizontal scrolling (21), colour
    // (22) and rectangular editing (28). Not claimed: a printer (2),
    // user-defined keys (8), national character sets (9), the technical
    // set (15), a locator (16, 29), state interrogation (17), windows (18).
    let attributes = "\x1b[?65;1;6;21;22;28c";
    assert_eq!(replies("\x1b[c"), attributes);
    assert_eq!(replies("\x1b[0c"), attributes);
    assert_eq!(replies("\x1bZ"), attributes);
    assert_eq!(replies("\x1b[1c"), "");
    // The answer says what the terminal is, not the level it is set to.
    assert_eq!(replies("\x1b[62\"p\x1b[c"), attributes);
}

#[test]
fn secondary_device_attributes() {
    // A VT520 (64), as the terminal starts at level 5; the patch level of
    // the xterm the core is checked against, since programs that see
    // `TERM=xterm-256color` read this number as an xterm patch level (vim
    // asks the terminal for its key codes only when it is high enough); no
    // ROM cartridge.
    assert_eq!(replies("\x1b[>c"), "\x1b[>64;414;0c");
    assert_eq!(replies("\x1b[>0c"), "\x1b[>64;414;0c");
    assert_eq!(replies("\x1b[>1c"), "");
}

#[test]
fn version_report_names_the_terminal() {
    let expected = format!("\x1bP>|BugTussle {}\x1b\\", bugtussle_core::VERSION);
    assert_eq!(replies("\x1b[>q"), expected);
    assert_eq!(replies("\x1b[>0q"), expected);
    assert_eq!(replies("\x1b[>1q"), "");
}

#[test]
fn text_area_size_report() {
    assert_eq!(replies_at(80, 24, "\x1b[18t"), "\x1b[8;24;80t");
}

// --- Modes ------------------------------------------------------------------

#[test]
fn mode_requests_report_set_reset_and_unknown() {
    // Autowrap is on at power-up; bracketed paste is off.
    assert_eq!(replies("\x1b[?7$p"), "\x1b[?7;1$y");
    assert_eq!(replies("\x1b[?2004$p"), "\x1b[?2004;2$y");
    assert_eq!(replies("\x1b[?2004h\x1b[?2004$p"), "\x1b[?2004;1$y");
    assert_eq!(replies("\x1b[?7l\x1b[?7$p"), "\x1b[?7;2$y");
    // A mode this terminal does not have.
    assert_eq!(replies("\x1b[?31337$p"), "\x1b[?31337;0$y");
}

#[test]
fn every_tracked_private_mode_can_be_queried() {
    for mode in [
        1, 5, 6, 9, 12, 1000, 1002, 1003, 1004, 1006, 1007, 2004, 2026,
    ] {
        assert_eq!(
            replies(&format!("\x1b[?{mode}$p\x1b[?{mode}h\x1b[?{mode}$p")),
            format!("\x1b[?{mode};2$y\x1b[?{mode};1$y"),
            "mode {mode}"
        );
    }
    // Cursor visibility is the one that starts set.
    assert_eq!(
        replies("\x1b[?25$p\x1b[?25l\x1b[?25$p"),
        "\x1b[?25;1$y\x1b[?25;2$y"
    );
}

#[test]
fn alternate_screen_modes_report_which_screen_is_showing() {
    for mode in [47, 1047, 1049] {
        assert_eq!(
            replies(&format!("\x1b[?{mode}$p\x1b[?{mode}h\x1b[?1049$p")),
            format!("\x1b[?{mode};2$y\x1b[?1049;1$y"),
            "mode {mode}"
        );
    }
}

#[test]
fn ansi_mode_requests() {
    assert_eq!(replies("\x1b[4$p\x1b[4h\x1b[4$p"), "\x1b[4;2$y\x1b[4;1$y");
    assert_eq!(replies("\x1b[20$p"), "\x1b[20;2$y");
    // A number no standard gives a mode.
    assert_eq!(replies("\x1b[6$p"), "\x1b[6;0$y");
}

// --- DECRQSS ---------------------------------------------------------------

#[test]
fn request_status_string_for_sgr() {
    assert_eq!(replies("\x1bP$qm\x1b\\"), "\x1bP1$r0m\x1b\\");
    assert_eq!(
        replies("\x1b[1;4;31m\x1bP$qm\x1b\\"),
        "\x1bP1$r0;1;4;31m\x1b\\"
    );
    assert_eq!(
        replies("\x1b[2;3;4:3;5;7;8;9;53m\x1bP$qm\x1b\\"),
        "\x1bP1$r0;2;3;4:3;5;7;8;9;53m\x1b\\"
    );
    assert_eq!(
        replies("\x1b[92;104m\x1bP$qm\x1b\\"),
        "\x1bP1$r0;92;104m\x1b\\"
    );
    assert_eq!(
        replies("\x1b[38;5;200;48;2;1;2;3;58;5;9m\x1bP$qm\x1b\\"),
        "\x1bP1$r0;38:5:200;48:2::1:2:3;58:5:9m\x1b\\"
    );
}

#[test]
fn the_sgr_status_string_recreates_the_pen() {
    // Feeding the reported parameters to a fresh terminal gives the same pen.
    let inputs = [
        "\x1b[1;3;4:5;7;35;46m",
        "\x1b[38;2;10;20;30;48;5;99;58;2;1;2;3;9m",
        "\x1b[97;100;21;53m",
        "\x1b[m",
    ];
    for input in inputs {
        let mut term = Terminal::new(10, 2);
        term.advance(input.as_bytes());
        let pen = term.screen().pen();
        term.advance(b"\x1bP$qm\x1b\\");
        let reply = String::from_utf8(term.take_replies()).unwrap();
        let setting = reply
            .strip_prefix("\x1bP1$r")
            .and_then(|rest| rest.strip_suffix("\x1b\\"))
            .expect("a valid DECRQSS reply");
        let mut fresh = Terminal::new(10, 2);
        fresh.advance(format!("\x1b[{setting}").as_bytes());
        assert_eq!(
            fresh.screen().pen(),
            pen,
            "{input:?} reported as {setting:?}"
        );
    }
}

#[test]
fn request_status_string_for_margins_and_cursor_style() {
    assert_eq!(replies("\x1bP$qr\x1b\\"), "\x1bP1$r1;6r\x1b\\");
    assert_eq!(replies("\x1b[2;4r\x1bP$qr\x1b\\"), "\x1bP1$r2;4r\x1b\\");
    assert_eq!(replies("\x1bP$q q\x1b\\"), "\x1bP1$r0 q\x1b\\");
    assert_eq!(replies("\x1b[4 q\x1bP$q q\x1b\\"), "\x1bP1$r4 q\x1b\\");
}

#[test]
fn request_status_string_for_an_unknown_setting_says_invalid() {
    assert_eq!(replies("\x1bP$qz\x1b\\"), "\x1bP0$r\x1b\\");
    assert_eq!(replies("\x1bP$q\x1b\\"), "\x1bP0$r\x1b\\");
    assert_eq!(replies("\x1bP$qmmmmmmmmmmmm\x1b\\"), "\x1bP0$r\x1b\\");
}

#[test]
fn other_device_control_strings_get_no_reply() {
    // Sixel graphics and XTSETTCAP. (XTGETTCAP, `+q`, was here until it
    // was given an answer.)
    assert_eq!(replies("\x1bPqsixel data\x1b\\\x1bP+p544e=31\x1b\\"), "");
}

// --- Cursor style ---------------------------------------------------------

#[test]
fn cursor_style_is_tracked() {
    let mut term = Terminal::new(10, 2);
    assert_eq!(term.screen().cursor_style(), 0);
    term.advance(b"\x1b[5 q");
    assert_eq!(term.screen().cursor_style(), 5);
    term.advance(b"\x1b[9 q");
    assert_eq!(
        term.screen().cursor_style(),
        5,
        "out-of-range styles are ignored"
    );
    term.advance(b"\x1b[ q");
    assert_eq!(term.screen().cursor_style(), 0);
    term.advance(b"\x1b[2 q\x1bc");
    assert_eq!(
        term.screen().cursor_style(),
        0,
        "a full reset restores the default"
    );
}

// --- Safety -----------------------------------------------------------------

#[test]
fn nothing_the_program_wrote_is_ever_echoed_back() {
    // Title reports, icon reports, answerback, and the window reports other
    // than the size in cells: none of them is answered.
    let hostile = "\x1b]2;rm -rf ~\x07\x1b[21t\x1b[20t\x1b[19t\x1b[14t\x1b[13t\x1b[11t\x05";
    assert_eq!(replies(hostile), "");
}

#[test]
fn replies_wait_until_taken_and_come_out_in_order() {
    let mut term = Terminal::new(10, 2);
    term.advance(b"\x1b[5n");
    term.advance(b"x\x1b[6n");
    assert_eq!(term.screen().replies(), b"\x1b[0n\x1b[1;2R");
    assert_eq!(term.take_replies(), b"\x1b[0n\x1b[1;2R");
    assert_eq!(term.take_replies(), b"");
    // A reset does not swallow replies already owed.
    term.advance(b"\x1b[5n\x1bc");
    assert_eq!(term.take_replies(), b"\x1b[0n");
}

#[test]
fn a_flood_of_requests_cannot_grow_the_reply_buffer_without_bound() {
    let mut term = Terminal::new(10, 2);
    let flood = "\x1b[5n".repeat(100_000);
    term.advance(flood.as_bytes());
    let pending = term.screen().replies().len();
    assert!(pending <= MAX_PENDING_REPLY_BYTES);
    assert!(
        pending > MAX_PENDING_REPLY_BYTES - 8,
        "the buffer fills before it stops"
    );
    // Whole replies only: nothing is cut in half.
    assert_eq!(pending % 4, 0);
    // Once drained, requests are answered again.
    term.take_replies();
    term.advance(b"\x1b[5n");
    assert_eq!(term.take_replies(), b"\x1b[0n");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// Whatever the program sends, the replies are complete, well-formed
    /// control sequences made only of printable ASCII: never text to be
    /// typed into the shell, never a sequence cut short.
    #[test]
    fn replies_are_always_well_formed(
        pieces in prop::collection::vec(
            prop_oneof![
                3 => prop::sample::select(vec![
                    "\x1b[5n", "\x1b[6n", "\x1b[?6n", "\x1b[c", "\x1b[>c", "\x1b[>q", "\x1bZ",
                    "\x1b[18t", "\x1b[21t", "\x1b[?7$p", "\x1b[?2026$p", "\x1b[4$p",
                    "\x1bP$qm\x1b\\", "\x1bP$qr\x1b\\", "\x1bP$q q\x1b\\", "\x1bP$q", "\x1b\\",
                    "\x1b[?6h", "\x1b[2;4r", "\x1b[1;38;5;9m", "\x1b[3 q", "\x1bc", "\x18",
                    "\x1b]4;1;?\x07", "\x1b]4;0;?;255;?\x1b\\", "\x1b]10;?;?;?\x07", "\x1b]11;?\x1b\\",
                    "\x1b]4;1;#123456\x07", "\x1b]12;rgb:f/0/f\x07", "\x1b]104\x07", "\x1b]4;1;?",
                ]).prop_map(|s| s.as_bytes().to_vec()),
                2 => prop::collection::vec(any::<u8>(), 1..8),
                1 => "[a-z\r\n]{1,6}".prop_map(String::into_bytes),
            ],
            0..80,
        ),
        size in (1usize..20, 1usize..8),
    ) {
        let mut term = Terminal::new(size.0, size.1);
        for piece in &pieces {
            term.advance(piece);
        }
        let replies = term.take_replies();
        // BEL is allowed only as the end of an OSC reply to a question that
        // itself ended with BEL; the walk below rejects it anywhere else.
        prop_assert!(
            replies
                .iter()
                .all(|byte| matches!(*byte, 0x07 | 0x1B) || (0x20..0x7F).contains(byte))
        );
        let events = parse(&replies);
        let mut inside_string = false;
        for event in &events {
            match event {
                Event::Csi { ignore: false, .. } => prop_assert!(!inside_string),
                Event::Hook { ignore: false, .. } => {
                    prop_assert!(!inside_string);
                    inside_string = true;
                }
                Event::Put(_) => prop_assert!(inside_string),
                Event::Unhook => inside_string = false,
                Event::Osc { data, .. } => {
                    prop_assert!(!inside_string);
                    prop_assert!(data.iter().all(|byte| (0x20..0x7F).contains(byte)));
                }
                // The backslash of the string terminator.
                Event::Esc { byte: b'\\', .. } => prop_assert!(!inside_string),
                other => prop_assert!(false, "unexpected {:?} in replies", other),
            }
        }
        prop_assert!(!inside_string, "a reply was cut short");
    }
}
