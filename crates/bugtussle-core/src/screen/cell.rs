//! Cells and the styles drawn in them.

use std::sync::Arc;

use super::shell::Marks;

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

/// Everything SGR can set, how a cell's text is drawn, and one thing SGR
/// does not touch: whether the character is protected from erasing.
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
    /// Protected: set with DECSCA or SPA, not with SGR, and kept by SGR 0.
    /// Erases that respect protection leave the cell as it is. It lives
    /// here because it travels exactly as the rendition does: from the pen
    /// into each cell written, and into what DECSC saves.
    pub protected: bool,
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

/// The longest hyperlink address kept, in bytes. This is the limit VTE and
/// iTerm2 use, named in the OSC 8 description; a longer address is not a
/// link.
pub const MAX_LINK_URI_BYTES: usize = 2083;

/// The longest hyperlink id kept, in bytes: VTE's limit, from the same
/// description. A longer id is dropped and the link is treated as having
/// none.
pub const MAX_LINK_ID_BYTES: usize = 250;

/// What ties the cells of one hyperlink together.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum LinkId {
    /// The id the program gave. Cells with the same id and address are one
    /// link wherever they are on screen.
    Given(Box<str>),
    /// No id was given: the cells written between one OSC 8 and the next
    /// are one link. The number is unique to that run.
    Run(u64),
}

/// A hyperlink set with OSC 8: where it points, and which cells belong
/// together.
///
/// Two cells are part of the same link when their hyperlinks compare equal.
/// That is what a renderer uses to underline a whole link when the pointer
/// is over any part of it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hyperlink {
    pub(crate) id: LinkId,
    pub(crate) uri: Box<str>,
}

impl Hyperlink {
    /// The address, exactly as the program sent it. It has been checked to
    /// be printable ASCII of bounded length and nothing more: whether it is
    /// safe to open is for the application to decide.
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// The id the program gave the link, if it gave one.
    pub fn id(&self) -> Option<&str> {
        match &self.id {
            LinkId::Given(id) => Some(id),
            LinkId::Run(_) => None,
        }
    }
}

/// The base "character" of a cell nothing has been written to. It is never
/// shown: [`Cell::base`] reports such a cell as a space.
const UNWRITTEN: char = '\0';

/// The parts of a cell that are usually absent, stored out of line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Rare {
    /// The rest of the grapheme cluster: combining marks, joiners, variation
    /// selectors.
    cluster: String,
    /// The hyperlink the cell is part of. Cells of one link share the
    /// allocation.
    link: Option<Arc<Hyperlink>>,
}

/// One position in the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// The base character, or [`UNWRITTEN`]. A cell a program printed a
    /// space into holds a space; a cell that was erased or never touched is
    /// unwritten. Both look the same on screen, but only the first is text:
    /// reflow keeps printed spaces and drops unwritten cells at the end of a
    /// line.
    ch: char,
    /// What only a few cells have: more characters in the cluster, or a
    /// hyperlink. `None` for almost every cell, which keeps every cell
    /// small. Never `Some` of an empty [`Rare`], so that equal cells compare
    /// equal.
    rare: Option<Box<Rare>>,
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
            rare: None,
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
            rare: None,
            style,
            kind,
        }
    }

    /// Make the cell part of `link`. Callers check for a link first, so the
    /// usual case of no link costs one branch at the call site and nothing
    /// here.
    pub(crate) fn set_link(&mut self, link: Arc<Hyperlink>) {
        self.rare.get_or_insert_default().link = Some(link);
    }

    /// Whether the out-of-line part, if present, holds something. An empty
    /// one would make two equal cells compare unequal.
    pub(crate) fn is_normalized(&self) -> bool {
        self.rare
            .as_deref()
            .is_none_or(|rare| !rare.cluster.is_empty() || rare.link.is_some())
    }

    /// The hyperlink the cell is part of, if any.
    pub fn link(&self) -> Option<&Hyperlink> {
        self.rare.as_deref()?.link.as_deref()
    }

    pub(crate) fn link_handle(&self) -> Option<Arc<Hyperlink>> {
        self.rare.as_deref()?.link.clone()
    }

    /// A cell with nothing written to it that keeps `style`: what is left
    /// when half of a wide character is overwritten.
    pub(crate) fn unwritten(style: Style) -> Self {
        Self {
            ch: UNWRITTEN,
            rare: None,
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
        self.rare.as_deref().map_or("", |rare| &rare.cluster)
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
        self.base() == ' ' && self.extra().is_empty() && self.kind == CellKind::Normal
    }

    /// Add a combining character to the cluster. Returns `false`, changing
    /// nothing, once the cluster is at its size limit.
    pub(crate) fn push_extra(&mut self, c: char) -> bool {
        if self.extra().len() + c.len_utf8() > MAX_CLUSTER_EXTRA_BYTES {
            return false;
        }
        self.rare.get_or_insert_default().cluster.push(c);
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
    /// Autowrap continued this line on the next at the right margin rather
    /// than the edge of the screen. Reverse wrap goes back over such a
    /// line; reflow and copying do not join it to the next, because text
    /// between margins is laid out in a column.
    pub(crate) turned: bool,
    /// What the shell said about this line with OSC 133.
    pub(crate) marks: Marks,
}

impl Row {
    pub(crate) fn blank(cols: usize, bg: Color) -> Self {
        Self {
            cells: vec![Cell::blank(bg); cols],
            wrapped: false,
            pad: false,
            turned: false,
            marks: Marks::default(),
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

    /// Whether autowrap continued this line on the next, at the edge of
    /// the screen or at the right margin.
    pub(crate) fn continues(&self) -> bool {
        self.wrapped || self.turned
    }

    /// The marks the shell put on this line with OSC 133.
    pub fn marks(&self) -> Marks {
        self.marks
    }

    /// Mark the line as ending in a line break rather than a wrap.
    pub(crate) fn clear_wrap(&mut self) {
        self.wrapped = false;
        self.pad = false;
        self.turned = false;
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

    /// Blank the wide character whose left half is at `col - 1` and right
    /// half at `col`, if there is one. Called before an edit that pulls the
    /// two columns apart and moves other cells next to them: afterwards a
    /// surviving half could sit beside half of another character and pass
    /// for a whole one, which [`Row::fix_wide`] could not tell apart.
    pub(crate) fn split_wide(&mut self, col: usize) {
        if col > 0 && col < self.cells.len() && self.cells[col].kind == CellKind::WideSpacer {
            for half in [col - 1, col] {
                let style = self.cells[half].style;
                self.cells[half] = Cell::unwritten(style);
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Cells are most of the terminal's memory: a screen and 10,000 lines of
    /// history at 120 columns is over a million of them. The rarely used
    /// parts live behind one pointer to keep the common cell this small.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn a_cell_is_forty_bytes() {
        assert_eq!(std::mem::size_of::<Cell>(), 40);
    }

    #[test]
    fn a_link_and_a_cluster_share_the_out_of_line_part() {
        let link = Arc::new(Hyperlink {
            id: LinkId::Run(1),
            uri: "http://x".into(),
        });
        let mut cell = Cell::new('e', Style::default(), CellKind::Normal);
        assert!(cell.is_normalized() && cell.link().is_none() && cell.extra().is_empty());
        cell.set_link(Arc::clone(&link));
        assert!(cell.push_extra('\u{301}'));
        assert_eq!(cell.text(), "e\u{301}");
        assert_eq!(cell.link(), Some(&*link));
        assert!(cell.is_normalized());

        // The other order gives an equal cell.
        let mut other = Cell::new('e', Style::default(), CellKind::Normal);
        assert!(other.push_extra('\u{301}'));
        other.set_link(link);
        assert_eq!(cell, other);
    }
}
