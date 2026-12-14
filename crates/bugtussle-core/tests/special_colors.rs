//! xterm's five "special" colours, the ones it can draw bold, underlined,
//! blinking, reversed and italic text in, and XTGETTCAP, the question
//! programs ask to learn how many colours there are. Checked against
//! xterm patch 414 (`ChangeAnsiColorRequest`, `ResetAnsiColorRequest`,
//! `ReportAnsiColorRequest` and the `+q` case of `do_dcs` in `misc.c`).

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{Rgb, Special};

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

fn ask(input: &str) -> String {
    replies(&mut Terminal::new(10, 4), input)
}

/// The theme's text colour, which every special colour starts as.
const TEXT: &str = "rgb:ebeb/dbdb/b2b2";

// --- Special colours ----------------------------------------------------------------

#[test]
fn special_colours_start_as_the_text_colour() {
    // xterm's resources for all five default to the foreground.
    for n in 0..5 {
        assert_eq!(
            ask(&format!("\x1b]5;{n};?\x1b\\")),
            format!("\x1b]5;{n};{TEXT}\x1b\\")
        );
    }
    let term = Terminal::new(10, 4);
    let palette = term.screen().palette();
    assert_eq!(palette.special(Special::Bold), palette.foreground());
    assert!(!palette.is_changed());
}

#[test]
fn osc_5_sets_and_reports_them_by_their_own_numbers() {
    // esctest2: ChangeSpecialColor_Multiple2
    let mut term = Terminal::new(10, 4);
    let set = "\x1b]5;0;rgb:f0f0/f0f0/f0f0;1;rgb:f0f0/0000/0000\x1b\\";
    assert_eq!(replies(&mut term, set), "");
    assert_eq!(
        replies(&mut term, "\x1b]5;0;?;1;?\x1b\\"),
        "\x1b]5;0;rgb:f0f0/f0f0/f0f0\x1b\\\x1b]5;1;rgb:f0f0/0000/0000\x1b\\"
    );
    let palette = term.screen().palette();
    assert_eq!(palette.special(Special::Bold), Rgb::new(0xf0, 0xf0, 0xf0));
    assert_eq!(palette.special(Special::Underline), Rgb::new(0xf0, 0, 0));
    assert!(palette.is_changed());
}

#[test]
fn the_five_are_bold_underline_blink_reverse_and_italic_in_that_order() {
    let mut term = Terminal::new(10, 4);
    term.advance(b"\x1b]5;0;#010000;1;#020000;2;#030000;3;#040000;4;#050000\x1b\\");
    let palette = term.screen().palette();
    let all = [
        Special::Bold,
        Special::Underline,
        Special::Blink,
        Special::Reverse,
        Special::Italic,
    ];
    for (which, red) in all.into_iter().zip(1u8..) {
        assert_eq!(palette.special(which), Rgb::new(red, 0, 0), "{which:?}");
    }
}

#[test]
fn osc_4_reaches_them_after_the_256_colours() {
    // esctest2: ChangeSpecialColor_Multiple, _RGB, _Hash3 and the rest,
    // which number them 256 to 260.
    let mut term = Terminal::new(10, 4);
    term.advance(b"\x1b]4;256;#aabbcc;260;#112233\x1b\\");
    assert_eq!(
        replies(&mut term, "\x1b]4;256;?;260;?\x1b\\"),
        "\x1b]4;256;rgb:aaaa/bbbb/cccc\x1b\\\x1b]4;260;rgb:1111/2222/3333\x1b\\"
    );
    // The same colours, asked for the other way.
    assert_eq!(
        replies(&mut term, "\x1b]5;0;?;4;?\x1b\\"),
        "\x1b]5;0;rgb:aaaa/bbbb/cccc\x1b\\\x1b]5;4;rgb:1111/2222/3333\x1b\\"
    );
}

#[test]
fn numbers_past_the_last_special_colour_are_no_colour() {
    let mut term = Terminal::new(10, 4);
    assert_eq!(replies(&mut term, "\x1b]4;261;?\x1b\\"), "");
    assert_eq!(replies(&mut term, "\x1b]5;5;?\x1b\\"), "");
    term.advance(b"\x1b]4;261;#aabbcc\x1b\\\x1b]5;5;#aabbcc\x1b\\\x1b]5;256;#aabbcc\x1b\\");
    assert!(!term.screen().palette().is_changed());
    // A pair that makes no sense is passed over and the next still counts.
    assert_eq!(
        replies(&mut term, "\x1b]5;9;?;x;?;1;?\x1b\\"),
        format!("\x1b]5;1;{TEXT}\x1b\\")
    );
}

#[test]
fn the_reply_ends_as_the_question_did() {
    assert_eq!(ask("\x1b]5;0;?\x07"), format!("\x1b]5;0;{TEXT}\x07"));
}

#[test]
fn osc_105_puts_special_colours_back() {
    // esctest2: ResetSpecialColor_Single, _Single2, _Multiple, _Multiple2
    let set = "\x1b]5;0;#aaaabbbbcccc;1;#ddddeeeeffff;2;#010203\x1b\\";
    let ask_three = "\x1b]5;0;?;1;?;2;?\x1b\\";
    let changed = "\x1b]5;0;rgb:aaaa/bbbb/cccc\x1b\\\x1b]5;1;rgb:dddd/eeee/ffff\x1b\\\x1b]5;2;rgb:0101/0202/0303\x1b\\";
    assert_eq!(ask(&format!("{set}{ask_three}")), changed);
    // One.
    assert_eq!(
        ask(&format!("{set}\x1b]105;0\x1b\\{ask_three}")),
        format!(
            "\x1b]5;0;{TEXT}\x1b\\\x1b]5;1;rgb:dddd/eeee/ffff\x1b\\\x1b]5;2;rgb:0101/0202/0303\x1b\\"
        )
    );
    // Two.
    assert_eq!(
        ask(&format!("{set}\x1b]105;0;1\x1b\\{ask_three}")),
        format!("\x1b]5;0;{TEXT}\x1b\\\x1b]5;1;{TEXT}\x1b\\\x1b]5;2;rgb:0101/0202/0303\x1b\\")
    );
    // All, with none named.
    assert_eq!(
        ask(&format!("{set}\x1b]105\x1b\\{ask_three}")),
        format!("\x1b]5;0;{TEXT}\x1b\\\x1b]5;1;{TEXT}\x1b\\\x1b]5;2;{TEXT}\x1b\\")
    );
}

#[test]
fn osc_105_leaves_the_256_colours_alone() {
    let mut term = Terminal::new(10, 4);
    term.advance(b"\x1b]4;1;#010203\x1b\\\x1b]105\x1b\\\x1b]105;1\x1b\\");
    assert_eq!(
        replies(&mut term, "\x1b]4;1;?\x1b\\"),
        "\x1b]4;1;rgb:0101/0202/0303\x1b\\"
    );
}

#[test]
fn osc_104_reaches_special_colours_by_their_numbers_after_255() {
    let set = "\x1b]5;0;#aaaabbbbcccc;1;#ddddeeeeffff\x1b\\\x1b]4;1;#010203\x1b\\";
    let ask_all = "\x1b]5;0;?;1;?\x1b\\\x1b]4;1;?\x1b\\";
    // 256 is the first special colour; the others stay.
    assert_eq!(
        ask(&format!("{set}\x1b]104;256\x1b\\{ask_all}")),
        format!(
            "\x1b]5;0;{TEXT}\x1b\\\x1b]5;1;rgb:dddd/eeee/ffff\x1b\\\x1b]4;1;rgb:0101/0202/0303\x1b\\"
        )
    );
    // With none named xterm resets them all, special colours included.
    assert_eq!(
        ask(&format!("{set}\x1b]104\x1b\\{ask_all}")),
        format!("\x1b]5;0;{TEXT}\x1b\\\x1b]5;1;{TEXT}\x1b\\\x1b]4;1;rgb:cccc/2424/1d1d\x1b\\")
    );
}

#[test]
fn both_resets_put_special_colours_back_as_they_do_the_256() {
    for reset in ["\x1b[!p", "\x1bc"] {
        let mut term = Terminal::new(10, 4);
        term.advance(b"\x1b]5;3;#aabbcc\x1b\\");
        term.advance(reset.as_bytes());
        assert!(!term.screen().palette().is_changed(), "{reset:?}");
    }
}

// --- XTGETTCAP ----------------------------------------------------------------------

/// Hexadecimal for each byte of `text`, as XTGETTCAP writes names and
/// values.
fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02X}")).collect()
}

fn capability(names: &str) -> String {
    ask(&format!("\x1bP+q{names}\x1b\\"))
}

#[test]
fn the_number_of_colours_is_256() {
    // esctest2 asks this before every test of a special colour, to learn
    // where they start.
    assert_eq!(capability("436F"), "\x1bP1+r436F=323536\x1b\\");
    assert_eq!(
        capability(&hex("colors")),
        format!("\x1bP1+r{}={}\x1b\\", hex("colors"), hex("256"))
    );
}

#[test]
fn the_terminal_name_is_the_one_in_term() {
    let name = hex("xterm-256color");
    assert_eq!(
        capability(&hex("TN")),
        format!("\x1bP1+r{}={name}\x1b\\", hex("TN"))
    );
    assert_eq!(
        capability(&hex("name")),
        format!("\x1bP1+r{}={name}\x1b\\", hex("name"))
    );
}

#[test]
fn direct_colour_is_eight_bits_a_channel() {
    assert_eq!(
        capability(&hex("RGB")),
        format!("\x1bP1+r{}={}\x1b\\", hex("RGB"), hex("8"))
    );
}

#[test]
fn a_name_is_echoed_as_it_was_written() {
    // Lower-case hexadecimal is read, and comes back as sent.
    assert_eq!(capability("436f"), "\x1bP1+r436f=323536\x1b\\");
}

#[test]
fn an_unknown_name_is_answered_with_a_zero_and_the_name() {
    // xterm echoes the name it could not find.
    for name in ["kf1", "Co ", "co", "TERM"] {
        assert_eq!(
            capability(&hex(name)),
            format!("\x1bP0+r{}\x1b\\", hex(name))
        );
    }
    assert_eq!(capability(""), "\x1bP0+r\x1b\\");
}

#[test]
fn what_is_not_a_name_in_hexadecimal_is_echoed_as_far_as_its_digits_go() {
    // An odd number of digits: no name, and xterm echoes the digits.
    assert_eq!(capability("436"), "\x1bP0+r436\x1b\\");
    // Even when all but the last digit spell a name that is known.
    assert_eq!(capability("436F4"), "\x1bP0+r436F4\x1b\\");
    // "Co" unencoded: "C" happens to be a digit and "o" is not.
    assert_eq!(capability("Co"), "\x1bP0+rC\x1b\\");
    // No digits at all.
    assert_eq!(capability("zz"), "\x1bP0+r\x1b\\");
    // A known name followed by something that is not a separator.
    assert_eq!(capability("436F,"), "\x1bP0+r436F\x1b\\");
}

#[test]
fn several_names_are_answered_in_one_reply_up_to_the_first_unknown() {
    let (co, tn, kf1) = (hex("Co"), hex("TN"), hex("kf1"));
    let (colours, name) = (hex("256"), hex("xterm-256color"));
    assert_eq!(
        capability(&format!("{co};{tn}")),
        format!("\x1bP1+r{co}={colours};{tn}={name}\x1b\\")
    );
    // xterm stops at a name it does not know, having echoed it.
    assert_eq!(
        capability(&format!("{co};{kf1};{tn}")),
        format!("\x1bP1+r{co}={colours};{kf1}\x1b\\")
    );
    assert_eq!(
        capability(&format!("{kf1};{co}")),
        format!("\x1bP0+r{kf1}\x1b\\")
    );
    // A separator with nothing after it.
    assert_eq!(
        capability(&format!("{co};")),
        format!("\x1bP1+r{co}={colours};\x1b\\")
    );
}

#[test]
fn a_request_too_long_to_be_names_is_answered_with_a_zero() {
    // Longer than 256 bytes: nothing is looked up and nothing echoed.
    let long = hex("Co").repeat(200);
    assert_eq!(capability(&long), "\x1bP0+r\x1b\\");
    let many = vec![hex("Co"); 100].join(";");
    assert_eq!(capability(&many), "\x1bP0+r\x1b\\");
}

#[test]
fn other_control_strings_starting_with_a_plus_are_ignored() {
    // XTSETTCAP (+p) would let a program change what keys send.
    assert_eq!(ask("\x1bP+p436F=31\x1b\\"), "");
    assert_eq!(ask("\x1bP+Q436F\x1b\\"), "");
}
