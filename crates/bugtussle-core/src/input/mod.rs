//! What the user does, turned into what the program reads: keys to bytes.
//!
//! The host (the window, or a test) says which key was pressed with which
//! modifiers, in terms of the keyboard and not of any encoding. The core
//! knows the modes the program has set (application cursor keys, the
//! application keypad, new-line mode, a locked keyboard) and answers with
//! the bytes to write to the program.
//!
//! The legacy encoding here is xterm's for a PC keyboard with its default
//! settings, plus Alt as an ESC prefix, which xterm calls
//! `metaSendsEscape` and every current terminal does. The tests in
//! `tests/keys.rs` name the source of each rule.
//!
//! A program that wants more asks for the kitty keyboard protocol, flag by
//! flag: keys told apart from the control characters they used to share,
//! repeats and releases, the keys of other layouts, every key as an escape
//! code, and the text it types. The tests in `tests/kitty_keys.rs` follow
//! the protocol's specification section by section.

mod kitty;
mod legacy;

pub(crate) use kitty::encode;

/// A key, named for what it is and not for what it sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// A key that types a character: the character it types with no
    /// modifier held, on the layout in use (`a`, `3`, `;`, `é`). Space is
    /// `Char(' ')`. A control character is not a key and sends nothing.
    Char(char),
    /// Enter, or Return.
    Enter,
    /// Tab.
    Tab,
    /// Backspace, the key that removes the character before the cursor.
    Backspace,
    /// Escape.
    Escape,
    /// Insert.
    Insert,
    /// Delete, the key that removes the character under the cursor.
    Delete,
    /// Home.
    Home,
    /// End.
    End,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// Cursor up.
    Up,
    /// Cursor down.
    Down,
    /// Cursor left.
    Left,
    /// Cursor right.
    Right,
    /// A function key, F1 to F35.
    F(u8),
    /// A key of the numeric keypad.
    Keypad(Keypad),
    /// The menu key.
    Menu,
    /// Caps Lock.
    CapsLock,
    /// Scroll Lock.
    ScrollLock,
    /// Num Lock.
    NumLock,
    /// Print Screen.
    PrintScreen,
    /// Pause.
    Pause,
    /// A modifier key itself, going down or coming up.
    Modifier(ModifierKey),
    /// A media key.
    Media(MediaKey),
    /// A key the host cannot name, or no key at all: text from an input
    /// method arrives this way, in [`KeyEvent::text`].
    Unidentified,
}

/// A modifier key, as a key: the event of Shift itself going down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModifierKey {
    /// The left Shift.
    LeftShift,
    /// The left Control.
    LeftControl,
    /// The left Alt.
    LeftAlt,
    /// The left Super.
    LeftSuper,
    /// The left Hyper.
    LeftHyper,
    /// The left Meta.
    LeftMeta,
    /// The right Shift.
    RightShift,
    /// The right Control.
    RightControl,
    /// The right Alt.
    RightAlt,
    /// The right Super.
    RightSuper,
    /// The right Hyper.
    RightHyper,
    /// The right Meta.
    RightMeta,
    /// ISO Level 3 Shift, the key most keyboards label AltGr.
    IsoLevel3Shift,
    /// ISO Level 5 Shift.
    IsoLevel5Shift,
}

/// A media key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaKey {
    /// Play.
    Play,
    /// Pause.
    Pause,
    /// Play or pause.
    PlayPause,
    /// Reverse.
    Reverse,
    /// Stop.
    Stop,
    /// Fast forward.
    FastForward,
    /// Rewind.
    Rewind,
    /// Next track.
    TrackNext,
    /// Previous track.
    TrackPrevious,
    /// Record.
    Record,
    /// Volume down.
    LowerVolume,
    /// Volume up.
    RaiseVolume,
    /// Mute.
    MuteVolume,
}

/// A key of the numeric keypad. With Num Lock on the host reports the
/// digits and the decimal point; with it off, the cursor and editing keys
/// printed below them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Keypad {
    /// A digit, 0 to 9.
    Digit(u8),
    /// The decimal point.
    Decimal,
    /// `/`.
    Divide,
    /// `*`.
    Multiply,
    /// `-`.
    Subtract,
    /// `+`.
    Add,
    /// The keypad's Enter.
    Enter,
    /// `=`, on keypads that have it.
    Equal,
    /// `,`, on keypads that have it.
    Separator,
    /// Cursor left: 4 with Num Lock off.
    Left,
    /// Cursor right: 6 with Num Lock off.
    Right,
    /// Cursor up: 8 with Num Lock off.
    Up,
    /// Cursor down: 2 with Num Lock off.
    Down,
    /// Page Up: 9 with Num Lock off.
    PageUp,
    /// Page Down: 3 with Num Lock off.
    PageDown,
    /// Home: 7 with Num Lock off.
    Home,
    /// End: 1 with Num Lock off.
    End,
    /// Insert: 0 with Num Lock off.
    Insert,
    /// Delete: the decimal point with Num Lock off.
    Delete,
    /// The middle key: 5 with Num Lock off.
    Begin,
}

/// The modifiers held or locked when a key was pressed. For the event of a
/// modifier key itself, the state after the event: Shift going down has
/// Shift in it, and Shift coming up has not, unless the other Shift is
/// still held.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers(u8);

impl Modifiers {
    /// No modifier.
    pub const NONE: Self = Self(0);
    /// Shift.
    pub const SHIFT: Self = Self(1);
    /// Alt (Option on a Mac).
    pub const ALT: Self = Self(1 << 1);
    /// Control.
    pub const CTRL: Self = Self(1 << 2);
    /// Super (the Windows key, Command on a Mac).
    pub const SUPER: Self = Self(1 << 3);
    /// Hyper.
    pub const HYPER: Self = Self(1 << 4);
    /// Meta.
    pub const META: Self = Self(1 << 5);
    /// Caps Lock is on.
    pub const CAPS_LOCK: Self = Self(1 << 6);
    /// Num Lock is on.
    pub const NUM_LOCK: Self = Self(1 << 7);

    /// The set with exactly the modifiers of `bits`, in the order
    /// [`Modifiers::bits`] gives them.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    /// Whether every modifier in `other` is in this set.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether no modifier is in this set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The modifiers as bits, in the order of the constants: Shift is 1,
    /// Alt 2, Control 4, Super 8, Hyper 16, Meta 32, Caps Lock 64 and Num
    /// Lock 128.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl std::ops::BitOr for Modifiers {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl std::fmt::Debug for Modifiers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const NAMES: [(Modifiers, &str); 8] = [
            (Modifiers::SHIFT, "Shift"),
            (Modifiers::ALT, "Alt"),
            (Modifiers::CTRL, "Ctrl"),
            (Modifiers::SUPER, "Super"),
            (Modifiers::HYPER, "Hyper"),
            (Modifiers::META, "Meta"),
            (Modifiers::CAPS_LOCK, "CapsLock"),
            (Modifiers::NUM_LOCK, "NumLock"),
        ];
        if self.is_empty() {
            return f.write_str("none");
        }
        let mut first = true;
        for (modifier, name) in NAMES {
            if self.contains(modifier) {
                if !first {
                    f.write_str("+")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }
        Ok(())
    }
}

/// Whether a key went down, is repeating, or came up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum KeyEventKind {
    /// The key went down.
    #[default]
    Press,
    /// The key is held and repeating.
    Repeat,
    /// The key came up.
    Release,
}

/// One thing that happened to one key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEvent {
    /// The key.
    pub key: Key,
    /// What was held or locked at the time.
    pub mods: Modifiers,
    /// Press, repeat or release.
    pub kind: KeyEventKind,
    /// For a [`Key::Char`]: the character the key types with Shift held on
    /// the layout in use (`A` for `a`, `$` for `4` on a US keyboard), when
    /// the host knows it. Without it a letter is upper-cased and any other
    /// character is left as it is.
    pub shifted: Option<char>,
    /// For a [`Key::Char`]: the character on the same physical key of a
    /// standard US keyboard (`c` for the Cyrillic `с`), when the host
    /// knows it. Programs match shortcuts against it.
    pub base_layout: Option<char>,
    /// Text the host's keyboard layer composed for this press and that the
    /// key and modifiers alone do not explain: AltGr, a dead key, an input
    /// method. It is sent as it is, less any control characters, and the
    /// modifiers are taken as used up in making it.
    pub text: Option<String>,
}

impl KeyEvent {
    /// A press of `key` with nothing held.
    #[must_use]
    pub const fn press(key: Key) -> Self {
        Self {
            key,
            mods: Modifiers::NONE,
            kind: KeyEventKind::Press,
            shifted: None,
            base_layout: None,
            text: None,
        }
    }

    /// The same event with `mods` held.
    #[must_use]
    pub const fn with(mut self, mods: Modifiers) -> Self {
        self.mods = mods;
        self
    }

    /// The same event, saying what Shift makes of the key.
    #[must_use]
    pub const fn shifted(mut self, shifted: char) -> Self {
        self.shifted = Some(shifted);
        self
    }

    /// The same event, saying which key of a US keyboard this one is.
    #[must_use]
    pub const fn base_layout(mut self, base: char) -> Self {
        self.base_layout = Some(base);
        self
    }

    /// The same event with text the host composed.
    #[must_use]
    pub fn text(mut self, text: &str) -> Self {
        self.text = Some(text.to_owned());
        self
    }
}
