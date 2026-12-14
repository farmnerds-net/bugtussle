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

use super::{Color, Protection, Screen, Style, Underline};
use crate::parser::Params;

/// The most reply bytes that may wait to be collected. Requests that arrive
/// while the buffer is full go unanswered, so a flood of them cannot grow
/// the buffer without bound.
pub const MAX_PENDING_REPLY_BYTES: usize = 64 * 1024;

/// A DECRQSS request may name a setting with at most this many bytes.
const MAX_DECRQSS_REQUEST: usize = 4;

/// The longest XTGETTCAP request that is looked at, in bytes: room for a
/// dozen names. A longer one is answered as unknown, unread.
const MAX_XTGETTCAP_REQUEST: usize = 256;

/// What the terminal calls itself: the value of `TERM`.
const TERMINAL_NAME: &str = "xterm-256color";

/// What a device control string in progress is for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) enum Dcs {
    /// Not one this terminal answers; its data is ignored.
    #[default]
    Ignored,
    /// DECRQSS: the bytes naming the setting being asked about.
    RequestStatus(Vec<u8>),
    /// XTGETTCAP: the names asked for, in hexadecimal.
    Capabilities(Vec<u8>),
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
        // xterm's number for it, in its status string and its SGR report.
        Underline::Double => ";21",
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

/// The value XTGETTCAP reports for a capability named in hexadecimal by
/// its termcap or terminfo name.
fn capability(hex_name: &[u8]) -> Option<&'static str> {
    let (pairs, odd) = hex_name.as_chunks::<2>();
    if !odd.is_empty() {
        return None;
    }
    let name: Vec<u8> = pairs
        .iter()
        .filter_map(|pair| {
            let high = char::from(pair[0]).to_digit(16)?;
            let low = char::from(pair[1]).to_digit(16)?;
            u8::try_from(high << 4 | low).ok()
        })
        .collect();
    match name.as_slice() {
        b"Co" | b"colors" => Some("256"),
        b"TN" | b"name" => Some(TERMINAL_NAME),
        // Bits for each of red, green and blue.
        b"RGB" => Some("8"),
        _ => None,
    }
}

/// What `style` and `other` have in common: an attribute both have, a
/// colour or kind of underline both have the same. Everything else is as
/// in a reset.
fn shared(style: Style, other: &Style) -> Style {
    let same_color = |a: Color, b: Color| if a == b { a } else { Color::Default };
    Style {
        fg: same_color(style.fg, other.fg),
        bg: same_color(style.bg, other.bg),
        underline_color: same_color(style.underline_color, other.underline_color),
        underline: if style.underline == other.underline {
            style.underline
        } else {
            Underline::None
        },
        bold: style.bold && other.bold,
        dim: style.dim && other.dim,
        italic: style.italic && other.italic,
        blink: style.blink && other.blink,
        inverse: style.inverse && other.inverse,
        hidden: style.hidden && other.hidden,
        strikethrough: style.strikethrough && other.strikethrough,
        overline: style.overline && other.overline,
        protected: style.protected && other.protected,
    }
}

/// The patch level of the xterm the core is checked against. It is the
/// version in the secondary device attributes: a program that sees
/// `TERM=xterm-256color` reads that number as an xterm patch level and
/// decides from it what the terminal can do.
const XTERM_PATCH: u16 = 414;

/// The primary device attributes: a level-5 terminal (65) with 132 columns
/// (1), selective erase (6), horizontal scrolling (21), ANSI colour (22)
/// and rectangular editing (28). These are the entries of xterm's list for
/// a VT520 that BugTussle has; the printer, user-defined keys, national and
/// technical character sets, locator, state interrogation and windows it
/// also lists are not claimed.
const PRIMARY_ATTRIBUTES: &str = "\x1b[?65;1;6;21;22;28c";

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

    /// DSR, `CSI Ps n`, and the DEC reports, `CSI ? Ps n`. The DEC ones
    /// came with different terminals, so each needs its level, and each
    /// answers what xterm answers where that is true here: no printer, no
    /// locator, nothing wrong.
    pub(super) fn device_status(&mut self, params: &Params, private: bool) {
        let level = self.level;
        match (params.get_or(0, 0), private) {
            (5, false) => self.reply("\x1b[0n"),
            (6, _) => {
                // In origin mode the position is counted from the top and
                // left margins, the same way CUP addresses it.
                let (first_row, first_col) = if self.modes.origin {
                    (self.top, self.left)
                } else {
                    (0, 0)
                };
                let row = self.cursor.row.saturating_sub(first_row) + 1;
                let col = self.cursor.col.saturating_sub(first_col) + 1;
                // DECXCPR also gives the page, always 1, from the VT330
                // on: for the VT520 BugTussle says it is, from level 3.
                if private && level >= 3 {
                    self.reply(&format!("\x1b[?{row};{col};1R"));
                } else {
                    let marker = if private { "?" } else { "" };
                    self.reply(&format!("\x1b[{marker}{row};{col}R"));
                }
            }
            // Printer: none.
            (15, true) if level >= 2 => self.reply("\x1b[?13n"),
            // User-defined keys: not locked.
            (25, true) if level >= 2 => self.reply("\x1b[?20n"),
            // Keyboard: North American; from level 3 "ready"; from level 4
            // the type, an LK201.
            (26, true) if level >= 2 => self.reply(match level {
                2 => "\x1b[?27;1n",
                3 => "\x1b[?27;1;0n",
                _ => "\x1b[?27;1;0;0n",
            }),
            // Locator: none, and so of no known type.
            (55, true) if level >= 3 => self.reply("\x1b[?53n"),
            (56, true) if level >= 3 => self.reply("\x1b[?57;0n"),
            // DECMSR: no space for macros. xterm writes the zero as four
            // hexadecimal digits here and in the next.
            (62, true) if level >= 4 => self.reply("\x1b[0000*{"),
            // DECCKSR: the checksum of the macros there are none of, with
            // the number the request gave.
            (63, true) if level >= 4 => {
                let id = params.get_or(1, 0);
                self.reply(&format!("\x1bP{id}!~0000\x1b\\"));
            }
            // Data integrity: no errors.
            (75, true) if level >= 4 => self.reply("\x1b[?70n"),
            // Multiple sessions: not configured.
            (85, true) if level >= 4 => self.reply("\x1b[?83n"),
            _ => {}
        }
    }

    /// XTGETTCAP, `DCS + q names ST`: what the terminal's description says
    /// for each name, names and values in hexadecimal. BugTussle answers
    /// for the number of colours (`Co`, `colors`), its name (`TN`, `name`)
    /// and direct colour (`RGB`); xterm also answers for keys, which wait
    /// for the input encoder.
    ///
    /// The shape of the reply is xterm's, oddities included: `1` or `0` for
    /// whether the first name was known, then each `name=value` with the
    /// name as it was written, stopping after the first name that is not
    /// known, which is still echoed as far as it was hexadecimal digits.
    /// Nothing but those digits, `=`, `;` and fixed values goes back.
    fn report_capabilities(&mut self, request: &[u8]) {
        let request = if request.len() > MAX_XTGETTCAP_REQUEST {
            &[][..]
        } else {
            request
        };
        let mut reply = String::new();
        let mut rest = request;
        loop {
            let digits = rest
                .iter()
                .take_while(|byte| byte.is_ascii_hexdigit())
                .count();
            let (name, after) = rest.split_at(digits);
            let ended = matches!(after.first(), None | Some(b';'));
            let value = capability(name).filter(|_| ended);
            if reply.is_empty() {
                reply.push_str(if value.is_some() {
                    "\x1bP1+r"
                } else {
                    "\x1bP0+r"
                });
            }
            // Hexadecimal digits are ASCII.
            reply.extend(name.iter().map(|&byte| char::from(byte)));
            let Some(value) = value else { break };
            reply.push('=');
            for byte in value.bytes() {
                let _ = write!(reply, "{byte:02X}");
            }
            match after.split_first() {
                Some((b';', next)) => {
                    reply.push(';');
                    rest = next;
                }
                _ => break,
            }
        }
        reply.push_str("\x1b\\");
        self.reply(&reply);
    }

    /// XTREPORTSGR, `CSI Pt ; Pl ; Pb ; Pr # |`: the rendition every cell
    /// of the rectangle shares, as the parameters of the SGR that sets it.
    /// A rectangle that is none reports a reset, as in xterm, which then
    /// has looked at no cell.
    ///
    /// Allowed without asking: the reply holds digits and separators and
    /// tells a program how cells are drawn, never what is written in them.
    pub(super) fn report_rendition(&mut self, params: &Params) {
        let common = self.rect(params, 0).and_then(|rect| {
            self.grid[rect.top..=rect.bottom]
                .iter()
                .flat_map(|row| &row.cells[rect.left..=rect.right])
                .map(|cell| cell.style)
                .reduce(|common, style| shared(common, &style))
        });
        let parameters = sgr_parameters(&common.unwrap_or_default());
        self.reply(&format!("\x1b[{parameters}m"));
    }

    /// Primary device attributes, `CSI c`.
    pub(super) fn primary_attributes(&mut self, params: &Params) {
        if params.get_or(0, 0) == 0 {
            self.reply(PRIMARY_ATTRIBUTES);
        }
    }

    /// DECID, `ESC Z`: answered like the primary device attributes.
    pub(super) fn reply_device_id(&mut self) {
        self.reply(PRIMARY_ATTRIBUTES);
    }

    /// Secondary device attributes, `CSI > c`: a VT520 (64), the xterm
    /// patch level, no ROM cartridge.
    pub(super) fn secondary_attributes(&mut self, params: &Params) {
        if params.get_or(0, 0) == 0 {
            self.reply(&format!("\x1b[>64;{XTERM_PATCH};0c"));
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
        let settable = |on: bool| if on { 1 } else { 2 };
        // 0 not recognised, 1 set, 2 reset, 4 permanently reset. The
        // answers are xterm's, for the modes BugTussle has or knows it will
        // never have; a mode for something xterm has and BugTussle does
        // not (a printer, national character sets) is not recognised.
        let value = if private {
            match mode {
                mode if self.dec_mode(mode).is_some() => {
                    settable(self.dec_mode(mode) == Some(true))
                }
                // Autorepeat and modes of DEC hardware and firmware that a
                // terminal emulator is not: block-mode transmission, edit
                // keys, cursor coupling between pages, keyboard usage,
                // transmit rate limiting.
                8 | 11 | 13 | 14 | 16 | 53 | 59 | 60 | 61 | 64 | 68 | 73 => 4,
                _ => 0,
            }
        } else {
            match mode {
                2 => settable(modes.keyboard_locked),
                // Control representation mode: xterm says "reset", and it
                // cannot be set.
                3 => 2,
                4 => settable(modes.insert),
                12 => settable(modes.send_receive),
                20 => settable(modes.linefeed_newline),
                // Guarded area transfer, status report transfer, vertical
                // and horizontal editing, positioning unit, format effector
                // action and transfer, multiple and selected area transfer,
                // tabulation stop, editing boundary: never set.
                1 | 5 | 7 | 10 | 11 | 13..=19 => 4,
                _ => 0,
            }
        };
        let marker = if private { "?" } else { "" };
        self.reply(&format!("\x1b[{marker}{mode};{value}$y"));
    }

    /// Whether DEC private mode `mode` is set, for the modes a program
    /// can set and reset. DECRQM reports these, and XTSAVE saves them.
    pub(super) fn dec_mode(&self, mode: u16) -> Option<bool> {
        let modes = &self.modes;
        Some(match mode {
            1 => modes.application_cursor_keys,
            3 => modes.column_132,
            4 => modes.smooth_scroll,
            5 => modes.reverse_video,
            6 => modes.origin,
            7 => modes.autowrap,
            9 => modes.mouse_x10,
            12 => modes.cursor_blink,
            25 => modes.cursor_visible,
            40 => modes.allow_column_mode,
            41 => modes.tab_wraps_first,
            45 => modes.reverse_wrap,
            1045 => modes.reverse_wrap_extended,
            66 => modes.application_keypad,
            67 => modes.backarrow_sends_backspace,
            69 => modes.left_right_margins,
            95 => modes.keep_on_column_change,
            47 | 1047 | 1049 => self.alternate_active,
            1000 => modes.mouse_normal,
            1002 => modes.mouse_button_event,
            1003 => modes.mouse_any_event,
            1004 => modes.focus_events,
            1006 => modes.mouse_sgr,
            1007 => modes.alternate_scroll,
            2004 => modes.bracketed_paste,
            2026 => modes.synchronized_output,
            _ => return None,
        })
    }

    /// The start of a device control string.
    pub(super) fn dcs_start(&mut self, intermediates: &[u8], ignore: bool, action: u8) {
        self.dcs = match (intermediates, action) {
            _ if ignore => Dcs::Ignored,
            (b"$", b'q') => Dcs::RequestStatus(Vec::new()),
            (b"+", b'q') => Dcs::Capabilities(Vec::new()),
            _ => Dcs::Ignored,
        };
    }

    /// One byte of device control string data.
    pub(super) fn dcs_data(&mut self, byte: u8) {
        // One byte over the limit is kept so the request reads as
        // unknown; the rest is dropped.
        let (request, limit) = match &mut self.dcs {
            Dcs::RequestStatus(request) => (request, MAX_DECRQSS_REQUEST),
            Dcs::Capabilities(request) => (request, MAX_XTGETTCAP_REQUEST),
            Dcs::Ignored => return,
        };
        if request.len() <= limit {
            request.push(byte);
        }
    }

    /// The end of a device control string.
    pub(super) fn dcs_end(&mut self) {
        let request = match std::mem::take(&mut self.dcs) {
            Dcs::RequestStatus(request) => request,
            Dcs::Capabilities(request) => return self.report_capabilities(&request),
            Dcs::Ignored => return,
        };
        // DECRQSS: answer with the sequence that would restore the setting.
        let setting = match request.as_slice() {
            b"m" => Some(format!("{}m", sgr_parameters(&self.pen))),
            b"r" => Some(format!("{};{}r", self.top + 1, self.bottom + 1)),
            b"s" => Some(format!("{};{}s", self.left + 1, self.right + 1)),
            b" q" => Some(format!("{} q", self.cursor_style)),
            // DECSCL: the level, and 7-bit controls, which is all there is.
            b"\"p" => Some(format!("6{};1\"p", self.level)),
            // DECSLPP and DECSNLS: lines per page and per screen are the
            // rows there are.
            // DECSCA: xterm answers 1 only while the DEC kind of
            // protection is the one in use.
            b"\"q" => {
                let protecting = self.protection == Protection::Dec && self.pen.protected;
                Some(format!("{}\"q", u8::from(protecting)))
            }
            b"*x" => Some(format!("{}*x", self.attribute_change_extent)),
            b"t" => Some(format!("{}t", self.rows)),
            b"*|" => Some(format!("{}*|", self.rows)),
            // DECSASD and DECSSDT: the main display is the active one and
            // there is no status line.
            b"$}" => Some("0$}".to_owned()),
            b"$~" => Some("0$~".to_owned()),
            _ => None,
        };
        match setting {
            Some(setting) => self.reply(&format!("\x1bP1$r{setting}\x1b\\")),
            None => self.reply("\x1bP0$r\x1b\\"),
        }
    }
}
