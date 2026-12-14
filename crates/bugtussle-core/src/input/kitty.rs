//! The kitty keyboard protocol: key events as `CSI ... u` sequences, as far
//! as the program's flags ask for them.
//!
//! Written from the protocol's specification. Nothing here is taken from
//! kitty's code.

use std::fmt::Write as _;

use super::legacy;
use super::{Key, KeyEvent, KeyEventKind, Keypad, MediaKey, ModifierKey, Modifiers};
use crate::screen::Modes;

/// Flag 1: keys that share bytes with other keys or with control sequences
/// are sent as escape codes.
const DISAMBIGUATE: u8 = 1;
/// Flag 2: repeats and releases are reported.
const EVENTS: u8 = 1 << 1;
/// Flag 4: the shifted and base-layout keys are added.
const ALTERNATES: u8 = 1 << 2;
/// Flag 8: every key is an escape code, the ones that type included.
const ALL_KEYS: u8 = 1 << 3;
/// Flag 16: with flag 8, the text a key types is added.
const TEXT: u8 = 1 << 4;

/// How a key is written as an escape code: `CSI number ; ... final`.
#[derive(Clone, Copy)]
struct Code {
    number: u32,
    last: u8,
}

impl Code {
    const fn u(number: u32) -> Self {
        Self { number, last: b'u' }
    }

    const fn tilde(number: u32) -> Self {
        Self { number, last: b'~' }
    }

    /// One of the keys written `CSI 1 ; modifiers letter`, where the 1 is
    /// left out with the modifiers.
    const fn letter(letter: u8) -> Self {
        Self {
            number: 1,
            last: letter,
        }
    }

    const fn is_letter(self) -> bool {
        self.last != b'u' && self.last != b'~'
    }
}

/// What kind of key an event is about, for the rules that differ.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    /// A key that types: a character key or one of the keypad's.
    Typing,
    /// Enter, Tab or Backspace: left as they are unless modified, and never
    /// released, so that a shell is usable after a program left its flags
    /// behind.
    Excepted,
    /// Escape.
    Escape,
    /// A modifier or lock key itself.
    Modifier,
    /// Any other key: cursor, editing, function, media.
    Functional,
}

/// The bytes `event` sends under `modes` and the protocol `flags`.
pub(crate) fn encode(event: &KeyEvent, modes: &Modes, flags: u8) -> Vec<u8> {
    if flags == 0 {
        return legacy::encode(event, modes);
    }
    if modes.keyboard_locked {
        return Vec::new();
    }
    let all = flags & ALL_KEYS != 0;
    let disambiguate = all || flags & DISAMBIGUATE != 0;
    let events = flags & EVENTS != 0;
    let release = event.kind == KeyEventKind::Release;
    if release && !events {
        return Vec::new();
    }
    // Without the first flag the keypad's cursor and editing keys are the
    // keys they are named for, as in the legacy encoding; with it they are
    // keys of their own.
    let key = match event.key {
        Key::Keypad(key) if !disambiguate => plain_key(key),
        key => key,
    };
    let Some((class, code)) = identify(key) else {
        // No key: text an input method committed, sent as text unless the
        // program asked for keys only.
        return match &event.text {
            Some(_) if release => Vec::new(),
            Some(text) if all && flags & TEXT != 0 => escape_code(
                Code::u(0),
                Modifiers::NONE,
                event.kind,
                flags,
                None,
                clean(text),
            ),
            Some(_) if all => Vec::new(),
            Some(text) => {
                let mut out = Vec::new();
                legacy::composed(&mut out, text);
                out
            }
            None => Vec::new(),
        };
    };
    // Shift, Alt, Control, Super, Hyper or Meta: the locks are not held.
    let held = Modifiers::from_bits(event.mods.bits() & 0b11_1111);
    let only_shift = Modifiers::from_bits(held.bits() & !Modifiers::SHIFT.bits()).is_empty();
    let character = match event.key {
        Key::Char(c) => Some(c),
        _ => None,
    };
    // What the event types, if it is typing: composed text, or the key's
    // character when nothing but Shift is held.
    let typed: Option<String> = match (&event.text, class) {
        (Some(text), Class::Typing) => Some(clean(text)),
        (None, Class::Typing) if only_shift => match event.key {
            Key::Char(c) => Some(legacy::typed(c, event).to_string()),
            Key::Keypad(key) => keypad_character(key).map(String::from),
            _ => None,
        },
        _ => None,
    };

    let as_escape_code = all
        || match class {
            Class::Typing => disambiguate && typed.is_none(),
            Class::Excepted => disambiguate && !held.is_empty(),
            Class::Escape => disambiguate || release,
            Class::Modifier => false,
            Class::Functional => true,
        };
    if !as_escape_code {
        // Text and the legacy bytes have no way to say a key came up.
        // (A modifier key, reported only with every other key, has no
        // legacy bytes at all.)
        if release {
            return Vec::new();
        }
        return match (class, typed) {
            // With the flags on, the keypad types what is on its keys
            // whatever the application keypad mode says.
            (Class::Typing, Some(text)) if disambiguate => text.into_bytes(),
            _ => legacy::encode(event, modes),
        };
    }
    // Enter, Tab and Backspace are not released unless every key is
    // reported.
    if release && class == Class::Excepted && !all {
        return Vec::new();
    }
    let alternates = match character {
        Some(c) if flags & ALTERNATES != 0 => Some(alternate_keys(c, event)),
        _ => None,
    };
    let text = if all && flags & TEXT != 0 && !release {
        typed.unwrap_or_default()
    } else {
        String::new()
    };
    // The locks are left out for keys that type and the three excepted
    // keys, to keep them usable by programs that know only the first
    // flag; with every key reported they are reported too.
    let quiet_locks = !all && matches!(class, Class::Typing | Class::Excepted);
    let mods = if quiet_locks { held } else { event.mods };
    escape_code(code, mods, event.kind, flags, alternates, text)
}

/// The key a keypad key stands for where the keypad has no keys of its
/// own: its cursor and editing keys, and Enter.
const fn plain_key(key: Keypad) -> Key {
    match key {
        Keypad::Enter => Key::Enter,
        Keypad::Left => Key::Left,
        Keypad::Right => Key::Right,
        Keypad::Up => Key::Up,
        Keypad::Down => Key::Down,
        Keypad::PageUp => Key::PageUp,
        Keypad::PageDown => Key::PageDown,
        Keypad::Home => Key::Home,
        Keypad::End => Key::End,
        Keypad::Insert => Key::Insert,
        Keypad::Delete => Key::Delete,
        other => Key::Keypad(other),
    }
}

/// `text` without control characters, which the protocol keeps out of a
/// key's text.
fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// The shifted and base-layout keys of the character key `key`, as the
/// sub-fields that follow its number: `:shifted`, `::base` or
/// `:shifted:base`, or nothing.
fn alternate_keys(key: char, event: &KeyEvent) -> String {
    let key = unshifted(key);
    let shifted = if event.mods.contains(Modifiers::SHIFT) {
        legacy::shifted(key, event)
    } else {
        None
    };
    let base = event
        .base_layout
        .filter(|base| !base.is_control() && *base != key);
    let mut out = String::new();
    if shifted.is_some() || base.is_some() {
        out.push(':');
    }
    if let Some(shifted) = shifted {
        let _ = write!(out, "{}", u32::from(shifted));
    }
    if let Some(base) = base {
        let _ = write!(out, ":{}", u32::from(base));
    }
    out
}

/// One key event as an escape code:
/// `CSI number alternates ; modifiers : event-type ; text final`, with
/// every field that says nothing left out.
fn escape_code(
    code: Code,
    mods: Modifiers,
    kind: KeyEventKind,
    flags: u8,
    alternates: Option<String>,
    text: String,
) -> Vec<u8> {
    let modifiers = u16::from(mods.bits()) + 1;
    let event_type = match kind {
        KeyEventKind::Repeat if flags & EVENTS != 0 => Some(2),
        KeyEventKind::Release if flags & EVENTS != 0 => Some(3),
        _ => None,
    };
    let second = modifiers != 1 || event_type.is_some();
    let mut out = String::from("\x1b[");
    // The keys written with a letter never type, so they have no text.
    if !(code.is_letter() && !second) {
        let _ = write!(out, "{}", code.number);
    }
    out.push_str(alternates.as_deref().unwrap_or(""));
    if second || !text.is_empty() {
        out.push(';');
    }
    if second {
        let _ = write!(out, "{modifiers}");
    }
    if let Some(event_type) = event_type {
        let _ = write!(out, ":{event_type}");
    }
    if !text.is_empty() {
        out.push(';');
        for (index, c) in text.chars().enumerate() {
            if index > 0 {
                out.push(':');
            }
            let _ = write!(out, "{}", u32::from(c));
        }
    }
    out.push(char::from(code.last));
    out.into_bytes()
}

/// The unshifted form of a character key: the protocol's key number is
/// never a capital.
fn unshifted(key: char) -> char {
    let mut lower = key.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(one), None) => one,
        _ => key,
    }
}

/// The character a keypad key types, for the ones that type.
const fn keypad_character(key: Keypad) -> Option<char> {
    Some(match key {
        Keypad::Digit(digit @ 0..=9) => (b'0' + digit) as char,
        Keypad::Decimal => '.',
        Keypad::Divide => '/',
        Keypad::Multiply => '*',
        Keypad::Subtract => '-',
        Keypad::Add => '+',
        Keypad::Equal => '=',
        Keypad::Separator => ',',
        _ => return None,
    })
}

/// The class and the protocol's number of a key: its "Functional key
/// definitions" table, and the unshifted character for a key that types.
/// `None` for no key at all, and for keys that do not exist.
fn identify(key: Key) -> Option<(Class, Code)> {
    use Class::{Escape, Excepted, Functional, Modifier, Typing};
    Some(match key {
        Key::Char(c) if c.is_control() => return None,
        Key::Char(c) => (Typing, Code::u(u32::from(unshifted(c)))),
        Key::Enter => (Excepted, Code::u(13)),
        Key::Tab => (Excepted, Code::u(9)),
        Key::Backspace => (Excepted, Code::u(127)),
        Key::Escape => (Escape, Code::u(27)),
        Key::Insert => (Functional, Code::tilde(2)),
        Key::Delete => (Functional, Code::tilde(3)),
        Key::PageUp => (Functional, Code::tilde(5)),
        Key::PageDown => (Functional, Code::tilde(6)),
        Key::Up => (Functional, Code::letter(b'A')),
        Key::Down => (Functional, Code::letter(b'B')),
        Key::Right => (Functional, Code::letter(b'C')),
        Key::Left => (Functional, Code::letter(b'D')),
        Key::Home => (Functional, Code::letter(b'H')),
        Key::End => (Functional, Code::letter(b'F')),
        Key::F(number) => (Functional, function(number)?),
        Key::CapsLock => (Modifier, Code::u(57358)),
        Key::ScrollLock => (Functional, Code::u(57359)),
        Key::NumLock => (Modifier, Code::u(57360)),
        Key::PrintScreen => (Functional, Code::u(57361)),
        Key::Pause => (Functional, Code::u(57362)),
        Key::Menu => (Functional, Code::u(57363)),
        Key::Keypad(key) => keypad(key)?,
        Key::Media(key) => (Functional, Code::u(57428 + media(key))),
        Key::Modifier(key) => (Modifier, Code::u(57441 + modifier(key))),
        Key::Unidentified => return None,
    })
}

/// F1 to F35. F3 is `CSI 13 ~`, since `CSI R` is a cursor position report.
fn function(number: u8) -> Option<Code> {
    const TILDE: [u32; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
    Some(match number {
        1 => Code::letter(b'P'),
        2 => Code::letter(b'Q'),
        3 => Code::tilde(13),
        4 => Code::letter(b'S'),
        5..=12 => Code::tilde(TILDE[usize::from(number) - 5]),
        13..=35 => Code::u(57376 + u32::from(number) - 13),
        _ => return None,
    })
}

fn keypad(key: Keypad) -> Option<(Class, Code)> {
    use Class::{Functional, Typing};
    Some(match key {
        Keypad::Digit(digit @ 0..=9) => (Typing, Code::u(57399 + u32::from(digit))),
        Keypad::Digit(_) => return None,
        Keypad::Decimal => (Typing, Code::u(57409)),
        Keypad::Divide => (Typing, Code::u(57410)),
        Keypad::Multiply => (Typing, Code::u(57411)),
        Keypad::Subtract => (Typing, Code::u(57412)),
        Keypad::Add => (Typing, Code::u(57413)),
        Keypad::Enter => (Functional, Code::u(57414)),
        Keypad::Equal => (Typing, Code::u(57415)),
        Keypad::Separator => (Typing, Code::u(57416)),
        Keypad::Left => (Functional, Code::u(57417)),
        Keypad::Right => (Functional, Code::u(57418)),
        Keypad::Up => (Functional, Code::u(57419)),
        Keypad::Down => (Functional, Code::u(57420)),
        Keypad::PageUp => (Functional, Code::u(57421)),
        Keypad::PageDown => (Functional, Code::u(57422)),
        Keypad::Home => (Functional, Code::u(57423)),
        Keypad::End => (Functional, Code::u(57424)),
        Keypad::Insert => (Functional, Code::u(57425)),
        Keypad::Delete => (Functional, Code::u(57426)),
        Keypad::Begin => (Functional, Code::letter(b'E')),
    })
}

const fn media(key: MediaKey) -> u32 {
    match key {
        MediaKey::Play => 0,
        MediaKey::Pause => 1,
        MediaKey::PlayPause => 2,
        MediaKey::Reverse => 3,
        MediaKey::Stop => 4,
        MediaKey::FastForward => 5,
        MediaKey::Rewind => 6,
        MediaKey::TrackNext => 7,
        MediaKey::TrackPrevious => 8,
        MediaKey::Record => 9,
        MediaKey::LowerVolume => 10,
        MediaKey::RaiseVolume => 11,
        MediaKey::MuteVolume => 12,
    }
}

const fn modifier(key: ModifierKey) -> u32 {
    match key {
        ModifierKey::LeftShift => 0,
        ModifierKey::LeftControl => 1,
        ModifierKey::LeftAlt => 2,
        ModifierKey::LeftSuper => 3,
        ModifierKey::LeftHyper => 4,
        ModifierKey::LeftMeta => 5,
        ModifierKey::RightShift => 6,
        ModifierKey::RightControl => 7,
        ModifierKey::RightAlt => 8,
        ModifierKey::RightSuper => 9,
        ModifierKey::RightHyper => 10,
        ModifierKey::RightMeta => 11,
        ModifierKey::IsoLevel3Shift => 12,
        ModifierKey::IsoLevel5Shift => 13,
    }
}
