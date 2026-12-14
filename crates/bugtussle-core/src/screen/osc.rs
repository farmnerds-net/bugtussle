//! Operating system commands: the `OSC` sequences.
//!
//! An OSC string is a number, then `;`, then text whose meaning depends on
//! the number. The reference is xterm's "Operating System Commands" list.

use std::sync::Arc;

use super::cell::{Hyperlink, LinkId};
use super::palette::{Dynamic, Rgb, Special};
use super::{MAX_LINK_ID_BYTES, MAX_LINK_URI_BYTES, MAX_TITLE_BYTES, Screen};

/// The first dynamic colour's OSC number, and the last one xterm defines.
/// BugTussle has colours for 10, 11 and 12; the rest are accepted and
/// ignored.
const DYNAMIC_FIRST: u32 = 10;
const DYNAMIC_LAST: u32 = 19;

/// A decimal number with nothing else around it. No sign, no spaces, and
/// short enough that it cannot overflow.
/// A colour OSC 4 and OSC 104 can name: one of the 256, or one of the
/// special colours that follow them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColorSlot {
    Indexed(u8),
    Special(Special),
}

impl ColorSlot {
    fn from_index(index: u32) -> Option<Self> {
        match u8::try_from(index) {
            Ok(index) => Some(Self::Indexed(index)),
            Err(_) => Special::from_number(index - 256).map(Self::Special),
        }
    }
}

fn number(text: &[u8]) -> Option<u32> {
    if text.is_empty() || text.len() > 6 || !text.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(
        text.iter()
            .fold(0, |n, &digit| n * 10 + u32::from(digit - b'0')),
    )
}

/// The text of a hyperlink's address or id, if it is one this terminal
/// keeps: not empty, not longer than `max` bytes, and printable ASCII only.
/// The description requires bytes 32 to 126 and calls anything else
/// undefined; refusing it keeps control characters and look-alike Unicode
/// out of what will be shown to the user as the link's target.
fn link_text(bytes: &[u8], max: usize) -> Option<&str> {
    if bytes.is_empty()
        || bytes.len() > max
        || !bytes.iter().all(|byte| (0x20..0x7F).contains(byte))
    {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// A window title or icon name as it is kept: without control characters,
/// which have no business in window chrome, and cut to the length limit.
fn title_text(text: &[u8]) -> String {
    let mut title = String::from_utf8_lossy(text).into_owned();
    title.retain(|c| !c.is_control());
    let mut end = title.len().min(MAX_TITLE_BYTES);
    while !title.is_char_boundary(end) {
        end -= 1;
    }
    title.truncate(end);
    title
}

impl Screen {
    /// Act on one OSC string. `bell_terminated` says which of the two
    /// terminators ended it; a reply ends the same way as the question, as
    /// xterm's does.
    pub(super) fn osc(&mut self, data: &[u8], bell_terminated: bool) {
        let (command, rest) = match data.iter().position(|&byte| byte == b';') {
            Some(index) => (&data[..index], &data[index + 1..]),
            None => (data, &[][..]),
        };
        let Some(command) = number(command) else {
            return;
        };
        let terminator = if bell_terminated { "\x07" } else { "\x1b\\" };
        match command {
            0..=2 => {
                // With XTSMTITLE mode 0 the text arrives as hexadecimal
                // digits; anything else in that mode is not a title.
                let decoded;
                let text = if self.window.titles_set_in_hex() {
                    let Some(bytes) = super::window::from_hex(rest) else {
                        return;
                    };
                    decoded = bytes;
                    &decoded[..]
                } else {
                    rest
                };
                let text = title_text(text);
                if command != 1 {
                    self.title.clone_from(&text);
                }
                if command != 2 {
                    self.icon_name = text;
                }
            }
            7 => self.osc_working_directory(rest),
            9 => self.osc_conemu(rest),
            133 => self.osc_shell_mark(rest),
            4 | 5 => self.osc_colors(command, rest, terminator),
            8 => self.osc_hyperlink(rest),
            52 => self.osc_clipboard(rest, bell_terminated),
            DYNAMIC_FIRST..=DYNAMIC_LAST => self.osc_dynamic_colors(command, rest, terminator),
            104 | 105 => self.osc_reset_colors(command, rest),
            110..=119 => {
                if let Some(which) = Dynamic::from_code(command - 100) {
                    self.palette.set_dynamic(which, None);
                }
            }
            _ => {}
        }
    }

    /// OSC 8: `params ; address` opens a hyperlink for the text that follows,
    /// and an empty address closes it. The description is "Hyperlinks in
    /// terminal emulators" (Egmont Koblinger), which every terminal with the
    /// feature follows.
    fn osc_hyperlink(&mut self, text: &[u8]) {
        // Without the second separator this is not a hyperlink command.
        let Some(split) = text.iter().position(|&byte| byte == b';') else {
            return;
        };
        let (params, uri) = (&text[..split], &text[split + 1..]);
        // An empty address closes the link. So does one this terminal will
        // not keep: the text after it must not look like part of whatever
        // link was open before.
        let Some(uri) = link_text(uri, MAX_LINK_URI_BYTES) else {
            self.link = None;
            return;
        };
        // Parameters are `key=value` pairs separated by colons; `id` is the
        // only key defined.
        let id = params
            .split(|&byte| byte == b':')
            .find_map(|pair| pair.strip_prefix(b"id="))
            .and_then(|id| link_text(id, MAX_LINK_ID_BYTES));
        let id = match id {
            Some(id) => LinkId::Given(id.into()),
            None => {
                self.link_runs += 1;
                LinkId::Run(self.link_runs)
            }
        };
        self.link = Some(Arc::new(Hyperlink {
            id,
            uri: uri.into(),
        }));
    }

    /// OSC 4 and OSC 5: `number ; colour` pairs. A colour of `?` asks what
    /// the entry currently is; the answer has the same shape as the
    /// request. OSC 4 numbers the 256 colours and then, from 256, the five
    /// special colours; OSC 5 (`first` 256) numbers the special colours
    /// from 0 (xterm's `ChangeAnsiColorRequest`).
    fn osc_colors(&mut self, command: u32, text: &[u8], terminator: &str) {
        let first: u32 = if command == 5 { 256 } else { 0 };
        let mut parts = text.split(|&byte| byte == b';');
        while let (Some(text), Some(spec)) = (parts.next(), parts.next()) {
            // A pair that makes no sense is skipped; the pairs after it
            // still count.
            let Some((given, slot)) = number(text).and_then(|given| {
                let slot = ColorSlot::from_index(first + given)?;
                Some((given, slot))
            }) else {
                continue;
            };
            if spec == b"?" {
                let mut reply = format!("\x1b]{command};{given};");
                self.color_in(slot).push_spec(&mut reply);
                reply.push_str(terminator);
                self.reply(&reply);
            } else if let Some(color) = Rgb::parse(spec) {
                self.set_color_in(slot, Some(color));
            }
        }
    }

    fn color_in(&self, slot: ColorSlot) -> Rgb {
        match slot {
            ColorSlot::Indexed(index) => self.palette.color(index),
            ColorSlot::Special(which) => self.palette.special(which),
        }
    }

    fn set_color_in(&mut self, slot: ColorSlot, color: Option<Rgb>) {
        match slot {
            ColorSlot::Indexed(index) => self.palette.set_color(index, color),
            ColorSlot::Special(which) => self.palette.set_special(which, color),
        }
    }

    /// OSC 10 to 19: the colours that are not in the indexed palette. The
    /// first value is for the colour the command names, the second for the
    /// next colour, and so on, so `OSC 10 ; fg ; bg` sets two colours.
    fn osc_dynamic_colors(&mut self, first: u32, text: &[u8], terminator: &str) {
        for (code, spec) in (first..=DYNAMIC_LAST).zip(text.split(|&byte| byte == b';')) {
            let Some(which) = Dynamic::from_code(code) else {
                continue;
            };
            if spec == b"?" {
                let mut reply = format!("\x1b]{code};");
                self.palette.dynamic(which).push_spec(&mut reply);
                reply.push_str(terminator);
                self.reply(&reply);
            } else if let Some(color) = Rgb::parse(spec) {
                self.palette.set_dynamic(which, Some(color));
            }
        }
    }

    /// OSC 104 and OSC 105: put the listed colours back to what the
    /// theme gives, or all of them when none is listed. They are numbered
    /// as in OSC 4 and OSC 5. With none listed OSC 104 resets the special
    /// colours along with the 256, as in xterm; OSC 105 only the special
    /// ones.
    fn osc_reset_colors(&mut self, command: u32, text: &[u8]) {
        let first: u32 = if command == 105 { 256 } else { 0 };
        if text.is_empty() {
            if command == 105 {
                self.palette.reset_special();
            } else {
                self.palette.reset_colors();
            }
            return;
        }
        for text in text.split(|&byte| byte == b';') {
            let slot = number(text).and_then(|given| ColorSlot::from_index(first + given));
            if let Some(slot) = slot {
                self.set_color_in(slot, None);
            }
        }
    }
}
