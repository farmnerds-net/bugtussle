//! Window operations (XTWINOPS, `CSI Ps ; Ps ; Ps t`): programs asking the
//! application to do something to its window, or to say something about it.
//!
//! The core has no window. What a program asks for becomes a
//! [`WindowRequest`] the application collects and may carry out, and what a
//! program asks about is answered from a [`WindowInfo`] the application
//! keeps up to date.
//!
//! Little of this is on by default:
//!
//! - Moving, resizing, iconifying and so on: only with
//!   [`Screen::set_window_ops`]. A program has no business rearranging the
//!   user's desktop unless the user said so. xterm's `allowWindowOps` is
//!   off by default as well.
//! - Reports of the window's position and state and of the screen's size:
//!   the same switch.
//! - Reports of the title and icon name: only with
//!   [`Screen::set_title_reports`]. They echo text a program chose back as
//!   if typed, which is how a file shown with `cat` injects keystrokes
//!   (spec, security defaults).
//! - Always answered: the size of the text area in cells and pixels and the
//!   size of a cell, which programs use to lay out images and which say
//!   nothing a program could not measure another way.
//! - Always done: the title stack, which is state of ours and nothing more.
//!
//! The details follow xterm, patch 414 (`window_ops` in `charproc.c`).

use std::collections::VecDeque;

use super::{MAX_TITLE_BYTES, Params, Screen};

/// The most window requests kept for the application. A program that asks
/// faster than the application collects loses the oldest.
pub const MAX_WINDOW_REQUESTS: usize = 64;

/// How many saved titles the title stack holds, as in xterm.
const TITLE_STACK: usize = 10;

/// One side of a new size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    /// Left out by the program: keep the size as it is.
    Keep,
    /// Given as zero: as large as the screen allows.
    Screen,
    /// This many cells or pixels.
    To(u16),
}

/// How much of the screen a maximised window takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maximize {
    /// Back to the size before maximising.
    Restore,
    /// The whole screen.
    Both,
    /// The full height, keeping the width.
    Vertically,
    /// The full width, keeping the height.
    Horizontally,
}

/// What a program asked about full-screen mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fullscreen {
    /// Leave full-screen mode.
    Off,
    /// Enter it.
    On,
    /// Switch to whichever it is not in.
    Toggle,
}

/// Something a program asked the application to do to its window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowRequest {
    /// Restore the window from its icon.
    Deiconify,
    /// Shrink the window to its icon.
    Iconify,
    /// Move the window so its corner is here, in screen pixels.
    Move {
        /// Distance from the left of the screen.
        x: u16,
        /// Distance from the top of the screen.
        y: u16,
    },
    /// Resize the text area to this size in pixels.
    ResizePixels {
        /// The new height.
        height: Dimension,
        /// The new width.
        width: Dimension,
    },
    /// Bring the window in front of the others.
    Raise,
    /// Put the window behind the others.
    Lower,
    /// Draw the window again.
    Refresh,
    /// Resize the text area to this many rows and columns. DECSLPP, a bare
    /// row count of 24 or more, arrives as this too.
    ResizeCells {
        /// The new number of rows.
        rows: Dimension,
        /// The new number of columns.
        cols: Dimension,
    },
    /// Maximise the window or restore it.
    Maximize(Maximize),
    /// Enter or leave full-screen mode.
    Fullscreen(Fullscreen),
}

/// What the application tells the core about its window, so that programs'
/// questions can be answered. Sizes and positions are in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowInfo {
    /// Whether the window is shrunk to its icon.
    pub iconified: bool,
    /// The window's corner on the screen: from the left, from the top.
    pub position: (u16, u16),
    /// The text area's corner on the screen.
    pub text_position: (u16, u16),
    /// The window, frame included: width, height.
    pub window_size: (u16, u16),
    /// The text area: width, height.
    pub text_size: (u16, u16),
    /// The screen the window is on: width, height.
    pub screen_size: (u16, u16),
    /// One character cell: width, height.
    pub cell_size: (u16, u16),
}

/// One level of the title stack. A level may hold only one of the two.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct SavedTitle {
    icon: Option<String>,
    window: Option<String>,
}

/// Window state the core keeps: what is allowed, what the application has
/// said, what programs have asked for, and the title stack.
#[derive(Debug, Clone, Default)]
pub(super) struct Window {
    ops_allowed: bool,
    title_reports_allowed: bool,
    info: Option<WindowInfo>,
    requests: VecDeque<WindowRequest>,
    titles: [SavedTitle; TITLE_STACK],
    /// How many titles have been pushed and not popped. xterm lets it run
    /// past the stack's size and wraps, overwriting the oldest.
    pushed: usize,
    /// XTSMTITLE bits: 0 titles are set in hex, 1 titles are reported in hex.
    /// (Bits 2 and 3 choose UTF-8 over Latin-1; titles here are always
    /// UTF-8.)
    title_modes: u8,
}

impl Window {
    /// The state after a full reset: the title modes go back to their
    /// start, as in xterm. What the application set and what programs have
    /// already asked for stay, and so does the title stack.
    pub(super) fn after_reset(mut self) -> Self {
        self.title_modes = 0;
        self
    }

    /// Whether OSC 0, 1 and 2 carry their text as hexadecimal digits.
    pub(super) fn titles_set_in_hex(&self) -> bool {
        self.title_modes & 1 != 0
    }
}

/// Text as hexadecimal digits of its UTF-8 bytes, the form xterm reports a
/// title in when asked to.
fn to_hex(text: &str) -> String {
    use std::fmt::Write as _;
    text.bytes().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02X}");
        out
    })
}

/// The bytes a string of hexadecimal digits stands for, or `None` when it
/// is not pairs of such digits.
pub(super) fn from_hex(digits: &[u8]) -> Option<Vec<u8>> {
    let (pairs, odd) = digits.as_chunks::<2>();
    if !odd.is_empty() {
        return None;
    }
    let value = |digit: u8| {
        char::from(digit)
            .to_digit(16)
            .and_then(|value| u8::try_from(value).ok())
    };
    pairs
        .iter()
        .map(|&[high, low]| Some(value(high)? << 4 | value(low)?))
        .collect()
}

/// A height or width as xterm reads it: left out, zero, or a number.
fn dimension(params: &Params, index: usize) -> Dimension {
    match params.get_or(index, 0) {
        0 if params.is_given(index) => Dimension::Screen,
        0 => Dimension::Keep,
        value => Dimension::To(value),
    }
}

impl Screen {
    /// Let programs ask for the window to be moved, resized, iconified and
    /// the like, and ask where it is. Off by default. Turning it off drops
    /// requests not yet collected.
    pub fn set_window_ops(&mut self, allowed: bool) {
        self.window.ops_allowed = allowed;
        if !allowed {
            self.window.requests.clear();
        }
    }

    /// Whether window operations are allowed.
    pub fn window_ops(&self) -> bool {
        self.window.ops_allowed
    }

    /// Let programs read the window title and icon name back. Off by
    /// default: the answer arrives as if typed, and the text is whatever a
    /// program last put there.
    pub fn set_title_reports(&mut self, allowed: bool) {
        self.window.title_reports_allowed = allowed;
    }

    /// Whether title and icon-name reports are allowed.
    pub fn title_reports(&self) -> bool {
        self.window.title_reports_allowed
    }

    /// Tell the core about the window, or with `None` that there is none.
    /// Reports about pixels and positions are only answered while there is
    /// one.
    pub fn set_window_info(&mut self, info: Option<WindowInfo>) {
        self.window.info = info;
    }

    /// What the core was last told about the window.
    pub fn window_info(&self) -> Option<WindowInfo> {
        self.window.info
    }

    /// Window requests waiting for the application, oldest first.
    pub fn pending_window_requests(&self) -> impl ExactSizeIterator<Item = &WindowRequest> {
        self.window.requests.iter()
    }

    /// Hand the waiting window requests to the application, oldest first.
    pub fn take_window_requests(&mut self) -> Vec<WindowRequest> {
        self.window.requests.drain(..).collect()
    }

    /// XTSMTITLE bits now set: bit 0 titles are set in hex, bit 1 titles
    /// are reported in hex.
    pub fn title_modes(&self) -> u8 {
        self.window.title_modes
    }

    fn request(&mut self, request: WindowRequest) {
        if !self.window.ops_allowed {
            return;
        }
        if self.window.requests.len() == MAX_WINDOW_REQUESTS {
            self.window.requests.pop_front();
        }
        self.window.requests.push_back(request);
    }

    /// Ask the application for this many columns, keeping the rows: what
    /// DECCOLM does.
    pub(super) fn request_columns(&mut self, cols: u16) {
        self.request(WindowRequest::ResizeCells {
            rows: Dimension::Keep,
            cols: Dimension::To(cols),
        });
    }

    /// Ask the application for this many rows, keeping the columns: what
    /// DECSNLS does.
    pub(super) fn request_rows(&mut self, rows: u16) {
        self.request(WindowRequest::ResizeCells {
            rows: Dimension::To(rows),
            cols: Dimension::Keep,
        });
    }

    /// `CSI > Pm t` (set) and `CSI > Pm T` (reset): XTSMTITLE and
    /// XTRMTITLE. With no parameter both go back to the starting modes.
    pub(super) fn title_mode(&mut self, params: &Params, set: bool) {
        if params.is_empty() {
            self.window.title_modes = 0;
            return;
        }
        for &mode in params.flat() {
            // Modes 2 and 3 choose UTF-8, which is all there is here.
            if mode < 2 {
                let bit = 1 << mode;
                if set {
                    self.window.title_modes |= bit;
                } else {
                    self.window.title_modes &= !bit;
                }
            }
        }
    }

    /// XTWINOPS, `CSI Ps ; Ps ; Ps t`.
    pub(super) fn window_op(&mut self, params: &Params) {
        let which = params.get_or(1, 0);
        match params.get_or(0, 0) {
            1 => self.request(WindowRequest::Deiconify),
            2 => self.request(WindowRequest::Iconify),
            3 => self.request(WindowRequest::Move {
                x: params.get_or(1, 0),
                y: params.get_or(2, 0),
            }),
            4 => self.request(WindowRequest::ResizePixels {
                height: dimension(params, 1),
                width: dimension(params, 2),
            }),
            5 => self.request(WindowRequest::Raise),
            6 => self.request(WindowRequest::Lower),
            7 => self.request(WindowRequest::Refresh),
            8 => self.request(WindowRequest::ResizeCells {
                rows: dimension(params, 1),
                cols: dimension(params, 2),
            }),
            9 => {
                let how = match which {
                    0 => Some(Maximize::Restore),
                    1 => Some(Maximize::Both),
                    2 => Some(Maximize::Vertically),
                    3 => Some(Maximize::Horizontally),
                    _ => None,
                };
                if let Some(how) = how {
                    self.request(WindowRequest::Maximize(how));
                }
            }
            10 => self.request(WindowRequest::Fullscreen(match which {
                1 => Fullscreen::On,
                2 => Fullscreen::Toggle,
                _ => Fullscreen::Off,
            })),
            11 => {
                self.report_guarded(|info| format!("\x1b[{}t", if info.iconified { 2 } else { 1 }))
            }
            13 => self.report_guarded(|info| {
                let (x, y) = if which == 2 {
                    info.text_position
                } else {
                    info.position
                };
                format!("\x1b[3;{x};{y}t")
            }),
            14 => self.report_open(|info| {
                let (width, height) = if which == 2 {
                    info.window_size
                } else {
                    info.text_size
                };
                format!("\x1b[4;{height};{width}t")
            }),
            15 => self.report_guarded(|info| {
                let (width, height) = info.screen_size;
                format!("\x1b[5;{height};{width}t")
            }),
            16 => self.report_open(|info| {
                let (width, height) = info.cell_size;
                format!("\x1b[6;{height};{width}t")
            }),
            // The text area in cells needs no window to answer.
            18 => self.reply(&format!("\x1b[8;{};{}t", self.rows, self.cols)),
            19 => self.report_guarded(|info| {
                let (width, height) = info.screen_size;
                let (cell_width, cell_height) = info.cell_size;
                // A window that has not been measured yet has cells of no
                // size; there is no answer to give then.
                match (
                    height.checked_div(cell_height),
                    width.checked_div(cell_width),
                ) {
                    (Some(rows), Some(cols)) => format!("\x1b[9;{rows};{cols}t"),
                    _ => String::new(),
                }
            }),
            20 => self.report_title(b'L', false),
            21 => self.report_title(b'l', true),
            22 => self.push_title(which, params.get_or(2, 0)),
            23 => self.pop_title(which, params.get_or(2, 0)),
            // DECSLPP: a bare number of lines.
            lines if lines >= 24 => self.request(WindowRequest::ResizeCells {
                rows: Dimension::To(lines),
                cols: Dimension::Keep,
            }),
            _ => {}
        }
    }

    /// Answer from the window's facts, for reports anyone may have.
    fn report_open(&mut self, answer: impl FnOnce(&WindowInfo) -> String) {
        if let Some(info) = self.window.info {
            let answer = answer(&info);
            if !answer.is_empty() {
                self.reply(&answer);
            }
        }
    }

    /// Answer from the window's facts, for reports that say something about
    /// the user's desktop: only when window operations are allowed.
    fn report_guarded(&mut self, answer: impl FnOnce(&WindowInfo) -> String) {
        if self.window.ops_allowed {
            self.report_open(answer);
        }
    }

    /// `CSI 20 t` and `CSI 21 t`: the icon name or the title, as `OSC L` or
    /// `OSC l`. Titles are kept without control characters, so the text
    /// cannot end the reply early.
    fn report_title(&mut self, letter: u8, window: bool) {
        if !self.window.title_reports_allowed {
            return;
        }
        let text = if window { &self.title } else { &self.icon_name };
        let text = if self.window.title_modes & 2 != 0 {
            to_hex(text)
        } else {
            text.clone()
        };
        self.reply(&format!("\x1b]{}{text}\x1b\\", char::from(letter)));
    }

    /// `CSI 22 ; Ps ; Ps t`: save the icon name (1), the title (2) or both
    /// (0). A third parameter names a level to store into without pushing.
    fn push_title(&mut self, which: u16, level: u16) {
        let item = SavedTitle {
            icon: (which == 0 || which == 1).then(|| self.icon_name.clone()),
            window: (which == 0 || which == 2).then(|| self.title.clone()),
        };
        let slot = if level == 0 {
            let slot = self.window.pushed % TITLE_STACK;
            self.window.pushed = self.window.pushed.saturating_add(1);
            slot
        } else {
            (usize::from(level) - 1) % TITLE_STACK
        };
        if let Some(saved) = self.window.titles.get_mut(slot) {
            *saved = item;
        }
    }

    /// `CSI 23 ; Ps ; Ps t`: restore the icon name (1), the title (2) or
    /// both (0) from the top of the stack, or from the level a third
    /// parameter names, which is then left in place.
    fn pop_title(&mut self, which: u16, level: u16) {
        let (slot, popped) = if level > 0 {
            ((usize::from(level) - 1) % TITLE_STACK, false)
        } else if self.window.pushed > 0 {
            self.window.pushed -= 1;
            (self.window.pushed % TITLE_STACK, true)
        } else {
            return;
        };
        // A level that holds only one of the two names takes the other
        // from the nearest level below that has it, as xterm does.
        let below = |name: fn(&SavedTitle) -> Option<&String>| {
            (0..TITLE_STACK)
                .map(|step| (slot + TITLE_STACK - step) % TITLE_STACK)
                .find_map(|at| self.window.titles.get(at).and_then(name).cloned())
        };
        let icon = below(|saved| saved.icon.as_ref());
        let window = below(|saved| saved.window.as_ref());
        if popped && let Some(saved) = self.window.titles.get_mut(slot) {
            *saved = SavedTitle::default();
        }
        if let (true, Some(icon)) = (which == 0 || which == 1, icon) {
            self.icon_name = icon;
        }
        if let (true, Some(window)) = (which == 0 || which == 2, window) {
            self.title = window;
        }
    }
}

// The cap on a title also bounds every saved copy of one.
const _: () = assert!(MAX_TITLE_BYTES <= 1 << 16);
