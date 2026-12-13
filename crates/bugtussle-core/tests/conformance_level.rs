//! DECSCL, the conformance level (`CSI Ps ; Ps " p`), and the features that
//! depend on the level. The behaviour is xterm's (patch 414, `CASE_DECSCL`
//! in `charproc.c`) set up as a VT520. Where a test restates a case from
//! the esctest2 conformance suite, it names it.

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::Modes;

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(20, 6);
    term.screen_mut().set_checksum_reports(true);
    term.advance(input.as_bytes());
    term
}

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

/// The cursor as (column, row), both counted from 1 as sequences count.
fn cursor(term: &Terminal) -> (usize, usize) {
    let cursor = term.screen().cursor();
    (cursor.col + 1, cursor.row + 1)
}

#[test]
fn the_terminal_starts_at_level_5() {
    let mut term = term("");
    assert_eq!(term.screen().conformance_level(), 5);
    // DECRQSS reports the level and 7-bit controls.
    assert_eq!(
        replies(&mut term, "\x1bP$q\"p\x1b\\"),
        "\x1bP1$r65;1\"p\x1b\\"
    );
}

#[test]
fn levels_61_to_65_are_accepted_and_nothing_else() {
    for (request, level) in [(61, 1), (62, 2), (63, 3), (64, 4), (65, 5)] {
        let term = term(&format!("\x1b[{request};1\"p"));
        assert_eq!(term.screen().conformance_level(), level, "{request}");
    }
    // Out of range, missing, or not a level at all: nothing changes,
    // including no reset.
    for request in ["60", "66", "0", "", "5", "650"] {
        let term = term(&format!("\x1b[4h\x1b[63\"p\x1b[4h\x1b[{request}\"p"));
        assert_eq!(term.screen().conformance_level(), 3, "{request:?}");
        assert!(term.screen().modes().insert, "{request:?} must not reset");
    }
}

#[test]
fn the_level_is_reported_whatever_was_asked_about_controls() {
    // Replies here are always 7-bit: a C1 control byte is not valid UTF-8.
    // So the second parameter is accepted and the report says 7-bit.
    for controls in ["", ";0", ";1", ";2"] {
        let mut term = term(&format!("\x1b[63{controls}\"p"));
        assert_eq!(
            replies(&mut term, "\x1bP$q\"p\x1b\\"),
            "\x1bP1$r63;1\"p\x1b\\",
            "{controls:?}"
        );
        // And a reply is still introduced by ESC [, not by a C1 byte.
        assert_eq!(replies(&mut term, "\x1b[6n"), "\x1b[1;1R");
    }
}

#[test]
fn changing_the_level_is_a_soft_reset() {
    // xterm follows the VT220 manual and DEC STD 070 here, not the later
    // manuals that say hard reset: the screen and the cursor stay.
    // Origin mode and the scroll region each home the cursor, so it is
    // placed last: row 2 of a region starting at row 2 is row 3.
    let set = "text\x1b[4h\x1b[?6h\x1b[2;3r\x1b[1m\x1b[?25l\x1b[2;4H";
    for level in [61, 63, 65] {
        let term = term(&format!("{set}\x1b[{level}\"p"));
        assert_eq!(*term.screen().modes(), Modes::default(), "{level}");
        assert_eq!(term.screen().scroll_region(), (0, 5), "{level}");
        assert!(!term.screen().pen().bold, "{level}");
        assert_eq!(term.screen().lines()[0], "text", "{level}");
        assert_eq!(cursor(&term), (4, 3), "{level}");
    }
}

#[test]
fn a_full_reset_goes_back_to_level_5_and_a_soft_reset_does_not() {
    let mut term = term("\x1b[62\"p\x1b[!p");
    assert_eq!(term.screen().conformance_level(), 2);
    term.advance(b"\x1bc");
    assert_eq!(term.screen().conformance_level(), 5);
}

#[test]
fn mode_requests_are_answered_from_level_3() {
    // esctest2: DECSCL_Level2DoesntSupportDECRQM,
    // DSCSCL_Level3_SupportsDECRQMDoesntSupportDECSLRM
    for (level, answered) in [(61, false), (62, false), (63, true), (64, true), (65, true)] {
        let mut term = term(&format!("\x1b[{level}\"p"));
        let reply = replies(&mut term, "\x1b[4$p\x1b[?7$p");
        let expected = if answered {
            "\x1b[4;2$y\x1b[?7;1$y"
        } else {
            ""
        };
        assert_eq!(reply, expected, "level {level}");
    }
}

#[test]
fn other_reports_do_not_depend_on_the_level() {
    let mut term = term("\x1b[61\"p");
    assert_eq!(
        replies(&mut term, "\x1b[6n\x1b[5n\x1b[18t"),
        "\x1b[1;1R\x1b[0n\x1b[8;6;20t"
    );
}

#[test]
fn left_and_right_margins_exist_from_level_4() {
    // esctest2: DSCSCL_Level3_SupportsDECRQMDoesntSupportDECSLRM. Below
    // level 4 the mode cannot be set, so `CSI 5 ; 6 s` saves the cursor
    // and "abc" runs on from column 5 to column 8.
    for (level, margins) in [
        (61, false),
        (62, false),
        (63, false),
        (64, true),
        (65, true),
    ] {
        let term = term(&format!("\x1b[{level}\"p\x1b[?69h\x1b[5;6s\x1b[1;5Habc"));
        assert_eq!(
            term.screen().modes().left_right_margins,
            margins,
            "level {level}"
        );
        let expected = if margins { (4, 5) } else { (0, 19) };
        assert_eq!(term.screen().margins(), expected, "level {level}");
        // With margins, "abc" wraps at column 6: a, b, then c on the next
        // line at column 5, leaving the cursor at 6.
        let column = if margins { 6 } else { 8 };
        assert_eq!(cursor(&term).0, column, "level {level}");
    }
}

#[test]
fn checksums_are_reported_from_level_4() {
    for (level, answered) in [(61, false), (63, false), (64, true), (65, true)] {
        let mut term = term(&format!("\x1b[{level}\"pa"));
        let reply = replies(&mut term, "\x1b[1;1;1;1;1;1*y");
        let expected = if answered { "\x1bP1!~FF9F\x1b\\" } else { "" };
        assert_eq!(reply, expected, "level {level}");
    }
}

#[test]
fn the_level_can_be_raised_again_from_level_1() {
    // A VT100 does not know DECSCL, but a later terminal set to level 1
    // still does, or there would be no way back.
    let term = term("\x1b[61\"p\x1b[65\"p");
    assert_eq!(term.screen().conformance_level(), 5);
}

#[test]
fn sequences_that_look_alike_do_not_set_the_level() {
    for other in [
        "\x1b[63p",
        "\x1b[63!p",
        "\x1b[63$p",
        "\x1b[?63\"p",
        "\x1b[63\"q",
    ] {
        let term = term(other);
        assert_eq!(term.screen().conformance_level(), 5, "{other:?}");
    }
}
