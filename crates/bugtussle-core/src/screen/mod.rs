//! The screen model: the grid of cells a program draws on.
//!
//! [`Screen`] receives the parser's events (it implements [`Perform`]) and
//! keeps the state a terminal has: the grid, the cursor, the current style,
//! the scroll region, tab stops, modes, the alternate screen and the lines
//! that have scrolled off the top.
//!
//! The reference for behaviour is xterm. This first version covers printing
//! (with wrapping, wide characters and grapheme clusters), the C0 controls,
//! cursor movement, erasing, inserting and deleting, scrolling and scroll
//! regions with all four margins, SGR, tab stops, save and restore cursor, the DEC line-drawing
//! character set, the alternate screen, resizing with reflow, the replies a
//! program can ask for, and the operating system commands: titles, colours,
//! hyperlinks, clipboard, working directory and shell marks.

mod base64;
mod cell;
mod checksum;
mod clipboard;
mod keyboard;
mod osc;
mod palette;
mod rect;
mod report;
mod resize;
mod sgr;
mod shell;
mod window;

use std::collections::VecDeque;
use std::sync::Arc;

use unicode_segmentation::UnicodeSegmentation;

pub use cell::{
    Cell, CellKind, Color, Hyperlink, MAX_CLUSTER_EXTRA_BYTES, MAX_LINK_ID_BYTES,
    MAX_LINK_URI_BYTES, Row, Style, Underline,
};
pub use checksum::{
    CHECKSUM_NO_ATTRIBUTES, CHECKSUM_NO_TRIM, CHECKSUM_POSITIVE, CHECKSUM_UNWRITTEN,
    CHECKSUM_WHOLE_CHARACTER,
};
pub use clipboard::{ClipboardRequest, ClipboardWrite, Selection};
use keyboard::KeyboardFlags;
pub use keyboard::MAX_KEYBOARD_STACK;
pub use palette::{Dynamic, Palette, Rgb, Special, Theme};
pub use report::MAX_PENDING_REPLY_BYTES;
pub use shell::{MAX_WORKING_DIRECTORY_BYTES, Marks, WorkingDirectory};
pub use window::{Dimension, Fullscreen, MAX_WINDOW_REQUESTS, Maximize, WindowInfo, WindowRequest};

use crate::parser::{Params, Perform};
use crate::width::{WidthClass, is_variation_base, width_class};

/// The widest and tallest screen supported, in cells.
pub const MAX_DIMENSION: usize = 10_000;

/// The default number of lines kept after they scroll off the top.
pub const DEFAULT_SCROLLBACK_LINES: usize = 10_000;

/// The longest window title kept, in bytes. Longer titles are cut.
pub const MAX_TITLE_BYTES: usize = 4096;

const VS15: char = '\u{FE0E}';
const VS16: char = '\u{FE0F}';

/// Where the cursor is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cursor {
    /// Row, counted from 0 at the top.
    pub row: usize,
    /// Column, counted from 0 at the left.
    pub col: usize,
    /// The last column has been written and the next printed character will
    /// wrap to the next line first. Until then the cursor stays on the last
    /// column.
    pub pending_wrap: bool,
}

/// A character set that can be designated into G0 or G1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Charset {
    #[default]
    Ascii,
    /// DEC Special Graphics: the VT100 line-drawing characters.
    DecGraphics,
}

/// Which erases leave protected characters alone. One setting for the
/// whole screen, as in xterm: the kind of mark used last decides for every
/// protected character, however it was marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Protection {
    /// Nothing has been marked since the last reset: no erase looks.
    #[default]
    Off,
    /// DECSCA was used last: only the selective erases (DECSED, DECSEL)
    /// respect the marks.
    Dec,
    /// SPA was used last: ED, EL and ECH respect them too.
    Iso,
}

/// What DECSC saves and DECRC restores.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SavedCursor {
    cursor: Cursor,
    pen: Style,
    link: Option<Arc<Hyperlink>>,
    origin: bool,
    charsets: [Charset; 2],
    active_charset: usize,
}

/// Modes a program can set and reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modes {
    /// DECAWM (`?7`): printing past the last column wraps to the next line.
    pub autowrap: bool,
    /// DECOM (`?6`): cursor addressing is relative to the scroll region.
    pub origin: bool,
    /// IRM (`4`): printing inserts instead of overwriting.
    pub insert: bool,
    /// LNM (`20`): line feed also returns to the first column.
    pub linefeed_newline: bool,
    /// DECTCEM (`?25`): the cursor is drawn.
    pub cursor_visible: bool,
    /// `?12`: the cursor blinks.
    pub cursor_blink: bool,
    /// DECCKM (`?1`): cursor keys send application sequences.
    pub application_cursor_keys: bool,
    /// DECKPAM (`ESC =`): the keypad sends application sequences.
    pub application_keypad: bool,
    /// DECSCNM (`?5`): the whole screen is drawn in reverse video.
    pub reverse_video: bool,
    /// `?1004`: the program wants focus-in and focus-out events.
    pub focus_events: bool,
    /// `?2004`: pasted text is wrapped in bracketed-paste markers.
    pub bracketed_paste: bool,
    /// `?2026`: the program is in the middle of a screen update, and the
    /// display should wait for it to finish.
    pub synchronized_output: bool,
    /// `?9`: X10 mouse reporting.
    pub mouse_x10: bool,
    /// `?1000`: report mouse button presses and releases.
    pub mouse_normal: bool,
    /// `?1002`: also report motion while a button is held.
    pub mouse_button_event: bool,
    /// `?1003`: report all mouse motion.
    pub mouse_any_event: bool,
    /// `?1006`: mouse reports use the SGR encoding.
    pub mouse_sgr: bool,
    /// `?1007`: the wheel sends cursor keys on the alternate screen.
    pub alternate_scroll: bool,
    /// DECLRMM (`?69`): the left and right margins can be set with DECSLRM,
    /// and `CSI s` means that rather than "save cursor".
    pub left_right_margins: bool,
    /// `?40`: DECCOLM is allowed to switch between 80 and 132 columns. An
    /// xterm setting more than a mode: no reset turns it off.
    pub allow_column_mode: bool,
    /// DECCOLM (`?3`): the terminal is in 132-column mode.
    pub column_132: bool,
    /// DECNCSM (`?95`): switching columns with DECCOLM leaves the screen's
    /// contents alone.
    pub keep_on_column_change: bool,
    /// KAM (`2`): the keyboard is locked and typing is ignored.
    pub keyboard_locked: bool,
    /// SRM (`12`): characters typed are sent to the program and not echoed
    /// by the terminal itself. Set at power-on; reset means local echo.
    pub send_receive: bool,
    /// DECSCLM (`?4`): the program asked for smooth scrolling.
    pub smooth_scroll: bool,
    /// DECBKM (`?67`): the backarrow key sends backspace and not delete.
    pub backarrow_sends_backspace: bool,
    /// `?41`: a tab received while a wrap is pending wraps first. xterm's
    /// fix for old versions of curses, which filled a line and then sent a
    /// tab expecting to be on the next one.
    pub tab_wraps_first: bool,
    /// `?45`: moving left from the first column goes to the end of the
    /// line above when autowrap continued that line onto this one.
    pub reverse_wrap: bool,
    /// `?1045`: moving left from the first column goes to the end of the
    /// line above whatever it holds, and from the top of the scrolling
    /// region to its bottom.
    pub reverse_wrap_extended: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            autowrap: true,
            origin: false,
            insert: false,
            linefeed_newline: false,
            cursor_visible: true,
            cursor_blink: false,
            application_cursor_keys: false,
            application_keypad: false,
            reverse_video: false,
            focus_events: false,
            bracketed_paste: false,
            synchronized_output: false,
            mouse_x10: false,
            mouse_normal: false,
            mouse_button_event: false,
            mouse_any_event: false,
            mouse_sgr: false,
            alternate_scroll: false,
            left_right_margins: false,
            allow_column_mode: false,
            column_132: false,
            keep_on_column_change: false,
            keyboard_locked: false,
            send_receive: true,
            smooth_scroll: false,
            backarrow_sends_backspace: false,
            tab_wraps_first: false,
            reverse_wrap: false,
            reverse_wrap_extended: false,
        }
    }
}

/// The screen model. See the [module documentation](self).
#[derive(Debug, Clone)]
pub struct Screen {
    cols: usize,
    rows: usize,
    /// The screen being drawn on.
    grid: Vec<Row>,
    /// The screen not being drawn on: the alternate screen while the primary
    /// is active, and the other way round.
    inactive: Vec<Row>,
    alternate_active: bool,

    cursor: Cursor,
    /// The style applied to printed characters.
    pen: Style,
    /// The hyperlink printed characters become part of, set by OSC 8.
    link: Option<Arc<Hyperlink>>,
    /// How many links without an id have been opened. Each gets the next
    /// number, so the cells of one such link can be told from another's.
    link_runs: u64,
    /// Saved cursors, one for the primary screen and one for the alternate.
    saved: [Option<SavedCursor>; 2],
    /// The kitty keyboard protocol flags and their stacks, one for the
    /// primary screen and one for the alternate.
    keyboard: [KeyboardFlags; 2],
    /// XTSAVE: the DEC private modes a program has saved, each with the
    /// value it had. One entry a mode, so no longer than the list of
    /// modes there are.
    saved_modes: Vec<(u16, bool)>,

    /// First and last row of the scroll region, inclusive.
    top: usize,
    bottom: usize,
    /// First and last column of the scroll region, inclusive: the left and
    /// right margins. The whole width unless DECLRMM is on and DECSLRM has
    /// narrowed them.
    left: usize,
    right: usize,

    modes: Modes,
    /// The conformance level set by DECSCL, 1 to 5: which generation of DEC
    /// terminal to behave as. A few features only exist from a level up.
    level: u8,
    /// Which erases respect protected characters.
    protection: Protection,
    /// DECSACE: 0 or 1 when DECCARA and DECRARA change a stream of
    /// characters, 2 when they change a rectangle.
    attribute_change_extent: u8,
    tab_stops: Vec<bool>,
    charsets: [Charset; 2],
    active_charset: usize,

    /// The last character printed, for REP.
    last_printed: Option<char>,
    /// The cell the last printed character was written to, while the next
    /// character may still join its grapheme cluster. Any event other than
    /// printing clears it, and so does a character that was dropped rather
    /// than written.
    last_put: Option<(usize, usize)>,
    ambiguous_wide: bool,

    scrollback: VecDeque<Row>,
    scrollback_limit: usize,

    title: String,
    /// The name for the window when it is minimised, set by OSC 1 and
    /// OSC 0.
    icon_name: String,
    /// Where the shell last said it is.
    working_directory: Option<WorkingDirectory>,
    bell_count: u64,
    /// The theme's colours and the changes programs have made to them.
    palette: Palette,
    /// Clipboard writes and reads waiting for the application, and what it
    /// allows.
    clipboards: clipboard::Clipboards,
    checksums: checksum::Checksums,
    /// What programs have asked of the window, what the application has
    /// said about it, and the title stack.
    window: window::Window,

    /// The cursor shape set by DECSCUSR: 0 is the default, 1 and 2 a block,
    /// 3 and 4 an underline, 5 and 6 a bar; odd values blink.
    cursor_style: u8,
    /// Replies waiting to be sent to the program.
    replies: Vec<u8>,
    /// The device control string in progress.
    dcs: report::Dcs,
}

/// The highest conformance level, and the one the terminal starts at: a
/// VT520.
const MAX_LEVEL: u8 = 5;

fn default_tab_stops(cols: usize) -> Vec<bool> {
    (0..cols).map(|col| col % 8 == 0 && col != 0).collect()
}

impl Screen {
    /// A blank screen of `cols` by `rows` cells. Each dimension is clamped to
    /// `1..=MAX_DIMENSION`.
    pub fn new(cols: usize, rows: usize) -> Self {
        let cols = cols.clamp(1, MAX_DIMENSION);
        let rows = rows.clamp(1, MAX_DIMENSION);
        Self {
            cols,
            rows,
            grid: vec![Row::blank(cols, Color::Default); rows],
            inactive: vec![Row::blank(cols, Color::Default); rows],
            alternate_active: false,
            cursor: Cursor::default(),
            pen: Style::default(),
            link: None,
            link_runs: 0,
            saved: [None, None],
            saved_modes: Vec::new(),
            keyboard: Default::default(),
            top: 0,
            bottom: rows - 1,
            left: 0,
            right: cols - 1,
            modes: Modes::default(),
            tab_stops: default_tab_stops(cols),
            charsets: [Charset::Ascii; 2],
            active_charset: 0,
            last_printed: None,
            last_put: None,
            ambiguous_wide: false,
            scrollback: VecDeque::new(),
            scrollback_limit: DEFAULT_SCROLLBACK_LINES,
            title: String::new(),
            icon_name: String::new(),
            working_directory: None,
            bell_count: 0,
            palette: Palette::default(),
            clipboards: clipboard::Clipboards::default(),
            checksums: checksum::Checksums::default(),
            level: MAX_LEVEL,
            protection: Protection::Off,
            attribute_change_extent: 0,
            window: window::Window::default(),
            cursor_style: 0,
            replies: Vec::new(),
            dcs: report::Dcs::default(),
        }
    }

    // --- Reading the screen -----------------------------------------------

    /// The width of the screen in cells.
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// The height of the screen in cells.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The cursor.
    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    /// The style the next printed character will have.
    pub fn pen(&self) -> Style {
        self.pen
    }

    /// The modes currently set.
    pub fn modes(&self) -> &Modes {
        &self.modes
    }

    /// The bytes `event` sends to the program under the modes it has set,
    /// without sending or echoing anything. See [`crate::Terminal::key`].
    pub fn encode_key(&self, event: &crate::input::KeyEvent) -> Vec<u8> {
        crate::input::encode(event, &self.modes, self.keyboard_flags())
    }

    /// The scroll region as `(top, bottom)` rows, inclusive, counted from 0.
    pub fn scroll_region(&self) -> (usize, usize) {
        (self.top, self.bottom)
    }

    /// The columns that have a tab stop, left to right, counted from 0.
    pub fn tab_stops(&self) -> impl Iterator<Item = usize> + '_ {
        self.tab_stops
            .iter()
            .enumerate()
            .filter_map(|(col, &set)| set.then_some(col))
    }

    /// Whether the alternate screen is being shown.
    pub fn is_alternate(&self) -> bool {
        self.alternate_active
    }

    /// One line of the visible screen, or `None` past the bottom.
    pub fn row(&self, row: usize) -> Option<&Row> {
        self.grid.get(row)
    }

    /// One cell of the visible screen, or `None` outside it.
    pub fn cell(&self, row: usize, col: usize) -> Option<&Cell> {
        self.grid.get(row)?.cells.get(col)
    }

    /// The visible lines as text, top to bottom, trailing blanks removed.
    pub fn lines(&self) -> Vec<String> {
        self.grid.iter().map(Row::text).collect()
    }

    /// The lines that have scrolled off the top, oldest first.
    pub fn scrollback(&self) -> impl ExactSizeIterator<Item = &Row> {
        self.scrollback.iter()
    }

    /// First and last column of the scroll region, counted from 0: the left
    /// and right margins. The whole width unless a program has set them.
    pub fn margins(&self) -> (usize, usize) {
        (self.left, self.right)
    }

    /// The window title set by the program.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The icon name set by the program: xterm's name for the window when
    /// it is minimised. OSC 0 sets it together with the title.
    pub fn icon_name(&self) -> &str {
        &self.icon_name
    }

    /// The hyperlink the next printed character will be part of: the one
    /// opened by OSC 8 and not yet closed.
    pub fn hyperlink(&self) -> Option<&Hyperlink> {
        self.link.as_deref()
    }

    /// The colours in effect: the theme, with the changes programs have made
    /// through OSC 4 and OSC 10 to 12.
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// Which erases currently leave protected characters alone.
    pub fn protection(&self) -> Protection {
        self.protection
    }

    /// The conformance level set by DECSCL: 1 behaves as a VT100, 5, the
    /// starting level, as a VT520.
    pub fn conformance_level(&self) -> u8 {
        self.level
    }

    /// The cursor shape the program asked for with DECSCUSR: 0 is the
    /// default, 1 and 2 a block, 3 and 4 an underline, 5 and 6 a bar. Odd
    /// values blink and even ones are steady.
    pub fn cursor_style(&self) -> u8 {
        self.cursor_style
    }

    /// How many times the program has rung the bell.
    pub fn bell_count(&self) -> u64 {
        self.bell_count
    }

    // --- Settings ----------------------------------------------------------

    /// Treat East Asian ambiguous characters as two cells wide.
    pub fn set_ambiguous_wide(&mut self, wide: bool) {
        self.ambiguous_wide = wide;
    }

    /// Set the theme: the colours shown wherever a program has not changed
    /// them.
    pub fn set_theme(&mut self, theme: Theme) {
        self.palette.set_theme(theme);
    }

    /// Set how many scrolled-off lines are kept. Lines beyond the new limit
    /// are dropped, oldest first.
    pub fn set_scrollback_limit(&mut self, lines: usize) {
        self.scrollback_limit = lines;
        while self.scrollback.len() > lines {
            self.scrollback.pop_front();
        }
    }

    /// Check the internal consistency of the screen. Returns a description
    /// of the first problem found. Used by tests and fuzzing; a healthy
    /// screen always returns `Ok`.
    pub fn check_invariants(&self) -> Result<(), String> {
        if !self.keyboard.iter().all(KeyboardFlags::is_sound) {
            return Err(format!("keyboard flags out of bounds: {:?}", self.keyboard));
        }
        if self.left >= self.right && self.cols > 1 || self.right >= self.cols {
            return Err(format!(
                "margins {}..={} on a screen {} wide",
                self.left, self.right, self.cols
            ));
        }
        if self.grid.len() != self.rows || self.inactive.len() != self.rows {
            return Err(format!(
                "{} and {} rows stored, {} expected",
                self.grid.len(),
                self.inactive.len(),
                self.rows
            ));
        }
        if self.cursor.row >= self.rows || self.cursor.col >= self.cols {
            return Err(format!("cursor {:?} is outside the grid", self.cursor));
        }
        if self.cursor.pending_wrap
            && self.cursor.col != self.cols - 1
            && self.cursor.col != self.right
        {
            return Err(format!(
                "pending wrap away from the right margin and the last column: {:?}",
                self.cursor
            ));
        }
        if (self.top >= self.bottom && self.rows > 1) || self.bottom >= self.rows {
            return Err(format!("bad scroll region {}..={}", self.top, self.bottom));
        }
        if self.tab_stops.len() != self.cols {
            return Err(format!(
                "{} tab stops for {} columns",
                self.tab_stops.len(),
                self.cols
            ));
        }
        if self.scrollback.len() > self.scrollback_limit {
            return Err(format!(
                "{} scrollback lines over the limit",
                self.scrollback.len()
            ));
        }
        let rows = self
            .grid
            .iter()
            .chain(&self.inactive)
            .chain(&self.scrollback);
        for (index, row) in rows.enumerate() {
            if row.cells.len() != self.cols {
                return Err(format!("row {index} has {} cells", row.cells.len()));
            }
            for (col, cell) in row.cells.iter().enumerate() {
                let ok = match cell.kind {
                    CellKind::Normal => true,
                    CellKind::Wide => row
                        .cells
                        .get(col + 1)
                        .is_some_and(|next| next.kind == CellKind::WideSpacer),
                    CellKind::WideSpacer => col > 0 && row.cells[col - 1].kind == CellKind::Wide,
                };
                if !ok {
                    return Err(format!("row {index} col {col}: unpaired {:?}", cell.kind));
                }
                if cell.extra().len() > MAX_CLUSTER_EXTRA_BYTES {
                    return Err(format!("row {index} col {col}: cluster too long"));
                }
                if !cell.is_normalized() {
                    return Err(format!("row {index} col {col}: an empty out-of-line part"));
                }
                if cell.kind == CellKind::WideSpacer && cell.link() != row.cells[col - 1].link() {
                    return Err(format!(
                        "row {index} col {col}: the halves of a wide character are in different links"
                    ));
                }
                if let Some(link) = cell.link() {
                    if cell.is_unwritten() {
                        return Err(format!(
                            "row {index} col {col}: an erased cell is in a link"
                        ));
                    }
                    let plain = |text: &str| text.bytes().all(|byte| (0x20..0x7F).contains(&byte));
                    let uri_ok = !link.uri().is_empty()
                        && link.uri().len() <= MAX_LINK_URI_BYTES
                        && plain(link.uri());
                    let id_ok = link.id().is_none_or(|id| {
                        !id.is_empty() && id.len() <= MAX_LINK_ID_BYTES && plain(id)
                    });
                    if !uri_ok || !id_ok {
                        return Err(format!(
                            "row {index} col {col}: a link this terminal should not keep"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    // --- Helpers -----------------------------------------------------------

    fn blank_cell(&self) -> Cell {
        Cell::blank(self.pen.bg)
    }

    fn blank_row(&self) -> Row {
        Row::blank(self.cols, self.pen.bg)
    }

    /// Whether the left and right margins are the edges of the screen.
    fn full_width(&self) -> bool {
        self.left == 0 && self.right == self.cols - 1
    }

    /// Whether the cursor is between the left and right margins.
    fn in_margins(&self) -> bool {
        (self.left..=self.right).contains(&self.cursor.col)
    }

    /// Scroll rows `top..=bottom` up by `count`, filling with blank lines at
    /// the bottom. Lines leaving the top of the primary screen are kept in
    /// the scrollback when `keep` is set. With left and right margins set,
    /// only the columns between them move, and nothing is kept: a column of
    /// a line is not a line of history.
    fn scroll_up(&mut self, top: usize, bottom: usize, count: usize, keep: bool) {
        let count = count.min(bottom + 1 - top);
        if !self.full_width() {
            self.scroll_columns(top, bottom, count, true);
            return;
        }
        for _ in 0..count {
            let line = self.grid.remove(top);
            if keep && top == 0 && !self.alternate_active && self.scrollback_limit > 0 {
                if self.scrollback.len() == self.scrollback_limit {
                    self.scrollback.pop_front();
                }
                self.scrollback.push_back(line);
            }
            let blank = self.blank_row();
            self.grid.insert(bottom, blank);
        }
    }

    /// Scroll rows `top..=bottom` down by `count`, filling with blank lines
    /// at the top. With left and right margins set, only the columns between
    /// them move.
    fn scroll_down(&mut self, top: usize, bottom: usize, count: usize) {
        let count = count.min(bottom + 1 - top);
        if !self.full_width() {
            self.scroll_columns(top, bottom, count, false);
            return;
        }
        for _ in 0..count {
            self.grid.remove(bottom);
            let blank = self.blank_row();
            self.grid.insert(top, blank);
        }
    }

    /// Scroll the rectangle of rows `top..=bottom` between the left and
    /// right margins by `count` rows, up or down, filling with blanks.
    fn scroll_columns(&mut self, top: usize, bottom: usize, count: usize, up: bool) {
        let (left, right) = (self.left, self.right);
        let blank = self.blank_cell();
        for row in &mut self.grid[top..=bottom] {
            // A wide character lying across a margin is cut by the scroll,
            // so it goes entirely. A line that is partly moved is no longer
            // the continuation of the one above it.
            row.split_wide(left);
            row.split_wide(right + 1);
            row.clear_wrap();
        }
        let height = bottom + 1 - top;
        for step in 0..height {
            // Work away from the direction of travel so that every row is
            // read before it is written.
            let to = if up { top + step } else { bottom - step };
            let from = if up {
                to.checked_add(count).filter(|&from| from <= bottom)
            } else {
                to.checked_sub(count).filter(|&from| from >= top)
            };
            match from {
                Some(from) => {
                    let (source, target) = if from < to {
                        let (head, tail) = self.grid.split_at_mut(to);
                        (&mut head[from], &mut tail[0])
                    } else {
                        let (head, tail) = self.grid.split_at_mut(from);
                        (&mut tail[0], &mut head[to])
                    };
                    for col in left..=right {
                        target.cells[col] =
                            std::mem::replace(&mut source.cells[col], blank.clone());
                    }
                }
                None => {
                    for cell in &mut self.grid[to].cells[left..=right] {
                        *cell = blank.clone();
                    }
                }
            }
        }
    }

    /// Move down one line, scrolling the region when at its bottom.
    fn index(&mut self) {
        if self.cursor.row == self.bottom {
            // Outside the left and right margins the cursor neither scrolls
            // the region nor leaves it (esctest2
            // LF_MovesDoesNotScrollOutsideLeftRight).
            if self.in_margins() {
                self.scroll_up(self.top, self.bottom, 1, true);
            }
        } else if self.cursor.row + 1 < self.rows {
            self.cursor.row += 1;
        }
        self.cursor.pending_wrap = false;
    }

    /// Move up one line, scrolling the region when at its top.
    fn reverse_index(&mut self) {
        if self.cursor.row == self.top {
            if self.in_margins() {
                self.scroll_down(self.top, self.bottom, 1);
            }
        } else if self.cursor.row > 0 {
            self.cursor.row -= 1;
        }
        self.cursor.pending_wrap = false;
    }

    /// CR: to the left margin from between the left and right margins,
    /// and to the left edge of the screen from outside them on either
    /// side, whatever the row. In origin mode always to the margin. This
    /// is xterm's `CarriageReturn` with its default `marginOptions`, 7
    /// (esctest2 CR_MovesToLeftOfScreenWhenLeftOfLeftMargin,
    /// CR_MovesToLeftMarginWhenLeftOfLeftMarginInOriginMode, SM_LNM_LR).
    fn carriage_return(&mut self) {
        self.cursor.col = if self.in_margins() || self.modes.origin {
            self.left
        } else {
            0
        };
        self.cursor.pending_wrap = false;
    }

    /// Where autowrap continues: the left margin, wherever the cursor was.
    /// It is not a carriage return (xterm's `WrapLine`).
    fn continue_at_left_margin(&mut self) {
        self.cursor.col = self.left;
        self.cursor.pending_wrap = false;
    }

    /// Absolute cursor addressing, honouring origin mode. `row` and `col`
    /// count from 0.
    fn move_to(&mut self, row: usize, col: usize) {
        let (first, last) = if self.modes.origin {
            (self.top, self.bottom)
        } else {
            (0, self.rows - 1)
        };
        self.cursor.row = first.saturating_add(row).min(last);
        self.cursor.pending_wrap = false;
        self.move_to_column(col);
    }

    /// Absolute column addressing, honouring origin mode: with it on, the
    /// column counts from the left margin and stops at the right one
    /// (esctest2 CUP_RespectsOriginMode, CHA_RespectsOriginMode).
    fn move_to_column(&mut self, col: usize) {
        let (first, last) = if self.modes.origin {
            (self.left, self.right)
        } else {
            (0, self.cols - 1)
        };
        self.cursor.col = first.saturating_add(col).min(last);
        self.cursor.pending_wrap = false;
    }

    /// The last column the cursor reaches by moving or printing rightwards
    /// from where it is: the right margin, or the edge of the screen when
    /// it is already past the margin.
    fn right_limit(&self) -> usize {
        if self.cursor.col <= self.right {
            self.right
        } else {
            self.cols - 1
        }
    }

    fn move_up(&mut self, count: usize) {
        let limit = if self.cursor.row >= self.top {
            self.top
        } else {
            0
        };
        self.cursor.row = self.cursor.row.saturating_sub(count).max(limit);
        self.cursor.pending_wrap = false;
    }

    fn move_down(&mut self, count: usize) {
        let limit = if self.cursor.row <= self.bottom {
            self.bottom
        } else {
            self.rows - 1
        };
        self.cursor.row = self.cursor.row.saturating_add(count).min(limit);
        self.cursor.pending_wrap = false;
    }

    fn move_right(&mut self, count: usize) {
        let limit = self.right_limit();
        self.cursor.col = self.cursor.col.saturating_add(count).min(limit);
        self.cursor.pending_wrap = false;
    }

    /// Leftwards the cursor stops at the left margin, or at the edge of the
    /// screen when it starts left of the margin. Backspace does the same.
    /// With reverse wrap it goes on from there to the line above.
    fn move_left(&mut self, count: usize) {
        let limit = if self.cursor.col >= self.left {
            self.left
        } else {
            0
        };
        let any_line = self.modes.reverse_wrap_extended && self.modes.autowrap;
        let wrapped_line = self.modes.reverse_wrap && self.modes.autowrap;
        if !(any_line || wrapped_line) {
            self.cursor.col = self.cursor.col.saturating_sub(count).max(limit);
            self.cursor.pending_wrap = false;
            return;
        }
        // After xterm's CursorBack. A wrap waiting at the end of the line
        // means the cursor is logically one past the last column, so the
        // first step back lands on the column it is shown in.
        let mut steps = count;
        if self.cursor.pending_wrap {
            steps = steps.saturating_sub(1);
            self.cursor.pending_wrap = false;
        }
        let (mut row, mut col) = (self.cursor.row, self.cursor.col);
        while steps > 0 {
            if col > limit {
                let along = steps.min(col - limit);
                col -= along;
                steps -= along;
                continue;
            }
            // At the left: the next step is the end of the line above, if
            // this mode goes there. The extended mode treats the scrolling
            // region as a ring. xterm computes a line above the screen
            // when the cursor is on the first line and outside the region;
            // here that is simply nowhere to go.
            let above = if any_line {
                if row == self.top {
                    Some(self.bottom)
                } else {
                    row.checked_sub(1)
                }
            } else {
                row.checked_sub(1)
                    .filter(|&above| self.grid[above].continues())
            };
            let Some(above) = above else { break };
            row = above;
            col = self.right;
            steps -= 1;
        }
        self.cursor.row = row;
        self.cursor.col = col;
    }

    /// Tabs stop at the right margin (esctest2 CHT_IgnoresScrollingRegion,
    /// whose name notwithstanding checks exactly that).
    fn tab_forward(&mut self, count: usize) {
        // The curses fix (`?41`): take the pending wrap before tabbing. A
        // wrap is only ever pending with autowrap on.
        if self.modes.tab_wraps_first && self.cursor.pending_wrap {
            self.continue_at_left_margin();
            self.index();
        }
        let limit = self.right_limit();
        for _ in 0..count {
            let next = (self.cursor.col + 1..=limit).find(|&col| self.tab_stops[col]);
            self.cursor.col = next.unwrap_or(limit);
        }
    }

    fn tab_backward(&mut self, count: usize) {
        for _ in 0..count {
            let previous = (0..self.cursor.col).rev().find(|&col| self.tab_stops[col]);
            self.cursor.col = previous.unwrap_or(0);
        }
        self.cursor.pending_wrap = false;
    }

    /// Erase columns `from..to` of `row` to blanks in the current background.
    /// Whether an erase leaves protected characters: a selective one
    /// (DECSED, DECSEL) whenever anything has been marked, an ordinary one
    /// (ED, EL, ECH) only while the ISO marks are in use.
    fn keeps_protected(&self, selective: bool) -> bool {
        match self.protection {
            Protection::Off => false,
            Protection::Dec => selective,
            Protection::Iso => true,
        }
    }

    /// Erase the cells of `row` from `from` up to `to`, all of them or all
    /// but the protected ones.
    fn erase(&mut self, row: usize, from: usize, to: usize, keep_protected: bool) {
        let blank = self.blank_cell();
        let to = to.min(self.cols);
        let line = &mut self.grid[row];
        let cells = &mut line.cells[from.min(to)..to];
        if keep_protected {
            for cell in cells.iter_mut().filter(|cell| !cell.style.protected) {
                *cell = blank.clone();
            }
        } else {
            for cell in cells {
                *cell = blank.clone();
            }
        }
        // With the right part erased the line no longer runs on, protected
        // characters or not, as in xterm.
        if to == self.cols {
            line.clear_wrap();
        }
        line.fix_wide();
    }

    fn erase_rows(&mut self, from: usize, to: usize, keep_protected: bool) {
        for row in from..to.min(self.rows) {
            let protected = |cell: &Cell| cell.style.protected;
            if keep_protected && self.grid[row].cells.iter().any(protected) {
                self.erase(row, 0, self.cols, true);
            } else {
                self.grid[row] = self.blank_row();
            }
        }
    }

    /// ED, and DECSED when `selective`.
    fn erase_in_display(&mut self, mode: u16, selective: bool) {
        let Cursor { row, col, .. } = self.cursor;
        let keep = self.keeps_protected(selective);
        match mode {
            0 => {
                self.erase(row, col, self.cols, keep);
                self.erase_rows(row + 1, self.rows, keep);
            }
            1 => {
                self.erase_rows(0, row, keep);
                self.erase(row, 0, col + 1, keep);
            }
            2 => self.erase_rows(0, self.rows, keep),
            // The scrollback holds nothing protected: xterm drops it
            // whichever of the two sequences asks.
            3 => self.scrollback.clear(),
            _ => return,
        }
        self.cursor.pending_wrap = false;
    }

    /// EL, and DECSEL when `selective`.
    fn erase_in_line(&mut self, mode: u16, selective: bool) {
        let Cursor { row, col, .. } = self.cursor;
        let keep = self.keeps_protected(selective);
        match mode {
            0 => self.erase(row, col, self.cols, keep),
            1 => self.erase(row, 0, col + 1, keep),
            2 => self.erase(row, 0, self.cols, keep),
            _ => return,
        }
        self.cursor.pending_wrap = false;
    }

    /// DECSCA, `CSI Ps " q`: 1 starts marking what is written as
    /// protected, 0 and 2 stop. Any use of it makes the DEC kind of
    /// protection the one in force.
    fn select_character_protection(&mut self, params: &Params) {
        self.protection = Protection::Dec;
        match params.get_or(0, 0) {
            0 | 2 => self.pen.protected = false,
            1 => self.pen.protected = true,
            _ => {}
        }
    }

    /// ICH: open `count` blank cells at the cursor, pushing the rest of the
    /// line towards the right margin and off it. Outside the margins it
    /// does nothing (esctest2 ICH_IsNoOpWhenCursorBeginsOutsideScrollRegion).
    fn insert_blanks(&mut self, count: usize) {
        self.cursor.pending_wrap = false;
        if !self.in_margins() {
            return;
        }
        let Cursor { row, col, .. } = self.cursor;
        self.insert_cells(row, col, count);
    }

    /// Open `count` blank cells at `col` of `row`, which must be between
    /// the left and right margins: what ICH does on the cursor's line and
    /// DECIC on every line of the region.
    fn insert_cells(&mut self, row: usize, col: usize, count: usize) {
        let end = self.right + 1;
        let count = count.min(end - col);
        let blank = self.blank_cell();
        let line = &mut self.grid[row];
        line.split_wide(end);
        line.cells[col..end].rotate_right(count);
        for cell in &mut line.cells[col..col + count] {
            *cell = blank.clone();
        }
        line.clear_wrap();
        line.fix_wide();
    }

    /// XTSAVE, `CSI ? Pm s`: remember the value of each DEC private mode
    /// named, for XTRESTORE. Saving again replaces what was remembered.
    fn save_modes(&mut self, params: &Params) {
        for &mode in params.flat() {
            if let Some(on) = self.dec_mode(mode) {
                self.saved_modes.retain(|&(saved, _)| saved != mode);
                self.saved_modes.push((mode, on));
            }
        }
    }

    /// XTRESTORE, `CSI ? Pm r`: put each DEC private mode named back to the
    /// value XTSAVE remembered, with everything setting it does. A mode
    /// that was never saved is left alone; xterm sets it to "reset", the
    /// value its table of saved modes starts with, which would turn
    /// autowrap off and hide the cursor.
    fn restore_modes(&mut self, params: &Params) {
        for &mode in params.flat() {
            let saved = self.saved_modes.iter().find(|&&(saved, _)| saved == mode);
            if let Some(&(_, on)) = saved {
                self.set_dec_mode(mode, on);
            }
        }
    }

    /// DECIC and DECDC: insert or delete `count` columns at `col` on every
    /// line of the scrolling region, between the left and right margins.
    /// Nothing happens unless the cursor is inside the region both ways
    /// (xterm's `xtermColScroll`). The cursor is not touched, nor a wrap
    /// that is pending.
    fn shift_columns(&mut self, col: usize, count: usize, delete: bool) {
        if !self.in_scroll_region() {
            return;
        }
        for row in self.top..=self.bottom {
            if delete {
                self.delete_cells(row, col, count);
            } else {
                self.insert_cells(row, col, count);
            }
        }
    }

    /// DECBI, `ESC 6`: the cursor goes back one column; at the left
    /// margin a column is inserted there instead.
    fn back_index(&mut self) {
        if self.level < 4 {
            return;
        }
        if self.cursor.col == self.left {
            self.shift_columns(self.left, 1, false);
        } else {
            self.move_left(1);
        }
    }

    /// DECFI, `ESC 9`: the cursor goes forward one column; at the right
    /// margin the column at the left margin is deleted instead.
    fn forward_index(&mut self) {
        if self.level < 4 {
            return;
        }
        if self.cursor.col == self.right {
            self.shift_columns(self.left, 1, true);
        } else {
            self.move_right(1);
        }
    }

    /// DCH: delete `count` cells at the cursor, pulling the rest of the line
    /// in from the right margin. Outside the left and right margins it does
    /// nothing; the top and bottom margins do not matter (esctest2
    /// DCH_DoesNothingOutsideLeftRightMargin, DCH_WorksOutsideTopBottomMargin).
    fn delete_chars(&mut self, count: usize) {
        self.cursor.pending_wrap = false;
        if !self.in_margins() {
            return;
        }
        let Cursor { row, col, .. } = self.cursor;
        self.delete_cells(row, col, count);
    }

    /// Delete `count` cells at `col` of `row`, which must be between the
    /// left and right margins: what DCH does on the cursor's line and
    /// DECDC on every line of the region.
    fn delete_cells(&mut self, row: usize, col: usize, count: usize) {
        let end = self.right + 1;
        let count = count.min(end - col);
        let blank = self.blank_cell();
        let line = &mut self.grid[row];
        // A wide character cut by either end of the deleted range goes
        // entirely. Without this, the left half of one and the right half of
        // another could be shifted together and look like one character.
        line.split_wide(col);
        line.split_wide(col + count);
        // So does one lying across the right margin: its left half moves.
        line.split_wide(end);
        line.cells[col..end].rotate_left(count);
        for cell in &mut line.cells[end - count..end] {
            *cell = blank.clone();
        }
        line.clear_wrap();
        line.fix_wide();
    }

    /// Whether the cursor is inside the scroll region, both ways. IL and DL
    /// work only there (esctest2 DL_OutsideLeftRightScrollRegion).
    fn in_scroll_region(&self) -> bool {
        (self.top..=self.bottom).contains(&self.cursor.row) && self.in_margins()
    }

    /// DECSLRM, `CSI Pl ; Pr s`: set the left and right margins. Parameters
    /// count from 1 and 0 means "default": the first and the last column.
    /// A right margin past the edge is the last column. Margins need at
    /// least two columns. Setting them moves the cursor home.
    fn set_margins(&mut self, left: usize, right: usize) {
        let left = left.max(1);
        let right = if right == 0 || right > self.cols {
            self.cols
        } else {
            right
        };
        if left < right {
            self.left = left - 1;
            self.right = right - 1;
            self.move_to(0, 0);
        }
    }

    fn set_scroll_region(&mut self, top: usize, bottom: usize) {
        // Parameters count from 1; 0 means "default". A bottom margin below
        // the screen means the last row, as in xterm (esctest2,
        // DECSTBM_MaxSizeOfRegionIsPageSize).
        let top = top.max(1);
        let bottom = if bottom == 0 || bottom > self.rows {
            self.rows
        } else {
            bottom
        };
        if top < bottom {
            self.top = top - 1;
            self.bottom = bottom - 1;
            self.move_to(0, 0);
        }
    }

    fn save_cursor(&mut self) {
        self.saved[usize::from(self.alternate_active)] = Some(SavedCursor {
            cursor: self.cursor,
            pen: self.pen,
            link: self.link.clone(),
            origin: self.modes.origin,
            charsets: self.charsets,
            active_charset: self.active_charset,
        });
    }

    fn restore_cursor(&mut self) {
        match self.saved[usize::from(self.alternate_active)].clone() {
            Some(saved) => {
                self.cursor = saved.cursor;
                // The margins may have moved since the cursor was saved.
                // In origin mode xterm addresses the saved position as CUP
                // would, which stops at the right and bottom margins
                // (`CursorRestoreFlags`).
                if saved.origin {
                    self.cursor.col = self.cursor.col.min(self.right);
                    self.cursor.row = self.cursor.row.min(self.bottom);
                }
                // A wrap is only pending at the end of a line.
                if self.cursor.col != self.right && self.cursor.col != self.cols - 1 {
                    self.cursor.pending_wrap = false;
                }
                self.pen = saved.pen;
                self.link = saved.link;
                self.modes.origin = saved.origin;
                self.charsets = saved.charsets;
                self.active_charset = saved.active_charset;
            }
            // With nothing saved, DECRC resets to the power-on state.
            None => {
                self.cursor = Cursor::default();
                self.pen = Style::default();
                self.link = None;
                self.modes.origin = false;
                self.charsets = [Charset::Ascii; 2];
                self.active_charset = 0;
            }
        }
    }

    fn set_alternate(&mut self, alternate: bool) {
        if self.alternate_active != alternate {
            std::mem::swap(&mut self.grid, &mut self.inactive);
            self.alternate_active = alternate;
            self.cursor.pending_wrap = false;
        }
    }

    fn reset(&mut self) {
        // xterm goes back to 80 columns on a full reset when DECCOLM had
        // made it 132 and switching is still allowed.
        let narrow = self.modes.column_132 && self.modes.allow_column_mode;
        let mut fresh = Self::new(self.cols, self.rows);
        // Whether DECCOLM may switch widths is kept in xterm across every
        // reset, like a setting.
        fresh.modes.allow_column_mode = self.modes.allow_column_mode;
        fresh.ambiguous_wide = self.ambiguous_wide;
        fresh.scrollback_limit = self.scrollback_limit;
        fresh.bell_count = self.bell_count;
        // A reset puts the numbered colours back and leaves the text,
        // background and cursor colours a program set, as xterm does
        // (`ResetAnsiColorRequest` in `ReallyReset`, for both resets).
        fresh.palette = std::mem::take(&mut self.palette);
        fresh.palette.reset_colors();
        // What the application allows is its setting, not the program's,
        // and clipboard work already handed over is still the application's
        // to collect.
        fresh.clipboards = std::mem::take(&mut self.clipboards);
        fresh.checksums = self.checksums.after_reset();
        fresh.window = std::mem::take(&mut self.window).after_reset();
        // Replies already owed to the program are still owed after a reset.
        fresh.replies = std::mem::take(&mut self.replies);
        *self = fresh;
        if narrow {
            self.request_columns(80);
        }
    }

    /// DECSTR, the soft reset: the modes and settings a program is most
    /// likely to have left in a bad way go back to their power-on values.
    /// The screen's contents, the cursor's position and the choice of
    /// screen stay. The list is xterm's (`ReallyReset` with `full` false).
    fn soft_reset(&mut self) {
        let fresh = Modes::default();
        self.modes.cursor_visible = fresh.cursor_visible;
        self.modes.cursor_blink = fresh.cursor_blink;
        self.cursor_style = 0;
        self.modes.origin = fresh.origin;
        self.modes.autowrap = fresh.autowrap;
        self.modes.insert = fresh.insert;
        self.modes.application_cursor_keys = fresh.application_cursor_keys;
        self.modes.application_keypad = fresh.application_keypad;
        self.modes.keyboard_locked = fresh.keyboard_locked;
        // A reset is how a terminal left in a program's keyboard mode is
        // made usable again.
        self.reset_keyboard_flags();
        self.modes.reverse_wrap = fresh.reverse_wrap;
        self.modes.reverse_wrap_extended = fresh.reverse_wrap_extended;
        self.modes.left_right_margins = fresh.left_right_margins;
        self.top = 0;
        self.bottom = self.rows - 1;
        self.left = 0;
        self.right = self.cols - 1;
        // A wrap pending at a right margin that no longer exists has
        // nothing to wrap at; one at the last column stands.
        if self.cursor.col != self.right {
            self.cursor.pending_wrap = false;
        }
        // The pen stops protecting with the rest of its style, and what
        // was protected is no longer kept.
        self.protection = Protection::Off;
        self.pen = Style::default();
        self.palette.reset_colors();
        self.charsets = [Charset::Ascii; 2];
        self.active_charset = 0;
        self.checksums = self.checksums.after_reset();
        // xterm saves the cursor as it now stands and then moves the saved
        // copy home, so a later DECRC lands there with everything reset.
        self.saved[usize::from(self.alternate_active)] = Some(SavedCursor {
            cursor: Cursor::default(),
            pen: self.pen,
            link: None,
            origin: self.modes.origin,
            charsets: self.charsets,
            active_charset: self.active_charset,
        });
    }

    /// DECSCL, `CSI Ps ; Ps " p`: behave as a terminal of level `Ps - 60`.
    /// Changing the level is a soft reset, as in xterm, which follows the
    /// VT220 manual and DEC STD 070 over the later manuals' "hard reset".
    /// The second parameter chooses 7-bit or 8-bit controls in replies;
    /// replies here are always 7-bit, because a C1 control byte is not
    /// valid UTF-8.
    fn set_conformance_level(&mut self, params: &Params) {
        let level = params.get_or(0, 0);
        if (61..=60 + u16::from(MAX_LEVEL)).contains(&level) {
            self.soft_reset();
            self.level = u8::try_from(level - 60).unwrap_or(MAX_LEVEL);
        }
    }

    /// DECSNLS, `CSI Ps * |`: ask for a screen of `Ps` lines, 1 to 255 as
    /// in xterm. Like every resize it is the application's to carry out.
    fn set_lines_per_screen(&mut self, params: &Params) {
        let lines = params.get_or(0, 0);
        if self.level >= 4 && (1..=255).contains(&lines) {
            self.request_rows(lines);
        }
    }

    /// DECALN: fill the screen with `E` to check alignment.
    fn alignment_test(&mut self) {
        let cell = Cell::new('E', Style::default(), CellKind::Normal);
        for row in &mut self.grid {
            row.cells.fill(cell.clone());
            row.clear_wrap();
        }
        self.top = 0;
        self.bottom = self.rows - 1;
        self.left = 0;
        self.right = self.cols - 1;
        self.cursor = Cursor::default();
    }

    fn set_dec_mode(&mut self, mode: u16, on: bool) {
        match mode {
            1 => self.modes.application_cursor_keys = on,
            3 => self.set_column_mode(on),
            4 => self.modes.smooth_scroll = on,
            5 => self.modes.reverse_video = on,
            6 => {
                self.modes.origin = on;
                self.move_to(0, 0);
            }
            7 => {
                self.modes.autowrap = on;
                if !on {
                    self.cursor.pending_wrap = false;
                }
            }
            9 => self.modes.mouse_x10 = on,
            12 => self.modes.cursor_blink = on,
            // Left and right margins arrived with the VT420. Below that
            // level the mode is never on, since changing level resets it.
            69 if self.level < 4 => {}
            69 => {
                self.modes.left_right_margins = on;
                if !on {
                    // Turning the mode off removes the margins. A wrap that
                    // was pending at the old right margin has nothing to
                    // wrap at any more.
                    self.left = 0;
                    self.right = self.cols - 1;
                    if self.cursor.col != self.right {
                        self.cursor.pending_wrap = false;
                    }
                }
            }
            25 => self.modes.cursor_visible = on,
            40 => self.modes.allow_column_mode = on,
            41 => self.modes.tab_wraps_first = on,
            45 => self.modes.reverse_wrap = on,
            1045 => self.modes.reverse_wrap_extended = on,
            // DECNKM is the application keypad by its mode number.
            66 => self.modes.application_keypad = on,
            67 => self.modes.backarrow_sends_backspace = on,
            // "No clearing on column change" arrived with the VT510.
            95 if self.level >= 5 => self.modes.keep_on_column_change = on,
            47 => self.set_alternate(on),
            1047 => {
                if !on && self.alternate_active {
                    self.erase_rows(0, self.rows, false);
                }
                self.set_alternate(on);
            }
            1048 => {
                if on {
                    self.save_cursor();
                } else {
                    self.restore_cursor();
                }
            }
            1049 => {
                if on {
                    self.save_cursor();
                    self.set_alternate(true);
                    self.erase_rows(0, self.rows, false);
                } else {
                    self.set_alternate(false);
                    self.restore_cursor();
                }
            }
            1000 => self.modes.mouse_normal = on,
            1002 => self.modes.mouse_button_event = on,
            1003 => self.modes.mouse_any_event = on,
            1004 => self.modes.focus_events = on,
            1006 => self.modes.mouse_sgr = on,
            1007 => self.modes.alternate_scroll = on,
            2004 => self.modes.bracketed_paste = on,
            2026 => self.modes.synchronized_output = on,
            _ => {}
        }
    }

    /// DECCOLM, `?3`: 132 columns or 80. Nothing happens unless `?40` allows
    /// it, which it does not at power-on, as in xterm. The screen is
    /// cleared (unless DECNCSM says to keep it), the margins go and the
    /// cursor goes home; the change of width itself is the application's
    /// to make, so it is requested, and only when window operations are
    /// allowed. (xterm: `srm_DECCOLM` and `set_column_mode`.)
    fn set_column_mode(&mut self, wide: bool) {
        if !self.modes.allow_column_mode {
            return;
        }
        if !self.modes.keep_on_column_change {
            self.erase_rows(0, self.rows, false);
        }
        let cols = if wide { 132 } else { 80 };
        if wide != self.modes.column_132 || self.cols != usize::from(cols) {
            self.request_columns(cols);
        }
        self.modes.column_132 = wide;
        self.top = 0;
        self.bottom = self.rows - 1;
        self.left = 0;
        self.right = self.cols - 1;
        self.cursor = Cursor::default();
    }

    fn set_ansi_mode(&mut self, mode: u16, on: bool) {
        match mode {
            2 => self.modes.keyboard_locked = on,
            4 => self.modes.insert = on,
            12 => self.modes.send_receive = on,
            20 => self.modes.linefeed_newline = on,
            _ => {}
        }
    }

    // --- Printing ----------------------------------------------------------

    fn map_charset(&self, c: char) -> char {
        if self.charsets[self.active_charset] != Charset::DecGraphics {
            return c;
        }
        match c {
            '_' => ' ',
            '`' => '◆',
            'a' => '▒',
            'b' => '␉',
            'c' => '␌',
            'd' => '␍',
            'e' => '␊',
            'f' => '°',
            'g' => '±',
            'h' => '␤',
            'i' => '␋',
            'j' => '┘',
            'k' => '┐',
            'l' => '┌',
            'm' => '└',
            'n' => '┼',
            'o' => '⎺',
            'p' => '⎻',
            'q' => '─',
            'r' => '⎼',
            's' => '⎽',
            't' => '├',
            'u' => '┤',
            'v' => '┴',
            'w' => '┬',
            'x' => '│',
            'y' => '≤',
            'z' => '≥',
            '{' => 'π',
            '|' => '≠',
            '}' => '£',
            '~' => '·',
            other => other,
        }
    }

    /// The cell a combining character attaches to: the one just printed,
    /// or, after anything else has happened, the one before the cursor.
    fn previous_cell(&self) -> Option<(usize, usize)> {
        if let Some((row, col)) = self.last_put {
            // Not always the cell left of the cursor: with autowrap off the
            // cursor stays on the last column after printing there.
            debug_assert!(row < self.rows && col < self.cols, "stale cluster cell");
            if row < self.rows && col < self.cols {
                return Some((row, col));
            }
        }
        let row = self.cursor.row;
        let mut col = if self.cursor.pending_wrap {
            self.cursor.col
        } else {
            self.cursor.col.checked_sub(1)?
        };
        if self.grid[row].cells[col].kind == CellKind::WideSpacer {
            col = col.checked_sub(1)?;
        }
        Some((row, col))
    }

    /// Make the one-cell character at `(row, col)` two cells wide, if the
    /// cursor sits directly after it and there is a column to grow into.
    fn widen(&mut self, row: usize, col: usize) {
        let cursor = self.cursor;
        if cursor.pending_wrap || cursor.row != row || cursor.col != col + 1 {
            return;
        }
        let style = self.grid[row].cells[col].style;
        let link = self.grid[row].cells[col].link_handle();
        let line = &mut self.grid[row];
        line.cells[col].kind = CellKind::Wide;
        line.cells[col + 1] = Cell::new(' ', style, CellKind::WideSpacer);
        if let Some(link) = link {
            line.cells[col + 1].set_link(link);
        }
        line.fix_wide();
        self.advance(2, col);
    }

    /// Make the two-cell character at `(row, col)` one cell wide, if the
    /// cursor sits directly after it.
    fn narrow(&mut self, row: usize, col: usize) {
        let cursor = self.cursor;
        let directly_after = cursor.row == row
            && ((!cursor.pending_wrap && cursor.col == col + 2)
                || (cursor.pending_wrap && cursor.col == col + 1));
        if !directly_after {
            return;
        }
        let style = self.grid[row].cells[col].style;
        let line = &mut self.grid[row];
        line.cells[col].kind = CellKind::Normal;
        line.cells[col + 1] = Cell::unwritten(style);
        self.cursor.col = col + 1;
        self.cursor.pending_wrap = false;
    }

    /// Place the cursor after a character of `width` cells written at `col`.
    fn advance(&mut self, width: usize, col: usize) {
        // The line ends at the right margin for a character written at or
        // before it, and at the edge of the screen for one written past it.
        let limit = if col <= self.right {
            self.right
        } else {
            self.cols - 1
        };
        if col + width > limit {
            self.cursor.col = limit;
            self.cursor.pending_wrap = self.modes.autowrap;
        } else {
            self.cursor.col = col + width;
        }
    }

    /// Continue on the next line: what autowrap does when a character
    /// arrives with the cursor at the end of the line. `pad` says the last
    /// cell was left empty because a wide character did not fit in it.
    fn wrap_line(&mut self, pad: bool) {
        // Only a line that ran to the edge of the screen is recorded as
        // wrapped. One that turned at a margin is laid out in a column,
        // which reflow and copying must not join up; it gets a mark of its
        // own, for reverse wrap.
        let full_width = self.full_width();
        let line = &mut self.grid[self.cursor.row];
        if full_width {
            line.wrapped = true;
            line.pad = pad;
        } else {
            line.turned = true;
        }
        self.index();
        self.continue_at_left_margin();
    }

    /// A zero-width character: it joins the character before the cursor.
    fn attach(&mut self, c: char) {
        let Some((row, col)) = self.previous_cell() else {
            return;
        };
        let cell = &mut self.grid[row].cells[col];
        if cell.is_blank() || !cell.push_extra(c) {
            return;
        }
        let (base, kind, first) = (cell.base(), cell.kind, cell.extra().chars().count() == 1);
        // A variation selector directly after a character that has
        // registered variation sequences changes its width.
        if first && is_variation_base(base) {
            if c == VS16 && kind == CellKind::Normal {
                self.widen(row, col);
            } else if c == VS15 && kind == CellKind::Wide {
                self.narrow(row, col);
            }
        }
    }

    /// Try to add a visible character to the previous cell's grapheme
    /// cluster: the second half of a flag, an emoji after a joiner, a skin
    /// tone, a spacing vowel sign. Returns whether it joined.
    fn join(&mut self, c: char) -> bool {
        let Some((row, col)) = self.previous_cell() else {
            return false;
        };
        let cell = &self.grid[row].cells[col];
        if cell.is_blank() {
            return false;
        }
        let mut text = cell.text();
        text.push(c);
        if text.graphemes(true).count() != 1 {
            return false;
        }
        let (base, kind) = (cell.base(), cell.kind);
        if !self.grid[row].cells[col].push_extra(c) {
            // The cluster is full. The character still belongs to it, so it
            // is dropped rather than printed on its own.
            return true;
        }
        let regional = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
        if regional(base) && regional(c) && kind == CellKind::Normal {
            self.widen(row, col);
        }
        true
    }

    /// Write a character of `width` cells (1 or 2) at the cursor.
    fn put(&mut self, c: char, width: usize) {
        // Until the character is actually written there is no cluster for
        // the next one to join: it may be dropped below.
        self.last_put = None;
        if self.cursor.pending_wrap {
            self.wrap_line(false);
        }
        if width == 2 {
            if self.cols < 2 {
                return;
            }
            if self.cursor.col == self.right_limit() {
                // A wide character does not fit in the last column.
                if !self.modes.autowrap {
                    return;
                }
                let Cursor { row, col, .. } = self.cursor;
                self.erase(row, col, col + 1, false);
                self.wrap_line(true);
            }
        }

        let Cursor { row, col, .. } = self.cursor;
        if self.modes.insert {
            self.insert_blanks(width);
        }
        self.last_put = Some((row, col));
        let pen = self.pen;
        let line = &mut self.grid[row];
        if width == 2 {
            line.cells[col] = Cell::new(c, pen, CellKind::Wide);
            line.cells[col + 1] = Cell::new(' ', pen, CellKind::WideSpacer);
        } else {
            line.cells[col] = Cell::new(c, pen, CellKind::Normal);
        }
        if let Some(link) = &self.link {
            for cell in &mut line.cells[col..col + width] {
                cell.set_link(Arc::clone(link));
            }
        }
        // Overwriting half of a wide character blanks the other half.
        let start = col.saturating_sub(1);
        let end = (col + width + 1).min(self.cols);
        let needs_fix = line.cells[start..end]
            .iter()
            .any(|cell| cell.kind != CellKind::Normal);
        if needs_fix {
            line.fix_wide();
        }
        self.advance(width, col);
    }

    fn print_char(&mut self, c: char) {
        let class = width_class(c);
        if !c.is_ascii() {
            if class == WidthClass::Zero {
                self.attach(c);
                return;
            }
            if self.last_put.is_some() && self.join(c) {
                return;
            }
        }
        self.put(c, usize::from(class.cells(self.ambiguous_wide)));
        self.last_printed = Some(c);
    }
}

fn count(params: &Params, index: usize) -> usize {
    usize::from(params.get_or(index, 1))
}

impl Perform for Screen {
    fn print(&mut self, c: char) {
        let c = self.map_charset(c);
        self.print_char(c);
    }

    fn execute(&mut self, byte: u8) {
        self.last_put = None;
        match byte {
            0x07 => self.bell_count = self.bell_count.saturating_add(1),
            0x08 => self.move_left(1),
            0x09 => self.tab_forward(1),
            0x0A..=0x0C => {
                self.index();
                if self.modes.linefeed_newline {
                    self.carriage_return();
                }
            }
            0x0D => self.carriage_return(),
            0x0E => self.active_charset = 1,
            0x0F => self.active_charset = 0,
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
        self.last_put = None;
        if ignore {
            return;
        }
        match (intermediates, byte) {
            (b"", b'7') => self.save_cursor(),
            (b"", b'8') => self.restore_cursor(),
            (b"", b'D') => self.index(),
            (b"", b'E') => {
                self.index();
                self.carriage_return();
            }
            (b"", b'M') => self.reverse_index(),
            (b"", b'6') => self.back_index(),
            (b"", b'9') => self.forward_index(),
            // SPA and EPA: start and end of a protected area, the ISO way
            // to mark what erasing leaves.
            (b"", b'V') => {
                self.protection = Protection::Iso;
                self.pen.protected = true;
            }
            (b"", b'W') => self.pen.protected = false,
            (b"", b'H') => self.tab_stops[self.cursor.col] = true,
            (b"", b'c') => self.reset(),
            // DECID, the old way to ask for the device attributes.
            (b"", b'Z') => self.reply_device_id(),
            (b"", b'=') => self.modes.application_keypad = true,
            (b"", b'>') => self.modes.application_keypad = false,
            (b"#", b'8') => self.alignment_test(),
            (b"(" | b")", _) => {
                let slot = usize::from(intermediates == b")");
                self.charsets[slot] = if byte == b'0' {
                    Charset::DecGraphics
                } else {
                    Charset::Ascii
                };
            }
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        self.last_put = None;
        if ignore {
            return;
        }
        match (intermediates, action) {
            (b"", b'A') => self.move_up(count(params, 0)),
            (b"", b'B' | b'e') => self.move_down(count(params, 0)),
            (b"", b'C' | b'a') => self.move_right(count(params, 0)),
            (b"", b'D') => self.move_left(count(params, 0)),
            (b"", b'E') => {
                self.move_down(count(params, 0));
                self.carriage_return();
            }
            (b"", b'F') => {
                self.move_up(count(params, 0));
                self.carriage_return();
            }
            (b"", b'G') => self.move_to_column(count(params, 0) - 1),
            // HPA addresses a column as CHA and CUP do: from the left
            // margin in origin mode (xterm's CursorSet; esctest2
            // HPA_IgnoresOriginMode reads the position back that way).
            (b"", b'`') => self.move_to_column(count(params, 0) - 1),
            (b"", b'H' | b'f') => self.move_to(count(params, 0) - 1, count(params, 1) - 1),
            (b"", b'd') => {
                // VPA moves between rows only; the column stays where it
                // is, whatever the margins are.
                let col = self.cursor.col;
                self.move_to(count(params, 0) - 1, 0);
                self.cursor.col = col;
            }
            (b"", b'I') => self.tab_forward(count(params, 0)),
            (b"", b'Z') => self.tab_backward(count(params, 0)),
            (b"", b'J') => self.erase_in_display(params.get_or(0, 0), false),
            (b"", b'K') => self.erase_in_line(params.get_or(0, 0), false),
            (b"?", b'J') => self.erase_in_display(params.get_or(0, 0), true),
            (b"?", b'K') => self.erase_in_line(params.get_or(0, 0), true),
            (b"\"", b'q') => self.select_character_protection(params),
            (b"$", b'x') => self.fill_rectangle(params),
            (b"$", b'z') => self.erase_rectangle(params),
            (b"$", b'{') => self.selective_erase_rectangle(params),
            (b"$", b'v') => self.copy_rectangle(params),
            (b"$", b'r') => self.change_attributes(params, false),
            (b"$", b't') => self.change_attributes(params, true),
            (b"*", b'x') => self.select_attribute_change_extent(params),
            (b"'", b'}') if self.level >= 4 => {
                self.shift_columns(self.cursor.col, count(params, 0), false);
            }
            (b"'", b'~') if self.level >= 4 => {
                self.shift_columns(self.cursor.col, count(params, 0), true);
            }
            (b"", b'X') => {
                let Cursor { row, col, .. } = self.cursor;
                let keep = self.keeps_protected(false);
                self.erase(row, col, col.saturating_add(count(params, 0)), keep);
                self.cursor.pending_wrap = false;
            }
            (b"", b'@') => self.insert_blanks(count(params, 0)),
            (b"", b'P') => self.delete_chars(count(params, 0)),
            (b"", b'L') => {
                if self.in_scroll_region() {
                    self.scroll_down(self.cursor.row, self.bottom, count(params, 0));
                    self.carriage_return();
                }
            }
            (b"", b'M') => {
                if self.in_scroll_region() {
                    self.scroll_up(self.cursor.row, self.bottom, count(params, 0), false);
                    self.carriage_return();
                }
            }
            (b"", b'S') => self.scroll_up(self.top, self.bottom, count(params, 0), true),
            (b"", b'T') => self.scroll_down(self.top, self.bottom, count(params, 0)),
            (b"", b'b') => {
                if let Some(c) = self.last_printed {
                    let width = usize::from(width_class(c).cells(self.ambiguous_wide));
                    for _ in 0..count(params, 0) {
                        self.put(c, width);
                    }
                }
            }
            (b"", b'g') => match params.get_or(0, 0) {
                0 => self.tab_stops[self.cursor.col] = false,
                3 => self.tab_stops.fill(false),
                _ => {}
            },
            (b"", b'm') => sgr::apply(&mut self.pen, params),
            (b"", b'r') => self.set_scroll_region(
                usize::from(params.get_or(0, 0)),
                usize::from(params.get_or(1, 0)),
            ),
            (b"?", b's') => self.save_modes(params),
            (b"?", b'r') => self.restore_modes(params),
            (b"", b'n') => self.device_status(params, false),
            (b"?", b'n') => self.device_status(params, true),
            (b"", b'c') => self.primary_attributes(params),
            (b">", b'c') => self.secondary_attributes(params),
            (b">", b'q') => self.report_version(params),
            (b"", b't') => self.window_op(params),
            (b">", b't') => self.title_mode(params, true),
            (b">", b'T') => self.title_mode(params, false),
            (b"*", b'y') => self.report_checksum(params),
            (b"#", b'y') => self.select_checksum_extension(params),
            (b"#", b'|') => self.report_rendition(params),
            (b"!", b'p') => self.soft_reset(),
            (b"*", b'|') => self.set_lines_per_screen(params),
            (b"\"", b'p') => self.set_conformance_level(params),
            (b"$", b'p') => self.request_mode(params, false),
            (b"?$", b'p') => self.request_mode(params, true),
            (b" ", b'q') => {
                let style = params.get_or(0, 0);
                if style <= 6 {
                    self.cursor_style = u8::try_from(style).unwrap_or(0);
                }
            }
            // With DECLRMM on this is DECSLRM; otherwise the old SCO "save
            // cursor", which shares its final byte.
            (b"", b's') if self.modes.left_right_margins => self.set_margins(
                usize::from(params.get_or(0, 0)),
                usize::from(params.get_or(1, 0)),
            ),
            (b"", b's') => self.save_cursor(),
            (b"", b'u') => self.restore_cursor(),
            (b"?", b'u') => self.report_keyboard_flags(),
            (b">", b'u') => self.push_keyboard_flags(params),
            (b"<", b'u') => self.pop_keyboard_flags(params),
            (b"=", b'u') => self.set_keyboard_flags(params),
            (b"", b'h' | b'l') => {
                for &mode in params.flat() {
                    self.set_ansi_mode(mode, action == b'h');
                }
            }
            (b"?", b'h' | b'l') => {
                for &mode in params.flat() {
                    self.set_dec_mode(mode, action == b'h');
                }
            }
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, data: &[u8], bell_terminated: bool) {
        self.last_put = None;
        self.osc(data, bell_terminated);
    }

    fn hook(&mut self, _params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        self.last_put = None;
        self.dcs_start(intermediates, ignore, action);
    }

    fn put(&mut self, byte: u8) {
        self.dcs_data(byte);
    }

    fn unhook(&mut self) {
        self.dcs_end();
    }
}
