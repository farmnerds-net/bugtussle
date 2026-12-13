//! Window operations (XTWINOPS, `CSI Ps ; Ps ; Ps t`), the title stack and
//! the title modes. The behaviour is xterm's (patch 414, `window_ops` in
//! `charproc.c`); what is allowed by default is the spec's.

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{
    Dimension, Fullscreen, MAX_WINDOW_REQUESTS, Maximize, WindowInfo, WindowRequest,
};
use proptest::prelude::*;

/// A window 30 pixels in from the corner of a 1920x1080 screen, with a
/// 10x20 pixel cell and a frame of 4 pixels at the sides and 24 above.
const INFO: WindowInfo = WindowInfo {
    iconified: false,
    position: (30, 40),
    text_position: (34, 64),
    window_size: (808, 528),
    text_size: (800, 500),
    screen_size: (1920, 1080),
    cell_size: (10, 20),
};

/// A terminal whose application allows everything and has a window.
fn open_terminal() -> Terminal {
    let mut term = Terminal::new(80, 25);
    let screen = term.screen_mut();
    screen.set_window_ops(true);
    screen.set_title_reports(true);
    screen.set_window_info(Some(INFO));
    term
}

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are UTF-8")
}

fn requests(term: &mut Terminal, input: &str) -> Vec<WindowRequest> {
    term.advance(input.as_bytes());
    term.screen_mut().take_window_requests()
}

fn titles(term: &Terminal) -> (&str, &str) {
    (term.screen().title(), term.screen().icon_name())
}

// --- What is allowed by default -------------------------------------------------

#[test]
fn by_default_a_program_cannot_touch_the_window() {
    let mut term = Terminal::new(80, 25);
    term.screen_mut().set_window_info(Some(INFO));
    assert!(!term.screen().window_ops());
    let asked = "\x1b[1t\x1b[2t\x1b[3;5;5t\x1b[4;100;100t\x1b[5t\x1b[6t\x1b[7t\x1b[8;10;10t\x1b[9;1t\x1b[10;1t\x1b[30t";
    assert_eq!(requests(&mut term, asked), []);
}

#[test]
fn by_default_a_program_cannot_learn_about_the_desktop_or_read_titles() {
    let mut term = Terminal::new(80, 25);
    term.screen_mut().set_window_info(Some(INFO));
    assert!(!term.screen().title_reports());
    let asked = "\x1b]2;secret\x07\x1b[11t\x1b[13t\x1b[13;2t\x1b[15t\x1b[19t\x1b[20t\x1b[21t";
    assert_eq!(replies(&mut term, asked), "");
}

#[test]
fn the_text_area_and_cell_sizes_are_always_reported() {
    let mut term = Terminal::new(80, 25);
    term.screen_mut().set_window_info(Some(INFO));
    assert_eq!(replies(&mut term, "\x1b[18t"), "\x1b[8;25;80t");
    assert_eq!(replies(&mut term, "\x1b[14t"), "\x1b[4;500;800t");
    assert_eq!(replies(&mut term, "\x1b[14;2t"), "\x1b[4;528;808t");
    assert_eq!(replies(&mut term, "\x1b[16t"), "\x1b[6;20;10t");
}

#[test]
fn without_a_window_only_the_size_in_cells_can_be_answered() {
    let mut term = Terminal::new(80, 25);
    term.screen_mut().set_window_ops(true);
    assert_eq!(term.screen().window_info(), None);
    assert_eq!(
        replies(
            &mut term,
            "\x1b[11t\x1b[13t\x1b[14t\x1b[15t\x1b[16t\x1b[19t\x1b[18t"
        ),
        "\x1b[8;25;80t"
    );
}

#[test]
fn the_size_in_cells_follows_a_resize() {
    let mut term = Terminal::new(80, 25);
    term.resize(132, 43);
    assert_eq!(replies(&mut term, "\x1b[18t"), "\x1b[8;43;132t");
}

// --- Requests -------------------------------------------------------------------

#[test]
fn each_operation_becomes_a_request_for_the_application() {
    let mut term = open_terminal();
    for (input, request) in [
        ("\x1b[1t", WindowRequest::Deiconify),
        ("\x1b[2t", WindowRequest::Iconify),
        ("\x1b[3;12;34t", WindowRequest::Move { x: 12, y: 34 }),
        ("\x1b[5t", WindowRequest::Raise),
        ("\x1b[6t", WindowRequest::Lower),
        ("\x1b[7t", WindowRequest::Refresh),
        ("\x1b[9;0t", WindowRequest::Maximize(Maximize::Restore)),
        ("\x1b[9t", WindowRequest::Maximize(Maximize::Restore)),
        ("\x1b[9;1t", WindowRequest::Maximize(Maximize::Both)),
        ("\x1b[9;2t", WindowRequest::Maximize(Maximize::Vertically)),
        ("\x1b[9;3t", WindowRequest::Maximize(Maximize::Horizontally)),
        ("\x1b[10;0t", WindowRequest::Fullscreen(Fullscreen::Off)),
        ("\x1b[10t", WindowRequest::Fullscreen(Fullscreen::Off)),
        ("\x1b[10;1t", WindowRequest::Fullscreen(Fullscreen::On)),
        ("\x1b[10;2t", WindowRequest::Fullscreen(Fullscreen::Toggle)),
        ("\x1b[10;7t", WindowRequest::Fullscreen(Fullscreen::Off)),
    ] {
        assert_eq!(requests(&mut term, input), [request], "{input:?}");
    }
    // An unknown way to maximise is not a request at all.
    assert_eq!(requests(&mut term, "\x1b[9;4t"), []);
}

#[test]
fn a_move_with_parts_left_out_goes_to_zero_there() {
    // esctest2: XtermWinops_MoveToXY_Defaults
    let mut term = open_terminal();
    assert_eq!(
        requests(&mut term, "\x1b[3;7t"),
        [WindowRequest::Move { x: 7, y: 0 }]
    );
    assert_eq!(
        requests(&mut term, "\x1b[3;;9t"),
        [WindowRequest::Move { x: 0, y: 9 }]
    );
    assert_eq!(
        requests(&mut term, "\x1b[3t"),
        [WindowRequest::Move { x: 0, y: 0 }]
    );
}

#[test]
fn a_size_left_out_keeps_and_a_zero_means_the_screen() {
    // esctest2: XtermWinops_ResizeChars_DefaultHeight, _ZeroHeight and the
    // pixel versions. xterm: "omitted parameters reuse the current height
    // or width; zero parameters use the display's height or width".
    use Dimension::{Keep, Screen, To};
    let mut term = open_terminal();
    for (tail, first, second) in [
        ("30;100", To(30), To(100)),
        (";100", Keep, To(100)),
        ("30", To(30), Keep),
        ("30;", To(30), Keep),
        ("", Keep, Keep),
        ("0;100", Screen, To(100)),
        ("30;0", To(30), Screen),
        ("0;0", Screen, Screen),
        (";0", Keep, Screen),
    ] {
        let sep = if tail.is_empty() { "" } else { ";" };
        assert_eq!(
            requests(&mut term, &format!("\x1b[8{sep}{tail}t")),
            [WindowRequest::ResizeCells {
                rows: first,
                cols: second
            }],
            "cells {tail:?}"
        );
        assert_eq!(
            requests(&mut term, &format!("\x1b[4{sep}{tail}t")),
            [WindowRequest::ResizePixels {
                height: first,
                width: second
            }],
            "pixels {tail:?}"
        );
    }
}

#[test]
fn a_bare_line_count_of_24_or_more_resizes_the_rows() {
    // DECSLPP. esctest2: XtermWinops_DECSLPP
    let mut term = open_terminal();
    for lines in [24u16, 25, 36, 48, 72, 144, 1000] {
        assert_eq!(
            requests(&mut term, &format!("\x1b[{lines}t")),
            [WindowRequest::ResizeCells {
                rows: Dimension::To(lines),
                cols: Dimension::Keep
            }],
            "{lines}"
        );
    }
    // Below 24 the numbers are other operations or nothing.
    assert_eq!(requests(&mut term, "\x1b[12t\x1b[17t\x1b[0t\x1b[t"), []);
}

#[test]
fn a_request_does_not_resize_anything_by_itself() {
    // The application decides. Until it does, the terminal is as it was.
    let mut term = open_terminal();
    term.advance(b"\x1b[8;10;40t");
    assert_eq!((term.screen().rows(), term.screen().cols()), (25, 80));
}

#[test]
fn requests_wait_in_order_and_are_handed_over_once() {
    let mut term = open_terminal();
    term.advance(b"\x1b[2t\x1b[5t");
    let waiting: Vec<_> = term.screen().pending_window_requests().copied().collect();
    assert_eq!(waiting, [WindowRequest::Iconify, WindowRequest::Raise]);
    assert_eq!(
        term.screen_mut().take_window_requests(),
        [WindowRequest::Iconify, WindowRequest::Raise]
    );
    assert_eq!(term.screen_mut().take_window_requests(), []);
}

#[test]
fn a_flood_of_requests_keeps_only_the_newest() {
    let mut term = open_terminal();
    for x in 0..(MAX_WINDOW_REQUESTS + 10) {
        term.advance(format!("\x1b[3;{x};0t").as_bytes());
    }
    let waiting = term.screen_mut().take_window_requests();
    assert_eq!(waiting.len(), MAX_WINDOW_REQUESTS);
    assert_eq!(waiting.first(), Some(&WindowRequest::Move { x: 10, y: 0 }));
    let last = u16::try_from(MAX_WINDOW_REQUESTS + 9).expect("small");
    assert_eq!(waiting.last(), Some(&WindowRequest::Move { x: last, y: 0 }));
}

#[test]
fn withdrawing_permission_drops_what_was_waiting() {
    let mut term = open_terminal();
    term.advance(b"\x1b[2t");
    term.screen_mut().set_window_ops(false);
    assert_eq!(term.screen_mut().take_window_requests(), []);
    term.screen_mut().set_window_ops(true);
    assert_eq!(term.screen_mut().take_window_requests(), []);
}

#[test]
fn a_full_reset_keeps_permissions_the_window_and_waiting_requests() {
    let mut term = open_terminal();
    assert_eq!(
        requests(&mut term, "\x1b[2t\x1bc"),
        [WindowRequest::Iconify]
    );
    assert!(term.screen().window_ops() && term.screen().title_reports());
    assert_eq!(term.screen().window_info(), Some(INFO));
    assert_eq!(replies(&mut term, "\x1b[14t"), "\x1b[4;500;800t");
}

// --- Reports that need permission -------------------------------------------------

#[test]
fn window_state_position_and_screen_size_are_reported_when_allowed() {
    let mut term = open_terminal();
    assert_eq!(replies(&mut term, "\x1b[11t"), "\x1b[1t");
    assert_eq!(replies(&mut term, "\x1b[13t"), "\x1b[3;30;40t");
    assert_eq!(replies(&mut term, "\x1b[13;2t"), "\x1b[3;34;64t");
    assert_eq!(replies(&mut term, "\x1b[15t"), "\x1b[5;1080;1920t");
    // 1080 / 20 rows by 1920 / 10 columns.
    assert_eq!(replies(&mut term, "\x1b[19t"), "\x1b[9;54;192t");
    term.screen_mut().set_window_info(Some(WindowInfo {
        iconified: true,
        ..INFO
    }));
    assert_eq!(replies(&mut term, "\x1b[11t"), "\x1b[2t");
}

#[test]
fn the_screen_in_cells_has_no_answer_before_cells_have_a_size() {
    let mut term = open_terminal();
    for cell_size in [(0, 20), (10, 0), (0, 0)] {
        term.screen_mut()
            .set_window_info(Some(WindowInfo { cell_size, ..INFO }));
        assert_eq!(replies(&mut term, "\x1b[19t"), "", "{cell_size:?}");
    }
}

// --- Title reports and title modes -----------------------------------------------

#[test]
fn titles_are_reported_when_allowed() {
    let mut term = open_terminal();
    term.advance("\x1b]2;window \u{e9}\x07\x1b]1;icon\x07".as_bytes());
    assert_eq!(replies(&mut term, "\x1b[21t"), "\x1b]lwindow \u{e9}\x1b\\");
    assert_eq!(replies(&mut term, "\x1b[20t"), "\x1b]Licon\x1b\\");
    // An empty title is still an answer.
    term.advance(b"\x1b]0;\x07");
    assert_eq!(
        replies(&mut term, "\x1b[21t\x1b[20t"),
        "\x1b]l\x1b\\\x1b]L\x1b\\"
    );
}

#[test]
fn a_reported_title_cannot_carry_controls() {
    // Whatever was sent as a title, the report holds no escape, bell or
    // line break that could end the reply early or act as a keypress.
    let mut term = open_terminal();
    term.advance(b"\x1b]2;a\x01b\x0dc\x7fd\x1b\\");
    let reply = replies(&mut term, "\x1b[21t");
    assert_eq!(reply, "\x1b]labcd\x1b\\");
}

#[test]
fn title_modes_switch_hex_on_and_off_for_setting_and_reporting() {
    // esctest2: the four SMTitle tests.
    let mut term = open_terminal();
    assert_eq!(term.screen().title_modes(), 0);
    // Set in hex, report plain.
    term.advance(b"\x1b[>0t\x1b]2;6162\x07\x1b]1;61\x07");
    assert_eq!(titles(&term), ("ab", "a"));
    assert_eq!(
        replies(&mut term, "\x1b[21t\x1b[20t"),
        "\x1b]lab\x1b\\\x1b]La\x1b\\"
    );
    // Set in hex, report in hex.
    term.advance(b"\x1b[>1t");
    assert_eq!(term.screen().title_modes(), 3);
    assert_eq!(
        replies(&mut term, "\x1b[21t\x1b[20t"),
        "\x1b]l6162\x1b\\\x1b]L61\x1b\\"
    );
    // Set plain, report in hex.
    term.advance("\x1b[>0T\x1b]0;\u{e9}z\x07".as_bytes());
    assert_eq!(titles(&term), ("\u{e9}z", "\u{e9}z"));
    assert_eq!(replies(&mut term, "\x1b[21t"), "\x1b]lC3A97A\x1b\\");
    // Both off again.
    term.advance(b"\x1b[>1T");
    assert_eq!(term.screen().title_modes(), 0);
    assert_eq!(replies(&mut term, "\x1b[21t"), "\x1b]l\u{e9}z\x1b\\");
}

#[test]
fn several_title_modes_can_be_given_at_once_and_none_means_the_default() {
    let mut term = open_terminal();
    term.advance(b"\x1b[>0;1t");
    assert_eq!(term.screen().title_modes(), 3);
    // Modes 2 and 3 choose UTF-8, which is all there is; they change nothing.
    term.advance(b"\x1b[>2;3T\x1b[>2;3t\x1b[>9t");
    assert_eq!(term.screen().title_modes(), 3);
    term.advance(b"\x1b[>T");
    assert_eq!(term.screen().title_modes(), 0);
    term.advance(b"\x1b[>0;1t\x1b[>t");
    assert_eq!(term.screen().title_modes(), 0);
}

#[test]
fn a_hex_title_that_is_not_hex_changes_nothing() {
    let mut term = open_terminal();
    term.advance(b"\x1b]2;kept\x07\x1b[>0t");
    for bad in ["616", "6g", "hello", "61 62"] {
        term.advance(format!("\x1b]2;{bad}\x07").as_bytes());
        assert_eq!(term.screen().title(), "kept", "{bad:?}");
    }
    // Upper and lower case digits both count, and nothing is still a title.
    term.advance(b"\x1b]2;4a4B\x07");
    assert_eq!(term.screen().title(), "JK");
    term.advance(b"\x1b]2;\x07");
    assert_eq!(term.screen().title(), "");
}

#[test]
fn a_hex_title_is_cleaned_like_any_other() {
    // 1B is ESC, 0A a line feed: decoded, then dropped as controls.
    let mut term = open_terminal();
    term.advance(b"\x1b[>0t\x1b]2;611B620A63\x07");
    assert_eq!(term.screen().title(), "abc");
}

#[test]
fn a_full_reset_puts_the_title_modes_back_and_a_soft_reset_does_not() {
    // esctest2: RIS_ResetTitleMode
    let mut term = open_terminal();
    term.advance(b"\x1b[>0;1t\x1b[!p");
    assert_eq!(term.screen().title_modes(), 3);
    term.advance(b"\x1bc");
    assert_eq!(term.screen().title_modes(), 0);
}

// --- The title stack ----------------------------------------------------------------

/// Set the window title and the icon name.
fn set(term: &mut Terminal, window: &str, icon: &str) {
    term.advance(format!("\x1b]2;{window}\x07\x1b]1;{icon}\x07").as_bytes());
}

#[test]
fn the_title_stack_needs_no_permission() {
    // It is state of ours and vim, among others, relies on it.
    let mut term = Terminal::new(80, 25);
    set(&mut term, "one", "uno");
    term.advance(b"\x1b[22t");
    set(&mut term, "two", "dos");
    term.advance(b"\x1b[23t");
    assert_eq!(titles(&term), ("one", "uno"));
}

#[test]
fn pushing_and_popping_can_be_for_the_title_the_icon_or_both() {
    // esctest2: XtermWinops_PushIconAndWindow_PopIcon and its siblings.
    for (pop, expected) in [
        ("0", ("one", "uno")),
        ("1", ("two", "uno")),
        ("2", ("one", "dos")),
    ] {
        let mut term = Terminal::new(80, 25);
        set(&mut term, "one", "uno");
        term.advance(b"\x1b[22;0t");
        set(&mut term, "two", "dos");
        term.advance(format!("\x1b[23;{pop}t").as_bytes());
        assert_eq!(titles(&term), expected, "pop {pop}");
    }
    for (push, expected) in [("1", ("two", "uno")), ("2", ("one", "dos"))] {
        let mut term = Terminal::new(80, 25);
        set(&mut term, "one", "uno");
        term.advance(format!("\x1b[22;{push}t").as_bytes());
        set(&mut term, "two", "dos");
        // Popping both restores only what that level holds.
        term.advance(b"\x1b[23;0t");
        assert_eq!(titles(&term), expected, "push {push}");
    }
}

#[test]
fn popping_an_empty_stack_changes_nothing() {
    let mut term = Terminal::new(80, 25);
    set(&mut term, "one", "uno");
    term.advance(b"\x1b[23t\x1b[23;1t\x1b[23;2t");
    assert_eq!(titles(&term), ("one", "uno"));
    // And the stack is not left with a negative depth.
    term.advance(b"\x1b[22t");
    set(&mut term, "two", "dos");
    term.advance(b"\x1b[23t");
    assert_eq!(titles(&term), ("one", "uno"));
}

#[test]
fn pops_come_back_in_reverse_order() {
    // esctest2: XtermWinops_PushMultiplePopMultiple_Window
    let mut term = Terminal::new(80, 25);
    for name in ["a", "b", "c"] {
        set(&mut term, name, name);
        term.advance(b"\x1b[22t");
    }
    set(&mut term, "top", "top");
    for name in ["c", "b", "a"] {
        term.advance(b"\x1b[23t");
        assert_eq!(titles(&term), (name, name));
    }
}

#[test]
fn a_level_holding_one_name_takes_the_other_from_below() {
    // esctest2: XtermWinops_PushIconThenWindowThenPopBoth. The icon is
    // pushed, then the title on top of it; one pop of both finds the title
    // on the top level and the icon on the one beneath.
    let mut term = Terminal::new(80, 25);
    set(&mut term, "one", "uno");
    term.advance(b"\x1b[22;1t\x1b[22;2t");
    set(&mut term, "two", "dos");
    term.advance(b"\x1b[23;0t");
    assert_eq!(titles(&term), ("one", "uno"));
}

#[test]
fn the_other_name_comes_from_the_nearest_level_below_not_from_above() {
    // Level 5 holds an icon name stored there directly, above everything
    // pushed. The pop of the title's level must find the icon name pushed
    // just beneath it, not that one.
    let mut term = Terminal::new(80, 25);
    set(&mut term, "far", "far");
    term.advance(b"\x1b[22;1;5t");
    set(&mut term, "one", "near");
    term.advance(b"\x1b[22;1t\x1b[22;2t");
    set(&mut term, "two", "dos");
    term.advance(b"\x1b[23;0t");
    assert_eq!(titles(&term), ("one", "near"));
}

#[test]
fn the_stack_holds_ten_levels_and_then_overwrites_the_oldest() {
    let mut term = Terminal::new(80, 25);
    for level in 0..12 {
        set(&mut term, &format!("t{level}"), "i");
        term.advance(b"\x1b[22;2t");
    }
    set(&mut term, "top", "i");
    // Twelve pops: the newest ten come back, then the two overwritten
    // levels give what replaced them and what was cleared on the way down.
    let mut seen = Vec::new();
    for _ in 0..12 {
        term.advance(b"\x1b[23;2t");
        seen.push(term.screen().title().to_owned());
    }
    assert_eq!(
        seen,
        [
            "t11", "t10", "t9", "t8", "t7", "t6", "t5", "t4", "t3", "t2", "t2", "t2"
        ]
    );
}

#[test]
fn a_third_parameter_names_a_level_to_store_or_read_without_moving_the_stack() {
    let mut term = Terminal::new(80, 25);
    set(&mut term, "kept", "kept");
    // Store into level 5 directly; the stack's depth does not change.
    term.advance(b"\x1b[22;0;5t");
    set(&mut term, "other", "other");
    term.advance(b"\x1b[23t");
    assert_eq!(titles(&term), ("other", "other"), "nothing was pushed");
    // Read level 5 as often as wanted.
    for _ in 0..2 {
        set(&mut term, "scratch", "scratch");
        term.advance(b"\x1b[23;0;5t");
        assert_eq!(titles(&term), ("kept", "kept"));
    }
    // Levels wrap at ten: level 15 is level 5.
    set(&mut term, "scratch", "scratch");
    term.advance(b"\x1b[23;2;15t");
    assert_eq!(titles(&term), ("kept", "scratch"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// Up to ten pushes of both names followed by as many pops give the
    /// names back in reverse, whatever happened in between.
    #[test]
    fn the_title_stack_is_a_stack(names in prop::collection::vec("[a-z]{1,6}", 1..=10)) {
        let mut term = Terminal::new(80, 25);
        for name in &names {
            set(&mut term, name, &name.to_uppercase());
            term.advance(b"\x1b[22t");
        }
        set(&mut term, "scratch", "scratch");
        for name in names.iter().rev() {
            term.advance(b"\x1b[23t");
            let upper = name.to_uppercase();
            prop_assert_eq!(titles(&term), (name.as_str(), upper.as_str()));
        }
    }

    /// Nothing a program sends makes a request or a guarded report appear
    /// while the application has not allowed them.
    #[test]
    fn nothing_gets_past_a_closed_door(
        codes in prop::collection::vec((0u16..40, prop::option::of(0u16..300), prop::option::of(0u16..300)), 1..20),
    ) {
        let mut term = Terminal::new(80, 25);
        term.screen_mut().set_window_info(Some(INFO));
        term.advance(b"\x1b]2;secret\x07");
        for (code, first, second) in codes {
            let part = |value: Option<u16>| value.map_or(String::new(), |v| v.to_string());
            term.advance(format!("\x1b[{code};{};{}t", part(first), part(second)).as_bytes());
        }
        prop_assert_eq!(term.screen().pending_window_requests().len(), 0);
        let replies = String::from_utf8(term.take_replies()).expect("UTF-8");
        prop_assert!(!replies.contains("secret"), "{:?}", replies);
        // Only the three open reports can have been answered.
        for reply in replies.split_inclusive('t') {
            prop_assert!(
                reply.starts_with("\x1b[4;") || reply.starts_with("\x1b[6;") || reply.starts_with("\x1b[8;"),
                "{:?}", reply
            );
        }
    }
}
