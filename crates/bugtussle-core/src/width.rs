//! How many terminal cells a character occupies.
//!
//! Programs decide where they think the cursor is using their own width
//! tables. If the terminal's table disagrees, the screen drifts into garbage,
//! so this is one of the places terminals most often go wrong.
//!
//! The table is generated at build time from the Unicode Character Database
//! files in this crate's `unicode/` directory (see `build.rs`). The rules,
//! with later rules winning over earlier ones:
//!
//! 1. Every character is **narrow** (one cell) unless a rule below says
//!    otherwise. That includes unassigned code points.
//! 2. East Asian Width `A` is **ambiguous**: one cell by default, two when
//!    the user asks for it.
//! 3. East Asian Width `W` or `F` is **wide** (two cells).
//! 4. `Emoji_Presentation` is **wide**, except the regional indicators
//!    (U+1F1E6 to U+1F1FF), which stay narrow: one alone is one cell, and
//!    the screen model makes a pair of them, a flag, two cells.
//! 5. General categories `Mn`, `Me` and `Cc` are **zero** width. So is `Cf`,
//!    except U+00AD SOFT HYPHEN and the prepended concatenation marks (such
//!    as U+0600 ARABIC NUMBER SIGN), which have visible glyphs and keep the
//!    width rules 1 to 4 give them.
//! 6. Hangul medial vowels and final consonants (`Hangul_Syllable_Type` V
//!    and T) are **zero** width: they combine with the consonant before.
//!
//! Known disagreements with the widely used `unicode-width` crate are listed
//! in `tests/data/width-vs-unicode-width.txt` and explained in
//! `docs/WIDTH.md`.
//!
//! These are widths of single characters. A grapheme cluster (a base
//! character with its combining marks, an emoji ZWJ sequence, a flag) is
//! measured by the screen model, which also applies the variation selectors
//! VS15 and VS16 using [`is_variation_base`].

include!(concat!(env!("OUT_DIR"), "/width_tables.rs"));

/// The width class of a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WidthClass {
    /// Takes no cell of its own: combining marks, format characters,
    /// controls.
    Zero = 0,
    /// One cell.
    Narrow = 1,
    /// Two cells.
    Wide = 2,
    /// East Asian "ambiguous": one cell unless configured as two.
    Ambiguous = 3,
}

impl WidthClass {
    /// The number of cells, given how ambiguous characters are configured.
    pub const fn cells(self, ambiguous_wide: bool) -> u8 {
        match self {
            Self::Zero => 0,
            Self::Narrow => 1,
            Self::Wide => 2,
            Self::Ambiguous => {
                if ambiguous_wide {
                    2
                } else {
                    1
                }
            }
        }
    }
}

/// The width class of `c`.
pub fn width_class(c: char) -> WidthClass {
    let cp = u32::from(c);
    // Printable ASCII, by far the most common input, needs no search.
    if (0x20..0x7F).contains(&cp) {
        return WidthClass::Narrow;
    }
    let index = WIDTH_RANGES.partition_point(|&(_, end, _)| end < cp);
    match WIDTH_RANGES.get(index) {
        Some(&(start, _, class)) if start <= cp => match class {
            0 => WidthClass::Zero,
            2 => WidthClass::Wide,
            3 => WidthClass::Ambiguous,
            _ => WidthClass::Narrow,
        },
        _ => WidthClass::Narrow,
    }
}

/// The number of cells `c` occupies on its own. `ambiguous_wide` selects two
/// cells for East Asian ambiguous characters.
pub fn char_width(c: char, ambiguous_wide: bool) -> u8 {
    width_class(c).cells(ambiguous_wide)
}

/// Whether Unicode registers text-style and emoji-style variation sequences
/// for `c`. After such a character, VS16 (U+FE0F) asks for the two-cell
/// emoji form and VS15 (U+FE0E) for the one-cell text form.
pub fn is_variation_base(c: char) -> bool {
    let cp = u32::from(c);
    let index = VARIATION_BASE_RANGES.partition_point(|&(_, end)| end < cp);
    matches!(VARIATION_BASE_RANGES.get(index), Some(&(start, _)) if start <= cp)
}
