//! Tests for the operating system commands (OSC). Behaviour follows xterm's
//! control-sequence documentation; where a test restates a case from the
//! esctest2 conformance suite, it names it.

// Helper functions in an integration test are test code, but clippy's
// allow-expect-in-tests setting only covers `#[test]` functions themselves.
#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{MAX_PENDING_REPLY_BYTES, Rgb, Theme};
use proptest::prelude::*;

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(20, 6);
    term.advance(input.as_bytes());
    term
}

/// Feed `input` to a terminal and return its replies as text.
fn replies(input: &str) -> String {
    String::from_utf8(term(input).take_replies()).expect("replies are ASCII")
}

// --- OSC 4: the indexed palette ---------------------------------------------

#[test]
fn a_palette_entry_can_be_set_and_asked_for() {
    // esctest2 ChangeColor_RGB.
    assert_eq!(
        replies("\x1b]4;0;rgb:f0f0/f0f0/f0f0\x1b\\\x1b]4;0;?\x1b\\"),
        "\x1b]4;0;rgb:f0f0/f0f0/f0f0\x1b\\"
    );
    assert_eq!(
        replies("\x1b]4;0;rgb:8080/8080/8080\x1b\\\x1b]4;0;?\x1b\\"),
        "\x1b]4;0;rgb:8080/8080/8080\x1b\\"
    );
}

#[test]
fn hash_colours_are_padded_not_scaled() {
    // esctest2 ChangeColor_Hash3 and Hash9.
    assert_eq!(
        replies("\x1b]4;0;#fff\x1b\\\x1b]4;0;?\x1b\\"),
        "\x1b]4;0;rgb:f0f0/f0f0/f0f0\x1b\\"
    );
    assert_eq!(
        replies("\x1b]4;0;#800800800\x1b\\\x1b]4;0;?\x1b\\"),
        "\x1b]4;0;rgb:8080/8080/8080\x1b\\"
    );
}

#[test]
fn several_entries_can_be_set_and_asked_for_in_one_sequence() {
    // esctest2 ChangeColor_Multiple: two pairs in, two replies out, in order.
    assert_eq!(
        replies(
            "\x1b]4;0;rgb:f0f0/f0f0/f0f0;1;rgb:f0f0/0000/0000\x1b\\\
             \x1b]4;0;?;1;?\x1b\\"
        ),
        "\x1b]4;0;rgb:f0f0/f0f0/f0f0\x1b\\\x1b]4;1;rgb:f0f0/0000/0000\x1b\\"
    );
}

#[test]
fn an_untouched_entry_reports_the_theme_colour() {
    assert_eq!(
        replies("\x1b]4;1;?\x1b\\"),
        "\x1b]4;1;rgb:cccc/2424/1d1d\x1b\\"
    );
    assert_eq!(
        replies("\x1b]4;196;?\x1b\\"),
        "\x1b]4;196;rgb:ffff/0000/0000\x1b\\"
    );
    assert_eq!(
        replies("\x1b]4;255;?\x1b\\"),
        "\x1b]4;255;rgb:eeee/eeee/eeee\x1b\\"
    );
}

#[test]
fn a_reply_ends_the_way_the_question_did() {
    assert_eq!(
        replies("\x1b]4;16;?\x07"),
        "\x1b]4;16;rgb:0000/0000/0000\x07"
    );
    assert_eq!(
        replies("\x1b]4;16;?\x1b\\"),
        "\x1b]4;16;rgb:0000/0000/0000\x1b\\"
    );
    assert_eq!(replies("\x1b]11;?\x07"), "\x1b]11;rgb:2828/2828/2828\x07");
}

#[test]
fn a_bad_pair_is_skipped_and_the_rest_still_count() {
    let mut t = term("\x1b]4;256;#111111;x;#222222;-1;#333333;7;nonsense;2;#444444;3\x07");
    let palette = t.screen().palette();
    assert_eq!(palette.color(2), Rgb::new(0x44, 0x44, 0x44));
    assert_eq!(palette.color(7), Theme::GRUVBOX_DARK.ansi[7]);
    assert_eq!(palette.color(3), Theme::GRUVBOX_DARK.ansi[3]);
    // Exactly one entry changed.
    let changed = (0..=255u8)
        .filter(|&i| palette.color(i) != Theme::GRUVBOX_DARK.indexed(i))
        .count();
    assert_eq!(changed, 1);
    assert_eq!(t.take_replies(), b"");
}

#[test]
fn a_question_about_an_entry_that_does_not_exist_gets_no_answer() {
    assert_eq!(
        // 261 is the first number past the 256 colours and the five
        // special colours that follow them.
        replies("\x1b]4;261;?\x07\x1b]4;;?\x07\x1b]4;?\x07\x1b]4\x07\x1b]4;\x07"),
        ""
    );
}

#[test]
fn changing_a_palette_entry_leaves_the_cells_alone() {
    // Cells keep the index; the palette decides what it looks like.
    let t = term("\x1b[31mred\x1b]4;1;#0000ff\x07");
    let cell = t.screen().cell(0, 0).expect("cell exists");
    assert_eq!(cell.style.fg, bugtussle_core::screen::Color::Indexed(1));
    assert_eq!(t.screen().palette().color(1), Rgb::new(0, 0, 0xff));
}

// --- OSC 10, 11, 12: foreground, background, cursor --------------------------

#[test]
fn default_colours_report_the_theme() {
    assert_eq!(
        replies("\x1b]10;?\x1b\\"),
        "\x1b]10;rgb:ebeb/dbdb/b2b2\x1b\\"
    );
    assert_eq!(
        replies("\x1b]11;?\x1b\\"),
        "\x1b]11;rgb:2828/2828/2828\x1b\\"
    );
    assert_eq!(
        replies("\x1b]12;?\x1b\\"),
        "\x1b]12;rgb:fefe/8080/1919\x1b\\"
    );
}

#[test]
fn several_values_set_successive_colours() {
    // esctest2 ChangeDynamicColor_Multiple.
    assert_eq!(
        replies("\x1b]10;rgb:f0f0/f0f0/f0f0;rgb:f0f0/0000/0000\x1b\\\x1b]10;?;?\x1b\\"),
        "\x1b]10;rgb:f0f0/f0f0/f0f0\x1b\\\x1b]11;rgb:f0f0/0000/0000\x1b\\"
    );
    let t = term("\x1b]10;#111111;#222222;#333333;#444444\x07");
    let palette = t.screen().palette();
    assert_eq!(palette.foreground(), Rgb::new(0x11, 0x11, 0x11));
    assert_eq!(palette.background(), Rgb::new(0x22, 0x22, 0x22));
    assert_eq!(palette.cursor(), Rgb::new(0x33, 0x33, 0x33));
}

#[test]
fn a_run_of_values_can_start_at_any_colour() {
    let t = term("\x1b]11;#222222;#333333\x07");
    let palette = t.screen().palette();
    assert_eq!(palette.foreground(), Theme::GRUVBOX_DARK.foreground);
    assert_eq!(palette.background(), Rgb::new(0x22, 0x22, 0x22));
    assert_eq!(palette.cursor(), Rgb::new(0x33, 0x33, 0x33));
}

#[test]
fn a_bad_value_is_skipped_but_still_takes_its_place_in_the_run() {
    let t = term("\x1b]10;nonsense;#222222\x07");
    let palette = t.screen().palette();
    assert_eq!(palette.foreground(), Theme::GRUVBOX_DARK.foreground);
    assert_eq!(palette.background(), Rgb::new(0x22, 0x22, 0x22));
}

#[test]
fn colours_this_terminal_does_not_have_are_ignored_quietly() {
    // 13 to 19 are xterm's pointer, Tektronix and highlight colours.
    let mut t = term("\x1b]13;#111111\x07\x1b]13;?\x07\x1b]17;?\x07\x1b]19;#222222;#333333;?\x07");
    assert!(!t.screen().palette().is_changed());
    assert_eq!(t.take_replies(), b"");
    // A run that starts on a colour we have and runs past the last one.
    let mut t = term("\x1b]12;#111111;#222222;?;?;?;?;?;?;?;?;?\x07");
    assert_eq!(t.screen().palette().cursor(), Rgb::new(0x11, 0x11, 0x11));
    assert_eq!(t.take_replies(), b"");
}

// --- OSC 104, 110, 111, 112: resets ------------------------------------------

#[test]
fn one_palette_entry_can_be_reset() {
    // esctest2 ResetColor_Standard.
    assert_eq!(
        replies("\x1b]4;0;#aaaabbbbcccc\x1b\\\x1b]4;0;?\x1b\\\x1b]104;0\x1b\\\x1b]4;0;?\x1b\\"),
        "\x1b]4;0;rgb:aaaa/bbbb/cccc\x1b\\\x1b]4;0;rgb:2828/2828/2828\x1b\\"
    );
}

#[test]
fn reset_touches_only_the_entries_it_lists() {
    let t = term("\x1b]4;1;#111111;2;#222222;3;#333333\x07\x1b]104;1;3;999;x\x07");
    let palette = t.screen().palette();
    assert_eq!(palette.color(1), Theme::GRUVBOX_DARK.ansi[1]);
    assert_eq!(palette.color(2), Rgb::new(0x22, 0x22, 0x22));
    assert_eq!(palette.color(3), Theme::GRUVBOX_DARK.ansi[3]);
}

#[test]
fn reset_without_a_list_resets_every_entry_but_not_the_dynamic_colours() {
    // esctest2 ResetColor_All.
    for reset in ["\x1b]104\x07", "\x1b]104;\x07", "\x1b]104\x1b\\"] {
        let input = format!("\x1b]4;3;#aabbcc;200;#010203\x07\x1b]11;#123456\x07{reset}");
        let t = term(&input);
        let palette = t.screen().palette();
        assert_eq!(palette.color(3), Theme::GRUVBOX_DARK.ansi[3], "{reset:?}");
        assert_eq!(
            palette.color(200),
            Theme::GRUVBOX_DARK.indexed(200),
            "{reset:?}"
        );
        assert_eq!(
            palette.background(),
            Rgb::new(0x12, 0x34, 0x56),
            "{reset:?}"
        );
    }
}

#[test]
fn each_dynamic_colour_has_its_own_reset() {
    let set = "\x1b]10;#111111;#222222;#333333\x07";
    let theme = Theme::GRUVBOX_DARK;
    let dark = |v: u8| Rgb::new(v, v, v);
    for (reset, expected) in [
        ("\x1b]110\x07", (theme.foreground, dark(0x22), dark(0x33))),
        ("\x1b]111\x07", (dark(0x11), theme.background, dark(0x33))),
        ("\x1b]112\x07", (dark(0x11), dark(0x22), theme.cursor)),
        // xterm allows a trailing semicolon.
        ("\x1b]112;\x07", (dark(0x11), dark(0x22), theme.cursor)),
        // 113 to 119 reset colours this terminal does not have.
        (
            "\x1b]113\x07\x1b]119\x07",
            (dark(0x11), dark(0x22), dark(0x33)),
        ),
    ] {
        let t = term(&format!("{set}{reset}"));
        let palette = t.screen().palette();
        assert_eq!(
            (palette.foreground(), palette.background(), palette.cursor()),
            expected,
            "{reset:?}"
        );
    }
}

#[test]
fn a_full_reset_resets_the_palette_and_keeps_the_dynamic_colours() {
    // Changed in T2. This test used to say `ESC c` leaves the palette,
    // reasoning from xterm's terminfo entry, which sends OSC 104 after it.
    // xterm's source settles it the other way: `ReallyReset` resets the
    // numbered colours on every reset, and does not touch the text,
    // background and cursor colours.
    let t = term("\x1b]4;1;#0000ff\x07\x1b]11;#101010\x07\x1bc");
    assert_eq!(t.screen().palette().color(1), Theme::GRUVBOX_DARK.ansi[1]);
    assert_eq!(
        t.screen().palette().background(),
        Rgb::new(0x10, 0x10, 0x10)
    );
}

#[test]
fn a_new_theme_shows_wherever_the_program_has_not_painted() {
    let mut t = term("\x1b]4;1;#0000ff\x07");
    let mut theme = Theme::GRUVBOX_DARK;
    theme.ansi[1] = Rgb::new(1, 1, 1);
    theme.ansi[2] = Rgb::new(2, 2, 2);
    theme.foreground = Rgb::new(3, 3, 3);
    t.screen_mut().set_theme(theme);
    t.advance(b"\x1b]4;1;?;2;?\x07\x1b]10;?\x07\x1b]104;1\x07\x1b]4;1;?\x07");
    assert_eq!(
        String::from_utf8(t.take_replies()).expect("replies are ASCII"),
        "\x1b]4;1;rgb:0000/0000/ffff\x07\x1b]4;2;rgb:0202/0202/0202\x07\
         \x1b]10;rgb:0303/0303/0303\x07\x1b]4;1;rgb:0101/0101/0101\x07"
    );
}

// --- Things that are not colours ---------------------------------------------

#[test]
fn titles_still_work() {
    assert_eq!(term("\x1b]0;one\x07").screen().title(), "one");
    assert_eq!(
        term("\x1b]2;two;with;semicolons\x1b\\").screen().title(),
        "two;with;semicolons"
    );
}

#[test]
fn a_command_that_is_not_a_plain_number_is_ignored() {
    for input in [
        "\x1b]+4;1;?\x07",
        "\x1b] 4;1;?\x07",
        "\x1b]4 ;1;?\x07",
        "\x1b]0x4;1;?\x07",
        "\x1b]4294967300;1;?\x07",
        "\x1b];4;1;?\x07",
        "\x1b]?\x07",
    ] {
        assert_eq!(replies(input), "", "{input:?}");
    }
}

#[test]
fn a_flood_of_questions_cannot_grow_the_replies_without_bound() {
    let mut t = Terminal::new(20, 6);
    let question = "\x1b]4;1;?;2;?;3;?;4;?;5;?;6;?;7;?;8;?\x07".repeat(2000);
    t.advance(question.as_bytes());
    let replies = t.take_replies();
    assert!(replies.len() <= MAX_PENDING_REPLY_BYTES);
    // What is there is whole replies, not one cut in half.
    assert!(replies.ends_with(b"\x07"));
    assert!(replies.starts_with(b"\x1b]4;1;rgb:"));
}

fn rgb() -> impl Strategy<Value = Rgb> {
    any::<(u8, u8, u8)>().prop_map(|(r, g, b)| Rgb::new(r, g, b))
}

proptest! {
    /// Any colour set at any index reads back as itself, through the
    /// accessor and through the reply, and no other entry moves.
    #[test]
    fn any_entry_set_reads_back(index in any::<u8>(), color in rgb(), bell in any::<bool>()) {
        let end = if bell { "\x07" } else { "\x1b\\" };
        let Rgb { r, g, b } = color;
        let mut t = Terminal::new(10, 3);
        t.advance(format!("\x1b]4;{index};#{r:02x}{g:02x}{b:02x}{end}\x1b]4;{index};?{end}").as_bytes());
        prop_assert_eq!(t.screen().palette().color(index), color);
        let expected = format!("\x1b]4;{index};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}{end}");
        prop_assert_eq!(String::from_utf8(t.take_replies()).expect("ASCII"), expected);
        for other in 0..=255u8 {
            if other != index {
                prop_assert_eq!(t.screen().palette().color(other), Theme::GRUVBOX_DARK.indexed(other));
            }
        }
        // The answer, sent back as a request, sets the same colour.
        t.advance(format!("\x1b]104\x07\x1b]4;{index};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}\x07").as_bytes());
        prop_assert_eq!(t.screen().palette().color(index), color);
    }

    /// Whatever text follows the command number, a colour command never
    /// panics, never leaves the screen inconsistent, and never touches the
    /// grid.
    #[test]
    fn colour_commands_with_arbitrary_text_are_harmless(
        command in prop::sample::select(vec![4u32, 10, 11, 12, 13, 19, 104, 110, 111, 112, 119]),
        text in prop::collection::vec(
            prop_oneof![
                4 => prop::sample::select(b"0123456789;?#rgb:/af".to_vec()),
                1 => 0x20u8..0x7F,
            ],
            0..60,
        ),
    ) {
        let mut t = Terminal::new(10, 3);
        t.advance(b"keep");
        let mut input = format!("\x1b]{command};").into_bytes();
        input.extend_from_slice(&text);
        input.push(0x07);
        t.advance(&input);
        prop_assert_eq!(t.screen().check_invariants(), Ok(()));
        let lines = t.screen().lines();
        prop_assert_eq!(lines[0].trim_end(), "keep");
        let replies = t.take_replies();
        prop_assert!(replies.iter().all(|byte| matches!(*byte, 0x07 | 0x1B) || (0x20..0x7F).contains(byte)));
    }
}
