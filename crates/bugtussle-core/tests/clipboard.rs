//! Tests for clipboard access, OSC 52. The sequence is xterm's "Manipulate
//! Selection Data"; the differences from xterm are deliberate and noted
//! where they are tested.

// Helper functions in an integration test are test code, but clippy's
// allow-expect-in-tests setting only covers `#[test]` functions themselves.
#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{ClipboardWrite, MAX_PENDING_REPLY_BYTES, Selection};
use proptest::prelude::*;

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(20, 4);
    term.advance(input.as_bytes());
    term
}

fn writes(input: &str) -> Vec<(Selection, String)> {
    term(input)
        .screen_mut()
        .take_clipboard_writes()
        .into_iter()
        .map(|w| (w.selection, String::from_utf8(w.data).expect("text")))
        .collect()
}

fn replies(term: &mut Terminal) -> String {
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

const HELLO: &str = "aGVsbG8=";
const WORLD: &str = "d29ybGQ=";

// --- Writing ------------------------------------------------------------------

#[test]
fn a_program_can_put_text_on_the_clipboard() {
    assert_eq!(
        writes(&format!("\x1b]52;c;{HELLO}\x07")),
        [(Selection::Clipboard, "hello".to_owned())]
    );
    assert_eq!(
        writes(&format!("\x1b]52;c;{HELLO}\x1b\\")),
        [(Selection::Clipboard, "hello".to_owned())]
    );
}

#[test]
fn a_write_is_handed_over_once() {
    let mut t = term(&format!("\x1b]52;c;{HELLO}\x07"));
    assert_eq!(t.screen().pending_clipboard_writes().count(), 1);
    assert_eq!(t.screen_mut().take_clipboard_writes().len(), 1);
    assert_eq!(t.screen_mut().take_clipboard_writes(), []);
    assert_eq!(t.screen().pending_clipboard_writes().count(), 0);
}

#[test]
fn the_letters_choose_the_clipboard() {
    let clipboard = [(Selection::Clipboard, "hello".to_owned())];
    let primary = [(Selection::Primary, "hello".to_owned())];
    let both = [clipboard[0].clone(), primary[0].clone()];
    // No letter means "s0" in xterm: the user's configured selection, which
    // here is the clipboard, and a cut buffer, which does not exist.
    assert_eq!(writes(&format!("\x1b]52;;{HELLO}\x07")), clipboard);
    assert_eq!(writes(&format!("\x1b]52;s;{HELLO}\x07")), clipboard);
    assert_eq!(writes(&format!("\x1b]52;s0;{HELLO}\x07")), clipboard);
    assert_eq!(writes(&format!("\x1b]52;p;{HELLO}\x07")), primary);
    assert_eq!(writes(&format!("\x1b]52;cp;{HELLO}\x07")), both);
    assert_eq!(writes(&format!("\x1b]52;pc;{HELLO}\x07")), both);
    assert_eq!(writes(&format!("\x1b]52;ccsp7q;{HELLO}\x07")), both);
}

#[test]
fn clipboards_this_terminal_does_not_have_are_skipped() {
    // The secondary selection and the eight cut buffers.
    assert_eq!(writes(&format!("\x1b]52;q;{HELLO}\x07")), []);
    assert_eq!(writes(&format!("\x1b]52;01234567;{HELLO}\x07")), []);
}

#[test]
fn a_letter_outside_the_set_makes_the_sequence_invalid() {
    // ("c;c" used to be in this list. Its second "c" is not a target but
    // the start of the data, which now decodes as xterm decodes it.)
    for targets in ["x", "cx", "C", "c ", "8"] {
        assert_eq!(
            writes(&format!("\x1b]52;{targets};{HELLO}\x07")),
            [],
            "{targets:?}"
        );
    }
    let too_many = "c".repeat(25);
    assert_eq!(writes(&format!("\x1b]52;{too_many};{HELLO}\x07")), []);
}

#[test]
fn the_latest_write_to_a_clipboard_wins() {
    assert_eq!(
        writes(&format!(
            "\x1b]52;c;{HELLO}\x07\x1b]52;p;{HELLO}\x07\x1b]52;c;{WORLD}\x07"
        )),
        [
            (Selection::Clipboard, "world".to_owned()),
            (Selection::Primary, "hello".to_owned())
        ]
    );
}

#[test]
fn padding_may_be_left_off() {
    assert_eq!(
        writes("\x1b]52;c;aGVsbG8\x07"),
        [(Selection::Clipboard, "hello".to_owned())]
    );
}

#[test]
fn base64_of_nothing_is_a_write_of_nothing() {
    // That is how a program clears the clipboard.
    assert_eq!(
        writes("\x1b]52;c;\x07"),
        [(Selection::Clipboard, String::new())]
    );
}

#[test]
fn stray_characters_in_the_data_are_skipped_as_in_xterm() {
    // Changed in T2. This test used to require that anything but clean
    // base64 be ignored, on the belief that xterm clears the selection
    // then. xterm's source (`AppendToSelectionBuffer`) decodes the
    // characters of the alphabet and skips the rest, and esctest2 relies
    // on it: under Python 3 it sends a stray apostrophe after its data.
    for (data, expected) in [
        ("aGVsbG8", "hello"),
        ("aGVsbG8='", "hello"),
        ("aGVs bG8=", "hello"),
        ("aGVsbG8=?", "hello"),
        ("?aGVsbG8=", "hello"),
    ] {
        let got = writes(&format!("\x1b]52;c;{WORLD}\x07\x1b]52;c;{data}\x07"));
        assert_eq!(
            got,
            [(Selection::Clipboard, expected.to_owned())],
            "{data:?}"
        );
    }
}

#[test]
fn data_with_nothing_to_decode_does_not_empty_the_clipboard() {
    // Decoding these the xterm way gives nothing at all. An empty `Pd`
    // empties the clipboard on purpose; garbage must not do it by
    // accident, so the earlier write stands. (One character of the
    // alphabet is six bits, not a byte, but it is not garbage either: it
    // decodes to an empty write, as in xterm.)
    for junk in ["!", "??", "====", " ", "-_"] {
        let got = writes(&format!("\x1b]52;c;{WORLD}\x07\x1b]52;c;{junk}\x07"));
        assert_eq!(
            got,
            [(Selection::Clipboard, "world".to_owned())],
            "{junk:?}"
        );
    }
    let got = writes(&format!("\x1b]52;c;{WORLD}\x07\x1b]52;c;Z\x07"));
    assert_eq!(got, [(Selection::Clipboard, String::new())]);
}

#[test]
fn the_data_need_not_be_text() {
    let mut t = term("\x1b]52;c;AP/+gA==\x07");
    assert_eq!(
        t.screen_mut().take_clipboard_writes(),
        [ClipboardWrite {
            selection: Selection::Clipboard,
            data: vec![0x00, 0xFF, 0xFE, 0x80]
        }]
    );
}

#[test]
fn a_sequence_without_both_parts_is_ignored() {
    assert_eq!(writes("\x1b]52\x07\x1b]52;\x07\x1b]52;c\x07"), []);
    // "c" alone is the Pc with no Pd at all, not an empty Pd.
    assert_eq!(writes(&format!("\x1b]52;{HELLO}\x07")), []);
}

#[test]
fn writing_can_be_turned_off() {
    let mut t = term(&format!("\x1b]52;c;{HELLO}\x07"));
    t.screen_mut().set_clipboard_write(false);
    // Turning it off drops what had not been collected.
    assert_eq!(t.screen_mut().take_clipboard_writes(), []);
    t.advance(format!("\x1b]52;c;{HELLO}\x07").as_bytes());
    assert_eq!(t.screen_mut().take_clipboard_writes(), []);
    t.screen_mut().set_clipboard_write(true);
    t.advance(format!("\x1b]52;c;{HELLO}\x07").as_bytes());
    assert_eq!(t.screen_mut().take_clipboard_writes().len(), 1);
}

#[test]
fn a_large_write_arrives_whole() {
    let data: Vec<u8> = (0..100_000u32).map(|n| (n % 251) as u8).collect();
    let mut encoded = String::new();
    // A local encoder, so the test does not lean on the code under test.
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for group in data.chunks(3) {
        let n = group.iter().fold(0u32, |n, &b| n << 8 | u32::from(b)) << (8 * (3 - group.len()));
        for index in 0..4 {
            if index <= group.len() {
                encoded.push(char::from(ALPHABET[(n >> (18 - 6 * index) & 63) as usize]));
            } else {
                encoded.push('=');
            }
        }
    }
    let mut t = term(&format!("\x1b]52;c;{encoded}\x07"));
    let got = t.screen_mut().take_clipboard_writes();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].data, data);
}

// --- Reading ------------------------------------------------------------------

#[test]
fn reading_is_off_by_default() {
    let mut t = term("\x1b]52;c;?\x07\x1b]52;;?\x07\x1b]52;p;?\x1b\\");
    assert_eq!(t.screen_mut().take_clipboard_requests(), []);
    assert_eq!(replies(&mut t), "");
    // And a question is not mistaken for a write.
    assert_eq!(t.screen_mut().take_clipboard_writes(), []);
}

#[test]
fn when_allowed_a_question_reaches_the_application_and_its_answer_goes_back() {
    let mut t = Terminal::new(20, 4);
    t.screen_mut().set_clipboard_read(true);
    t.advance(b"\x1b]52;c;?\x07");
    assert_eq!(
        replies(&mut t),
        "",
        "nothing is sent until the application answers"
    );
    let requests = t.screen_mut().take_clipboard_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].selection(), Selection::Clipboard);
    t.screen_mut()
        .answer_clipboard_request(&requests[0], b"hello");
    assert_eq!(replies(&mut t), format!("\x1b]52;c;{HELLO}\x07"));
    assert_eq!(t.screen_mut().take_clipboard_requests(), []);
}

#[test]
fn the_answer_repeats_the_letters_and_ends_the_way_the_question_did() {
    let mut t = Terminal::new(20, 4);
    t.screen_mut().set_clipboard_read(true);
    for (question, selection, answer) in [
        // esctest2 ManipulateSelectionData_default: no letters reads back
        // as "s0".
        (
            "\x1b]52;;?\x1b\\",
            Selection::Clipboard,
            format!("\x1b]52;s0;{HELLO}\x1b\\"),
        ),
        (
            "\x1b]52;p;?\x07",
            Selection::Primary,
            format!("\x1b]52;p;{HELLO}\x07"),
        ),
        // The first clipboard named that exists answers.
        (
            "\x1b]52;0pc;?\x07",
            Selection::Primary,
            format!("\x1b]52;0pc;{HELLO}\x07"),
        ),
    ] {
        t.advance(question.as_bytes());
        let requests = t.screen_mut().take_clipboard_requests();
        assert_eq!(requests.len(), 1, "{question:?}");
        assert_eq!(requests[0].selection(), selection, "{question:?}");
        t.screen_mut()
            .answer_clipboard_request(&requests[0], b"hello");
        assert_eq!(replies(&mut t), answer, "{question:?}");
    }
}

#[test]
fn a_question_about_no_clipboard_this_terminal_has_is_dropped() {
    let mut t = Terminal::new(20, 4);
    t.screen_mut().set_clipboard_read(true);
    t.advance(b"\x1b]52;q0;?\x07\x1b]52;x;?\x07");
    assert_eq!(t.screen_mut().take_clipboard_requests(), []);
}

#[test]
fn repeated_questions_do_not_pile_up() {
    let mut t = Terminal::new(20, 4);
    t.screen_mut().set_clipboard_read(true);
    t.advance("\x1b]52;c;?\x07\x1b]52;p;?\x07".repeat(500).as_bytes());
    let requests = t.screen_mut().take_clipboard_requests();
    assert_eq!(requests.len(), 2);
}

#[test]
fn an_answer_too_large_to_send_is_not_sent_in_part() {
    let mut t = Terminal::new(20, 4);
    t.screen_mut().set_clipboard_read(true);
    t.advance(b"\x1b[5n\x1b]52;c;?\x07");
    let requests = t.screen_mut().take_clipboard_requests();
    t.screen_mut()
        .answer_clipboard_request(&requests[0], &vec![b'x'; MAX_PENDING_REPLY_BYTES]);
    // The status reply that was already waiting is untouched.
    assert_eq!(replies(&mut t), "\x1b[0n");
}

#[test]
fn turning_reading_off_cancels_what_was_asked() {
    let mut t = Terminal::new(20, 4);
    t.screen_mut().set_clipboard_read(true);
    t.advance(b"\x1b]52;c;?\x07");
    let requests = t.screen_mut().take_clipboard_requests();
    t.advance(b"\x1b]52;p;?\x07");
    t.screen_mut().set_clipboard_read(false);
    assert_eq!(t.screen_mut().take_clipboard_requests(), []);
    // An answer to a question taken before the switch is not sent either.
    t.screen_mut()
        .answer_clipboard_request(&requests[0], b"secret");
    assert_eq!(replies(&mut t), "");
}

// --- Resets ---------------------------------------------------------------------

#[test]
fn a_full_reset_changes_neither_the_settings_nor_what_is_waiting() {
    // What is allowed is the application's choice; a program cannot switch
    // reading on, or lose the user a copy, by resetting the terminal.
    let mut t = term(&format!("\x1b]52;c;{HELLO}\x07\x1bc\x1b]52;c;?\x07"));
    assert_eq!(t.screen_mut().take_clipboard_requests(), []);
    assert_eq!(t.screen_mut().take_clipboard_writes().len(), 1);

    let mut t = Terminal::new(20, 4);
    t.screen_mut().set_clipboard_read(true);
    t.screen_mut().set_clipboard_write(false);
    t.advance(format!("\x1bc\x1b]52;c;?\x07\x1b]52;c;{HELLO}\x07").as_bytes());
    assert_eq!(t.screen_mut().take_clipboard_requests().len(), 1);
    assert_eq!(t.screen_mut().take_clipboard_writes(), []);
}

// --- Properties -------------------------------------------------------------------

proptest! {
    /// With reading off, which is the default, nothing a program sends as
    /// OSC 52 ever produces a reply or a request.
    #[test]
    fn with_reading_off_nothing_comes_back(
        payloads in prop::collection::vec(
            prop::collection::vec(prop::sample::select(b"cpqs07;?=AZaz+/ x".to_vec()), 0..24),
            1..6,
        ),
        bell in any::<bool>(),
    ) {
        let mut t = Terminal::new(10, 3);
        for payload in &payloads {
            t.advance(b"\x1b]52;");
            t.advance(payload);
            t.advance(if bell { b"\x07" } else { b"\x1b\\" });
        }
        prop_assert_eq!(t.take_replies(), b"");
        prop_assert_eq!(t.screen_mut().take_clipboard_requests(), []);
        prop_assert!(t.screen_mut().take_clipboard_writes().len() <= 2);
        prop_assert_eq!(t.screen().check_invariants(), Ok(()));
    }

    /// Any bytes written come out exactly as they went in.
    #[test]
    fn any_data_written_arrives_unchanged(data in prop::collection::vec(any::<u8>(), 0..300)) {
        use std::fmt::Write as _;
        // Hex is not base64; build the base64 by hand from 6-bit groups.
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut encoded = String::new();
        for group in data.chunks(3) {
            let n = group.iter().fold(0u32, |n, &b| n << 8 | u32::from(b)) << (8 * (3 - group.len()));
            for index in 0..=group.len() {
                encoded.push(char::from(ALPHABET[(n >> (18 - 6 * index) & 63) as usize]));
            }
        }
        let mut input = String::new();
        let _ = write!(input, "\x1b]52;c;{encoded}\x07");
        let mut t = Terminal::new(10, 3);
        t.advance(input.as_bytes());
        let got = t.screen_mut().take_clipboard_writes();
        prop_assert_eq!(got.len(), 1);
        prop_assert_eq!(&got[0].data, &data);
    }

    /// With reading on, an answer is always one whole OSC 52 reply that
    /// decodes to what the application gave.
    #[test]
    fn any_answer_is_one_whole_reply(
        data in prop::collection::vec(any::<u8>(), 0..200),
        targets in prop::sample::select(vec!["", "c", "p", "s", "cp", "0c"]),
        bell in any::<bool>(),
    ) {
        let end = if bell { "\x07" } else { "\x1b\\" };
        let mut t = Terminal::new(10, 3);
        t.screen_mut().set_clipboard_read(true);
        t.advance(format!("\x1b]52;{targets};?{end}").as_bytes());
        let requests = t.screen_mut().take_clipboard_requests();
        prop_assert_eq!(requests.len(), 1);
        t.screen_mut().answer_clipboard_request(&requests[0], &data);
        let reply = String::from_utf8(t.take_replies()).expect("ASCII");
        let shown = if targets.is_empty() { "s0" } else { targets };
        let prefix = format!("\x1b]52;{shown};");
        prop_assert!(reply.starts_with(&prefix) && reply.ends_with(end), "{:?}", reply);
        let body = &reply[prefix.len()..reply.len() - end.len()];
        prop_assert!(body.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)));
        // Feeding the answer's data back as a write returns the same bytes.
        t.advance(format!("\x1b]52;c;{body}\x07").as_bytes());
        let got = t.screen_mut().take_clipboard_writes();
        prop_assert_eq!(&got[0].data, &data);
    }
}
