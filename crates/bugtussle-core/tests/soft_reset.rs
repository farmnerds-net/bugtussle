//! DECSTR, the soft reset (`CSI ! p`), and what a reset does to colours.
//! The list of what is reset is xterm's (patch 414, `ReallyReset` in
//! `charproc.c`). Where a test restates a case from the esctest2
//! conformance suite, it names it.

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{Color, Dynamic, Modes, Rgb, Style, Theme};

const DECSTR: &str = "\x1b[!p";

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

// --- What stays ----------------------------------------------------------------

#[test]
fn the_cursor_stays_where_it_is() {
    // esctest2: DECSTR_CursorStaysPut
    let term = term(20, 8, &format!("\x1b[6;5H{DECSTR}"));
    assert_eq!(cursor(&term), (5, 6));
}

#[test]
fn the_screen_and_the_scrollback_are_untouched() {
    let term = term(6, 2, &format!("one\r\ntwo\r\nthree{DECSTR}"));
    assert_eq!(lines(&term), ["two", "three"]);
    assert_eq!(term.screen().scrollback().len(), 1);
}

#[test]
fn a_soft_reset_does_not_leave_the_alternate_screen() {
    let mut term = term(6, 2, &format!("main\x1b[?1049h\x1b[Halt{DECSTR}"));
    assert!(term.screen().is_alternate());
    assert_eq!(lines(&term), ["alt", ""]);
    term.advance(b"\x1b[?1049l");
    assert_eq!(lines(&term), ["main", ""]);
}

#[test]
fn settings_outside_the_soft_reset_keep_their_values() {
    // Mouse reporting, focus events, bracketed paste, reverse video,
    // new-line mode, tab stops and the title are only reset by `ESC c`.
    let set = "\x1b[?1000h\x1b[?1006h\x1b[?1004h\x1b[?2004h\x1b[?5h\x1b[20h\x1b[3g\x1b]2;title\x07";
    let term = term(20, 4, &format!("{set}{DECSTR}"));
    let modes = term.screen().modes();
    assert!(modes.mouse_normal && modes.mouse_sgr);
    assert!(modes.focus_events && modes.bracketed_paste);
    assert!(modes.reverse_video && modes.linefeed_newline);
    assert_eq!(term.screen().tab_stops().count(), 0);
    assert_eq!(term.screen().title(), "title");
}

#[test]
fn an_open_hyperlink_stays_open() {
    // A soft reset clears the rendition, and a hyperlink is not rendition:
    // SGR 0 does not close one either.
    let term = term(20, 4, &format!("\x1b]8;;http://x\x1b\\a{DECSTR}b"));
    assert!(term.screen().hyperlink().is_some());
    assert!(
        term.screen()
            .cell(0, 1)
            .and_then(|cell| cell.link())
            .is_some()
    );
}

// --- What is reset --------------------------------------------------------------

#[test]
fn the_modes_it_covers_go_back_to_their_power_on_values() {
    let set = "\x1b[?25l\x1b[?12h\x1b[?6h\x1b[?7l\x1b[4h\x1b[?1h\x1b=\x1b[?69h";
    let before = term(20, 4, set);
    let modes = before.screen().modes();
    assert!(!modes.cursor_visible && modes.cursor_blink && modes.origin);
    assert!(!modes.autowrap && modes.insert && modes.application_cursor_keys);
    assert!(modes.application_keypad && modes.left_right_margins);

    let after = term(20, 4, &format!("{set}{DECSTR}"));
    assert_eq!(*after.screen().modes(), Modes::default());
}

#[test]
fn insert_mode_is_off_afterwards() {
    // esctest2: DECSTR_IRM
    let term = term(10, 2, &format!("\x1b[4h{DECSTR}\x1b[Ha\x1b[Hb"));
    assert_eq!(lines(&term), ["b", ""]);
}

#[test]
fn autowrap_is_on_afterwards() {
    // esctest2: DECSTR_DECAWM. xterm starts with autowrap on, and a soft
    // reset goes back to how it started.
    let term = term(10, 3, &format!("\x1b[?7l{DECSTR}\x1b[1;9Hxxx"));
    assert_eq!(cursor(&term), (2, 2));
}

#[test]
fn the_scroll_region_is_the_whole_screen_afterwards() {
    // esctest2: DECSTR_STBM
    let term = term(10, 8, &format!("\x1b[3;4r{DECSTR}\x1b[4;1H\r\n"));
    assert_eq!(term.screen().scroll_region(), (0, 7));
    assert_eq!(cursor(&term), (1, 5));
}

#[test]
fn the_left_and_right_margins_and_their_mode_are_gone_afterwards() {
    // esctest2: DECSTR_DECLRMM
    let mut term = term(20, 8, &format!("\x1b[?69h\x1b[5;6s{DECSTR}\x1b[5;5Hab"));
    assert_eq!(term.screen().margins(), (0, 19));
    assert_eq!(cursor(&term), (7, 5));
    // With the mode off, `CSI s` saves the cursor again.
    term.advance(b"\x1b[2;3s\x1b[H\x1b[u");
    assert_eq!(term.screen().margins(), (0, 19));
    assert_eq!(cursor(&term), (7, 5));
}

#[test]
fn origin_mode_is_off_afterwards() {
    // esctest2: DECSTR_DECOM. With origin mode still on, the X would land
    // inside the margins set after the reset.
    let input = format!("\x1b[3;4r\x1b[?6h{DECSTR}\x1b[?69h\x1b[3;4s\x1b[4;5r\x1b[HX");
    let term = term(10, 8, &input);
    assert_eq!(term.screen().cell(0, 0).map(|cell| cell.base()), Some('X'));
}

#[test]
fn the_rendition_is_normal_afterwards() {
    let term = term(
        10,
        2,
        &format!("\x1b[1;3;4;5;7;8;9;53;31;42;58;5;3m{DECSTR}x"),
    );
    assert_eq!(term.screen().pen(), Style::default());
    let cell = term.screen().cell(0, 0).expect("cell");
    assert_eq!(cell.style, Style::default());
    assert_eq!(cell.style.fg, Color::Default);
}

#[test]
fn line_drawing_is_off_in_both_character_sets_afterwards() {
    // G0 and G1 both designated as line drawing, G1 shifted in.
    let mut term = term(10, 2, &format!("\x1b(0\x1b)0\x0e{DECSTR}q"));
    assert_eq!(lines(&term)[0], "q");
    // Shifting to G1 still gives ASCII: the designation was reset too.
    term.advance(b"\x0eq");
    assert_eq!(lines(&term)[0], "qq");
}

#[test]
fn the_first_character_set_is_the_one_in_use_afterwards() {
    // The second set was shifted in before the reset. Making it line
    // drawing again afterwards changes nothing on screen unless the shift
    // survived.
    let term = term(10, 2, &format!("\x1b)0\x0e{DECSTR}\x1b)0q"));
    assert_eq!(lines(&term)[0], "q");
}

#[test]
fn the_cursor_shape_is_the_default_afterwards() {
    let term = term(10, 2, &format!("\x1b[5 q{DECSTR}"));
    assert_eq!(term.screen().cursor_style(), 0);
}

#[test]
fn the_saved_cursor_is_the_home_position_with_everything_reset() {
    // esctest2: DECSTR_DECSC
    let saved = "\x1b[6;5H\x1b[1;31m\x1b(0\x1b[?6h\x1b7";
    let mut term = term(20, 8, &format!("{saved}\x1b[3;3H{DECSTR}\x1b8"));
    assert_eq!(cursor(&term), (1, 1));
    assert_eq!(term.screen().pen(), Style::default());
    assert!(!term.screen().modes().origin);
    term.advance(b"q");
    assert_eq!(lines(&term)[0], "q");
}

#[test]
fn each_screen_has_its_own_saved_cursor_and_only_the_showing_one_is_reset() {
    let input = format!("\x1b[4;4H\x1b7\x1b[?47h\x1b[2;2H\x1b7{DECSTR}\x1b8");
    let mut term = term(20, 8, &input);
    assert_eq!(
        cursor(&term),
        (1, 1),
        "the alternate screen's saved cursor was reset"
    );
    term.advance(b"\x1b[?47l\x1b8");
    assert_eq!(
        cursor(&term),
        (4, 4),
        "the primary screen's saved cursor was not"
    );
}

#[test]
fn a_wrap_pending_at_the_last_column_is_still_pending() {
    // xterm's soft reset does not touch the pending wrap.
    let term = term(4, 3, &format!("abcd{DECSTR}e"));
    assert_eq!(lines(&term), ["abcd", "e", ""]);
}

#[test]
fn a_wrap_pending_at_a_margin_that_is_gone_is_dropped() {
    // The margin the wrap was waiting at no longer exists, so the next
    // character goes on along the line.
    let term = term(8, 3, &format!("\x1b[?69h\x1b[1;4sabcd{DECSTR}e"));
    assert_eq!(lines(&term), ["abce", "", ""]);
    assert_eq!(cursor(&term), (5, 1));
}

#[test]
fn the_checksum_form_goes_back_to_the_applications() {
    let mut term = term(10, 2, &format!("\x1b[5#y{DECSTR}"));
    assert_eq!(term.screen().checksum_extension(), 0);
    term.screen_mut().set_checksum_extension(23);
    term.advance(format!("\x1b[1#y{DECSTR}").as_bytes());
    assert_eq!(term.screen().checksum_extension(), 23);
}

#[test]
fn parameters_are_ignored_and_other_sequences_ending_in_p_are_not_resets() {
    let set = "\x1b[4h";
    for reset in ["\x1b[!p", "\x1b[0!p", "\x1b[7;8!p"] {
        let term = term(10, 2, &format!("{set}{reset}"));
        assert!(!term.screen().modes().insert, "{reset:?}");
    }
    for other in ["\x1b[p", "\x1b[?!p", "\x1b[!q", "\x1b[\"p", "\x1b[$p"] {
        let term = term(10, 2, &format!("{set}{other}"));
        assert!(term.screen().modes().insert, "{other:?}");
    }
}

#[test]
fn the_reports_agree_with_the_reset() {
    let set = "\x1b[?6h\x1b[?7l\x1b[4h\x1b[?69h\x1b[2;3r\x1b[1m";
    let mut term = term(20, 8, &format!("{set}{DECSTR}"));
    term.advance(b"\x1b[?6$p\x1b[?7$p\x1b[4$p\x1b[?69$p\x1bP$qr\x1b\\\x1bP$qm\x1b\\");
    let replies = String::from_utf8(term.take_replies()).expect("ASCII");
    assert_eq!(
        replies,
        "\x1b[?6;2$y\x1b[?7;1$y\x1b[4;2$y\x1b[?69;2$y\x1bP1$r1;8r\x1b\\\x1bP1$r0m\x1b\\"
    );
}

// --- Colours on reset ------------------------------------------------------------

/// Change palette entries 1 and 200 and all three dynamic colours.
const RECOLOUR: &str =
    "\x1b]4;1;#0000ff;200;#010203\x07\x1b]10;#111111\x07\x1b]11;#222222\x07\x1b]12;#333333\x07";

#[test]
fn both_resets_put_the_palette_back_and_leave_the_dynamic_colours() {
    // xterm resets the numbered colours on a soft and on a full reset
    // (`ResetAnsiColorRequest` in `ReallyReset`), and neither touches the
    // text, background and cursor colours.
    for reset in [DECSTR, "\x1bc"] {
        let term = term(10, 2, &format!("{RECOLOUR}{reset}"));
        let palette = term.screen().palette();
        assert_eq!(palette.color(1), Theme::GRUVBOX_DARK.ansi[1], "{reset:?}");
        assert_eq!(
            palette.color(200),
            Theme::GRUVBOX_DARK.indexed(200),
            "{reset:?}"
        );
        assert_eq!(
            palette.dynamic(Dynamic::Foreground),
            Rgb::new(0x11, 0x11, 0x11),
            "{reset:?}"
        );
        assert_eq!(
            palette.dynamic(Dynamic::Background),
            Rgb::new(0x22, 0x22, 0x22),
            "{reset:?}"
        );
        assert_eq!(
            palette.dynamic(Dynamic::Cursor),
            Rgb::new(0x33, 0x33, 0x33),
            "{reset:?}"
        );
    }
}
