//! Resizing the screen, with reflow.
//!
//! When the width changes, text on the primary screen is laid out again:
//! lines that wrapped because they were too long are joined and re-wrapped to
//! the new width, while line breaks the program sent are kept. The scrollback
//! reflows with the screen, as one continuous document. The cursor stays on
//! the character it was on.
//!
//! The alternate screen is not reflowed. Full-screen programs repaint when
//! they are told the size changed, so its rows are only cut or padded.

use std::collections::VecDeque;

use super::{
    Cell, CellKind, Color, Cursor, MAX_DIMENSION, Marks, Row, Screen, Style, default_tab_stops,
};

/// Whether a cell is empty space: never written to, and with no colour or
/// other style that would make it visible.
fn is_empty_space(cell: &Cell) -> bool {
    cell.is_unwritten() && cell.kind == CellKind::Normal && cell.style == Style::default()
}

/// Whether a row holds nothing at all and ends in a line break.
fn is_empty(row: &Row) -> bool {
    !row.wrapped && row.cells.iter().all(is_empty_space)
}

/// Lay one logical line out at `cols` wide, appending its rows to `out`.
///
/// `cursor_offset` is the cursor's position in the line, counted in cells
/// from its start; it may lie past the end. Returns the cursor's new position
/// when an offset was given.
fn wrap_line(
    out: &mut Vec<Row>,
    mut cells: Vec<Cell>,
    marks: Marks,
    cols: usize,
    cursor_offset: Option<usize>,
    autowrap: bool,
) -> Option<Cursor> {
    let first = out.len();
    let mut row = Row::blank(cols, Color::Default);
    let mut col = 0;
    let mut cursor = None;
    let mut index = 0;
    while index < cells.len() {
        let paired = cells[index].kind == CellKind::Wide
            && cells
                .get(index + 1)
                .is_some_and(|next| next.kind == CellKind::WideSpacer);
        let width = if paired { 2 } else { 1 };
        if !paired {
            // Half of a wide character on its own cannot be drawn.
            cells[index].kind = CellKind::Normal;
        }
        if width > cols {
            // A wide character on a one-column screen is dropped.
            index += width;
            continue;
        }
        if col + width > cols {
            row.wrapped = true;
            row.pad = col < cols;
            out.push(std::mem::replace(
                &mut row,
                Row::blank(cols, Color::Default),
            ));
            col = 0;
        }
        for part in 0..width {
            if cursor_offset == Some(index + part) {
                cursor = Some(Cursor {
                    row: out.len(),
                    col: col + part,
                    pending_wrap: false,
                });
            }
            row.cells[col + part] = std::mem::take(&mut cells[index + part]);
        }
        col += width;
        index += width;
    }

    if let (Some(offset), None) = (cursor_offset, cursor) {
        // The cursor is past the end of the text, or was on a character that
        // was dropped.
        let extra = offset.saturating_sub(cells.len());
        let target = col + extra;
        cursor = Some(if target < cols {
            Cursor {
                row: out.len(),
                col: target,
                pending_wrap: false,
            }
        } else {
            Cursor {
                row: out.len(),
                col: cols - 1,
                // Directly after a line that exactly fills the row: the
                // same state as having just printed its last character.
                pending_wrap: extra == 0 && col == cols && autowrap,
            }
        });
    }
    out.push(row);
    // The shell's marks belong to the line, so they go on its first row.
    out[first].marks = marks;
    cursor
}

/// Re-wrap `rows` to `cols` wide. `cursor.row` indexes into `rows`, and the
/// returned cursor's row indexes into the returned rows.
fn reflow(
    rows: Vec<Row>,
    cursor: Option<Cursor>,
    cols: usize,
    autowrap: bool,
) -> (Vec<Row>, Option<Cursor>) {
    let mut out = Vec::with_capacity(rows.len());
    let mut new_cursor = None;
    let mut line: Vec<Cell> = Vec::new();
    let mut marks = Marks::default();
    let mut cursor_offset = None;
    let count = rows.len();
    for (index, row) in rows.into_iter().enumerate() {
        let continues = row.wrapped && index + 1 < count;
        let mut cells = row.cells;
        let here = cursor.filter(|cursor| cursor.row == index);
        if continues {
            if row.pad && cells.last().is_some_and(Cell::is_blank) {
                cells.pop();
            }
        } else {
            // Cells nothing was written to are empty space, not text. Spaces
            // the program printed stay.
            while cells.last().is_some_and(is_empty_space) {
                cells.pop();
            }
        }
        if let Some(cursor) = here {
            let col = cursor.col + usize::from(cursor.pending_wrap);
            let within = if continues { col.min(cells.len()) } else { col };
            cursor_offset = Some(line.len() + within);
        }
        line.append(&mut cells);
        marks.merge(row.marks);
        if !continues {
            let placed = wrap_line(
                &mut out,
                std::mem::take(&mut line),
                std::mem::take(&mut marks),
                cols,
                cursor_offset.take(),
                autowrap,
            );
            if placed.is_some() {
                new_cursor = placed;
            }
        }
    }
    (out, new_cursor)
}

/// Cut or pad a grid to the new size without moving any text.
fn resize_plain(grid: &mut Vec<Row>, cols: usize, rows: usize) {
    grid.resize(rows, Row::blank(cols, Color::Default));
    for row in grid {
        row.cells.resize(cols, Cell::blank(Color::Default));
        row.clear_wrap();
        row.fix_wide();
    }
}

fn clamp(cursor: Cursor, cols: usize, rows: usize) -> Cursor {
    Cursor {
        row: cursor.row.min(rows - 1),
        col: cursor.col.min(cols - 1),
        pending_wrap: false,
    }
}

impl Screen {
    /// Change the size of the screen to `cols` by `rows` cells, each clamped
    /// to `1..=MAX_DIMENSION`.
    ///
    /// The primary screen and its scrollback reflow; the alternate screen is
    /// cut or padded. The scroll region is reset to the whole screen. Tab
    /// stops in the columns that remain are kept, and new columns get the
    /// default stops.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.clamp(1, MAX_DIMENSION);
        let rows = rows.clamp(1, MAX_DIMENSION);
        if cols == self.cols && rows == self.rows {
            return;
        }

        // Work with the primary screen in `grid` and the alternate in
        // `inactive`, whichever is showing.
        let alternate = self.alternate_active;
        if alternate {
            std::mem::swap(&mut self.grid, &mut self.inactive);
        }

        // The cursor to carry through the reflow: the live one, or, while a
        // full-screen program is up, the one saved when it started.
        let tracked = if alternate {
            self.saved[0].as_ref().map(|saved| saved.cursor)
        } else {
            Some(self.cursor)
        };

        let history = self.scrollback.len();
        let mut document: Vec<Row> = std::mem::take(&mut self.scrollback).into();
        document.append(&mut self.grid);
        // Blank lines below both the text and the cursor are empty space,
        // not content to keep.
        let keep = tracked.map_or(0, |cursor| history + cursor.row + 1);
        while document.len() > keep && document.last().is_some_and(is_empty) {
            document.pop();
        }

        let cursor = tracked.map(|cursor| Cursor {
            row: history + cursor.row,
            ..cursor
        });
        let (mut document, mut cursor) = reflow(document, cursor, cols, self.modes.autowrap);

        // The last `rows` lines are the screen; anything above them is
        // scrollback.
        let excess = document.len().saturating_sub(rows);
        let mut scrollback: VecDeque<Row> = document.drain(..excess).collect();
        while scrollback.len() > self.scrollback_limit {
            scrollback.pop_front();
        }
        document.resize(rows, Row::blank(cols, Color::Default));
        if let Some(cursor) = &mut cursor {
            if cursor.row < excess {
                // The cursor's line went into the scrollback: more text lay
                // below it than the new screen can hold.
                *cursor = Cursor::default();
            } else {
                cursor.row -= excess;
            }
        }

        self.grid = document;
        self.scrollback = scrollback;
        resize_plain(&mut self.inactive, cols, rows);

        let cursor = cursor.map(|cursor| Cursor {
            row: cursor.row.min(rows - 1),
            col: cursor.col.min(cols - 1),
            pending_wrap: cursor.pending_wrap && cursor.col == cols - 1,
        });
        if alternate {
            std::mem::swap(&mut self.grid, &mut self.inactive);
            self.cursor = clamp(self.cursor, cols, rows);
            if let (Some(saved), Some(cursor)) = (&mut self.saved[0], cursor) {
                saved.cursor = cursor;
            }
        } else if let Some(cursor) = cursor {
            self.cursor = cursor;
        }
        for (index, saved) in self.saved.iter_mut().enumerate() {
            // The primary screen's saved cursor was carried through the
            // reflow above when the alternate screen is showing.
            if let Some(saved) = saved
                && !(alternate && index == 0)
            {
                saved.cursor = clamp(saved.cursor, cols, rows);
            }
        }

        let mut tab_stops = default_tab_stops(cols);
        let kept = self.cols.min(cols);
        tab_stops[..kept].copy_from_slice(&self.tab_stops[..kept]);
        self.tab_stops = tab_stops;

        self.cols = cols;
        self.rows = rows;
        self.top = 0;
        self.bottom = rows - 1;
        self.left = 0;
        self.right = cols - 1;
        self.last_put = None;
    }
}
