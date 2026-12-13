//! The rectangle operations that write to the screen: DECFRA (fill),
//! DECERA (erase), DECSERA (selective erase) and DECCRA (copy), and the
//! setting DECSACE keeps for the two that change attributes.
//!
//! The rectangle itself is read by [`Screen::rect`], shared with the
//! checksum report. None of these moves the cursor or touches a pending
//! wrap, and all of them need conformance level 4.
//!
//! Behaviour follows xterm patch 414 (`ScrnFillRectangle`,
//! `ScrnWipeRectangle` and `ScrnCopyRectangle` in `screen.c`), with the
//! differences noted where they are.

use super::checksum::Rect;
use super::{Cell, CellKind, Color, Protection, Row, Screen, Style, Underline};
use crate::parser::Params;
use crate::width::char_width;

/// A space where a character was, drawn as the character was: what
/// xterm's `Clear1Cell` leaves.
fn cleared(cell: &Cell) -> Cell {
    Cell::new(' ', cell.style, CellKind::Normal)
}

/// Blank both halves of a wide character that the left or right edge of
/// the columns `left..=right` cuts in two, unless `keep` says to leave the
/// character. Afterwards every wide character in the row is wholly inside
/// or wholly outside.
fn split_at_edges(row: &mut Row, left: usize, right: usize, keep: impl Fn(&Cell) -> bool) {
    let cells = &mut row.cells;
    for spacer in [left, right + 1] {
        let cut = spacer > 0
            && cells
                .get(spacer)
                .is_some_and(|cell| cell.kind == CellKind::WideSpacer && !keep(cell));
        if cut {
            for half in [spacer - 1, spacer] {
                cells[half] = cleared(&cells[half]);
            }
        }
    }
}

/// DECCARA's attributes: the SGR numbers for bold, underline, blink,
/// inverse and invisible, the numbers that end each, and 0 for the first
/// four off (xterm's `SGR_MASK`; invisible is not in it).
fn set_attribute(style: &mut Style, change: u16) {
    match change {
        0 => {
            style.bold = false;
            style.underline = Underline::None;
            style.blink = false;
            style.inverse = false;
        }
        1 => style.bold = true,
        // A cell underlined some other way stays underlined that way.
        4 if style.underline == Underline::None => style.underline = Underline::Single,
        5 => style.blink = true,
        7 => style.inverse = true,
        8 => style.hidden = true,
        22 => style.bold = false,
        24 => style.underline = Underline::None,
        25 => style.blink = false,
        27 => style.inverse = false,
        28 => style.hidden = false,
        _ => {}
    }
}

/// DECRARA's attributes: the same five, each turned over, and 0 for the
/// first four at once. There are no numbers for "off".
fn toggle_attribute(style: &mut Style, change: u16) {
    let flip_underline = |style: &mut Style| {
        style.underline = match style.underline {
            Underline::None => Underline::Single,
            _ => Underline::None,
        };
    };
    match change {
        0 => {
            style.bold = !style.bold;
            flip_underline(style);
            style.blink = !style.blink;
            style.inverse = !style.inverse;
        }
        1 => style.bold = !style.bold,
        4 => flip_underline(style),
        5 => style.blink = !style.blink,
        7 => style.inverse = !style.inverse,
        8 => style.hidden = !style.hidden,
        _ => {}
    }
}

impl Screen {
    /// DECFRA, `CSI Pch ; Pt ; Pl ; Pb ; Pr $ x`: fill the rectangle with
    /// the character whose code is `Pch`.
    pub(super) fn fill_rectangle(&mut self, params: &Params) {
        if self.level < 4 {
            return;
        }
        let fill = match params.get_or(0, 0) {
            0 => Some(' '),
            code => char::from_u32(u32::from(code)).filter(|&c| self.fills_a_cell(c)),
        };
        let (Some(fill), Some(rect)) = (fill, self.rect(params, 1)) else {
            return;
        };
        let pen = self.pen;
        // xterm leaves the colours of the cells alone unless the pen has a
        // colour of its own, and then gives them the pen's pair.
        let pen_has_colour = pen.fg != Color::Default || pen.bg != Color::Default;
        for row in &mut self.grid[rect.top..=rect.bottom] {
            split_at_edges(row, rect.left, rect.right, |_| false);
            for cell in &mut row.cells[rect.left..=rect.right] {
                let style = if pen_has_colour {
                    pen
                } else {
                    Style {
                        fg: cell.style.fg,
                        bg: cell.style.bg,
                        ..pen
                    }
                };
                *cell = Cell::new(fill, style, CellKind::Normal);
            }
        }
    }

    /// Whether DECFRA may fill with `c`: printable ASCII or Latin-1, or any
    /// other character one cell wide. xterm also takes two-cell
    /// characters and puts one in every cell; here a character that does
    /// not fit a cell is refused.
    fn fills_a_cell(&self, c: char) -> bool {
        match u32::from(c) {
            0x20..=0x7E | 0xA0..=0xFF => true,
            0..=0xFF => false,
            _ => char_width(c, self.ambiguous_wide) == 1,
        }
    }

    /// DECERA, `CSI Pt ; Pl ; Pb ; Pr $ z`: erase the rectangle, protected
    /// characters included.
    ///
    /// xterm fills it with spaces in the pen's rendition and keeps each
    /// cell's colours when the pen has none. Here the cells are erased as
    /// ED erases them: unwritten, plain, in the pen's background.
    pub(super) fn erase_rectangle(&mut self, params: &Params) {
        if self.level < 4 {
            return;
        }
        let Some(rect) = self.rect(params, 0) else {
            return;
        };
        for row in rect.top..=rect.bottom {
            self.erase(row, rect.left, rect.right + 1, false);
        }
    }

    /// DECSERA, `CSI Pt ; Pl ; Pb ; Pr $ {`: turn every character in the
    /// rectangle that is not protected into a space, leaving its
    /// rendition. Only DEC protection counts here: while the ISO marks
    /// are in use nothing is spared, as in xterm.
    pub(super) fn selective_erase_rectangle(&mut self, params: &Params) {
        if self.level < 4 {
            return;
        }
        let Some(rect) = self.rect(params, 0) else {
            return;
        };
        let respect = self.protection == Protection::Dec;
        let spared = |cell: &Cell| respect && cell.style.protected;
        for row in &mut self.grid[rect.top..=rect.bottom] {
            split_at_edges(row, rect.left, rect.right, spared);
            for cell in &mut row.cells[rect.left..=rect.right] {
                if !spared(cell) {
                    *cell = cleared(cell);
                }
            }
        }
    }

    /// DECCRA, `CSI Pts ; Pls ; Pbs ; Prs ; Pps ; Ptd ; Pld ; Ppd $ v`:
    /// copy the source rectangle so that its top left corner lands on row
    /// `Ptd`, column `Pld`. There is one page, so the page numbers are
    /// ignored. The whole source is read before anything is written, and
    /// what would land outside the screen (in origin mode, outside the
    /// margins) is dropped.
    pub(super) fn copy_rectangle(&mut self, params: &Params) {
        if self.level < 4 {
            return;
        }
        let Some(source) = self.rect(params, 0) else {
            return;
        };
        // Only the corner of the destination is given; the far edges it
        // could have are the ones the copy is cut off at.
        let corner = [params.get_or(5, 0), params.get_or(6, 0), 0, 0];
        let Some(Rect {
            top,
            left,
            bottom: last_row,
            right: last_col,
        }) = self.rect_of(corner)
        else {
            return;
        };
        let rows = (source.bottom - source.top + 1).min(last_row - top + 1);
        let cols = (source.right - source.left + 1).min(last_col - left + 1);

        let copied: Vec<Vec<Cell>> = (0..rows)
            .map(|offset| {
                let from = &self.grid[source.top + offset].cells;
                let mut cells = from[source.left..source.left + cols].to_vec();
                // Half a wide character at either end has lost its other
                // half.
                if let Some(first) = cells.first_mut().filter(|c| c.kind == CellKind::WideSpacer) {
                    *first = cleared(first);
                }
                if let Some(last) = cells.last_mut().filter(|c| c.kind == CellKind::Wide) {
                    *last = cleared(last);
                }
                cells
            })
            .collect();
        for (offset, cells) in copied.into_iter().enumerate() {
            let row = &mut self.grid[top + offset];
            split_at_edges(row, left, left + cols - 1, |_| false);
            for (cell, copy) in row.cells[left..left + cols].iter_mut().zip(cells) {
                *cell = copy;
            }
        }
    }

    /// DECCARA, `CSI Pt ; Pl ; Pb ; Pr ; Ps.. $ r`, and with `toggle`
    /// DECRARA, `.. $ t`: change the rendition of what is on the screen.
    ///
    /// DECSACE decides what the four numbers mean. As a rectangle they
    /// are one, and cells nothing was written to become blanks in it. As
    /// a stream, the default, they are the first and the last character:
    /// the first line is changed from the left number on, the last up to
    /// the right number, lines between whole, and cells nothing was
    /// written to are passed over. The stream runs along the lines of the
    /// screen even in origin mode, as in xterm.
    pub(super) fn change_attributes(&mut self, params: &Params, toggle: bool) {
        if self.level < 4 {
            return;
        }
        let Some(rect) = self.rect(params, 0) else {
            return;
        };
        let exact = self.attribute_change_extent == 2;
        let last_col = self.cols - 1;
        // The attributes, in the order given. A place left empty is not
        // a zero here: xterm passes over it.
        let changes: Vec<u16> = (4..params.len())
            .filter(|&index| params.is_given(index))
            .map(|index| params.get_or(index, 0))
            .collect();
        let rows = self.grid.iter_mut().enumerate();
        for (index, row) in rows.take(rect.bottom + 1).skip(rect.top) {
            let left = if exact || index == rect.top {
                rect.left
            } else {
                0
            };
            let right = if exact || index == rect.bottom {
                rect.right
            } else {
                last_col
            };
            for cell in &mut row.cells[left..=right] {
                if cell.is_unwritten() {
                    if !exact {
                        continue;
                    }
                    *cell = cleared(cell);
                }
                for &change in &changes {
                    if toggle {
                        toggle_attribute(&mut cell.style, change);
                    } else {
                        set_attribute(&mut cell.style, change);
                    }
                }
            }
        }
    }

    /// DECSACE, `CSI Ps * x`: whether DECCARA and DECRARA change a stream
    /// of characters (0 and 1) or a rectangle (2).
    pub(super) fn select_attribute_change_extent(&mut self, params: &Params) {
        if let extent @ 0..=2 = params.get_or(0, 0) {
            self.attribute_change_extent = extent as u8;
        }
    }
}
