//! DECRQCRA, the checksum of a rectangle of the screen, and XTCHECKSUM,
//! xterm's switch for how the sum is formed.
//!
//! A checksum of a one-cell rectangle is that cell's character, so this
//! report lets a program read the screen back. xterm does not answer it
//! unless configured to (`GetChecksum` is in its default
//! `disallowedWindowOps`), and neither do we: it is off until the
//! application turns it on with [`Screen::set_checksum_reports`]. The
//! conformance suite esctest2 reads the screen this way, which is why it
//! exists at all.
//!
//! The arithmetic follows xterm, patch 414 (`xtermCheckRect` in `screen.c`
//! and `xtermCharSetDec` in `charsets.c`), since xterm is the reference and
//! DEC's manuals leave the details out.

use super::cell::{Cell, CellKind, Style, Underline};
use super::{Params, Screen};

/// XTCHECKSUM bit 0: report the sum as it is; without it the sum is negated,
/// as DEC terminals do.
pub const CHECKSUM_POSITIVE: u8 = 1;
/// XTCHECKSUM bit 1: leave the video attributes out of the sum.
pub const CHECKSUM_NO_ATTRIBUTES: u8 = 1 << 1;
/// XTCHECKSUM bit 2: count blanks, including cells nothing was written to,
/// which count as spaces.
pub const CHECKSUM_NO_TRIM: u8 = 1 << 2;
/// XTCHECKSUM bit 3: look at cells nothing was written to. On its own, such
/// a cell still only counts when it carries an attribute or is the first
/// cell of the rectangle.
pub const CHECKSUM_UNWRITTEN: u8 = 1 << 3;
/// XTCHECKSUM bit 4: use each cell's whole character code. Without it the
/// code is cut down to what a 7-bit DEC terminal would hold, and combining
/// characters are added.
pub const CHECKSUM_WHOLE_CHARACTER: u8 = 1 << 4;

/// Every bit XTCHECKSUM defines. xterm lists a sixth, for 7-bit masking,
/// that its code does not consult.
const CHECKSUM_BITS: u8 = 0b11_1111;

/// What the application allows and how the sum is formed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Checksums {
    /// Whether DECRQCRA is answered.
    allowed: bool,
    /// The form the application chose; a reset returns to it.
    configured: u8,
    /// The form in use, which XTCHECKSUM changes.
    extension: u8,
}

impl Checksums {
    /// The state after a reset: what the program selected is forgotten,
    /// what the application set is kept.
    pub(super) fn after_reset(self) -> Self {
        Self {
            extension: self.configured,
            ..self
        }
    }
}

/// A rectangle of the screen, all four edges inclusive and counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rect {
    pub(super) top: usize,
    pub(super) left: usize,
    pub(super) bottom: usize,
    pub(super) right: usize,
}

/// The value xterm sums for a character when it is not asked for the whole
/// code: what the cell would hold on a 7-bit DEC terminal showing ASCII.
/// Anything outside Latin-1, and any control, counts as ESC.
fn dec_value(c: char) -> u32 {
    match u32::from(c) {
        0x20 => 0x20,
        0x7F | 0xFF => 0,
        code if !(0x20..=0xFF).contains(&code) || code == 0xA0 => 0x1B,
        code => code & 0x7F,
    }
}

/// The video attributes as DEC terminals add them to a cell's value.
fn attribute_bits(style: &Style) -> u32 {
    let mut bits = 0;
    if style.protected {
        bits += 0x04;
    }
    if style.hidden {
        bits += 0x08;
    }
    if style.underline != Underline::None {
        bits += 0x10;
    }
    if style.inverse {
        bits += 0x20;
    }
    if style.blink {
        bits += 0x40;
    }
    if style.bold {
        bits += 0x80;
    }
    bits
}

impl Screen {
    /// Let programs ask for checksums of the screen (DECRQCRA), which lets
    /// them read what is on it. Off by default, as in xterm.
    pub fn set_checksum_reports(&mut self, allowed: bool) {
        self.checksums.allowed = allowed;
    }

    /// Whether DECRQCRA is answered.
    pub fn checksum_reports(&self) -> bool {
        self.checksums.allowed
    }

    /// Choose how checksums are formed, as xterm's `checksumExtension`
    /// resource does: a combination of the `CHECKSUM_` bits. Zero, the
    /// default, is DEC's own arithmetic. A program can change the form with
    /// XTCHECKSUM; a reset returns to what is set here.
    pub fn set_checksum_extension(&mut self, bits: u8) {
        self.checksums.configured = bits & CHECKSUM_BITS;
        self.checksums.extension = bits & CHECKSUM_BITS;
    }

    /// The form of checksum in use: a combination of the `CHECKSUM_` bits.
    pub fn checksum_extension(&self) -> u8 {
        self.checksums.extension
    }

    /// XTCHECKSUM, `CSI Ps # y`.
    pub(super) fn select_checksum_extension(&mut self, params: &Params) {
        let bits = params.flat().first().copied().unwrap_or(0);
        self.checksums.extension = u8::try_from(bits & u16::from(CHECKSUM_BITS)).unwrap_or(0);
    }

    /// DECRQCRA, `CSI Pid ; Pp ; Pt ; Pl ; Pb ; Pr * y`. The page number
    /// `Pp` is ignored: there is one page.
    pub(super) fn report_checksum(&mut self, params: &Params) {
        // The report arrived with the VT420.
        if !self.checksums.allowed || self.level < 4 {
            return;
        }
        let id = params.flat().first().copied().unwrap_or(0);
        // xterm skips the id and the page only when something follows them;
        // with fewer parameters it reads those two as the top and left.
        let skip = if params.len() > 2 { 2 } else { 0 };
        let sum = self
            .rect(params, skip)
            .map_or(0, |rect| self.checksum(rect));
        self.reply(&format!("\x1bP{id}!~{sum:04X}\x1b\\"));
    }

    /// The rectangle named by four parameters starting at `first`: top,
    /// left, bottom, right, counted from 1, each defaulting to its edge.
    /// (xterm's `xtermParseRect` and `validRect`.)
    pub(super) fn rect(&self, params: &Params, first: usize) -> Option<Rect> {
        self.rect_of([0, 1, 2, 3].map(|index| params.get_or(first + index, 0)))
    }

    /// The rectangle with these edges: top, left, bottom, right, counted
    /// from 1, 0 for "the edge". Out of origin mode the edges are the
    /// screen's. In origin mode they are the margins': the numbers count
    /// from the top and left margins and the rectangle cannot reach past
    /// any of the four. An edge beyond is pulled in; a rectangle that ends
    /// before it starts is none at all.
    ///
    /// xterm adds the margin offset to a defaulted top or left edge a
    /// second time in origin mode, which nothing suggests is meant; here a
    /// defaulted edge is the edge.
    pub(super) fn rect_of(&self, edges: [u16; 4]) -> Option<Rect> {
        let (first_row, last_row, first_col, last_col) = if self.modes.origin {
            (self.top, self.bottom, self.left, self.right)
        } else {
            (0, self.rows - 1, 0, self.cols - 1)
        };
        let edge = |value: u16, default: usize, first: usize, last: usize| match value {
            0 => default,
            value => (first + usize::from(value) - 1).min(last),
        };
        let [top, left, bottom, right] = edges;
        let rect = Rect {
            top: edge(top, first_row, first_row, last_row),
            left: edge(left, first_col, first_col, last_col),
            bottom: edge(bottom, last_row, first_row, last_row),
            right: edge(right, last_col, first_col, last_col),
        };
        (rect.top <= rect.bottom && rect.left <= rect.right).then_some(rect)
    }

    /// The checksum of `rect` in the form now selected, as the 16 bits
    /// reported.
    fn checksum(&self, rect: Rect) -> u16 {
        let mode = self.checksums.extension;
        let has = |bit: u8| mode & bit != 0;
        // Sums wrap at 32 bits and only the low 16 are reported, so
        // wrapping arithmetic gives what xterm's `int` gives.
        //
        // xterm keeps two sums. `total` takes every cell looked at, and
        // combining characters too unless whole characters were asked for.
        // `trimmed` leaves out plain blanks that were never drawn, other
        // than the very first cell looked at in the first row. Untrimmed
        // forms report the first, the rest the second. (xterm also carries
        // a count of "embedded" blanks, which no combination of bits lets
        // reach the result; it is not reproduced.)
        let mut total: u32 = 0;
        let mut trimmed: u32 = 0;
        let mut first = true;
        for row in rect.top..=rect.bottom {
            let cells = self.grid.get(row).map_or(&[][..], |row| &row.cells[..]);
            let cells = cells.get(rect.left..=rect.right).unwrap_or(&[]);
            for cell in cells {
                let Some(mut value) = self.cell_value(cell) else {
                    continue;
                };
                if !has(CHECKSUM_NO_ATTRIBUTES) {
                    value += attribute_bits(&cell.style);
                }
                // Every written cell has been drawn, so only cells nothing
                // was written to can be dropped here, and those only when
                // they carry no colour or attribute either.
                let drawn = !cell.is_unwritten() || cell.style != Style::default();
                if first || value != 0x20 || drawn {
                    trimmed = trimmed.wrapping_add(value);
                }
                total = total.wrapping_add(value);
                if !has(CHECKSUM_WHOLE_CHARACTER) {
                    for c in cell.extra().chars() {
                        total = total.wrapping_add(u32::from(c));
                    }
                }
                first = false;
            }
            first = false;
        }
        if !has(CHECKSUM_NO_TRIM) {
            total = trimmed;
        }
        if !has(CHECKSUM_POSITIVE) {
            total = total.wrapping_neg();
        }
        (total & 0xFFFF) as u16
    }

    /// What one cell contributes before attributes, or `None` when the
    /// selected form leaves the cell out.
    fn cell_value(&self, cell: &Cell) -> Option<u32> {
        let mode = self.checksums.extension;
        let whole = mode & CHECKSUM_WHOLE_CHARACTER != 0;
        if cell.kind == CellKind::WideSpacer {
            // xterm holds a marker outside Latin-1 in the second half of a
            // wide character: left out of whole-character sums, and ESC
            // like any other such code otherwise.
            return (!whole).then_some(0x1B);
        }
        if cell.is_unwritten() {
            return (mode & (CHECKSUM_NO_TRIM | CHECKSUM_UNWRITTEN) != 0).then_some(0x20);
        }
        Some(if whole {
            u32::from(cell.base())
        } else {
            dec_value(cell.base())
        })
    }
}
