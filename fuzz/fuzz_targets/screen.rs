//! Fuzz the whole headless terminal: parser, screen model, replies, and
//! resizes mixed into the output.
//!
//! The input is read as a small script. The first three bytes choose the
//! screen size and the scrollback limit. After that, bytes are program
//! output, except that `0xFF c r` resizes the screen, `0xFE` collects the
//! pending replies and `0xFD k v m` presses a key. (None of the three bytes
//! can appear in valid UTF-8, so nothing a real program prints is lost by
//! giving them a meaning here.)
//!
//! Whatever the script, the terminal must not panic, hang or grow without
//! bound, and the screen must stay internally consistent.

#![no_main]

use bugtussle_core::Terminal;
use bugtussle_core::input::{Key, KeyEvent, KeyEventKind, Keypad, MediaKey, ModifierKey, Modifiers};
use bugtussle_core::parser::{Params, Parser, Perform};
use bugtussle_core::screen::{MAX_PENDING_REPLY_BYTES, MAX_WINDOW_REQUESTS, WindowInfo};
use libfuzzer_sys::fuzz_target;

const MAX_COLS: u8 = 48;
const MAX_ROWS: u8 = 14;

fn check(term: &Terminal, what: &str) {
    if let Err(problem) = term.screen().check_invariants() {
        panic!("after {what}: {problem}");
    }
    assert!(term.screen().replies().len() <= MAX_PENDING_REPLY_BYTES);
    // At most one write waits for each of the two clipboards.
    assert!(term.screen().pending_clipboard_writes().count() <= 2);
    assert!(term.screen().pending_window_requests().len() <= MAX_WINDOW_REQUESTS);
}

/// Checks that the replies are whole control sequences and nothing else.
/// Replies are written to the program's input, so anything that is not a
/// sequence would arrive as typed text.
#[derive(Default)]
struct ReplyChecker {
    in_string: bool,
}

fn printable(byte: u8) -> bool {
    (0x20..0x7F).contains(&byte)
}

impl Perform for ReplyChecker {
    fn print(&mut self, c: char) {
        panic!("a reply contains the text {c:?}");
    }

    fn execute(&mut self, byte: u8) {
        panic!("a reply contains the control character {byte:#04x}");
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, byte: u8) {
        // The only escape sequence in a reply is the string terminator.
        assert!(intermediates.is_empty() && byte == b'\\' && !self.in_string);
    }

    fn csi_dispatch(&mut self, _params: &Params, _intermediates: &[u8], ignore: bool, _action: u8) {
        assert!(!ignore && !self.in_string);
    }

    fn osc_dispatch(&mut self, data: &[u8], _bell_terminated: bool) {
        // An OSC reply ends the way its question did, so it may end in BEL.
        // The parser has already taken the terminator off; what is left
        // must be text with no control character in it. A reported title
        // may hold any other character, so this is not limited to ASCII.
        let text = std::str::from_utf8(data).expect("an OSC reply is UTF-8");
        assert!(!self.in_string && !text.chars().any(char::is_control));
    }

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], ignore: bool, _action: u8) {
        assert!(!ignore && !self.in_string);
        self.in_string = true;
    }

    fn put(&mut self, byte: u8) {
        assert!(self.in_string && printable(byte));
    }

    fn unhook(&mut self) {
        self.in_string = false;
    }
}

fn check_replies(replies: &[u8]) {
    let mut parser = Parser::new();
    let mut checker = ReplyChecker::default();
    parser.advance(&mut checker, replies);
    assert!(
        parser.is_ground() && !checker.in_string,
        "a reply was cut short"
    );
}

/// A key event made of three bytes of the input: which key, a value for
/// the keys that have one, and the modifiers. The top bits of the first
/// byte choose press, repeat or release and whether the host says what
/// Shift and a US layout make of the key.
fn key_event(which: u8, value: u8, mods: u8) -> KeyEvent {
    const NAMED: [Key; 22] = [
        Key::Enter,
        Key::Tab,
        Key::Backspace,
        Key::Escape,
        Key::Insert,
        Key::Delete,
        Key::Home,
        Key::End,
        Key::PageUp,
        Key::PageDown,
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Menu,
        Key::CapsLock,
        Key::ScrollLock,
        Key::NumLock,
        Key::PrintScreen,
        Key::Pause,
        Key::Unidentified,
        Key::Modifier(ModifierKey::LeftShift),
    ];
    const KEYPAD: [Keypad; 12] = [
        Keypad::Decimal,
        Keypad::Divide,
        Keypad::Multiply,
        Keypad::Subtract,
        Keypad::Add,
        Keypad::Enter,
        Keypad::Equal,
        Keypad::Separator,
        Keypad::Left,
        Keypad::Home,
        Keypad::Delete,
        Keypad::Begin,
    ];
    let key = match which % 8 {
        0 => Key::Char(char::from(value)),
        // Letters of other scripts, and whatever else is up there.
        1 => Key::Char(char::from_u32(0x380 + u32::from(value) * 7).unwrap_or('x')),
        2 => Key::F(value),
        3 => Key::Keypad(Keypad::Digit(value % 12)),
        4 => Key::Keypad(KEYPAD[usize::from(value) % KEYPAD.len()]),
        5 => Key::Media(MediaKey::Stop),
        6 => Key::Modifier(ModifierKey::RightAlt),
        _ => NAMED[usize::from(value) % NAMED.len()],
    };
    let kind = match which >> 6 {
        0 | 1 => KeyEventKind::Press,
        2 => KeyEventKind::Repeat,
        _ => KeyEventKind::Release,
    };
    KeyEvent {
        key,
        mods: Modifiers::from_bits(mods),
        kind,
        shifted: (which & 0x20 != 0).then(|| char::from(value ^ 0x20)),
        base_layout: (which & 0x10 != 0).then(|| char::from(value & 0x7f)),
        text: (which & 0x08 != 0 && value & 1 != 0)
            .then(|| String::from_utf8_lossy(&[value, mods, value]).into_owned()),
    }
}

/// What a key sent when every key is to be an escape code: one whole CSI
/// sequence, or nothing.
#[derive(Default)]
struct KeyChecker {
    sequences: usize,
}

impl Perform for KeyChecker {
    fn print(&mut self, c: char) {
        panic!("a key reported as an escape code typed {c:?}");
    }

    fn execute(&mut self, byte: u8) {
        panic!("a key reported as an escape code sent the control character {byte:#04x}");
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, _byte: u8) {
        panic!("a key reported as an escape code sent a bare escape sequence");
    }

    fn csi_dispatch(&mut self, _params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        assert!(!ignore && intermediates.is_empty());
        assert!(b"u~ABCDEFHPQS".contains(&action));
        self.sequences += 1;
    }

    fn osc_dispatch(&mut self, _data: &[u8], _bell_terminated: bool) {
        panic!("a key sent an OSC string");
    }

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _action: u8) {
        panic!("a key sent a DCS string");
    }
}

fn press(term: &mut Terminal, event: &KeyEvent) {
    let flags = term.screen().keyboard_flags();
    let locked = term.screen().modes().keyboard_locked;
    let encoded = term.screen().encode_key(event);
    let sent = term.key(event);
    assert_eq!(encoded, sent, "encoding a key and pressing it differ");
    // The longest is a key with alternates, modifiers, an event type and
    // three code points of text.
    assert!(sent.len() <= 96, "a key sent {} bytes", sent.len());
    assert!(std::str::from_utf8(&sent).is_ok());
    if locked {
        assert!(sent.is_empty(), "a locked keyboard sent {sent:?}");
    }
    if flags & 8 != 0 {
        let mut parser = Parser::new();
        let mut checker = KeyChecker::default();
        parser.advance(&mut checker, &sent);
        assert!(parser.is_ground() && checker.sequences <= 1);
    }
}

fuzz_target!(|data: &[u8]| {
    let [cols, rows, limit, script @ ..] = data else {
        return;
    };
    let mut term = Terminal::new(
        usize::from(cols % MAX_COLS) + 1,
        usize::from(rows % MAX_ROWS) + 1,
    );
    term.screen_mut()
        .set_scrollback_limit(usize::from(limit % 16));
    // Half the runs let programs read the clipboard, so that path and its
    // replies are exercised too. It is off by default.
    term.screen_mut().set_clipboard_read(limit & 0x80 != 0);
    // Likewise checksum reports, which read the screen back and are off by
    // default.
    term.screen_mut().set_checksum_reports(limit & 0x40 != 0);
    // And window operations and title reports, with a window to report on.
    // The window's numbers come from the input, zero-sized cells included.
    if limit & 0x20 != 0 {
        let screen = term.screen_mut();
        screen.set_window_ops(true);
        screen.set_title_reports(true);
        screen.set_window_info(Some(WindowInfo {
            iconified: limit & 0x10 != 0,
            position: (u16::from(*cols), u16::from(*rows)),
            text_position: (u16::from(*rows), u16::from(*cols)),
            window_size: (u16::from(*cols) * 100, u16::from(*rows) * 100),
            text_size: (u16::from(*cols) * 90, u16::from(*rows) * 90),
            screen_size: (u16::from(*cols) * 257, u16::from(*rows) * 257),
            cell_size: (u16::from(*cols % 16), u16::from(*rows % 32)),
        }));
    }

    let mut rest = script;
    while !rest.is_empty() {
        let end = rest
            .iter()
            .position(|&byte| byte >= 0xFD)
            .unwrap_or(rest.len());
        if end > 0 {
            term.advance(&rest[..end]);
            check(&term, "output");
        }
        match &rest[end..] {
            [0xFF, cols, rows, tail @ ..] => {
                term.resize(
                    usize::from(cols % MAX_COLS) + 1,
                    usize::from(rows % MAX_ROWS) + 1,
                );
                check(&term, "a resize");
                rest = tail;
            }
            [0xFD, which, value, mods, tail @ ..] => {
                // With send/receive mode reset the key is echoed, so the
                // screen is checked as after output.
                press(&mut term, &key_event(*which, *value, *mods));
                check(&term, "a key");
                rest = tail;
            }
            [0xFE, tail @ ..] => {
                // Play the application: collect clipboard writes, and
                // answer clipboard questions with whatever comes next in
                // the input.
                let _ = term.screen_mut().take_window_requests();
                let _ = term.screen_mut().take_clipboard_writes();
                for request in term.screen_mut().take_clipboard_requests() {
                    let answer = &tail[..tail.len().min(48)];
                    term.screen_mut().answer_clipboard_request(&request, answer);
                }
                check_replies(&term.take_replies());
                rest = tail;
            }
            // A resize command cut short by the end of the input.
            [0xFF, ..] | [] => break,
            [_, tail @ ..] => rest = tail,
        }
    }
    check(&term, "the whole script");
    check_replies(term.screen().replies());
});
