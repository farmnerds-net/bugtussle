//! The kitty keyboard protocol's flags: what a program has asked the
//! keyboard to report, and the stack it can push them on.

use super::Screen;
use crate::parser::Params;

/// How many sets of flags a screen keeps for a program to pop back to. A
/// push past this drops the oldest.
pub const MAX_KEYBOARD_STACK: usize = 16;

/// The flags BugTussle has: disambiguate (1), event types (2), alternate
/// keys (4), all keys as escape codes (8) and associated text (16).
const SUPPORTED: u16 = 0b1_1111;

/// One screen's flags and the flags pushed below them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct KeyboardFlags {
    current: u8,
    pushed: Vec<u8>,
}

impl KeyboardFlags {
    /// Whether the flags are within what exists and the stack within its
    /// bound.
    pub(super) fn is_sound(&self) -> bool {
        u16::from(self.current) <= SUPPORTED
            && self.pushed.len() <= MAX_KEYBOARD_STACK
            && self
                .pushed
                .iter()
                .all(|&flags| u16::from(flags) <= SUPPORTED)
    }
}

/// The flags of a request, less the ones BugTussle does not have.
fn supported(flags: u16) -> u8 {
    // The mask leaves five bits.
    (flags & SUPPORTED) as u8
}

impl Screen {
    fn keyboard(&mut self) -> &mut KeyboardFlags {
        &mut self.keyboard[usize::from(self.alternate_active)]
    }

    /// The kitty keyboard protocol flags in force on the screen in use:
    /// 1 disambiguate, 2 event types, 4 alternate keys, 8 all keys as
    /// escape codes, 16 associated text. Each screen, main and alternate,
    /// has its own.
    pub fn keyboard_flags(&self) -> u8 {
        self.keyboard[usize::from(self.alternate_active)].current
    }

    /// The flags a program has pushed on the screen in use, oldest first.
    pub fn keyboard_flag_stack(&self) -> &[u8] {
        &self.keyboard[usize::from(self.alternate_active)].pushed
    }

    /// `CSI ? u`: report the flags.
    pub(super) fn report_keyboard_flags(&mut self) {
        let flags = self.keyboard_flags();
        self.reply(&format!("\x1b[?{flags}u"));
    }

    /// `CSI > flags u`: keep the flags in force for a later pop and set
    /// these. A full stack drops its oldest entry.
    pub(super) fn push_keyboard_flags(&mut self, params: &Params) {
        let flags = supported(params.get_or(0, 0));
        let keyboard = self.keyboard();
        if keyboard.pushed.len() == MAX_KEYBOARD_STACK {
            keyboard.pushed.remove(0);
        }
        keyboard.pushed.push(keyboard.current);
        keyboard.current = flags;
    }

    /// `CSI < number u`: go back that many pushes. Going back further
    /// than was pushed resets the flags.
    pub(super) fn pop_keyboard_flags(&mut self, params: &Params) {
        let count = params.get_or(0, 1);
        let keyboard = self.keyboard();
        for _ in 0..count {
            match keyboard.pushed.pop() {
                Some(flags) => keyboard.current = flags,
                None => {
                    keyboard.current = 0;
                    break;
                }
            }
        }
    }

    /// `CSI = flags ; mode u`: set exactly these flags (mode 1, the
    /// default), add them (2) or remove them (3).
    pub(super) fn set_keyboard_flags(&mut self, params: &Params) {
        let flags = supported(params.get_or(0, 0));
        let mode = params.get_or(1, 1);
        let keyboard = self.keyboard();
        match mode {
            1 => keyboard.current = flags,
            2 => keyboard.current |= flags,
            3 => keyboard.current &= !flags,
            _ => {}
        }
    }

    /// Both screens back to no flags and nothing pushed.
    pub(super) fn reset_keyboard_flags(&mut self) {
        self.keyboard = Default::default();
    }
}
