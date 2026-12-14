//! Keys to bytes, the legacy way: what xterm sends for a PC keyboard with
//! its defaults, Alt as an ESC prefix, and the modes a program can set.
//!
//! Sources, named at each test: xterm's control sequences document
//! ("PC-Style Function Keys", "VT220-Style Function Keys"), its `input.c`,
//! Xlib's `XLookupString` for what Control does to a character, and the
//! legacy tables of the kitty keyboard protocol specification, which
//! describe the same conventions.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use bugtussle_core::Terminal;
use bugtussle_core::input::{Key, KeyEvent, KeyEventKind, Keypad, Modifiers};
use proptest::prelude::*;

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const CTRL: Modifiers = Modifiers::CTRL;

/// What `key` with `mods` sends on a terminal that was first given `setup`.
fn sent_after(setup: &str, key: Key, mods: Modifiers) -> String {
    let mut term = Terminal::new(20, 4);
    term.advance(setup.as_bytes());
    let bytes = term.key(&KeyEvent::press(key).with(mods));
    String::from_utf8(bytes).expect("keys send valid UTF-8")
}

fn sent(key: Key, mods: Modifiers) -> String {
    sent_after("", key, mods)
}

fn char_key(c: char, mods: Modifiers) -> String {
    sent(Key::Char(c), mods)
}

// --- Keys that type ----------------------------------------------------------------

#[test]
fn a_character_key_sends_its_character() {
    assert_eq!(char_key('a', NONE), "a");
    assert_eq!(char_key('3', NONE), "3");
    assert_eq!(char_key(' ', NONE), " ");
    assert_eq!(char_key('é', NONE), "é");
    assert_eq!(char_key('日', NONE), "日");
}

#[test]
fn shift_sends_the_shifted_character() {
    // The host says what Shift makes of the key on its layout.
    let shifted = |c, with| {
        let mut term = Terminal::new(20, 4);
        let event = KeyEvent::press(Key::Char(c)).with(SHIFT).shifted(with);
        String::from_utf8(term.key(&event)).unwrap()
    };
    assert_eq!(shifted('4', '$'), "$");
    assert_eq!(shifted('ö', 'Ö'), "Ö");
    // Without that, a letter is upper-cased and anything else is left.
    assert_eq!(char_key('a', SHIFT), "A");
    assert_eq!(char_key('é', SHIFT), "É");
    assert_eq!(char_key('4', SHIFT), "4");
    // A letter whose capital is more than one character stays as it is.
    assert_eq!(char_key('ß', SHIFT), "ß");
}

#[test]
fn control_makes_a_control_character_of_what_xlib_does() {
    // XLookupString: '@' to '~' and space lose their top three bits.
    for (key, byte) in [
        ('a', 0x01),
        ('i', 0x09),
        ('m', 0x0d),
        ('z', 0x1a),
        ('[', 0x1b),
        ('\\', 0x1c),
        (']', 0x1d),
        ('`', 0x00),
        (' ', 0x00),
    ] {
        assert_eq!(char_key(key, CTRL).as_bytes(), [byte], "Ctrl+{key:?}");
    }
    // Digits: 2 is NUL, 3 to 7 are ESC to US, 8 is DEL; and slash is US.
    for (key, byte) in [
        ('2', 0x00),
        ('3', 0x1b),
        ('4', 0x1c),
        ('5', 0x1d),
        ('6', 0x1e),
        ('7', 0x1f),
        ('8', 0x7f),
        ('/', 0x1f),
    ] {
        assert_eq!(char_key(key, CTRL).as_bytes(), [byte], "Ctrl+{key:?}");
    }
    // Anything else is left as it is.
    for key in ['0', '1', '9', ';', '\'', ',', '.', '-', '=', 'é'] {
        assert_eq!(char_key(key, CTRL), key.to_string(), "Ctrl+{key:?}");
    }
}

#[test]
fn control_applies_to_the_shifted_character() {
    // As in X, where Control is applied to the symbol Shift gave: on a US
    // layout Ctrl+Shift+2 is Ctrl+@, Ctrl+Shift+6 is Ctrl+^, Ctrl+Shift+-
    // is Ctrl+_, and a letter gives the same either way.
    let both = Modifiers::CTRL | Modifiers::SHIFT;
    let with = |c, shifted| {
        let mut term = Terminal::new(20, 4);
        term.key(&KeyEvent::press(Key::Char(c)).with(both).shifted(shifted))
    };
    assert_eq!(with('2', '@'), [0x00]);
    assert_eq!(with('6', '^'), [0x1e]);
    assert_eq!(with('-', '_'), [0x1f]);
    assert_eq!(with('i', 'I'), [0x09]);
    assert_eq!(with('`', '~'), [0x1e]);
    // xterm adds one of its own: Ctrl+? is DEL (input.c).
    assert_eq!(with('/', '?'), [0x7f]);
    // Shift+1 is "!", which Control leaves alone.
    assert_eq!(with('1', '!'), b"!");
}

#[test]
fn alt_puts_escape_in_front() {
    // xterm with metaSendsEscape, and every terminal since.
    assert_eq!(char_key('x', ALT), "\x1bx");
    assert_eq!(char_key('x', ALT | SHIFT), "\x1bX");
    assert_eq!(char_key('é', ALT), "\x1bé");
    assert_eq!(char_key(' ', ALT), "\x1b ");
    assert_eq!(char_key('i', ALT | CTRL), "\x1b\x09");
    assert_eq!(char_key('3', ALT | CTRL), "\x1b\x1b");
    assert_eq!(char_key(' ', ALT | CTRL), "\x1b\x00");
}

#[test]
fn text_the_host_composed_is_sent_as_it_is() {
    // AltGr, a dead key or an input method made this text; the modifiers
    // that made it are not applied again.
    let mut term = Terminal::new(20, 4);
    let euro = KeyEvent::press(Key::Char('e'))
        .with(Modifiers::CTRL | Modifiers::ALT)
        .text("€");
    assert_eq!(term.key(&euro), "€".as_bytes());
    let word = KeyEvent::press(Key::Char('n')).text("日本語");
    assert_eq!(term.key(&word), "日本語".as_bytes());
}

#[test]
fn the_other_modifiers_do_not_change_what_a_key_types() {
    // Legacy encoding has no place for Super, Hyper, Meta or the locks
    // (xterm leaves Meta out of its parameters unless alwaysUseMods is set).
    for extra in [
        Modifiers::SUPER,
        Modifiers::HYPER,
        Modifiers::META,
        Modifiers::CAPS_LOCK,
        Modifiers::NUM_LOCK,
    ] {
        assert_eq!(char_key('3', extra), "3", "{extra:?}");
        assert_eq!(sent(Key::Up, extra), "\x1b[A", "{extra:?}");
        assert_eq!(sent(Key::F(5), extra | SHIFT), "\x1b[15;2~", "{extra:?}");
    }
    for extra in [
        Modifiers::SUPER,
        Modifiers::HYPER,
        Modifiers::META,
        Modifiers::NUM_LOCK,
    ] {
        assert_eq!(char_key('a', extra), "a", "{extra:?}");
    }
}

#[test]
fn caps_lock_capitalises_letters_and_shift_undoes_it() {
    // The host names a key by its unshifted character, so the lock has to
    // be applied here. (This file first expected "a": the lock was
    // ignored, and a host had no way to say otherwise.)
    assert_eq!(char_key('a', Modifiers::CAPS_LOCK), "A");
    assert_eq!(char_key('a', Modifiers::CAPS_LOCK | SHIFT), "a");
    assert_eq!(char_key('é', Modifiers::CAPS_LOCK), "É");
    assert_eq!(char_key('ß', Modifiers::CAPS_LOCK), "ß");
    assert_eq!(char_key('a', Modifiers::CAPS_LOCK | CTRL), "\x01");
    assert_eq!(char_key('a', Modifiers::CAPS_LOCK | ALT), "\x1bA");
}

#[test]
fn a_control_character_is_not_a_key_and_composed_text_has_none() {
    // Enter is `Key::Enter`, not the character it sends; and nothing a
    // keyboard layer composes has a control character in it, so one in
    // the text is dropped before a program reads it as a key.
    for control in ['\r', '\x1b', '\x7f', '\0', '\u{9b}'] {
        assert_eq!(char_key(control, NONE), "", "{control:?}");
        assert_eq!(char_key(control, ALT), "", "{control:?}");
    }
    let mut term = Terminal::new(20, 4);
    let composed = KeyEvent::press(Key::Char('x')).text("a\x1b[2Jb\r");
    assert_eq!(term.key(&composed), b"a[2Jb");
    // A shifted character that is a control character is not believed.
    let odd = KeyEvent::press(Key::Char('a')).with(SHIFT).shifted('\x03');
    assert_eq!(term.key(&odd), b"A");
}

// --- Enter, Tab, Backspace, Escape ------------------------------------------------

#[test]
fn enter_tab_backspace_and_escape() {
    // The "C0 controls" table of the kitty specification's legacy section,
    // which is also what xterm sends.
    let rows: [(Key, [&str; 7]); 4] = [
        (
            Key::Enter,
            ["\r", "\r", "\x1b\r", "\r", "\r", "\x1b\r", "\x1b\r"],
        ),
        (
            Key::Escape,
            [
                "\x1b", "\x1b", "\x1b\x1b", "\x1b", "\x1b", "\x1b\x1b", "\x1b\x1b",
            ],
        ),
        (
            Key::Backspace,
            [
                "\x7f", "\x08", "\x1b\x7f", "\x7f", "\x08", "\x1b\x7f", "\x1b\x08",
            ],
        ),
        (
            Key::Tab,
            [
                "\t",
                "\t",
                "\x1b\t",
                "\x1b[Z",
                "\x1b[Z",
                "\x1b\x1b[Z",
                "\x1b\t",
            ],
        ),
    ];
    let columns = [
        NONE,
        CTRL,
        ALT,
        SHIFT,
        CTRL | SHIFT,
        ALT | SHIFT,
        CTRL | ALT,
    ];
    for (key, expected) in rows {
        for (mods, expected) in columns.into_iter().zip(expected) {
            assert_eq!(sent(key, mods), expected, "{key:?} with {mods:?}");
        }
    }
}

#[test]
fn shift_makes_tab_a_back_tab_whatever_else_is_held() {
    assert_eq!(sent(Key::Tab, SHIFT | CTRL | ALT), "\x1b\x1b[Z");
    assert_eq!(sent(Key::Tab, SHIFT | Modifiers::SUPER), "\x1b[Z");
}

#[test]
fn backspace_follows_the_backarrow_key_mode() {
    // DECBKM (`?67`): set, Backspace sends BS and Control gives DEL; the
    // other way round when reset (xterm's IsBackarrowToggle).
    assert_eq!(sent_after("\x1b[?67h", Key::Backspace, NONE), "\x08");
    assert_eq!(sent_after("\x1b[?67h", Key::Backspace, CTRL), "\x7f");
    assert_eq!(sent_after("\x1b[?67h", Key::Backspace, ALT), "\x1b\x08");
    assert_eq!(
        sent_after("\x1b[?67h\x1b[?67l", Key::Backspace, NONE),
        "\x7f"
    );
}

#[test]
fn enter_adds_a_line_feed_in_new_line_mode() {
    // LNM: xterm's unparseputc follows every carriage return it sends with
    // a line feed, whichever key made it.
    assert_eq!(sent_after("\x1b[20h", Key::Enter, NONE), "\r\n");
    assert_eq!(sent_after("\x1b[20h", Key::Enter, ALT), "\x1b\r\n");
    assert_eq!(sent_after("\x1b[20h", Key::Char('m'), CTRL), "\r\n");
    assert_eq!(
        sent_after("\x1b[20h", Key::Keypad(Keypad::Enter), NONE),
        "\r\n"
    );
    assert_eq!(sent_after("\x1b[20h\x1b[20l", Key::Enter, NONE), "\r");
    // A line feed typed is one line feed.
    assert_eq!(sent_after("\x1b[20h", Key::Char('j'), CTRL), "\n");
}

// --- Cursor, editing and function keys -----------------------------------------

#[test]
fn cursor_keys_and_home_and_end() {
    // "PC-Style Function Keys": CSI in normal mode, SS3 with DECCKM.
    for (key, letter) in [
        (Key::Up, 'A'),
        (Key::Down, 'B'),
        (Key::Right, 'C'),
        (Key::Left, 'D'),
        (Key::Home, 'H'),
        (Key::End, 'F'),
    ] {
        assert_eq!(sent(key, NONE), format!("\x1b[{letter}"), "{key:?}");
        assert_eq!(
            sent_after("\x1b[?1h", key, NONE),
            format!("\x1bO{letter}"),
            "{key:?} with DECCKM"
        );
        assert_eq!(
            sent_after("\x1b[?1h\x1b[?1l", key, NONE),
            format!("\x1b[{letter}"),
            "{key:?} with DECCKM reset again"
        );
        // With a modifier the form is CSI 1 ; m letter in either mode.
        assert_eq!(sent(key, SHIFT), format!("\x1b[1;2{letter}"), "{key:?}");
        assert_eq!(
            sent_after("\x1b[?1h", key, CTRL),
            format!("\x1b[1;5{letter}"),
            "{key:?} with DECCKM"
        );
    }
}

#[test]
fn the_editing_keys() {
    for (key, number) in [
        (Key::Insert, 2),
        (Key::Delete, 3),
        (Key::PageUp, 5),
        (Key::PageDown, 6),
    ] {
        assert_eq!(sent(key, NONE), format!("\x1b[{number}~"), "{key:?}");
        assert_eq!(sent(key, ALT), format!("\x1b[{number};3~"), "{key:?}");
        // DECCKM is for the cursor keys only.
        assert_eq!(
            sent_after("\x1b[?1h", key, NONE),
            format!("\x1b[{number}~"),
            "{key:?} with DECCKM"
        );
    }
}

#[test]
fn the_modifier_parameter() {
    // xterm's table: 2 Shift, 3 Alt, 4 Shift+Alt, 5 Control, 6 Shift+Control,
    // 7 Alt+Control, 8 all three.
    let table = [
        (SHIFT, 2),
        (ALT, 3),
        (SHIFT | ALT, 4),
        (CTRL, 5),
        (SHIFT | CTRL, 6),
        (ALT | CTRL, 7),
        (SHIFT | ALT | CTRL, 8),
    ];
    for (mods, code) in table {
        assert_eq!(sent(Key::Up, mods), format!("\x1b[1;{code}A"), "{mods:?}");
        assert_eq!(
            sent(Key::Delete, mods),
            format!("\x1b[3;{code}~"),
            "{mods:?}"
        );
        assert_eq!(sent(Key::F(1), mods), format!("\x1b[1;{code}P"), "{mods:?}");
        assert_eq!(
            sent(Key::F(12), mods),
            format!("\x1b[24;{code}~"),
            "{mods:?}"
        );
    }
}

#[test]
fn function_keys() {
    // F1 to F4 are SS3 P to S, and CSI 1 ; m P to S with a modifier.
    for (number, letter) in [(1, 'P'), (2, 'Q'), (3, 'R'), (4, 'S')] {
        assert_eq!(sent(Key::F(number), NONE), format!("\x1bO{letter}"));
        assert_eq!(sent(Key::F(number), CTRL), format!("\x1b[1;5{letter}"));
        // DECCKM does not touch them.
        assert_eq!(
            sent_after("\x1b[?1h", Key::F(number), NONE),
            format!("\x1bO{letter}")
        );
    }
    // F5 to F12, then the VT220's F13 to F20, with the gaps the VT220 has.
    let codes = [
        (5, 15),
        (6, 17),
        (7, 18),
        (8, 19),
        (9, 20),
        (10, 21),
        (11, 23),
        (12, 24),
        (13, 25),
        (14, 26),
        (15, 28),
        (16, 29),
        (17, 31),
        (18, 32),
        (19, 33),
        (20, 34),
    ];
    for (number, code) in codes {
        assert_eq!(
            sent(Key::F(number), NONE),
            format!("\x1b[{code}~"),
            "F{number}"
        );
        assert_eq!(
            sent(Key::F(number), SHIFT),
            format!("\x1b[{code};2~"),
            "F{number}"
        );
    }
    // Past F20 xterm numbers them on from 42 (input.c, decfuncvalue).
    assert_eq!(sent(Key::F(21), NONE), "\x1b[42~");
    assert_eq!(sent(Key::F(24), NONE), "\x1b[45~");
    assert_eq!(sent(Key::F(35), NONE), "\x1b[56~");
    // There is no F0 and no F36.
    assert_eq!(sent(Key::F(0), NONE), "");
    assert_eq!(sent(Key::F(36), NONE), "");
}

#[test]
fn the_menu_key_is_the_vt220s_do_key() {
    // xterm maps XK_Menu to 29, the code of F16.
    assert_eq!(sent(Key::Menu, NONE), "\x1b[29~");
    assert_eq!(sent(Key::Menu, SHIFT), "\x1b[29;2~");
}

#[test]
fn keys_with_no_legacy_encoding_send_nothing() {
    for key in [
        Key::CapsLock,
        Key::ScrollLock,
        Key::NumLock,
        Key::PrintScreen,
        Key::Pause,
    ] {
        assert_eq!(sent(key, NONE), "", "{key:?}");
        assert_eq!(sent(key, CTRL), "", "{key:?}");
    }
}

// --- The keypad ----------------------------------------------------------------------

const NUM: Modifiers = Modifiers::NUM_LOCK;

#[test]
fn the_keypad_in_numeric_mode_types_what_is_on_its_keys() {
    for (key, text) in [
        (Keypad::Digit(0), "0"),
        (Keypad::Digit(9), "9"),
        (Keypad::Decimal, "."),
        (Keypad::Divide, "/"),
        (Keypad::Multiply, "*"),
        (Keypad::Subtract, "-"),
        (Keypad::Add, "+"),
        (Keypad::Separator, ","),
        (Keypad::Equal, "="),
        (Keypad::Enter, "\r"),
    ] {
        assert_eq!(sent(Key::Keypad(key), NONE), text, "{key:?}");
        assert_eq!(sent(Key::Keypad(key), NUM), text, "{key:?} with Num Lock");
    }
    // xterm sends the character from its table whatever is held down.
    assert_eq!(sent(Key::Keypad(Keypad::Digit(5)), ALT), "5");
    assert_eq!(sent(Key::Keypad(Keypad::Digit(5)), CTRL), "5");
    assert_eq!(sent(Key::Keypad(Keypad::Divide), CTRL | SHIFT), "/");
    assert_eq!(sent(Key::Keypad(Keypad::Enter), ALT), "\r");
}

#[test]
fn the_application_keypad_sends_ss3_codes() {
    // "VT220-Style Function Keys": DECKPAM, `ESC =`.
    for (key, letter) in [
        (Keypad::Digit(0), 'p'),
        (Keypad::Digit(1), 'q'),
        (Keypad::Digit(5), 'u'),
        (Keypad::Digit(9), 'y'),
        (Keypad::Decimal, 'n'),
        (Keypad::Divide, 'o'),
        (Keypad::Multiply, 'j'),
        (Keypad::Subtract, 'm'),
        (Keypad::Add, 'k'),
        (Keypad::Separator, 'l'),
        (Keypad::Equal, 'X'),
        (Keypad::Enter, 'M'),
    ] {
        assert_eq!(
            sent_after("\x1b=", Key::Keypad(key), NONE),
            format!("\x1bO{letter}"),
            "{key:?}"
        );
        // `ESC >` and `?66l` both end it.
        let plain = sent(Key::Keypad(key), NONE);
        assert_eq!(sent_after("\x1b=\x1b>", Key::Keypad(key), NONE), plain);
        assert_eq!(
            sent_after("\x1b[?66h\x1b[?66l", Key::Keypad(key), NONE),
            plain
        );
    }
    assert_eq!(
        sent_after("\x1b[?66h", Key::Keypad(Keypad::Add), NONE),
        "\x1bOk"
    );
    // With a modifier xterm puts its parameter between SS3 and the letter
    // (input.c: MODIFIER_PARM on the SS3 reply).
    assert_eq!(
        sent_after("\x1b=", Key::Keypad(Keypad::Digit(5)), SHIFT),
        "\x1bO2u"
    );
    assert_eq!(
        sent_after("\x1b=", Key::Keypad(Keypad::Enter), CTRL | ALT),
        "\x1bO7M"
    );
}

#[test]
fn num_lock_overrides_the_application_keypad() {
    // "Use the NumLock key to override the application mode." vim turns
    // the application keypad on and expects digits from a keypad with Num
    // Lock lit.
    for (key, text) in [
        (Keypad::Digit(7), "7"),
        (Keypad::Decimal, "."),
        (Keypad::Add, "+"),
        (Keypad::Enter, "\r"),
    ] {
        assert_eq!(sent_after("\x1b=", Key::Keypad(key), NUM), text, "{key:?}");
    }
}

#[test]
fn keypad_keys_that_move_are_the_keys_they_are_named_for() {
    // With Num Lock off the keypad is a second set of cursor and editing
    // keys. xterm turns XK_KP_Home and its neighbours into XK_Home and so
    // on before anything else, application keypad or not.
    let pairs = [
        (Keypad::Up, Key::Up),
        (Keypad::Down, Key::Down),
        (Keypad::Left, Key::Left),
        (Keypad::Right, Key::Right),
        (Keypad::Home, Key::Home),
        (Keypad::End, Key::End),
        (Keypad::PageUp, Key::PageUp),
        (Keypad::PageDown, Key::PageDown),
        (Keypad::Insert, Key::Insert),
        (Keypad::Delete, Key::Delete),
    ];
    for setup in ["", "\x1b=", "\x1b[?1h", "\x1b=\x1b[?1h"] {
        for (keypad, key) in pairs {
            for mods in [NONE, SHIFT, CTRL | ALT] {
                assert_eq!(
                    sent_after(setup, Key::Keypad(keypad), mods),
                    sent_after(setup, key, mods),
                    "{keypad:?} with {mods:?} after {setup:?}"
                );
            }
        }
    }
    // The middle key, 5 with Num Lock off, is "Begin": CSI E, a cursor key.
    assert_eq!(sent(Key::Keypad(Keypad::Begin), NONE), "\x1b[E");
    assert_eq!(
        sent_after("\x1b[?1h", Key::Keypad(Keypad::Begin), NONE),
        "\x1bOE"
    );
    assert_eq!(sent(Key::Keypad(Keypad::Begin), CTRL), "\x1b[1;5E");
}

// --- Modes that stop or echo typing --------------------------------------------------

#[test]
fn a_locked_keyboard_sends_nothing() {
    // KAM (mode 2): xterm's Input returns at once.
    assert_eq!(sent_after("\x1b[2h", Key::Char('a'), NONE), "");
    assert_eq!(sent_after("\x1b[2h", Key::Enter, NONE), "");
    assert_eq!(sent_after("\x1b[2h", Key::Up, CTRL), "");
    assert_eq!(sent_after("\x1b[2h\x1b[2l", Key::Char('a'), NONE), "a");
}

#[test]
fn only_presses_and_repeats_send_in_the_legacy_encoding() {
    let mut term = Terminal::new(20, 4);
    let event = |kind| KeyEvent {
        kind,
        ..KeyEvent::press(Key::Char('a'))
    };
    assert_eq!(term.key(&event(KeyEventKind::Press)), b"a");
    assert_eq!(term.key(&event(KeyEventKind::Repeat)), b"a");
    assert_eq!(term.key(&event(KeyEventKind::Release)), b"");
    let up = KeyEvent {
        kind: KeyEventKind::Release,
        ..KeyEvent::press(Key::Up)
    };
    assert_eq!(term.key(&up), b"");
}

#[test]
fn with_send_receive_mode_reset_typing_is_echoed_on_the_terminal() {
    // SRM (mode 12) reset: "we echo characters locally" (xterm).
    let mut term = Terminal::new(20, 4);
    term.advance(b"\x1b[12l");
    assert_eq!(term.key(&KeyEvent::press(Key::Char('h'))), b"h");
    assert_eq!(term.key(&KeyEvent::press(Key::Char('i'))), b"i");
    assert_eq!(term.screen().lines()[0], "hi");
    // What a key sends is what is echoed, so Enter is a carriage return.
    term.key(&KeyEvent::press(Key::Enter));
    term.key(&KeyEvent::press(Key::Char('y')));
    assert_eq!(term.screen().lines()[0], "yi");

    // Set again (the default), nothing is echoed.
    let mut term = Terminal::new(20, 4);
    term.key(&KeyEvent::press(Key::Char('h')));
    assert_eq!(term.screen().lines()[0], "");
    term.advance(b"\x1b[12l\x1b[12h");
    term.key(&KeyEvent::press(Key::Char('h')));
    assert_eq!(term.screen().lines()[0], "");
}

#[test]
fn encoding_a_key_does_not_change_the_terminal() {
    // `Screen::encode_key` is the same answer without the echo.
    let mut term = Terminal::new(20, 4);
    term.advance(b"\x1b[12l\x1b[?1h");
    let bytes = term.screen().encode_key(&KeyEvent::press(Key::Up));
    assert_eq!(bytes, b"\x1bOA");
    let typed = term.screen().encode_key(&KeyEvent::press(Key::Char('q')));
    assert_eq!(typed, b"q");
    assert_eq!(term.screen().lines()[0], "");
}

// --- Every key, every modifier, every mode ------------------------------------------

fn any_key() -> impl Strategy<Value = Key> {
    let keypad = prop_oneof![
        (0u8..=12).prop_map(Keypad::Digit),
        Just(Keypad::Decimal),
        Just(Keypad::Divide),
        Just(Keypad::Multiply),
        Just(Keypad::Subtract),
        Just(Keypad::Add),
        Just(Keypad::Enter),
        Just(Keypad::Equal),
        Just(Keypad::Separator),
        Just(Keypad::Left),
        Just(Keypad::Right),
        Just(Keypad::Up),
        Just(Keypad::Down),
        Just(Keypad::PageUp),
        Just(Keypad::PageDown),
        Just(Keypad::Home),
        Just(Keypad::End),
        Just(Keypad::Insert),
        Just(Keypad::Delete),
        Just(Keypad::Begin),
    ];
    prop_oneof![
        any::<char>().prop_map(Key::Char),
        (0x20u8..0x7f).prop_map(|byte| Key::Char(char::from(byte))),
        any::<u8>().prop_map(Key::F),
        keypad.prop_map(Key::Keypad),
        Just(Key::Enter),
        Just(Key::Tab),
        Just(Key::Backspace),
        Just(Key::Escape),
        Just(Key::Insert),
        Just(Key::Delete),
        Just(Key::Home),
        Just(Key::End),
        Just(Key::PageUp),
        Just(Key::PageDown),
        Just(Key::Up),
        Just(Key::Down),
        Just(Key::Left),
        Just(Key::Right),
        Just(Key::Menu),
        Just(Key::CapsLock),
        Just(Key::ScrollLock),
        Just(Key::NumLock),
        Just(Key::PrintScreen),
        Just(Key::Pause),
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

/// The modes a key's encoding depends on, each set or not.
fn any_setup() -> impl Strategy<Value = String> {
    proptest::collection::vec(any::<bool>(), 5).prop_map(|on| {
        let modes = ["\x1b[?1h", "\x1b=", "\x1b[20h", "\x1b[?67h", "\x1b[12l"];
        modes
            .into_iter()
            .zip(on)
            .filter(|(_, on)| *on)
            .map(|(mode, _)| mode)
            .collect()
    })
}

proptest! {
    #[test]
    fn any_key_sends_a_few_bytes_of_valid_text_and_leaves_the_terminal_sound(
        key in any_key(),
        mods in any_mods(),
        shifted in proptest::option::of(any::<char>()),
        release in any::<bool>(),
        setup in any_setup(),
    ) {
        let mut term = Terminal::new(12, 3);
        term.advance(setup.as_bytes());
        let event = KeyEvent {
            kind: if release { KeyEventKind::Release } else { KeyEventKind::Press },
            shifted,
            ..KeyEvent::press(key).with(mods)
        };
        let encoded = term.screen().encode_key(&event);
        let sent = term.key(&event);
        // Encoding is the same with and without the echo.
        prop_assert_eq!(&encoded, &sent);
        // The longest are a modified function key and Alt with a
        // four-byte character: nothing a program must buffer for.
        prop_assert!(sent.len() <= 8, "{:?} is {} bytes", sent, sent.len());
        prop_assert!(std::str::from_utf8(&sent).is_ok(), "{:?}", sent);
        if release {
            prop_assert!(sent.is_empty());
        }
        // A repeat is a press.
        let repeat = KeyEvent { kind: KeyEventKind::Repeat, ..event.clone() };
        if !release {
            prop_assert_eq!(term.screen().encode_key(&repeat), sent);
        }
        // Whatever was echoed, the screen is still a screen.
        prop_assert_eq!(term.screen().check_invariants(), Ok(()));
    }

    #[test]
    fn a_locked_keyboard_sends_nothing_whatever_the_key(
        key in any_key(),
        mods in any_mods(),
    ) {
        let mut term = Terminal::new(12, 3);
        term.advance(b"\x1b[2h");
        prop_assert!(term.key(&KeyEvent::press(key).with(mods)).is_empty());
    }
}
