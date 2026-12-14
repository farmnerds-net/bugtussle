//! The kitty keyboard protocol: the flags a program sets and what each key
//! sends under them.
//!
//! The source is the protocol's specification (kitty's
//! `docs/keyboard-protocol.rst`); section names are given at the tests.
//! Where it leaves something open, the test says what was chosen, and
//! `docs/DECISIONS.md` (2026-12-14, the kitty keyboard protocol) says why.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use bugtussle_core::Terminal;
use bugtussle_core::input::{
    Key, KeyEvent, KeyEventKind, Keypad, MediaKey, ModifierKey, Modifiers,
};
use bugtussle_core::parser::{Params, Parser, Perform};
use bugtussle_core::screen::MAX_KEYBOARD_STACK;
use proptest::prelude::*;

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const CTRL: Modifiers = Modifiers::CTRL;
const SUPER: Modifiers = Modifiers::SUPER;
const CAPS: Modifiers = Modifiers::CAPS_LOCK;
const NUM: Modifiers = Modifiers::NUM_LOCK;

const DISAMBIGUATE: u8 = 1;
const EVENTS: u8 = 2;
const ALTERNATES: u8 = 4;
const ALL_KEYS: u8 = 8;
const TEXT: u8 = 16;

// --- The flags ----------------------------------------------------------------------

/// The terminal's answers to everything in `input`, as text.
fn replies(input: &str) -> String {
    let mut term = Terminal::new(20, 4);
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).unwrap()
}

/// The flags in force after `input`, asked for with `CSI ? u`.
fn flags_after(input: &str) -> u8 {
    let reply = replies(&format!("{input}\x1b[?u"));
    reply
        .strip_prefix("\x1b[?")
        .and_then(|rest| rest.strip_suffix('u'))
        .unwrap_or_else(|| panic!("not a flags report: {reply:?}"))
        .parse()
        .unwrap()
}

#[test]
fn the_flags_start_at_zero_and_can_be_asked_for() {
    // "Progressive enhancement": CSI ? u is answered CSI ? flags u.
    assert_eq!(replies("\x1b[?u"), "\x1b[?0u");
    let term = Terminal::new(20, 4);
    assert_eq!(term.screen().keyboard_flags(), 0);
}

#[test]
fn pushing_sets_the_flags_and_popping_brings_the_old_ones_back() {
    assert_eq!(flags_after("\x1b[>5u"), 5);
    // "if flags omitted default to zero".
    assert_eq!(flags_after("\x1b[>5u\x1b[>u"), 0);
    assert_eq!(flags_after("\x1b[>1u\x1b[>3u"), 3);
    assert_eq!(flags_after("\x1b[>1u\x1b[>3u\x1b[<u"), 1);
    assert_eq!(flags_after("\x1b[>1u\x1b[>3u\x1b[<1u"), 1);
    assert_eq!(
        flags_after("\x1b[>1u\x1b[>3u\x1b[<0u"),
        1,
        "0 is the default, 1"
    );
    assert_eq!(flags_after("\x1b[>1u\x1b[>3u\x1b[<u\x1b[<u"), 0);
    // Several at once.
    assert_eq!(flags_after("\x1b[>1u\x1b[>3u\x1b[>7u\x1b[<2u"), 1);
    assert_eq!(flags_after("\x1b[>1u\x1b[>3u\x1b[<2u"), 0);
}

#[test]
fn popping_more_than_was_pushed_resets_the_flags() {
    // "If a pop request is received that empties the stack, all flags are
    // reset."
    assert_eq!(flags_after("\x1b[<u"), 0);
    assert_eq!(flags_after("\x1b[=5u\x1b[<u"), 0);
    assert_eq!(flags_after("\x1b[=1u\x1b[>3u\x1b[<9u"), 0);
    assert_eq!(flags_after("\x1b[>3u\x1b[<65535u\x1b[>1u\x1b[<u"), 0);
}

#[test]
fn setting_flags_replaces_adds_or_removes() {
    // CSI = flags ; mode u. Mode 1, the default, sets exactly these.
    assert_eq!(flags_after("\x1b[=5u"), 5);
    assert_eq!(flags_after("\x1b[=5u\x1b[=2u"), 2);
    assert_eq!(flags_after("\x1b[=5u\x1b[=2;1u"), 2);
    assert_eq!(flags_after("\x1b[=5u\x1b[=;1u"), 0);
    // Mode 2 sets the given bits and leaves the others.
    assert_eq!(flags_after("\x1b[=5u\x1b[=2;2u"), 7);
    assert_eq!(flags_after("\x1b[=5u\x1b[=4;2u"), 5);
    // Mode 3 resets the given bits and leaves the others.
    assert_eq!(flags_after("\x1b[=7u\x1b[=4;3u"), 3);
    assert_eq!(flags_after("\x1b[=3u\x1b[=4;3u"), 3);
    // Any other mode is not a request the protocol has.
    assert_eq!(flags_after("\x1b[=5u\x1b[=2;4u"), 5);
    assert_eq!(flags_after("\x1b[=5u\x1b[=2;0u"), 2, "0 is the default, 1");
}

#[test]
fn setting_does_not_touch_the_stack() {
    assert_eq!(flags_after("\x1b[>1u\x1b[=3u\x1b[<u"), 0);
    assert_eq!(flags_after("\x1b[=3u\x1b[>1u\x1b[=8u\x1b[<u"), 3);
}

#[test]
fn only_the_flags_bugtussle_has_are_set_or_reported() {
    // "terminals must only report the flags they support". Serials (32)
    // belong to kitty's protocol for opening URLs, which is not here.
    assert_eq!(flags_after("\x1b[>63u"), 31);
    assert_eq!(flags_after("\x1b[=255u"), 31);
    assert_eq!(flags_after("\x1b[=32u"), 0);
    assert_eq!(flags_after("\x1b[=1u\x1b[=32;2u"), 1);
    assert_eq!(flags_after("\x1b[=65535u"), 31);
}

#[test]
fn the_stack_is_bounded_and_drops_its_oldest_entry() {
    // "If a push request is received and the stack is full, the oldest
    // entry from the stack must be evicted."
    let limit = MAX_KEYBOARD_STACK;
    assert!((4..=64).contains(&limit));
    let pushes = limit + 4;
    let value = |push: usize| push % 31 + 1;
    let mut input = String::new();
    for push in 1..=pushes {
        input.push_str(&format!("\x1b[>{}u", value(push)));
    }
    assert_eq!(usize::from(flags_after(&input)), value(pushes));
    // Each pop brings back what was in force before the matching push, for
    // as many pushes as the stack holds.
    for pops in 1..=limit {
        let popped = format!("{input}\x1b[<{pops}u");
        let expected = value(pushes - pops);
        assert_eq!(usize::from(flags_after(&popped)), expected, "{pops} pops");
    }
    // The pushes before those are forgotten: one more pop finds the stack
    // empty and resets the flags.
    assert_eq!(flags_after(&format!("{input}\x1b[<{}u", limit + 1)), 0);
}

#[test]
fn the_main_and_alternate_screens_keep_their_own_flags() {
    // "Terminals must maintain separate stacks for the main and alternate
    // screens."
    assert_eq!(flags_after("\x1b[>1u\x1b[?1049h"), 0);
    assert_eq!(flags_after("\x1b[>1u\x1b[?1049h\x1b[>3u"), 3);
    assert_eq!(flags_after("\x1b[>1u\x1b[?1049h\x1b[>3u\x1b[?1049l"), 1);
    let both = "\x1b[>1u\x1b[?1049h\x1b[>3u\x1b[?1049l\x1b[?1049h";
    assert_eq!(flags_after(both), 3);
    // A pop on one screen takes nothing from the other.
    assert_eq!(flags_after("\x1b[>1u\x1b[?1049h\x1b[<u\x1b[?1049l"), 1);
    assert_eq!(flags_after("\x1b[>1u\x1b[?47h\x1b[=8u\x1b[?47l\x1b[<u"), 0);
}

#[test]
fn both_resets_clear_the_flags_and_stacks_of_both_screens() {
    for reset in ["\x1bc", "\x1b[!p"] {
        assert_eq!(
            flags_after(&format!("\x1b[>1u\x1b[>3u{reset}")),
            0,
            "{reset:?}"
        );
        // Nothing is left to pop.
        let popped = format!("\x1b[>1u\x1b[>3u{reset}\x1b[>8u\x1b[<u");
        assert_eq!(flags_after(&popped), 0, "{reset:?}");
        // The alternate screen's are cleared from the main screen too.
        let other = format!("\x1b[?1049h\x1b[>3u\x1b[?1049l{reset}\x1b[?1049h");
        assert_eq!(flags_after(&other), 0, "{reset:?}");
    }
}

#[test]
fn restore_cursor_is_still_restore_cursor() {
    // CSI u with no marker is SCORC, as it was before.
    let mut term = Terminal::new(20, 4);
    term.advance(b"\x1b[2;3H\x1b[s\x1b[H\x1b[u");
    let cursor = term.screen().cursor();
    assert_eq!((cursor.row, cursor.col), (1, 2));
    assert_eq!(term.screen().keyboard_flags(), 0);
    assert_eq!(term.take_replies(), b"");
}

// --- What keys send -------------------------------------------------------------------

/// What `event` sends with `flags` set, after `setup`.
fn sent_after(setup: &str, flags: u8, event: &KeyEvent) -> String {
    let mut term = Terminal::new(20, 4);
    term.advance(setup.as_bytes());
    term.advance(format!("\x1b[={flags}u").as_bytes());
    String::from_utf8(term.key(event)).unwrap()
}

fn sent(flags: u8, key: Key, mods: Modifiers) -> String {
    sent_after("", flags, &KeyEvent::press(key).with(mods))
}

fn kind(key: Key, mods: Modifiers, kind: KeyEventKind) -> KeyEvent {
    KeyEvent {
        kind,
        ..KeyEvent::press(key).with(mods)
    }
}

const A: Key = Key::Char('a');

#[test]
fn disambiguate_leaves_typing_alone() {
    // "Disambiguate escape codes": keys that type still send their text.
    assert_eq!(sent(DISAMBIGUATE, A, NONE), "a");
    assert_eq!(sent(DISAMBIGUATE, A, SHIFT), "A");
    assert_eq!(sent(DISAMBIGUATE, Key::Char(' '), NONE), " ");
    assert_eq!(sent(DISAMBIGUATE, Key::Char('é'), SHIFT), "É");
    let composed = KeyEvent::press(Key::Char('e')).text("€");
    assert_eq!(sent_after("", DISAMBIGUATE, &composed), "€");
}

#[test]
fn disambiguate_sends_escape_and_modified_keys_as_csi_u() {
    // "report the Esc, alt+key, ctrl+key, ctrl+alt+key, shift+alt+key keys
    // using CSI u sequences". The number is the key's unshifted character
    // and the modifiers are one more than their bits added up.
    assert_eq!(sent(DISAMBIGUATE, Key::Escape, NONE), "\x1b[27u");
    assert_eq!(sent(DISAMBIGUATE, Key::Escape, ALT), "\x1b[27;3u");
    assert_eq!(sent(DISAMBIGUATE, A, CTRL), "\x1b[97;5u");
    assert_eq!(sent(DISAMBIGUATE, A, ALT), "\x1b[97;3u");
    assert_eq!(sent(DISAMBIGUATE, A, CTRL | ALT), "\x1b[97;7u");
    assert_eq!(sent(DISAMBIGUATE, A, SHIFT | ALT), "\x1b[97;4u");
    assert_eq!(sent(DISAMBIGUATE, A, CTRL | SHIFT), "\x1b[97;6u");
    assert_eq!(sent(DISAMBIGUATE, A, SUPER), "\x1b[97;9u");
    assert_eq!(sent(DISAMBIGUATE, A, Modifiers::HYPER), "\x1b[97;17u");
    assert_eq!(sent(DISAMBIGUATE, A, Modifiers::META), "\x1b[97;33u");
    assert_eq!(sent(DISAMBIGUATE, Key::Char(' '), CTRL), "\x1b[32;5u");
    assert_eq!(sent(DISAMBIGUATE, Key::Char('['), ALT), "\x1b[91;3u");
    assert_eq!(sent(DISAMBIGUATE, Key::Char('é'), CTRL), "\x1b[233;5u");
    // "It must not be CSI 65; modifiers u": a host that names the key by
    // its capital still gets the unshifted number.
    assert_eq!(
        sent(DISAMBIGUATE, Key::Char('A'), CTRL | SHIFT),
        "\x1b[97;6u"
    );
}

#[test]
fn enter_tab_and_backspace_stay_as_they_were_unless_modified() {
    // "The only exceptions are the Enter, Tab and Backspace keys which
    // still generate the same bytes as in legacy mode", so that `reset`
    // can be typed after a program left the flags on. With a modifier
    // they are CSI u, which is how Shift+Enter is told from Enter
    // (Alacritty reads the specification the same way).
    assert_eq!(sent(DISAMBIGUATE, Key::Enter, NONE), "\r");
    assert_eq!(sent(DISAMBIGUATE, Key::Tab, NONE), "\t");
    assert_eq!(sent(DISAMBIGUATE, Key::Backspace, NONE), "\x7f");
    assert_eq!(sent(DISAMBIGUATE, Key::Enter, SHIFT), "\x1b[13;2u");
    assert_eq!(sent(DISAMBIGUATE, Key::Enter, CTRL), "\x1b[13;5u");
    assert_eq!(sent(DISAMBIGUATE, Key::Tab, SHIFT), "\x1b[9;2u");
    // The specification's own correction of fixterms.
    assert_eq!(sent(DISAMBIGUATE, Key::Tab, CTRL | SHIFT), "\x1b[9;6u");
    assert_eq!(sent(DISAMBIGUATE, Key::Backspace, CTRL), "\x1b[127;5u");
    assert_eq!(sent(DISAMBIGUATE, Key::Backspace, ALT), "\x1b[127;3u");
    // A lock is not a modifier held.
    assert_eq!(sent(DISAMBIGUATE, Key::Enter, CAPS | NUM), "\r");
    assert_eq!(sent(DISAMBIGUATE, Key::Enter, SHIFT | NUM), "\x1b[13;2u");
    // The legacy bytes follow the legacy modes.
    let enter = KeyEvent::press(Key::Enter);
    assert_eq!(sent_after("\x1b[20h", DISAMBIGUATE, &enter), "\r\n");
    let backspace = KeyEvent::press(Key::Backspace);
    assert_eq!(sent_after("\x1b[?67h", DISAMBIGUATE, &backspace), "\x08");
}

#[test]
fn lock_modifiers_are_not_reported_for_keys_that_type() {
    // "the Lock modifiers are not reported for text producing keys, to keep
    // them usable in legacy programs".
    assert_eq!(sent(DISAMBIGUATE, A, NUM), "a");
    assert_eq!(sent(DISAMBIGUATE, A, CTRL | NUM | CAPS), "\x1b[97;5u");
    // They are for the others: "If a modifier is active when the key event
    // occurs ... the key event must have the bit for that modifier set."
    assert_eq!(sent(DISAMBIGUATE, Key::Up, NUM), "\x1b[1;129A");
    assert_eq!(sent(DISAMBIGUATE, Key::Up, CAPS), "\x1b[1;65A");
    assert_eq!(sent(DISAMBIGUATE, Key::F(5), CAPS | SHIFT), "\x1b[15;66~");
    assert_eq!(sent(DISAMBIGUATE, Key::Escape, NUM), "\x1b[27;129u");
}

#[test]
fn caps_lock_capitalises_letters() {
    // The key is named by its unshifted character, so the lock is applied
    // here: letters only, and Shift undoes it.
    for flags in [0, DISAMBIGUATE] {
        assert_eq!(sent(flags, A, CAPS), "A", "flags {flags}");
        assert_eq!(sent(flags, A, CAPS | SHIFT), "a", "flags {flags}");
        assert_eq!(sent(flags, Key::Char('é'), CAPS), "É", "flags {flags}");
        assert_eq!(sent(flags, Key::Char('4'), CAPS), "4", "flags {flags}");
        let four = KeyEvent::press(Key::Char('4'))
            .with(CAPS | SHIFT)
            .shifted('$');
        assert_eq!(sent_after("", flags, &four), "$", "flags {flags}");
    }
    // Control gives the same control character either way.
    assert_eq!(sent(0, A, CAPS | CTRL), "\x01");
    assert_eq!(sent(0, A, CAPS | ALT), "\x1bA");
}

#[test]
fn functional_keys_have_one_form_whatever_the_cursor_key_mode() {
    // "all key events that do not generate text are represented in one of
    // the following two forms: CSI number; modifier u, CSI 1; modifier
    // [~ABCDEFHPQS]". The legacy SS3 forms "used only in cursor key mode"
    // belong to the legacy encoding.
    let table = [
        (Key::Up, "\x1b[A", "\x1b[1;5A"),
        (Key::Down, "\x1b[B", "\x1b[1;5B"),
        (Key::Right, "\x1b[C", "\x1b[1;5C"),
        (Key::Left, "\x1b[D", "\x1b[1;5D"),
        (Key::Home, "\x1b[H", "\x1b[1;5H"),
        (Key::End, "\x1b[F", "\x1b[1;5F"),
        (Key::Insert, "\x1b[2~", "\x1b[2;5~"),
        (Key::Delete, "\x1b[3~", "\x1b[3;5~"),
        (Key::PageUp, "\x1b[5~", "\x1b[5;5~"),
        (Key::PageDown, "\x1b[6~", "\x1b[6;5~"),
        (Key::F(1), "\x1b[P", "\x1b[1;5P"),
        (Key::F(2), "\x1b[Q", "\x1b[1;5Q"),
        // "CSI R conflicts with the Cursor Position Report".
        (Key::F(3), "\x1b[13~", "\x1b[13;5~"),
        (Key::F(4), "\x1b[S", "\x1b[1;5S"),
        (Key::F(5), "\x1b[15~", "\x1b[15;5~"),
        (Key::F(6), "\x1b[17~", "\x1b[17;5~"),
        (Key::F(7), "\x1b[18~", "\x1b[18;5~"),
        (Key::F(8), "\x1b[19~", "\x1b[19;5~"),
        (Key::F(9), "\x1b[20~", "\x1b[20;5~"),
        (Key::F(10), "\x1b[21~", "\x1b[21;5~"),
        (Key::F(11), "\x1b[23~", "\x1b[23;5~"),
        (Key::F(12), "\x1b[24~", "\x1b[24;5~"),
        (Key::F(13), "\x1b[57376u", "\x1b[57376;5u"),
        (Key::F(20), "\x1b[57383u", "\x1b[57383;5u"),
        (Key::F(35), "\x1b[57398u", "\x1b[57398;5u"),
        (Key::ScrollLock, "\x1b[57359u", "\x1b[57359;5u"),
        (Key::PrintScreen, "\x1b[57361u", "\x1b[57361;5u"),
        (Key::Pause, "\x1b[57362u", "\x1b[57362;5u"),
        (Key::Menu, "\x1b[57363u", "\x1b[57363;5u"),
        (Key::Media(MediaKey::Play), "\x1b[57428u", "\x1b[57428;5u"),
        (
            Key::Media(MediaKey::MuteVolume),
            "\x1b[57440u",
            "\x1b[57440;5u",
        ),
    ];
    for setup in ["", "\x1b[?1h", "\x1b="] {
        for (key, plain, with_control) in table {
            let press = KeyEvent::press(key);
            assert_eq!(sent_after(setup, DISAMBIGUATE, &press), plain, "{key:?}");
            assert_eq!(
                sent_after(setup, DISAMBIGUATE, &press.clone().with(CTRL)),
                with_control,
                "{key:?} with Control"
            );
        }
    }
    assert_eq!(sent(DISAMBIGUATE, Key::F(0), NONE), "");
    assert_eq!(sent(DISAMBIGUATE, Key::F(36), NONE), "");
}

#[test]
fn every_media_key_has_its_number() {
    let keys = [
        (MediaKey::Play, 57428),
        (MediaKey::Pause, 57429),
        (MediaKey::PlayPause, 57430),
        (MediaKey::Reverse, 57431),
        (MediaKey::Stop, 57432),
        (MediaKey::FastForward, 57433),
        (MediaKey::Rewind, 57434),
        (MediaKey::TrackNext, 57435),
        (MediaKey::TrackPrevious, 57436),
        (MediaKey::Record, 57437),
        (MediaKey::LowerVolume, 57438),
        (MediaKey::RaiseVolume, 57439),
        (MediaKey::MuteVolume, 57440),
    ];
    for (key, number) in keys {
        assert_eq!(
            sent(DISAMBIGUATE, Key::Media(key), NONE),
            format!("\x1b[{number}u"),
            "{key:?}"
        );
        // They have no legacy encoding.
        assert_eq!(sent(0, Key::Media(key), NONE), "", "{key:?}");
    }
}

#[test]
fn the_keypad_under_disambiguate() {
    // "all non text keypad keys will be reported as separate keys with CSI
    // u encoding, using dedicated numbers".
    let moving = [
        (Keypad::Enter, "\x1b[57414u"),
        (Keypad::Left, "\x1b[57417u"),
        (Keypad::Right, "\x1b[57418u"),
        (Keypad::Up, "\x1b[57419u"),
        (Keypad::Down, "\x1b[57420u"),
        (Keypad::PageUp, "\x1b[57421u"),
        (Keypad::PageDown, "\x1b[57422u"),
        (Keypad::Home, "\x1b[57423u"),
        (Keypad::End, "\x1b[57424u"),
        (Keypad::Insert, "\x1b[57425u"),
        (Keypad::Delete, "\x1b[57426u"),
        // "KP_BEGIN: 1 E".
        (Keypad::Begin, "\x1b[E"),
    ];
    for (key, expected) in moving {
        assert_eq!(
            sent(DISAMBIGUATE, Key::Keypad(key), NONE),
            expected,
            "{key:?}"
        );
    }
    assert_eq!(
        sent(DISAMBIGUATE, Key::Keypad(Keypad::Left), SHIFT),
        "\x1b[57417;2u"
    );
    assert_eq!(
        sent(DISAMBIGUATE, Key::Keypad(Keypad::Begin), CTRL),
        "\x1b[1;5E"
    );
    // They do not type, so the locks are reported for them as for any
    // other functional key.
    assert_eq!(
        sent(DISAMBIGUATE, Key::Keypad(Keypad::Enter), NUM),
        "\x1b[57414;129u"
    );
    // All keys implies disambiguate, for the keypad too.
    assert_eq!(
        sent(ALL_KEYS, Key::Keypad(Keypad::Left), NONE),
        "\x1b[57417u"
    );
    assert_eq!(
        sent(ALL_KEYS, Key::Keypad(Keypad::Enter), NONE),
        "\x1b[57414u"
    );
    // The keys that type, type; with a modifier held they are their own
    // keys, and as for other keys that type the locks are left out.
    let typing = [
        (Keypad::Digit(0), "0", 57399),
        (Keypad::Digit(5), "5", 57404),
        (Keypad::Digit(9), "9", 57408),
        (Keypad::Decimal, ".", 57409),
        (Keypad::Divide, "/", 57410),
        (Keypad::Multiply, "*", 57411),
        (Keypad::Subtract, "-", 57412),
        (Keypad::Add, "+", 57413),
        (Keypad::Equal, "=", 57415),
        (Keypad::Separator, ",", 57416),
    ];
    for (key, text, number) in typing {
        let key = Key::Keypad(key);
        assert_eq!(sent(DISAMBIGUATE, key, NUM), text, "{key:?}");
        assert_eq!(
            sent(DISAMBIGUATE, key, NUM | CTRL),
            format!("\x1b[{number};5u"),
            "{key:?}"
        );
        // The application keypad is a legacy mode.
        let press = KeyEvent::press(key);
        assert_eq!(sent_after("\x1b=", DISAMBIGUATE, &press), text, "{key:?}");
    }
}

#[test]
fn modifier_and_lock_keys_are_only_reported_with_all_keys() {
    // "with this mode, events for pressing modifier keys are reported."
    let keys = [
        (
            Key::Modifier(ModifierKey::LeftShift),
            SHIFT,
            "\x1b[57441;2u",
        ),
        (
            Key::Modifier(ModifierKey::LeftControl),
            CTRL,
            "\x1b[57442;5u",
        ),
        (Key::Modifier(ModifierKey::LeftAlt), ALT, "\x1b[57443;3u"),
        (
            Key::Modifier(ModifierKey::LeftSuper),
            SUPER,
            "\x1b[57444;9u",
        ),
        (Key::Modifier(ModifierKey::LeftHyper), NONE, "\x1b[57445u"),
        (Key::Modifier(ModifierKey::LeftMeta), NONE, "\x1b[57446u"),
        (
            Key::Modifier(ModifierKey::RightShift),
            SHIFT,
            "\x1b[57447;2u",
        ),
        (
            Key::Modifier(ModifierKey::RightControl),
            CTRL,
            "\x1b[57448;5u",
        ),
        (Key::Modifier(ModifierKey::RightAlt), ALT, "\x1b[57449;3u"),
        (
            Key::Modifier(ModifierKey::RightSuper),
            SUPER,
            "\x1b[57450;9u",
        ),
        (Key::Modifier(ModifierKey::RightHyper), NONE, "\x1b[57451u"),
        (Key::Modifier(ModifierKey::RightMeta), NONE, "\x1b[57452u"),
        (
            Key::Modifier(ModifierKey::IsoLevel3Shift),
            NONE,
            "\x1b[57453u",
        ),
        (
            Key::Modifier(ModifierKey::IsoLevel5Shift),
            NONE,
            "\x1b[57454u",
        ),
        (Key::CapsLock, CAPS, "\x1b[57358;65u"),
        (Key::NumLock, NUM, "\x1b[57360;129u"),
    ];
    for (key, mods, expected) in keys {
        assert_eq!(sent(ALL_KEYS, key, mods), expected, "{key:?}");
        for flags in [0, DISAMBIGUATE, DISAMBIGUATE | EVENTS | ALTERNATES | TEXT] {
            assert_eq!(sent(flags, key, mods), "", "{key:?} with flags {flags}");
        }
    }
    // The release of a modifier key says the modifier is no longer held:
    // the host gives the state after the event.
    let release = kind(
        Key::Modifier(ModifierKey::LeftShift),
        NONE,
        KeyEventKind::Release,
    );
    assert_eq!(
        sent_after("", ALL_KEYS | EVENTS, &release),
        "\x1b[57441;1:3u"
    );
}

// --- Event types ----------------------------------------------------------------------

#[test]
fn without_event_types_a_repeat_is_a_press_and_a_release_is_nothing() {
    for flags in [DISAMBIGUATE, ALL_KEYS, DISAMBIGUATE | ALTERNATES] {
        for (key, mods) in [(A, CTRL), (Key::Up, NONE), (Key::Escape, NONE), (A, NONE)] {
            let press = sent(flags, key, mods);
            let repeat = kind(key, mods, KeyEventKind::Repeat);
            assert_eq!(sent_after("", flags, &repeat), press, "{key:?}");
            let release = kind(key, mods, KeyEventKind::Release);
            assert_eq!(sent_after("", flags, &release), "", "{key:?}");
        }
    }
}

#[test]
fn event_types_mark_repeats_and_releases() {
    // "Event types": a sub-field of the modifiers, 2 for repeat and 3 for
    // release; the modifiers are then always there, 1 for none. A press
    // is the default and is not marked.
    let flags = DISAMBIGUATE | EVENTS;
    let all = |key, mods| {
        [
            KeyEventKind::Press,
            KeyEventKind::Repeat,
            KeyEventKind::Release,
        ]
        .map(|k| sent_after("", flags, &kind(key, mods, k)))
    };
    assert_eq!(all(A, CTRL), ["\x1b[97;5u", "\x1b[97;5:2u", "\x1b[97;5:3u"]);
    assert_eq!(
        all(Key::Escape, NONE),
        ["\x1b[27u", "\x1b[27;1:2u", "\x1b[27;1:3u"]
    );
    assert_eq!(all(Key::Up, NONE), ["\x1b[A", "\x1b[1;1:2A", "\x1b[1;1:3A"]);
    assert_eq!(
        all(Key::F(5), SHIFT),
        ["\x1b[15;2~", "\x1b[15;2:2~", "\x1b[15;2:3~"]
    );
    assert_eq!(
        all(Key::F(3), NONE),
        ["\x1b[13~", "\x1b[13;1:2~", "\x1b[13;1:3~"]
    );
    assert_eq!(
        all(Key::Keypad(Keypad::Enter), NONE),
        ["\x1b[57414u", "\x1b[57414;1:2u", "\x1b[57414;1:3u"]
    );
    // A key that types is text, and text has no events.
    assert_eq!(all(A, NONE), ["a", "a", ""]);
    assert_eq!(all(A, SHIFT), ["A", "A", ""]);
}

#[test]
fn enter_tab_and_backspace_have_no_release_without_all_keys() {
    // "The Enter, Tab and Backspace keys will not have release events
    // unless Report all keys as escape codes is also set".
    let flags = DISAMBIGUATE | EVENTS;
    for key in [Key::Enter, Key::Tab, Key::Backspace] {
        for mods in [NONE, SHIFT, CTRL] {
            let release = kind(key, mods, KeyEventKind::Release);
            assert_eq!(sent_after("", flags, &release), "", "{key:?} {mods:?}");
        }
        // Unmodified, a repeat is the same bytes again.
        let repeat = kind(key, NONE, KeyEventKind::Repeat);
        assert_eq!(
            sent_after("", flags, &repeat),
            sent(flags, key, NONE),
            "{key:?}"
        );
    }
    // Modified, they are escape codes and a repeat says so.
    let repeat = kind(Key::Enter, SHIFT, KeyEventKind::Repeat);
    assert_eq!(sent_after("", flags, &repeat), "\x1b[13;2:2u");
    // With all keys they are released like any other.
    let release = kind(Key::Enter, NONE, KeyEventKind::Release);
    assert_eq!(sent_after("", flags | ALL_KEYS, &release), "\x1b[13;1:3u");
}

#[test]
fn event_types_alone_report_the_keys_that_are_escape_codes_anyway() {
    // Without disambiguate the keys that type, Enter, Tab, Backspace and
    // Escape are pressed the legacy way; functional keys are in the
    // protocol's form so that their events can be told apart, and Escape,
    // which is not one of the three excepted keys, is released.
    assert_eq!(sent(EVENTS, A, CTRL), "\x01");
    assert_eq!(sent(EVENTS, A, ALT), "\x1ba");
    assert_eq!(sent(EVENTS, Key::Escape, NONE), "\x1b");
    assert_eq!(sent(EVENTS, Key::Tab, SHIFT), "\x1b[Z");
    let release = |key, mods| sent_after("", EVENTS, &kind(key, mods, KeyEventKind::Release));
    assert_eq!(release(A, CTRL), "");
    assert_eq!(release(Key::Enter, NONE), "");
    assert_eq!(release(Key::Escape, NONE), "\x1b[27;1:3u");
    assert_eq!(release(Key::Up, NONE), "\x1b[1;1:3A");
    assert_eq!(sent(EVENTS, Key::Up, NONE), "\x1b[A");
    let up = KeyEvent::press(Key::Up);
    assert_eq!(sent_after("\x1b[?1h", EVENTS, &up), "\x1b[A");
    // The keypad's keys of its own come with disambiguate. Without it the
    // keypad's cursor keys and Enter are the keys they are named for, as
    // in the legacy encoding, application keypad included.
    assert_eq!(sent(EVENTS, Key::Keypad(Keypad::Left), NONE), "\x1b[D");
    assert_eq!(release(Key::Keypad(Keypad::Left), SHIFT), "\x1b[1;2:3D");
    assert_eq!(sent(EVENTS, Key::Keypad(Keypad::Enter), NONE), "\r");
    assert_eq!(release(Key::Keypad(Keypad::Enter), NONE), "");
    let keypad_enter = KeyEvent::press(Key::Keypad(Keypad::Enter));
    assert_eq!(sent_after("\x1b=", EVENTS, &keypad_enter), "\x1bOM");
    assert_eq!(sent(EVENTS, Key::Keypad(Keypad::Digit(5)), NUM), "5");
}

// --- Alternate keys -------------------------------------------------------------------

#[test]
fn alternate_keys_add_the_shifted_and_base_layout_keys() {
    // "Report alternate keys": key:shifted:base. "the shifted key must be
    // present only if shift is also present in the modifiers".
    let flags = DISAMBIGUATE | ALTERNATES;
    let event = |c: char, mods| KeyEvent::press(Key::Char(c)).with(mods);
    let send = |event: &KeyEvent| sent_after("", flags, event);
    assert_eq!(
        send(&event('a', CTRL | SHIFT).shifted('A')),
        "\x1b[97:65;6u"
    );
    assert_eq!(send(&event('a', CTRL).shifted('A')), "\x1b[97;5u");
    assert_eq!(
        send(&event('=', CTRL | SHIFT).shifted('+')),
        "\x1b[61:43;6u"
    );
    // Without the host's word a letter's capital is known, and nothing
    // else is.
    assert_eq!(send(&event('a', CTRL | SHIFT)), "\x1b[97:65;6u");
    assert_eq!(send(&event('4', CTRL | SHIFT)), "\x1b[52;6u");
    // "if the user is using a Cyrillic keyboard ... pressing the ctrl+С
    // key will be ctrl+c in the standard layout": 99 after an empty
    // shifted key.
    let es = event('с', CTRL).base_layout('c');
    assert_eq!(send(&es), "\x1b[1089::99;5u");
    let shifted_es = event('с', CTRL | SHIFT).shifted('С').base_layout('c');
    assert_eq!(send(&shifted_es), "\x1b[1089:1057:99;6u");
    // A base layout key that is the key itself says nothing new.
    assert_eq!(send(&event('c', CTRL).base_layout('c')), "\x1b[99;5u");
    // "only if a key event was already going to be represented as an
    // escape code ... will this enhancement affect it".
    assert_eq!(send(&event('a', SHIFT).shifted('A')), "A");
    assert_eq!(send(&event('с', NONE).base_layout('c')), "с");
    // Keys that are not characters have no alternates.
    let up = KeyEvent::press(Key::Up).with(SHIFT).base_layout('k');
    assert_eq!(send(&up), "\x1b[1;2A");
    // And without the flag nothing is added.
    let plain = event('a', CTRL | SHIFT).shifted('A').base_layout('q');
    assert_eq!(sent_after("", DISAMBIGUATE, &plain), "\x1b[97;6u");
}

// --- All keys, and their text -------------------------------------------------------

#[test]
fn all_keys_makes_every_key_an_escape_code() {
    // "Report all keys as escape codes": "text will not be sent, instead
    // only key events are sent", "including Enter, Tab, Backspace".
    assert_eq!(sent(ALL_KEYS, A, NONE), "\x1b[97u");
    assert_eq!(sent(ALL_KEYS, A, SHIFT), "\x1b[97;2u");
    assert_eq!(sent(ALL_KEYS, Key::Char(' '), NONE), "\x1b[32u");
    assert_eq!(sent(ALL_KEYS, Key::Char('é'), NONE), "\x1b[233u");
    assert_eq!(sent(ALL_KEYS, Key::Enter, NONE), "\x1b[13u");
    assert_eq!(sent(ALL_KEYS, Key::Tab, NONE), "\x1b[9u");
    assert_eq!(sent(ALL_KEYS, Key::Backspace, NONE), "\x1b[127u");
    assert_eq!(sent(ALL_KEYS, Key::Escape, NONE), "\x1b[27u");
    assert_eq!(sent(ALL_KEYS, Key::Up, NONE), "\x1b[A");
    // "this enhancement implies all keys are automatically disambiguated".
    assert_eq!(sent(ALL_KEYS, A, CTRL), "\x1b[97;5u");
    // The lock modifiers are reported for every key now.
    assert_eq!(sent(ALL_KEYS, A, NUM), "\x1b[97;129u");
    assert_eq!(sent(ALL_KEYS, A, CAPS), "\x1b[97;65u");
    assert_eq!(sent(ALL_KEYS, Key::Enter, CAPS), "\x1b[13;65u");
    // The keypad's typing keys are their own keys.
    assert_eq!(
        sent(ALL_KEYS, Key::Keypad(Keypad::Digit(5)), NUM),
        "\x1b[57404;129u"
    );
    assert_eq!(
        sent(ALL_KEYS, Key::Keypad(Keypad::Add), NONE),
        "\x1b[57413u"
    );
    // Legacy modes that change bytes have nothing to change.
    let enter = KeyEvent::press(Key::Enter);
    assert_eq!(sent_after("\x1b[20h", ALL_KEYS, &enter), "\x1b[13u");
    let backspace = KeyEvent::press(Key::Backspace);
    assert_eq!(sent_after("\x1b[?67h", ALL_KEYS, &backspace), "\x1b[127u");
    // Text the host composed is not sent either: the program asked for
    // keys. It asks for the text with the next flag.
    let euro = KeyEvent::press(Key::Char('e')).text("€");
    assert_eq!(sent_after("", ALL_KEYS, &euro), "\x1b[101u");
    let committed = KeyEvent::press(Key::Unidentified).text("日本");
    assert_eq!(sent_after("", ALL_KEYS, &committed), "");
}

#[test]
fn all_keys_with_event_types_reports_everything_coming_up() {
    let flags = ALL_KEYS | EVENTS;
    let release = |key, mods| sent_after("", flags, &kind(key, mods, KeyEventKind::Release));
    assert_eq!(release(A, NONE), "\x1b[97;1:3u");
    assert_eq!(release(Key::Enter, NONE), "\x1b[13;1:3u");
    assert_eq!(release(Key::Tab, SHIFT), "\x1b[9;2:3u");
    assert_eq!(release(Key::Backspace, NONE), "\x1b[127;1:3u");
    let repeat = kind(A, NONE, KeyEventKind::Repeat);
    assert_eq!(sent_after("", flags, &repeat), "\x1b[97;1:2u");
}

#[test]
fn associated_text_is_a_third_field_of_code_points() {
    // "Report associated text" and "Text as code points". The
    // specification's examples: shift+a is CSI 97 ; 2 ; 65 u, and text
    // with no modifiers leaves the modifiers field empty.
    let flags = ALL_KEYS | TEXT;
    let send = |event: &KeyEvent| sent_after("", flags, event);
    assert_eq!(send(&KeyEvent::press(A)), "\x1b[97;;97u");
    assert_eq!(
        send(&KeyEvent::press(A).with(SHIFT).shifted('A')),
        "\x1b[97;2;65u"
    );
    assert_eq!(send(&KeyEvent::press(Key::Char(' '))), "\x1b[32;;32u");
    assert_eq!(send(&KeyEvent::press(A).with(CAPS)), "\x1b[97;65;65u");
    assert_eq!(
        send(&KeyEvent::press(Key::Keypad(Keypad::Digit(5))).with(NUM)),
        "\x1b[57404;129;53u"
    );
    // Composed text, several code points separated by colons; "If no
    // known key is associated with the text the key number 0 must be
    // used."
    assert_eq!(
        send(&KeyEvent::press(Key::Char('e')).text("€")),
        "\x1b[101;;8364u"
    );
    assert_eq!(
        send(&KeyEvent::press(Key::Unidentified).text("日本")),
        "\x1b[0;;26085:26412u"
    );
    // "The associated text must not contain control codes".
    assert_eq!(send(&KeyEvent::press(A).with(CTRL)), "\x1b[97;5u");
    assert_eq!(send(&KeyEvent::press(Key::Enter)), "\x1b[13u");
    assert_eq!(send(&KeyEvent::press(Key::Tab)), "\x1b[9u");
    assert_eq!(
        send(&KeyEvent::press(Key::Char('x')).text("a\x07b\u{9b}c\x7f")),
        "\x1b[120;;97:98:99u"
    );
    // A key that is not typing has no text: with Alt or Super held, or a
    // key that never types.
    assert_eq!(send(&KeyEvent::press(A).with(ALT)), "\x1b[97;3u");
    assert_eq!(send(&KeyEvent::press(A).with(SUPER)), "\x1b[97;9u");
    assert_eq!(send(&KeyEvent::press(Key::Up)), "\x1b[A");
    assert_eq!(send(&KeyEvent::press(Key::F(1))), "\x1b[P");
}

#[test]
fn text_comes_with_presses_and_repeats_and_not_with_releases() {
    let flags = ALL_KEYS | TEXT | EVENTS;
    let send = |k| sent_after("", flags, &kind(A, NONE, k));
    assert_eq!(send(KeyEventKind::Press), "\x1b[97;;97u");
    assert_eq!(send(KeyEventKind::Repeat), "\x1b[97;1:2;97u");
    assert_eq!(send(KeyEventKind::Release), "\x1b[97;1:3u");
}

#[test]
fn the_text_flag_without_all_keys_changes_nothing() {
    // "this flag is an enhancement to Report all keys as escape codes and
    // is undefined if used without it": here, no effect.
    for (key, mods) in [
        (A, NONE),
        (A, SHIFT),
        (A, CTRL),
        (Key::Up, NONE),
        (Key::Enter, NONE),
    ] {
        assert_eq!(
            sent(DISAMBIGUATE | TEXT, key, mods),
            sent(DISAMBIGUATE, key, mods),
            "{key:?} {mods:?}"
        );
    }
}

#[test]
fn everything_at_once() {
    let flags = DISAMBIGUATE | EVENTS | ALTERNATES | ALL_KEYS | TEXT;
    let event = KeyEvent {
        kind: KeyEventKind::Repeat,
        ..KeyEvent::press(Key::Char('a'))
            .with(SHIFT)
            .shifted('A')
            .base_layout('q')
    };
    assert_eq!(sent_after("", flags, &event), "\x1b[97:65:113;2:2;65u");
    let control = KeyEvent::press(Key::Char('с')).with(CTRL).base_layout('c');
    assert_eq!(sent_after("", flags, &control), "\x1b[1089::99;5u");
}

// --- Whatever the flags ---------------------------------------------------------------

#[test]
fn a_locked_keyboard_sends_nothing_under_any_flags() {
    for flags in 0..32 {
        for key in [A, Key::Up, Key::Enter, Key::Escape] {
            let event = KeyEvent::press(key);
            assert_eq!(sent_after("\x1b[2h", flags, &event), "", "flags {flags}");
        }
    }
}

#[test]
fn with_no_flags_the_new_keys_are_silent_and_text_is_text() {
    assert_eq!(sent(0, Key::Modifier(ModifierKey::LeftShift), SHIFT), "");
    assert_eq!(sent(0, Key::Unidentified, NONE), "");
    let committed = KeyEvent::press(Key::Unidentified).text("日本");
    assert_eq!(sent_after("", 0, &committed), "日本");
    assert_eq!(sent_after("", DISAMBIGUATE, &committed), "日本");
    assert_eq!(sent(DISAMBIGUATE, Key::Unidentified, CTRL), "");
    // Text is committed once: nothing comes with a release, whatever is
    // reported.
    let released = KeyEvent {
        kind: KeyEventKind::Release,
        ..committed
    };
    for flags in [0, EVENTS, DISAMBIGUATE | EVENTS, ALL_KEYS | TEXT | EVENTS] {
        assert_eq!(sent_after("", flags, &released), "", "flags {flags}");
    }
}

#[test]
fn the_keys_follow_the_screen_the_program_is_on() {
    // An editor sets its flags on the alternate screen; back on the main
    // screen the shell gets the legacy keys again.
    let mut term = Terminal::new(20, 4);
    term.advance(b"\x1b[?1049h\x1b[>1u");
    assert_eq!(term.key(&KeyEvent::press(Key::Escape)), b"\x1b[27u");
    term.advance(b"\x1b[?1049l");
    assert_eq!(term.key(&KeyEvent::press(Key::Escape)), b"\x1b");
    term.advance(b"\x1b[?1049h");
    assert_eq!(term.key(&KeyEvent::press(Key::Escape)), b"\x1b[27u");
    term.advance(b"\x1b[<u");
    assert_eq!(term.key(&KeyEvent::press(Key::Escape)), b"\x1b");
}

/// Counts what a key's bytes are when read back as terminal input.
#[derive(Default)]
struct Reader {
    text: usize,
    controls: usize,
    escapes: usize,
    sequences: Vec<(Vec<Vec<u16>>, u8)>,
    other: usize,
}

impl Perform for Reader {
    fn print(&mut self, _: char) {
        self.text += 1;
    }

    fn execute(&mut self, _: u8) {
        self.controls += 1;
    }

    fn esc_dispatch(&mut self, _: &[u8], _: bool, _: u8) {
        self.escapes += 1;
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        if ignore || !intermediates.is_empty() {
            self.other += 1;
        }
        let fields = params.iter().map(<[u16]>::to_vec).collect();
        self.sequences.push((fields, action));
    }

    fn osc_dispatch(&mut self, _: &[u8], _: bool) {
        self.other += 1;
    }

    fn hook(&mut self, _: &Params, _: &[u8], _: bool, _: u8) {
        self.other += 1;
    }

    fn put(&mut self, _: u8) {}

    fn unhook(&mut self) {}
}

fn read_back(bytes: &[u8]) -> Reader {
    let mut reader = Reader::default();
    Parser::new().advance(&mut reader, bytes);
    reader
}

fn any_key() -> impl Strategy<Value = Key> {
    let keypad = prop_oneof![
        (0u8..=9).prop_map(Keypad::Digit),
        Just(Keypad::Decimal),
        Just(Keypad::Add),
        Just(Keypad::Enter),
        Just(Keypad::Left),
        Just(Keypad::Home),
        Just(Keypad::Begin),
    ];
    prop_oneof![
        any::<char>().prop_map(Key::Char),
        (0x20u8..0x7f).prop_map(|byte| Key::Char(char::from(byte))),
        (1u8..=35).prop_map(Key::F),
        keypad.prop_map(Key::Keypad),
        Just(Key::Enter),
        Just(Key::Tab),
        Just(Key::Backspace),
        Just(Key::Escape),
        Just(Key::Insert),
        Just(Key::Delete),
        Just(Key::Home),
        Just(Key::Up),
        Just(Key::Menu),
        Just(Key::CapsLock),
        Just(Key::Pause),
        Just(Key::Unidentified),
        Just(Key::Modifier(ModifierKey::RightAlt)),
        Just(Key::Media(MediaKey::Stop)),
    ]
}

fn any_mods() -> impl Strategy<Value = Modifiers> {
    proptest::collection::vec(any::<bool>(), 8).prop_map(|held| {
        let all = [
            Modifiers::SHIFT,
            Modifiers::ALT,
            Modifiers::CTRL,
            Modifiers::SUPER,
            Modifiers::HYPER,
            Modifiers::META,
            Modifiers::CAPS_LOCK,
            Modifiers::NUM_LOCK,
        ];
        all.into_iter()
            .zip(held)
            .filter(|(_, held)| *held)
            .fold(Modifiers::NONE, |set, (modifier, _)| set | modifier)
    })
}

fn any_kind() -> impl Strategy<Value = KeyEventKind> {
    prop_oneof![
        Just(KeyEventKind::Press),
        Just(KeyEventKind::Repeat),
        Just(KeyEventKind::Release),
    ]
}

proptest! {
    #[test]
    fn with_all_keys_every_key_is_one_whole_csi_sequence(
        key in any_key(),
        mods in any_mods(),
        kind in any_kind(),
        shifted in proptest::option::of(any::<char>()),
        base in proptest::option::of(any::<char>()),
        text in proptest::option::of(".{0,6}"),
        other_flags in 0u8..32,
        modes in proptest::collection::vec(any::<bool>(), 4),
    ) {
        let flags = other_flags | ALL_KEYS;
        let mut term = Terminal::new(12, 3);
        let setup = ["\x1b[?1h", "\x1b=", "\x1b[20h", "\x1b[?67h"];
        for (mode, on) in setup.into_iter().zip(modes) {
            if on {
                term.advance(mode.as_bytes());
            }
        }
        term.advance(format!("\x1b[={flags}u").as_bytes());
        let event = KeyEvent { key, mods, kind, shifted, base_layout: base, text };
        let sent = term.key(&event);
        let read = read_back(&sent);
        // Nothing arrives as typing, a control character or anything but
        // one CSI sequence ending in a key's final byte.
        prop_assert_eq!((read.text, read.controls, read.escapes, read.other), (0, 0, 0, 0), "{:?}", sent);
        prop_assert!(read.sequences.len() <= 1, "{:?}", sent);
        if let Some((fields, action)) = read.sequences.first() {
            prop_assert!(b"u~ABCDEFHPQS".contains(action), "{:?}", sent);
            // Key, modifiers, text: no more fields than the protocol has,
            // and every code point of the text is printable.
            prop_assert!(fields.len() <= 3, "{:?}", sent);
            prop_assert!(fields.first().is_none_or(|key| key.len() <= 3), "{:?}", sent);
            prop_assert!(fields.get(1).is_none_or(|mods| mods.len() <= 2), "{:?}", sent);
        }
        prop_assert!(sent.len() <= 96, "{} bytes", sent.len());
        prop_assert_eq!(term.screen().check_invariants(), Ok(()));
    }

    #[test]
    fn with_disambiguate_no_key_sends_a_lone_escape_or_an_escape_prefix(
        key in any_key(),
        mods in any_mods(),
        kind in any_kind(),
        shifted in proptest::option::of(any::<char>()),
        flags in 0u8..32,
    ) {
        prop_assume!(flags & (DISAMBIGUATE | ALL_KEYS) != 0);
        let mut term = Terminal::new(12, 3);
        term.advance(format!("\x1b[={flags}u").as_bytes());
        let event = KeyEvent { key, mods, kind, shifted, base_layout: None, text: None };
        let sent = term.key(&event);
        let read = read_back(&sent);
        // The ambiguities the flag is for are gone: every escape byte
        // starts a CSI sequence, and what is not a sequence is text or one
        // of the three excepted keys.
        prop_assert_eq!(read.escapes, 0, "{:?}", sent);
        prop_assert_eq!(read.other, 0, "{:?}", sent);
        prop_assert_eq!(sent.iter().filter(|&&byte| byte == 0x1b).count(), read.sequences.len(), "{:?}", sent);
        if read.controls > 0 {
            let excepted = matches!(key, Key::Enter | Key::Tab | Key::Backspace);
            prop_assert!(excepted, "{:?} from {:?}", sent, key);
        }
    }

    #[test]
    fn any_sequence_of_flag_requests_keeps_the_flags_within_what_exists(
        requests in proptest::collection::vec((0u8..4, any::<u16>(), 0u16..5), 0..40),
    ) {
        let mut term = Terminal::new(12, 3);
        for (request, flags, mode) in requests {
            let sequence = match request {
                0 => format!("\x1b[>{flags}u"),
                1 => format!("\x1b[<{}u", flags % 4),
                2 => format!("\x1b[={flags};{mode}u"),
                _ => "\x1b[?1049h\x1b[?1049l\x1b[?47h".to_owned(),
            };
            term.advance(sequence.as_bytes());
            prop_assert!(term.screen().keyboard_flags() < 32);
        }
        term.advance(b"\x1b[?u");
        let expected = format!("\x1b[?{}u", term.screen().keyboard_flags());
        prop_assert_eq!(term.take_replies(), expected.into_bytes());
    }
}
