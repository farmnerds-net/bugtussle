//! Cells and the styles drawn in them.

/// A colour for text, background or underline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Color {
    /// The theme's default foreground or background.
    #[default]
    Default,
    /// One of the 256 palette colours. 0 to 7 are the normal colours, 8 to 15
    /// the bright ones.
    Indexed(u8),
    /// A 24-bit colour.
    Rgb(u8, u8, u8),
}

/// The shape of an underline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Underline {
    /// No underline.
    #[default]
    None,
    /// A single straight line.
    Single,
    /// Two straight lines.
    Double,
    /// A wavy line.
    Curly,
    /// A dotted line.
    Dotted,
    /// A dashed line.
    Dashed,
}

/// Everything SGR can set: how a cell's text is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Style {
    /// Text colour.
    pub fg: Color,
    /// Background colour.
    pub bg: Color,
    /// Underline colour; `Default` means "same as the text".
    pub underline_color: Color,
    /// Underline shape.
    pub underline: Underline,
    /// Bold (increased intensity).
    pub bold: bool,
    /// Dim (decreased intensity).
    pub dim: bool,
    /// Italic.
    pub italic: bool,
    /// Blinking.
    pub blink: bool,
    /// Foreground and background swapped.
    pub inverse: bool,
    /// Hidden: drawn as blank.
    pub hidden: bool,
    /// Struck through.
    pub strikethrough: bool,
    /// A line above the text.
    pub overline: bool,
}

/// Which part of a character a cell holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CellKind {
    /// A one-cell character, or a blank.
    #[default]
    Normal,
    /// The left half of a two-cell character. It holds the text.
    Wide,
    /// The right half of a two-cell character. It holds no text.
    WideSpacer,
}

/// The longest grapheme cluster a cell will hold, in bytes of UTF-8 after
/// the base character. Further combining characters are dropped, so text
/// stacked with thousands of combining marks cannot grow a cell without
/// bound.
pub const MAX_CLUSTER_EXTRA_BYTES: usize = 64;

/// The base "character" of a cell nothing has been written to. It is never
/// shown: [`Cell::base`] reports such a cell as a space.
const UNWRITTEN: char = '\0';

/// One position in the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// The base character, or [`UNWRITTEN`]. A cell a program printed a
    /// space into holds a space; a cell that was erased or never touched is
    /// unwritten. Both look the same on screen, but only the first is text:
    /// reflow keeps printed spaces and drops unwritten cells at the end of a
    /// line.
    ch: char,
    /// The rest of the grapheme cluster: combining marks, joiners, variation
    /// selectors. `None` for almost every cell.
    extra: Option<Box<str>>,
    /// How the cell is drawn.
    pub style: Style,
    /// Whether this is a normal cell or half of a wide character.
    pub kind: CellKind,
}

impl Default for Cell {
    fn default() -> Self {
        Self::blank(Color::Default)
    }
}

impl Cell {
    /// An erased cell. Erasing keeps the current background colour and drops
    /// every other attribute, as xterm does.
    pub fn blank(bg: Color) -> Self {
        Self {
            ch: UNWRITTEN,
            extra: None,
            style: Style {
                bg,
                ..Style::default()
            },
            kind: CellKind::Normal,
        }
    }

    pub(crate) fn new(ch: char, style: Style, kind: CellKind) -> Self {
        Self {
            ch,
            extra: None,
            style,
            kind,
        }
    }

    /// A cell with nothing written to it that keeps `style`: what is left
    /// when half of a wide character is overwritten.
    pub(crate) fn unwritten(style: Style) -> Self {
        Self {
            ch: UNWRITTEN,
            extra: None,
            style,
            kind: CellKind::Normal,
        }
    }

    /// The base character of the cell; a space when the cell is blank.
    pub fn base(&self) -> char {
        if self.ch == UNWRITTEN { ' ' } else { self.ch }
    }

    /// Whether nothing has been written to the cell since it was last
    /// erased. A printed space is written; see the note on the field.
    pub fn is_unwritten(&self) -> bool {
        self.ch == UNWRITTEN
    }

    /// The combining characters that follow the base, if any.
    pub fn extra(&self) -> &str {
        self.extra.as_deref().unwrap_or("")
    }

    /// The cell's whole grapheme cluster, appended to `out`. A wide
    /// character's right half appends nothing.
    pub fn push_text(&self, out: &mut String) {
        if self.kind == CellKind::WideSpacer {
            return;
        }
        out.push(self.base());
        out.push_str(self.extra());
    }

    /// The cell's whole grapheme cluster as a string.
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.push_text(&mut out);
        out
    }

    /// Whether the cell shows nothing: unwritten, or a space with no
    /// combining characters.
    pub fn is_blank(&self) -> bool {
        self.base() == ' ' && self.extra.is_none() && self.kind == CellKind::Normal
    }

    /// Add a combining character to the cluster. Returns `false`, changing
    /// nothing, once the cluster is at its size limit.
    pub(crate) fn push_extra(&mut self, c: char) -> bool {
        let current = self.extra();
        if current.len() + c.len_utf8() > MAX_CLUSTER_EXTRA_BYTES {
            return false;
        }
        let mut text = String::with_capacity(current.len() + c.len_utf8());
        text.push_str(current);
        text.push(c);
        self.extra = Some(text.into_boxed_str());
        true
    }
}

/// One line of the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub(crate) cells: Vec<Cell>,
    /// The line was filled to its last column and the text continued on the
    /// next line without a line break from the program.
    pub(crate) wrapped: bool,
    /// The last cell is padding: a wide character did not fit there and
    /// wrapped whole. Reflow drops the padding instead of treating it as a
    /// space the program wrote.
    pub(crate) pad: bool,
}

impl Row {
    pub(crate) fn blank(cols: usize, bg: Color) -> Self {
        Self {
            cells: vec![Cell::blank(bg); cols],
            wrapped: false,
            pad: false,
        }
    }

    /// The cells of the line, left to right.
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// Whether the text of this line continues on the next without a line
    /// break.
    pub fn is_wrapped(&self) -> bool {
        self.wrapped
    }

    /// Whether the last cell of this wrapped line is padding: a wide
    /// character did not fit there and moved whole to the next line. The
    /// padding is not text the program wrote, so copying the line or
    /// reflowing it leaves that cell out.
    pub fn has_wrap_padding(&self) -> bool {
        self.wrapped && self.pad
    }

    /// Mark the line as ending in a line break rather than a wrap.
    pub(crate) fn clear_wrap(&mut self) {
        self.wrapped = false;
        self.pad = false;
    }

    /// The text of the line, with trailing blanks removed.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for cell in &self.cells {
            cell.push_text(&mut out);
        }
        out.truncate(out.trim_end_matches(' ').len());
        out
    }

    /// Repair halves of wide characters left without their partner after an
    /// edit: each becomes a blank that keeps its style.
    pub(crate) fn fix_wide(&mut self) {
        let len = self.cells.len();
        for col in 0..len {
            let orphan = match self.cells[col].kind {
                CellKind::Normal => false,
                CellKind::Wide => {
                    col + 1 >= len || self.cells[col + 1].kind != CellKind::WideSpacer
                }
                CellKind::WideSpacer => col == 0 || self.cells[col - 1].kind != CellKind::Wide,
            };
            if orphan {
                let style = self.cells[col].style;
                self.cells[col] = Cell::unwritten(style);
            }
        }
    }
}
