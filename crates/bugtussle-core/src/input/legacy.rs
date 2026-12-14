//! The legacy key encoding: xterm's for a PC keyboard.

use super::{Key, KeyEvent, KeyEventKind, Keypad, Modifiers};
use crate::screen::Modes;

const ESC: u8 = 0x1b;

/// The bytes `event` sends in the legacy encoding, under `modes`.
pub(crate) fn encode(event: &KeyEvent, modes: &Modes) -> Vec<u8> {
    // A locked keyboard sends nothing, and the legacy encoding has no way
    // to say that a key came up.
    if modes.keyboard_locked || event.kind == KeyEventKind::Release {
        return Vec::new();
    }
    let mut out = Vec::new();
    match event.key {
        Key::Char(c) => text_key(&mut out, c, event),
        Key::Enter => prefixed(&mut out, event.mods, b"\r"),
        Key::Escape => prefixed(&mut out, event.mods, &[ESC]),
        Key::Tab => {
            // Shift makes it a back tab, whatever else is held.
            if event.mods.contains(Modifiers::SHIFT) {
                prefixed(&mut out, event.mods, b"\x1b[Z");
            } else {
                prefixed(&mut out, event.mods, b"\t");
            }
        }
        Key::Backspace => {
            // DECBKM chooses between BS and DEL, and Control gives the
            // other one.
            let backspace = modes.backarrow_sends_backspace ^ event.mods.contains(Modifiers::CTRL);
            prefixed(
                &mut out,
                event.mods,
                if backspace { b"\x08" } else { b"\x7f" },
            );
        }
        Key::Up => cursor(&mut out, b'A', event.mods, modes),
        Key::Down => cursor(&mut out, b'B', event.mods, modes),
        Key::Right => cursor(&mut out, b'C', event.mods, modes),
        Key::Left => cursor(&mut out, b'D', event.mods, modes),
        Key::Home => cursor(&mut out, b'H', event.mods, modes),
        Key::End => cursor(&mut out, b'F', event.mods, modes),
        Key::Insert => numbered(&mut out, 2, event.mods),
        Key::Delete => numbered(&mut out, 3, event.mods),
        Key::PageUp => numbered(&mut out, 5, event.mods),
        Key::PageDown => numbered(&mut out, 6, event.mods),
        Key::Menu => numbered(&mut out, 29, event.mods),
        Key::F(number) => function(&mut out, number, event.mods),
        Key::Keypad(key) => keypad(&mut out, key, event.mods, modes),
        Key::Unidentified => {
            if let Some(text) = &event.text {
                composed(&mut out, text);
            }
        }
        Key::CapsLock
        | Key::ScrollLock
        | Key::NumLock
        | Key::PrintScreen
        | Key::Pause
        | Key::Modifier(_)
        | Key::Media(_) => {}
    }
    // In new-line mode every carriage return sent is followed by a line
    // feed, whichever key made it.
    if modes.linefeed_newline && out.last() == Some(&b'\r') {
        out.push(b'\n');
    }
    out
}

/// xterm's modifier parameter: one more than Shift (1), Alt (2) and
/// Control (4) added up, or nothing when none is held.
fn parameter(mods: Modifiers) -> Option<u8> {
    let held = mods.bits() & (Modifiers::SHIFT | Modifiers::ALT | Modifiers::CTRL).bits();
    (held != 0).then_some(held + 1)
}

/// `bytes`, after an ESC when Alt is held.
fn prefixed(out: &mut Vec<u8>, mods: Modifiers, bytes: &[u8]) {
    if mods.contains(Modifiers::ALT) {
        out.push(ESC);
    }
    out.extend_from_slice(bytes);
}

/// Text the host composed, less any control characters: nothing a
/// keyboard layer composes has them, and they would be read as keys.
pub(super) fn composed(out: &mut Vec<u8>, text: &str) {
    let mut utf8 = [0; 4];
    for c in text.chars().filter(|c| !c.is_control()) {
        out.extend_from_slice(c.encode_utf8(&mut utf8).as_bytes());
    }
}

/// The capital of a letter, when it is one character.
pub(super) fn capital(c: char) -> Option<char> {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(one), None) if one != c => Some(one),
        _ => None,
    }
}

/// What Shift makes of the key `key`: what the host says, or a letter's
/// capital. `None` when that is not known or is the key itself.
pub(super) fn shifted(key: char, event: &KeyEvent) -> Option<char> {
    event
        .shifted
        .filter(|shifted| !shifted.is_control() && *shifted != key)
        .or_else(|| capital(key))
}

/// The character the key `key` types with the Shift and Caps Lock of
/// `event`. Caps Lock capitalises letters only, and Shift undoes it.
pub(super) fn typed(key: char, event: &KeyEvent) -> char {
    let shift = event.mods.contains(Modifiers::SHIFT);
    let caps = event.mods.contains(Modifiers::CAPS_LOCK) && key.is_alphabetic();
    match (shift, caps) {
        (true, false) => shifted(key, event).unwrap_or(key),
        (false, true) => capital(key).unwrap_or(key),
        _ => key,
    }
}

/// A key that types.
fn text_key(out: &mut Vec<u8>, key: char, event: &KeyEvent) {
    if let Some(text) = &event.text {
        composed(out, text);
        return;
    }
    // A control character is not a key.
    if key.is_control() {
        return;
    }
    let mut typed = typed(key, event);
    if event.mods.contains(Modifiers::CTRL) {
        typed = control(typed);
    }
    let mut utf8 = [0; 4];
    prefixed(out, event.mods, typed.encode_utf8(&mut utf8).as_bytes());
}

/// What Control makes of a character: Xlib's `XLookupString`, and xterm's
/// own addition that Control with `?` is DEL.
fn control(c: char) -> char {
    match c {
        '@'..='~' | ' ' => char::from(c as u8 & 0x1f),
        '2' => '\0',
        '3'..='7' => char::from(c as u8 - b'3' + ESC),
        '8' | '?' => '\x7f',
        '/' => '\x1f',
        other => other,
    }
}

/// A cursor key, Home or End: `CSI letter`, `SS3 letter` with DECCKM, and
/// `CSI 1 ; m letter` with a modifier in either mode.
fn cursor(out: &mut Vec<u8>, letter: u8, mods: Modifiers, modes: &Modes) {
    match parameter(mods) {
        Some(parameter) => {
            out.extend_from_slice(format!("\x1b[1;{parameter}").as_bytes());
        }
        None if modes.application_cursor_keys => out.extend_from_slice(b"\x1bO"),
        None => out.extend_from_slice(b"\x1b["),
    }
    out.push(letter);
}

/// A key sent as `CSI number ~`, or `CSI number ; m ~` with a modifier.
fn numbered(out: &mut Vec<u8>, number: u8, mods: Modifiers) {
    let sequence = match parameter(mods) {
        Some(parameter) => format!("\x1b[{number};{parameter}~"),
        None => format!("\x1b[{number}~"),
    };
    out.extend_from_slice(sequence.as_bytes());
}

/// A function key. F1 to F4 are `SS3 P` to `SS3 S`; F5 to F20 have the
/// VT220's numbers; past F20 xterm numbers them on from 42.
fn function(out: &mut Vec<u8>, number: u8, mods: Modifiers) {
    const VT220: [u8; 16] = [
        15, 17, 18, 19, 20, 21, 23, 24, 25, 26, 28, 29, 31, 32, 33, 34,
    ];
    match number {
        1..=4 => {
            let letter = b'P' + number - 1;
            match parameter(mods) {
                Some(parameter) => {
                    out.extend_from_slice(format!("\x1b[1;{parameter}").as_bytes());
                }
                None => out.extend_from_slice(b"\x1bO"),
            }
            out.push(letter);
        }
        5..=20 => numbered(out, VT220[usize::from(number) - 5], mods),
        21..=35 => numbered(out, 42 + number - 21, mods),
        _ => {}
    }
}

/// A key of the numeric keypad.
fn keypad(out: &mut Vec<u8>, key: Keypad, mods: Modifiers, modes: &Modes) {
    // With Num Lock off the keypad is a second set of cursor and editing
    // keys, and they are those keys.
    let (plain, application) = match key {
        Keypad::Left => return cursor(out, b'D', mods, modes),
        Keypad::Right => return cursor(out, b'C', mods, modes),
        Keypad::Up => return cursor(out, b'A', mods, modes),
        Keypad::Down => return cursor(out, b'B', mods, modes),
        Keypad::Home => return cursor(out, b'H', mods, modes),
        Keypad::End => return cursor(out, b'F', mods, modes),
        Keypad::Begin => return cursor(out, b'E', mods, modes),
        Keypad::PageUp => return numbered(out, 5, mods),
        Keypad::PageDown => return numbered(out, 6, mods),
        Keypad::Insert => return numbered(out, 2, mods),
        Keypad::Delete => return numbered(out, 3, mods),
        Keypad::Digit(digit @ 0..=9) => (b'0' + digit, b'p' + digit),
        Keypad::Digit(_) => return,
        Keypad::Decimal => (b'.', b'n'),
        Keypad::Divide => (b'/', b'o'),
        Keypad::Multiply => (b'*', b'j'),
        Keypad::Subtract => (b'-', b'm'),
        Keypad::Add => (b'+', b'k'),
        Keypad::Separator => (b',', b'l'),
        Keypad::Equal => (b'=', b'X'),
        Keypad::Enter => (b'\r', b'M'),
    };
    // Num Lock overrides the application keypad.
    if modes.application_keypad && !mods.contains(Modifiers::NUM_LOCK) {
        out.extend_from_slice(b"\x1bO");
        if let Some(parameter) = parameter(mods) {
            out.extend_from_slice(parameter.to_string().as_bytes());
        }
        out.push(application);
    } else {
        // xterm sends the character from its table whatever is held.
        out.push(plain);
    }
}
