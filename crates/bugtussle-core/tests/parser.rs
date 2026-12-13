//! Example-based tests for the escape-sequence parser. Each test names the
//! behaviour it pins down; the state machine they check is
//! <https://vt100.net/emu/dec_ansi_parser> with the deviations listed in the
//! parser's module documentation.

mod common;

use bugtussle_core::parser::{MAX_OSC_LEN, MAX_PARAMS, Params, Parser, Perform};
use common::{Event, Recorder, parse, printed};

fn csi(params: &[&[u16]], intermediates: &[u8], action: u8) -> Event {
    Event::Csi {
        params: params.iter().map(|group| group.to_vec()).collect(),
        intermediates: intermediates.to_vec(),
        ignore: false,
        action,
    }
}

fn esc(intermediates: &[u8], byte: u8) -> Event {
    Event::Esc {
        intermediates: intermediates.to_vec(),
        ignore: false,
        byte,
    }
}

// --- Text ---------------------------------------------------------------

#[test]
fn ascii_text_prints() {
    assert_eq!(
        parse(b"hi!"),
        [Event::Print('h'), Event::Print('i'), Event::Print('!')]
    );
}

#[test]
fn utf8_text_prints_whole_characters() {
    let text = "é ✓ 日本 🙂";
    assert_eq!(printed(&parse(text.as_bytes())), text);
}

#[test]
fn utf8_character_split_across_calls() {
    let bytes = "🙂".as_bytes();
    let mut parser = Parser::new();
    let mut recorder = Recorder::default();
    for byte in bytes {
        assert!(recorder.events.is_empty());
        parser.advance(&mut recorder, &[*byte]);
    }
    assert_eq!(recorder.events, [Event::Print('🙂')]);
    assert!(parser.is_ground());
}

#[test]
fn invalid_utf8_becomes_replacement_characters() {
    // Each case matches String::from_utf8_lossy.
    let cases: &[&[u8]] = &[
        b"\x80",             // stray continuation byte
        b"\xC0\xAF",         // overlong encoding of '/'
        b"\xC1\xBF",         // overlong
        b"\xE0\x80\xAF",     // overlong three-byte form
        b"\xED\xA0\x80",     // UTF-16 surrogate
        b"\xF4\x90\x80\x80", // beyond U+10FFFF
        b"\xF5\x80\x80\x80", // invalid lead byte
        b"\xE2\x82",         // truncated at end of input... then text
        b"a\xE2\x82z",       // truncated by an ASCII byte
        b"\xF0\x9F\x99",     // truncated four-byte form
        b"\xFF\xFE",
    ];
    for case in cases {
        let mut input = case.to_vec();
        input.push(b'.'); // flush any pending character
        assert_eq!(
            printed(&parse(&input)),
            String::from_utf8_lossy(&input),
            "input {case:02X?}"
        );
    }
}

#[test]
fn control_inside_a_utf8_character_replaces_it_and_still_executes() {
    assert_eq!(
        parse(b"\xE2\x82\nx"),
        [
            Event::Print('\u{FFFD}'),
            Event::Execute(b'\n'),
            Event::Print('x')
        ]
    );
}

#[test]
fn escape_inside_a_utf8_character_replaces_it_and_starts_a_sequence() {
    assert_eq!(
        parse(b"\xE2\x1B[m"),
        [Event::Print('\u{FFFD}'), csi(&[], b"", b'm')]
    );
}

#[test]
fn c1_controls_encoded_as_utf8_are_dropped() {
    // U+009B is CSI as a C1 control. It must neither print nor start a
    // sequence, so the "31m" that follows is plain text.
    assert_eq!(printed(&parse("a\u{9B}31m".as_bytes())), "a31m");
    assert_eq!(parse("\u{80}\u{9F}".as_bytes()), []);
    // U+00A0, just past the C1 range, prints.
    assert_eq!(parse("\u{A0}".as_bytes()), [Event::Print('\u{A0}')]);
}

#[test]
fn raw_c1_bytes_are_invalid_utf8_not_controls() {
    assert_eq!(printed(&parse(b"\x9B31m")), "\u{FFFD}31m");
}

#[test]
fn del_is_ignored() {
    assert_eq!(parse(b"a\x7Fb"), [Event::Print('a'), Event::Print('b')]);
}

// --- C0 controls ----------------------------------------------------------

#[test]
fn c0_controls_execute() {
    let events = parse(b"\x07\x08\x09\x0A\x0B\x0C\x0D\x00");
    let expected: Vec<Event> = [7u8, 8, 9, 10, 11, 12, 13, 0]
        .into_iter()
        .map(Event::Execute)
        .collect();
    assert_eq!(events, expected);
}

#[test]
fn c0_control_inside_a_csi_executes_without_ending_it() {
    assert_eq!(
        parse(b"\x1B[1\n;2H"),
        [Event::Execute(b'\n'), csi(&[&[1], &[2]], b"", b'H')]
    );
}

// --- Escape sequences -----------------------------------------------------

#[test]
fn simple_escape_sequences_dispatch() {
    assert_eq!(parse(b"\x1B7"), [esc(b"", b'7')]);
    assert_eq!(parse(b"\x1BM"), [esc(b"", b'M')]);
    assert_eq!(parse(b"\x1Bc"), [esc(b"", b'c')]);
    assert_eq!(parse(b"\x1B="), [esc(b"", b'=')]);
}

#[test]
fn escape_sequence_with_intermediates() {
    assert_eq!(parse(b"\x1B(0"), [esc(b"(", b'0')]);
    assert_eq!(parse(b"\x1B#8"), [esc(b"#", b'8')]);
    assert_eq!(parse(b"\x1B F"), [esc(b" ", b'F')]);
}

#[test]
fn escape_restarts_an_unfinished_sequence() {
    assert_eq!(parse(b"\x1B[12\x1B[3m"), [csi(&[&[3]], b"", b'm')]);
    assert_eq!(parse(b"\x1B\x1B7"), [esc(b"", b'7')]);
}

#[test]
fn too_many_intermediates_flags_ignore() {
    assert_eq!(
        parse(b"\x1B !\"#$0"),
        [Event::Esc {
            intermediates: b" !\"#".to_vec(),
            ignore: true,
            byte: b'0'
        }]
    );
}

// --- CSI ------------------------------------------------------------------

#[test]
fn csi_without_parameters() {
    assert_eq!(parse(b"\x1B[m"), [csi(&[], b"", b'm')]);
}

#[test]
fn csi_with_parameters() {
    assert_eq!(parse(b"\x1B[1;23H"), [csi(&[&[1], &[23]], b"", b'H')]);
}

#[test]
fn csi_omitted_parameters_are_zero() {
    assert_eq!(parse(b"\x1B[;H"), [csi(&[&[0], &[0]], b"", b'H')]);
    assert_eq!(parse(b"\x1B[;5H"), [csi(&[&[0], &[5]], b"", b'H')]);
    assert_eq!(parse(b"\x1B[5;H"), [csi(&[&[5], &[0]], b"", b'H')]);
}

/// Records, for each control sequence, which of its first four parameters
/// were written out.
#[derive(Default)]
struct Given(Vec<[bool; 4]>);

impl Perform for Given {
    fn csi_dispatch(&mut self, params: &Params, _: &[u8], _: bool, _: u8) {
        self.0
            .push([0, 1, 2, 3].map(|index| params.is_given(index)));
    }

    fn hook(&mut self, params: &Params, _: &[u8], _: bool, _: u8) {
        self.0
            .push([0, 1, 2, 3].map(|index| params.is_given(index)));
    }
}

fn given(input: &[u8]) -> Vec<[bool; 4]> {
    let mut parser = Parser::new();
    let mut seen = Given::default();
    parser.advance(&mut seen, input);
    seen.0
}

#[test]
fn an_omitted_parameter_can_be_told_from_a_zero() {
    // Both are stored as 0; a few sequences treat them differently.
    assert_eq!(parse(b"\x1B[8;;0t"), parse(b"\x1B[8;0;t"));
    assert_eq!(given(b"\x1B[8;;0t"), [[true, false, true, false]]);
    assert_eq!(given(b"\x1B[8;0;t"), [[true, true, false, false]]);
    assert_eq!(given(b"\x1B[t"), [[false; 4]]);
    assert_eq!(given(b"\x1B[;t"), [[false; 4]]);
    assert_eq!(given(b"\x1B[0t"), [[true, false, false, false]]);
    assert_eq!(given(b"\x1B[000;00t"), [[true, true, false, false]]);
    // A parameter past the end was not given.
    assert_eq!(given(b"\x1B[1;2;3t"), [[true, true, true, false]]);
}

#[test]
fn whether_a_parameter_was_given_is_counted_in_parameters_not_values() {
    // The second parameter here is a group of subparameters; the third is
    // the lone 7. Only a parameter's first value decides.
    assert_eq!(given(b"\x1B[1;38:2::255;7m"), [[true, true, true, false]]);
    assert_eq!(given(b"\x1B[1;:5;7m"), [[true, false, true, false]]);
    assert_eq!(given(b"\x1B[;4:;m"), [[false, true, false, false]]);
}

#[test]
fn what_was_given_does_not_carry_over_to_the_next_sequence() {
    assert_eq!(
        given(b"\x1B[1;2;3;4t\x1B[;;;t\x1BP1;;3q\x1B\\\x1B[;5t"),
        [
            [true, true, true, true],
            [false; 4],
            [true, false, true, false],
            [false, true, false, false]
        ]
    );
}

#[test]
fn csi_subparameters_group_with_their_parameter() {
    assert_eq!(
        parse(b"\x1B[1;38:2::255:0:10;4:3m"),
        [csi(&[&[1], &[38, 2, 0, 255, 0, 10], &[4, 3]], b"", b'm')]
    );
}

#[test]
fn csi_leading_colon_is_an_empty_first_value() {
    assert_eq!(parse(b"\x1B[:5m"), [csi(&[&[0, 5]], b"", b'm')]);
}

#[test]
fn csi_private_marker_is_the_first_intermediate() {
    assert_eq!(parse(b"\x1B[?25h"), [csi(&[&[25]], b"?", b'h')]);
    assert_eq!(parse(b"\x1B[>c"), [csi(&[], b">", b'c')]);
    assert_eq!(parse(b"\x1B[?2026$p"), [csi(&[&[2026]], b"?$", b'p')]);
}

#[test]
fn csi_intermediate_bytes() {
    assert_eq!(parse(b"\x1B[2 q"), [csi(&[&[2]], b" ", b'q')]);
    assert_eq!(parse(b"\x1B[!p"), [csi(&[], b"!", b'p')]);
}

#[test]
fn csi_parameter_saturates_instead_of_overflowing() {
    // 70000 wraps to 4464 in 16 bits; it must clamp to the maximum instead.
    assert_eq!(parse(b"\x1B[70000@"), [csi(&[&[u16::MAX]], b"", b'@')]);
    assert_eq!(parse(b"\x1B[65535@"), [csi(&[&[u16::MAX]], b"", b'@')]);
    assert_eq!(parse(b"\x1B[65534@"), [csi(&[&[65534]], b"", b'@')]);
    assert_eq!(
        parse(b"\x1B[123456789012345678901234567890;7@"),
        [csi(&[&[u16::MAX], &[7]], b"", b'@')]
    );
}

#[test]
fn csi_with_too_many_parameters_flags_ignore() {
    let mut input = b"\x1B[".to_vec();
    for _ in 0..MAX_PARAMS {
        input.extend_from_slice(b"1;");
    }
    input.extend_from_slice(b"1m");
    match parse(&input).as_slice() {
        [
            Event::Csi {
                params,
                ignore: true,
                action: b'm',
                ..
            },
        ] => assert_eq!(params.len(), MAX_PARAMS),
        other => panic!("unexpected events: {other:?}"),
    }

    // Exactly the limit is fine.
    let mut input = b"\x1B[".to_vec();
    input.extend_from_slice(b"1;".repeat(MAX_PARAMS - 1).as_slice());
    input.extend_from_slice(b"1m");
    assert!(matches!(
        parse(&input).as_slice(),
        [Event::Csi { ignore: false, .. }]
    ));
}

#[test]
fn csi_malformed_sequences_are_swallowed() {
    // A private marker after parameters, and a parameter after an
    // intermediate, both go to "CSI ignore": nothing is dispatched and the
    // final byte does not print.
    assert_eq!(parse(b"\x1B[1?hX"), [Event::Print('X')]);
    assert_eq!(parse(b"\x1B[ 1qX"), [Event::Print('X')]);
}

#[test]
fn cancel_and_substitute_abort_a_sequence() {
    assert_eq!(
        parse(b"\x1B[12\x18m"),
        [Event::Execute(0x18), Event::Print('m')]
    );
    assert_eq!(
        parse(b"\x1B(\x1A0"),
        [Event::Execute(0x1A), Event::Print('0')]
    );
}

#[test]
fn high_bytes_inside_a_csi_are_ignored() {
    assert_eq!(parse(b"\x1B[1\xC3\xA9m"), [csi(&[&[1]], b"", b'm')]);
}

#[test]
fn del_inside_a_csi_is_ignored() {
    assert_eq!(parse(b"\x1B[1\x7F2m"), [csi(&[&[12]], b"", b'm')]);
}

#[test]
fn params_get_or_treats_zero_and_missing_as_default() {
    struct Check;
    impl Perform for Check {
        fn csi_dispatch(&mut self, params: &Params, _: &[u8], _: bool, _: u8) {
            assert_eq!(params.len(), 3);
            assert!(!params.is_empty());
            assert_eq!(params.flat(), [0, 7, 4, 3]);
            assert_eq!(params.get_or(0, 1), 1);
            assert_eq!(params.get_or(1, 1), 7);
            assert_eq!(params.get_or(2, 1), 4);
            assert_eq!(params.get_or(3, 9), 9);
            assert_eq!(format!("{params:?}"), "[[0], [7], [4, 3]]");
        }
    }
    Parser::new().advance(&mut Check, b"\x1B[;7;4:3m");
}

// --- OSC ------------------------------------------------------------------

#[test]
fn osc_ends_with_bel() {
    assert_eq!(
        parse(b"\x1B]0;title\x07x"),
        [
            Event::Osc {
                data: b"0;title".to_vec(),
                bell_terminated: true
            },
            Event::Print('x')
        ]
    );
}

#[test]
fn osc_ends_with_st() {
    assert_eq!(
        parse(b"\x1B]2;t\x1B\\x"),
        [
            Event::Osc {
                data: b"2;t".to_vec(),
                bell_terminated: false
            },
            esc(b"", b'\\'),
            Event::Print('x')
        ]
    );
}

#[test]
fn osc_carries_utf8_untouched() {
    let mut input = b"\x1B]2;".to_vec();
    input.extend_from_slice("naïve 日本".as_bytes());
    input.push(0x07);
    assert_eq!(
        parse(&input),
        [Event::Osc {
            data: "2;naïve 日本".as_bytes().to_vec(),
            bell_terminated: true
        }]
    );
}

#[test]
fn osc_ignores_other_c0_controls() {
    assert_eq!(
        parse(b"\x1B]0;a\nb\x07"),
        [Event::Osc {
            data: b"0;ab".to_vec(),
            bell_terminated: true
        }]
    );
}

#[test]
fn osc_cancelled_by_can_is_dropped() {
    assert_eq!(
        parse(b"\x1B]0;secret\x18x"),
        [Event::Execute(0x18), Event::Print('x')]
    );
}

#[test]
fn empty_osc_dispatches_empty_data() {
    assert_eq!(
        parse(b"\x1B]\x07"),
        [Event::Osc {
            data: Vec::new(),
            bell_terminated: true
        }]
    );
}

#[test]
fn oversized_osc_is_dropped_whole_and_the_parser_recovers() {
    let mut input = b"\x1B]52;c;".to_vec();
    input.resize(input.len() + MAX_OSC_LEN + 1, b'A');
    input.push(0x07);
    input.extend_from_slice(b"\x1B]0;ok\x07");
    assert_eq!(
        parse(&input),
        [Event::Osc {
            data: b"0;ok".to_vec(),
            bell_terminated: true
        }]
    );
}

#[test]
fn osc_at_exactly_the_limit_is_kept() {
    let mut input = b"\x1B]".to_vec();
    input.resize(2 + MAX_OSC_LEN, b'A');
    input.push(0x07);
    match parse(&input).as_slice() {
        [Event::Osc { data, .. }] => assert_eq!(data.len(), MAX_OSC_LEN),
        other => panic!("unexpected events: {} event(s)", other.len()),
    }
}

// --- DCS and the ignored strings -----------------------------------------

#[test]
fn dcs_hooks_puts_and_unhooks() {
    assert_eq!(
        parse(b"\x1BP1$qm\x1B\\"),
        [
            Event::Hook {
                params: vec![vec![1]],
                intermediates: b"$".to_vec(),
                ignore: false,
                action: b'q'
            },
            Event::Put(b'm'),
            Event::Unhook,
            esc(b"", b'\\'),
        ]
    );
}

#[test]
fn dcs_cancelled_by_can_still_unhooks() {
    assert_eq!(
        parse(b"\x1BPqab\x18"),
        [
            Event::Hook {
                params: vec![],
                intermediates: vec![],
                ignore: false,
                action: b'q'
            },
            Event::Put(b'a'),
            Event::Put(b'b'),
            Event::Unhook,
            Event::Execute(0x18),
        ]
    );
}

#[test]
fn dcs_with_a_colon_parameter_is_ignored_until_st() {
    assert_eq!(
        parse(b"\x1BP1:2qdata\x1B\\x"),
        [esc(b"", b'\\'), Event::Print('x')]
    );
}

#[test]
fn sos_pm_and_apc_strings_are_ignored_until_st() {
    for introducer in *b"X^_" {
        let mut input = vec![0x1B, introducer];
        input.extend_from_slice(b"anything \x07 at all\x1B\\x");
        assert_eq!(
            parse(&input),
            [esc(b"", b'\\'), Event::Print('x')],
            "introducer {:?}",
            char::from(introducer)
        );
    }
}

// --- State ----------------------------------------------------------------

#[test]
fn is_ground_reflects_pending_input() {
    let mut parser = Parser::new();
    let mut recorder = Recorder::default();
    assert!(parser.is_ground());
    for partial in [&b"\x1B"[..], b"[", b"1", b";"] {
        parser.advance(&mut recorder, partial);
        assert!(!parser.is_ground());
    }
    parser.advance(&mut recorder, b"H");
    assert!(parser.is_ground());
    parser.advance(&mut recorder, b"\xE2");
    assert!(!parser.is_ground());
}
