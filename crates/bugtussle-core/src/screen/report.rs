//! Replies the terminal sends back to the program.
//!
//! A program can ask the terminal questions: where is the cursor, what kind
//! of terminal are you, is this mode set. The answers are bytes the terminal
//! "types" back. They collect in a buffer the host drains with
//! [`Screen::take_replies`] and writes to the program's input.
//!
//! Formats follow the xterm control-sequence documentation.
//!
//! Nothing here ever sends back text the program chose: no title report and
//! no answerback string. A file full of escape sequences shown with `cat`
//! must not be able to make the terminal type commands into the shell.

use std::fmt::Write as _;

use super::{Color, Screen, Style, Underline};
use crate::parser::Params;

/// The most reply bytes that may wait to be collected. Requests that arrive
/// while the buffer is full go unanswered, so a flood of them cannot grow
/// the buffer without bound.
pub const MAX_PENDING_REPLY_BYTES: usize = 64 * 1024;

/// A DECRQSS request may name a setting with at most this many bytes.
const MAX_DECRQSS_REQUEST: usize = 4;

/// What a device control string in progress is for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) enum Dcs {
    /// Not one this terminal answers; its data is ignored.
    #[default]
    Ignored,
    /// DECRQSS: the bytes naming the setting being asked about.
    RequestStatus(Vec<u8>),
}

/// Whether a mode is set, in DECRQM's numbering: 1 set, 2 reset, 0 for a
/// mode this terminal does not know.
fn mode_value(state: Option<bool>) -> u8 {
    match state {
        Some(true) => 1,
        Some(false) => 2,
        None => 0,
    }
}

fn push_color(out: &mut String, color: Color, base: u16) {
    // `base` is 30 for text, 40 for background, 50 for underline colour.
    let _ = match (color, base) {
        (Color::Default, _) => Ok(()),
        (Color::Indexed(index @ 0..=7), 30 | 40) => write!(out, ";{}", base + u16::from(index)),
        (Color::Indexed(index @ 8..=15), 30 | 40) => {
            write!(out, ";{}", base + 60 + u16::from(index - 8))
        }
        (Color::Indexed(index), _) => write!(out, ";{}:5:{index}", base + 8),
        (Color::Rgb(r, g, b), _) => write!(out, ";{}:2::{r}:{g}:{b}", base + 8),
    };
}

/// The SGR parameters that would recreate `style`, starting from a reset.
fn sgr_parameters(style: &Style) -> String {
    let mut out = String::from("0");
    let flags = [(style.bold, ";1"), (style.dim, ";2"), (style.italic, ";3")];
    for (set, code) in flags {
        if set {
            out.push_str(code);
        }
    }
    out.push_str(match style.underline {
        Underline::None => "",
        Underline::Single => ";4",
        Underline::Double => ";4:2",
        Underline::Curly => ";4:3",
        Underline::Dotted => ";4:4",
        Underline::Dashed => ";4:5",
    });
    let flags = [
        (style.blink, ";5"),
        (style.inverse, ";7"),
        (style.hidden, ";8"),
        (style.strikethrough, ";9"),
        (style.overline, ";53"),
    ];
    for (set, code) in flags {
        if set {
            out.push_str(code);
        }
    }
    push_color(&mut out, style.fg, 30);
    push_color(&mut out, style.bg, 40);
    push_color(&mut out, style.underline_color, 50);
    out
}

/// The crate version as one number, for the secondary device attributes:
/// 1.2.3 becomes 10203.
fn version_number() -> u32 {
    crate::VERSION
        .split('.')
        .map(|part| part.parse::<u32>().unwrap_or(0))
        .fold(0, |number, part| number * 100 + part.min(99))
}

impl Screen {
    /// The replies waiting to be sent to the program, without removing them.
    pub fn replies(&self) -> &[u8] {
        &self.replies
    }

    /// Take the replies waiting to be sent to the program. The host writes
    /// them to the program's input, in order.
    pub fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.replies)
    }

    pub(super) fn reply(&mut self, text: &str) {
        if self.replies.len() + text.len() <= MAX_PENDING_REPLY_BYTES {
            self.replies.extend_from_slice(text.as_bytes());
        }
    }

    /// DSR, `CSI Ps n`.
    pub(super) fn device_status(&mut self, params: &Params, private: bool) {
        match (params.get_or(0, 0), private) {
            (5, false) => self.reply("\x1b[0n"),
            (6, _) => {
                // In origin mode the row is counted from the top of the
                // scroll region, the same way CUP addresses it.
                let first = if self.modes.origin { self.top } else { 0 };
                let row = self.cursor.row.saturating_sub(first) + 1;
                let col = self.cursor.col + 1;
                let marker = if private { "?" } else { "" };
                self.reply(&format!("\x1b[{marker}{row};{col}R"));
            }
            _ => {}
        }
    }

    /// Primary device attributes, `CSI c`: a VT220 with ANSI colour.
    pub(super) fn primary_attributes(&mut self, params: &Params) {
        if params.get_or(0, 0) == 0 {
            self.reply("\x1b[?62;22c");
        }
    }

    /// DECID, `ESC Z`: answered like the primary device attributes.
    pub(super) fn reply_device_id(&mut self) {
        self.reply("\x1b[?62;22c");
    }

    /// Secondary device attributes, `CSI > c`.
    pub(super) fn secondary_attributes(&mut self, params: &Params) {
        if params.get_or(0, 0) == 0 {
            self.reply(&format!("\x1b[>1;{};0c", version_number()));
        }
    }

    /// XTVERSION, `CSI > q`: the terminal's name and version.
    pub(super) fn report_version(&mut self, params: &Params) {
        if params.get_or(0, 0) == 0 {
            self.reply(&format!("\x1bP>|BugTussle {}\x1b\\", crate::VERSION));
        }
    }

    /// DECRQM, `CSI Ps $ p` and `CSI ? Ps $ p`.
    pub(super) fn request_mode(&mut self, params: &Params, private: bool) {
        // DECRQM arrived with the VT300 series.
        if self.level < 3 {
            return;
        }
        let mode = params.get_or(0, 0);
        let modes = &self.modes;
        let state = if private {
            match mode {
                1 => Some(modes.application_cursor_keys),
                5 => Some(modes.reverse_video),
                6 => Some(modes.origin),
                7 => Some(modes.autowrap),
                9 => Some(modes.mouse_x10),
                12 => Some(modes.cursor_blink),
                25 => Some(modes.cursor_visible),
                3 => Some(modes.column_132),
                40 => Some(modes.allow_column_mode),
                69 => Some(modes.left_right_margins),
                95 => Some(modes.keep_on_column_change),
                47 | 1047 | 1049 => Some(self.alternate_active),
                1000 => Some(modes.mouse_normal),
                1002 => Some(modes.mouse_button_event),
                1003 => Some(modes.mouse_any_event),
                1004 => Some(modes.focus_events),
                1006 => Some(modes.mouse_sgr),
                1007 => Some(modes.alternate_scroll),
                2004 => Some(modes.bracketed_paste),
                2026 => Some(modes.synchronized_output),
                _ => None,
            }
        } else {
            match mode {
                4 => Some(modes.insert),
                20 => Some(modes.linefeed_newline),
                _ => None,
            }
        };
        let marker = if private { "?" } else { "" };
        self.reply(&format!("\x1b[{marker}{mode};{}$y", mode_value(state)));
    }

    /// The start of a device control string.
    pub(super) fn dcs_start(&mut self, intermediates: &[u8], ignore: bool, action: u8) {
        self.dcs = if !ignore && intermediates == b"$" && action == b'q' {
            Dcs::RequestStatus(Vec::new())
        } else {
            Dcs::Ignored
        };
    }

    /// One byte of device control string data.
    pub(super) fn dcs_data(&mut self, byte: u8) {
        if let Dcs::RequestStatus(request) = &mut self.dcs {
            // One byte over the limit is kept so the request reads as
            // unknown; the rest is dropped.
            if request.len() <= MAX_DECRQSS_REQUEST {
                request.push(byte);
            }
        }
    }

    /// The end of a device control string.
    pub(super) fn dcs_end(&mut self) {
        let Dcs::RequestStatus(request) = std::mem::take(&mut self.dcs) else {
            return;
        };
        // DECRQSS: answer with the sequence that would restore the setting.
        let setting = match request.as_slice() {
            b"m" => Some(format!("{}m", sgr_parameters(&self.pen))),
            b"r" => Some(format!("{};{}r", self.top + 1, self.bottom + 1)),
            b"s" => Some(format!("{};{}s", self.left + 1, self.right + 1)),
            b" q" => Some(format!("{} q", self.cursor_style)),
            // DECSCL: the level, and 7-bit controls, which is all there is.
            b"\"p" => Some(format!("6{};1\"p", self.level)),
            _ => None,
        };
        match setting {
            Some(setting) => self.reply(&format!("\x1bP1$r{setting}\x1b\\")),
            None => self.reply("\x1bP0$r\x1b\\"),
        }
    }
}
