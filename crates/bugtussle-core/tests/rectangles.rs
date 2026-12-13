//! The rectangle operations that write: fill (DECFRA), erase (DECERA),
//! selective erase (DECSERA) and copy (DECCRA). All arrived with the VT400
//! series, so all need conformance level 4. Checked against xterm patch
//! 414 (`ScrnFillRectangle`, `ScrnWipeRectangle`, `ScrnCopyRectangle` in
//! `screen.c`); where BugTussle differs the test says so.

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{CellKind, Color, Underline};
use proptest::prelude::*;

/// Four lines of eight letters on a screen of 10 by 5.
const TEXT: &str = "abcdefgh\r\nijklmnop\r\nqrstuvwx\r\nyz012345";

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(10, 5);
    term.advance(TEXT.as_bytes());
    term.advance(input.as_bytes());
    term
}

fn lines(input: &str) -> Vec<String> {
    term(input).screen().lines()
}

fn unchanged() -> Vec<String> {
    lines("")
}

/// Left and right margins at columns 2 to 9, top and bottom at rows 2 to
/// 4, and origin mode.
const ORIGIN: &str = "\x1b[?69h\x1b[2;9s\x1b[2;4r\x1b[?6h";

// --- DECFRA ---------------------------------------------------------------------

#[test]
fn fill_puts_the_character_in_every_cell_of_the_rectangle() {
    // esctest2: DECFRA_basic. 33 is "!"; rows 2-3, columns 3-5.
    assert_eq!(
        lines("\x1b[33;2;3;3;5$x"),
        ["abcdefgh", "ij!!!nop", "qr!!!vwx", "yz012345", ""]
    );
}

#[test]
fn fill_with_no_rectangle_fills_the_screen() {
    // esctest2: DECFRA_defaultArgs
    assert_eq!(lines("\x1b[33$x"), vec!["!".repeat(10); 5]);
}

#[test]
fn fill_with_no_character_or_zero_fills_with_spaces() {
    // esctest2: DECFRA_defaultArgsCharacterNone, DECFRA_defaultArgsCharacterZero
    for fill in ["\x1b[;1;1;1;3$x", "\x1b[0;1;1;1;3$x"] {
        let term = term(fill);
        assert_eq!(term.screen().lines()[0], "   defgh", "{fill:?}");
        // Spaces that were written, not erased cells.
        let cell = &term.screen().row(0).expect("row 0").cells()[0];
        assert_eq!((cell.base(), cell.is_unwritten()), (' ', false));
    }
}

#[test]
fn fill_with_no_parameters_at_all_fills_the_screen_with_spaces() {
    // esctest2: DECFRA_defaultArgsCharacterNone sends exactly this.
    let term = term("\x1b[$x");
    assert_eq!(term.screen().lines(), ["", "", "", "", ""]);
    let cell = &term.screen().row(4).expect("row 4").cells()[9];
    assert_eq!((cell.base(), cell.is_unwritten()), (' ', false));
}

#[test]
fn fill_accepts_printable_ascii_latin_1_and_wider_single_cell_characters() {
    assert_eq!(lines("\x1b[126;1;1;1;2$x")[0], "~~cdefgh");
    assert_eq!(lines("\x1b[233;1;1;1;2$x")[0], "\u{e9}\u{e9}cdefgh");
    assert_eq!(lines("\x1b[9472;1;1;1;2$x")[0], "\u{2500}\u{2500}cdefgh");
}

#[test]
fn fill_refuses_what_cannot_fill_a_cell() {
    // Controls (C0, DEL, C1), a combining mark, a zero-width space, a
    // two-cell character, and a number that is not a character.
    for code in [7, 27, 31, 127, 128, 159, 769, 8203, 19990, 55296] {
        let fill = format!("\x1b[{code};1;1;2;2$x");
        assert_eq!(lines(&fill), unchanged(), "{code}");
    }
}

#[test]
fn fill_with_a_rectangle_that_ends_before_it_starts_does_nothing() {
    // esctest2: DECFRA_invalidRectDoesNothing
    assert_eq!(lines("\x1b[33;3;3;2;2$x"), unchanged());
    assert_eq!(lines("\x1b[33;2;5;3;4$x"), unchanged());
    // However far apart the edges are, and for every operation.
    assert_eq!(lines("\x1b[33;1;7;4;2$x"), unchanged());
    assert_eq!(lines("\x1b[33;4;1;1;8$x"), unchanged());
    for operation in ["$z", "${", ";1;1;1;1$v"] {
        assert_eq!(lines(&format!("\x1b[1;7;4;2{operation}")), unchanged());
        assert_eq!(lines(&format!("\x1b[4;1;1;8{operation}")), unchanged());
    }
}

#[test]
fn fill_is_cut_off_at_the_edge_of_the_screen() {
    // esctest2: DECFRA_overlyLargeSourceClippedToScreenSize
    assert_eq!(
        lines("\x1b[33;4;8;99;99$x"),
        [
            "abcdefgh",
            "ijklmnop",
            "qrstuvwx",
            "yz01234!!!",
            "       !!!"
        ]
    );
}

#[test]
fn fill_ignores_the_margins_out_of_origin_mode() {
    // esctest2: DECFRA_ignoresMargins
    assert_eq!(
        lines("\x1b[?69h\x1b[3;4s\x1b[2;3r\x1b[33;1;1;4;2$x"),
        ["!!cdefgh", "!!klmnop", "!!stuvwx", "!!012345", ""]
    );
}

#[test]
fn in_origin_mode_fill_counts_from_the_margins_and_stays_inside_them() {
    // esctest2: DECFRA_respectsOriginMode, DECFRA_outsideMarginsInOriginMode
    assert_eq!(
        lines(&format!("{ORIGIN}\x1b[33;1;1;2;2$x")),
        ["abcdefgh", "i!!lmnop", "q!!tuvwx", "yz012345", ""]
    );
    // Rows 3 to 9 of the margins: there are only three, so only the last
    // is filled, and only as far as the right margin.
    assert_eq!(
        lines(&format!("{ORIGIN}\x1b[33;3;7;9;99$x")),
        ["abcdefgh", "ijklmnop", "qrstuvwx", "yz01234!!", ""]
    );
    // With no rectangle, the margins are the rectangle.
    assert_eq!(
        lines(&format!("{ORIGIN}\x1b[33$x")),
        ["abcdefgh", "i!!!!!!!!", "q!!!!!!!!", "y!!!!!!!!", ""]
    );
}

#[test]
fn fill_does_not_move_the_cursor_or_take_a_pending_wrap() {
    // esctest2: DECFRA_cursorDoesNotMove
    let mut term = term("\x1b[3;4H\x1b[33;2;2;4;4$x");
    let cursor = term.screen().cursor();
    assert_eq!((cursor.row, cursor.col), (2, 3));
    term.advance(b"\x1b[5;1H0123456789\x1b[33;1;1;1;1$xZ");
    // The wrap that was pending is still taken: "Z" goes to a new line.
    assert_eq!(term.screen().lines()[3], "0123456789");
    assert_eq!(term.screen().lines()[4], "Z");
}

#[test]
fn fill_needs_level_4() {
    assert_eq!(lines("\x1b[63\"p\x1b[33;1;1;2;2$x"), unchanged());
    assert_eq!(lines("\x1b[64\"p\x1b[33;1;1;1;2$x")[0], "!!cdefgh");
}

#[test]
fn fill_uses_the_pens_rendition() {
    let term = term("\x1b[1;4;7m\x1b[1\"q\x1b[33;1;1;1;1$x");
    let style = term.screen().row(0).expect("row 0").cells()[0].style;
    assert!(style.bold && style.inverse && style.protected);
    assert_eq!(style.underline, Underline::Single);
    // And only in the rectangle.
    let beside = term.screen().row(0).expect("row 0").cells()[1].style;
    assert!(!beside.bold && !beside.protected);
}

#[test]
fn fill_takes_the_pens_colours_when_it_has_any_and_else_keeps_the_cells() {
    // Text on red, then a fill with a default pen: xterm leaves the
    // colours of the cells alone.
    let kept = term("\x1b[H\x1b[32;41mab\x1b[m\x1b[33;1;1;1;2$x");
    let style = kept.screen().row(0).expect("row 0").cells()[0].style;
    assert_eq!((style.fg, style.bg), (Color::Indexed(2), Color::Indexed(1)));
    // A pen with a colour replaces both.
    let taken = term("\x1b[H\x1b[32;41mab\x1b[m\x1b[34m\x1b[33;1;1;1;2$x");
    let style = taken.screen().row(0).expect("row 0").cells()[0].style;
    assert_eq!((style.fg, style.bg), (Color::Indexed(4), Color::Default));
    let taken = term("\x1b[H\x1b[32;41mab\x1b[m\x1b[45m\x1b[33;1;1;1;2$x");
    let style = taken.screen().row(0).expect("row 0").cells()[0].style;
    assert_eq!((style.fg, style.bg), (Color::Default, Color::Indexed(5)));
}

#[test]
fn fill_over_half_a_wide_character_blanks_the_other_half() {
    // A two-cell character in columns 2-3 and one in 5-6.
    let wide = "\x1b[H\x1b[2K-\u{4e16}-\u{754c}-";
    assert_eq!(lines(wide)[0], "-\u{4e16}-\u{754c}-");
    // Filling columns 3 to 5 cuts both.
    assert_eq!(lines(&format!("{wide}\x1b[33;1;3;1;5$x"))[0], "- !!! -");
    // Filling exactly a whole one cuts nothing.
    assert_eq!(
        lines(&format!("{wide}\x1b[33;1;2;1;3$x"))[0],
        "-!!-\u{754c}-"
    );
}

// --- DECERA ---------------------------------------------------------------------

#[test]
fn erase_rectangle_erases_the_cells() {
    // esctest2: DECERA_basic, DECERA_defaultArgs
    assert_eq!(
        lines("\x1b[2;3;3;5$z"),
        ["abcdefgh", "ij   nop", "qr   vwx", "yz012345", ""]
    );
    assert_eq!(lines("\x1b[$z"), ["", "", "", "", ""]);
}

#[test]
fn erase_rectangle_leaves_erased_cells_in_the_pens_background() {
    // xterm fills with spaces in the pen's rendition and leaves the cells'
    // colours when the pen has none. BugTussle erases as ED does: nothing
    // written, no rendition, the pen's background.
    let term = term("\x1b[1;4;45m\x1b[1;1;1;2$z");
    let cell = &term.screen().row(0).expect("row 0").cells()[0];
    assert!(cell.is_unwritten());
    assert!(!cell.style.bold);
    assert_eq!(cell.style.underline, Underline::None);
    assert_eq!(cell.style.bg, Color::Indexed(5));
}

#[test]
fn erase_rectangle_takes_protected_characters_of_either_kind() {
    assert_eq!(lines("\x1b[H\x1b[1\"qAB\x1b[0\"q\x1b[1;1;1;8$z")[0], "");
    assert_eq!(lines("\x1b[H\x1bVAB\x1bW\x1b[1;1;1;8$z")[0], "");
}

#[test]
fn erase_rectangle_follows_the_same_rules_for_its_rectangle() {
    // esctest2: DECERA_respectsOriginMode, _ignoresMargins,
    // _overlyLargeSourceClippedToScreenSize, _invalidRectDoesNothing
    assert_eq!(
        lines(&format!("{ORIGIN}\x1b[1;1;2;2$z")),
        ["abcdefgh", "i  lmnop", "q  tuvwx", "yz012345", ""]
    );
    assert_eq!(
        lines("\x1b[?69h\x1b[3;4s\x1b[2;3r\x1b[1;1;4;2$z"),
        ["  cdefgh", "  klmnop", "  stuvwx", "  012345", ""]
    );
    assert_eq!(lines("\x1b[4;3;99;99$z")[3], "yz");
    assert_eq!(lines("\x1b[3;3;2;2$z"), unchanged());
    assert_eq!(lines("\x1b[63\"p\x1b[$z"), unchanged());
}

// --- DECSERA --------------------------------------------------------------------

/// The second and fourth lines protected the DEC way.
const PROTECTED: &str = "\x1b[H\x1b[0\"qabcdefgh\r\n\x1b[1\"qijklmnop\r\n\x1b[0\"qqrstuvwx\r\n\x1b[1\"qyz012345\x1b[0\"q";

#[test]
fn selective_erase_rectangle_leaves_dec_protected_characters() {
    // esctest2: DECSERA_basic
    assert_eq!(
        lines(&format!("{PROTECTED}\x1b[1;3;4;5${{")),
        ["ab   fgh", "ijklmnop", "qr   vwx", "yz012345", ""]
    );
    // esctest2: DECSERA_defaultArgs
    assert_eq!(
        lines(&format!("{PROTECTED}\x1b[${{")),
        ["", "ijklmnop", "", "yz012345", ""]
    );
}

#[test]
fn selective_erase_rectangle_takes_iso_protected_characters() {
    // esctest2: DECSERA_doesNotRespectISOProtect. Unlike DECSED and
    // DECSEL, this one looks only for the DEC kind.
    assert_eq!(lines("\x1b[H\x1b[2Ka\x1bVb\x1bW\x1b[1;1;1;2${")[0], "");
    // And with nothing protected it erases everything in the rectangle.
    assert_eq!(lines("\x1b[1;1;1;3${")[0], "   defgh");
}

#[test]
fn selective_erase_rectangle_leaves_the_rendition() {
    // What is erased becomes a space and keeps how it was drawn, as on a
    // VT and in xterm.
    let term = term("\x1b[H\x1b[1;41mab\x1b[m\x1b[1;1;1;1${");
    let cell = &term.screen().row(0).expect("row 0").cells()[0];
    assert_eq!((cell.base(), cell.is_unwritten()), (' ', false));
    assert!(cell.style.bold);
    assert_eq!(cell.style.bg, Color::Indexed(1));
}

#[test]
fn selective_erase_rectangle_and_wide_characters() {
    let wide = "\x1b[H\x1b[2K-\u{4e16}-\u{754c}-";
    // Cut at both edges: both characters go, whole.
    assert_eq!(lines(&format!("{wide}\x1b[1;3;1;5${{"))[0], "-     -");
    // A protected one that the edge cuts stays whole.
    let guarded = "\x1b[H\x1b[2K-\x1b[1\"q\u{4e16}\x1b[0\"q-\u{754c}-";
    assert_eq!(
        lines(&format!("{guarded}\x1b[1;3;1;5${{"))[0],
        "-\u{4e16}   -"
    );
}

#[test]
fn selective_erase_rectangle_follows_the_same_rules_for_its_rectangle() {
    // esctest2: DECSERA_respectsOriginMode, _ignoresMargins,
    // _overlyLargeSourceClippedToScreenSize
    assert_eq!(
        lines(&format!("{ORIGIN}\x1b[1;1;2;2${{")),
        ["abcdefgh", "i  lmnop", "q  tuvwx", "yz012345", ""]
    );
    assert_eq!(lines("\x1b[?69h\x1b[3;4s\x1b[1;1;1;2${")[0], "  cdefgh");
    assert_eq!(lines("\x1b[4;3;99;99${")[3], "yz");
    assert_eq!(lines("\x1b[3;3;2;2${"), unchanged());
    assert_eq!(lines("\x1b[63\"p\x1b[${"), unchanged());
}

// --- DECCRA ---------------------------------------------------------------------

#[test]
fn copy_puts_the_source_at_the_destination() {
    // esctest2: DECCRA_nonOverlappingSourceAndDest. Rows 1-2, columns 2-4,
    // to row 3, column 6.
    assert_eq!(
        lines("\x1b[1;2;2;4;1;3;6;1$v"),
        ["abcdefgh", "ijklmnop", "qrstubcd", "yz012jkl", ""]
    );
}

#[test]
fn copy_onto_itself_reads_everything_before_writing_anything() {
    // esctest2: DECCRA_overlappingSourceAndDest. Down and right by one.
    assert_eq!(
        lines("\x1b[1;1;3;3;1;2;2;1$v"),
        ["abcdefgh", "iabcmnop", "qijkuvwx", "yqrs2345", ""]
    );
    // Up and left by one.
    assert_eq!(
        lines("\x1b[2;2;4;4;1;1;1;1$v"),
        ["jkldefgh", "rstlmnop", "z01tuvwx", "yz012345", ""]
    );
}

#[test]
fn copy_with_no_destination_goes_to_the_top_left() {
    // esctest2: DECCRA_defaultValuesInDest
    assert_eq!(lines("\x1b[2;2;3;3;1$v")[0..2], ["jkcdefgh", "rsklmnop"]);
}

#[test]
fn copy_with_no_source_copies_the_screen() {
    // esctest2: DECCRA_defaultValuesInSource has the far edges given.
    assert_eq!(
        lines("\x1b[;;2;2;1;4;7;1$v"),
        ["abcdefgh", "ijklmnop", "qrstuvwx", "yz0123ab", "      ij"]
    );
    // All four left out: the whole screen, moved down one and right two,
    // loses what falls off.
    assert_eq!(
        lines("\x1b[;;;;1;2;3;1$v"),
        [
            "abcdefgh",
            "ijabcdefgh",
            "qrijklmnop",
            "yzqrstuvwx",
            "  yz012345"
        ]
    );
}

#[test]
fn copy_is_cut_off_at_the_edge_of_the_screen() {
    // esctest2: DECCRA_destinationPartiallyOffscreen,
    // DECCRA_overlyLargeSourceClippedToScreenSize
    assert_eq!(
        lines("\x1b[2;2;4;4;1;4;9;1$v"),
        [
            "abcdefgh",
            "ijklmnop",
            "qrstuvwx",
            "yz012345jk",
            "        rs"
        ]
    );
    assert_eq!(lines("\x1b[4;7;99;99;1;1;1;1$v")[0], "45  efgh");
}

#[test]
fn copy_copies_cells_that_were_never_written_as_they_are() {
    // The last two columns hold nothing; copying them erases.
    let term = term("\x1b[1;9;1;10;1;1;1;1$v");
    assert_eq!(term.screen().lines()[0], "  cdefgh");
    assert!(term.screen().row(0).expect("row 0").cells()[0].is_unwritten());
}

#[test]
fn copy_takes_rendition_and_protection_along() {
    let term = term("\x1b[H\x1b[1;31m\x1b[1\"qa\x1b[m\x1b[0\"q\x1b[1;1;1;1;1;5;5;1$v");
    let cell = &term.screen().row(4).expect("row 4").cells()[4];
    assert_eq!(cell.base(), 'a');
    assert!(cell.style.bold && cell.style.protected);
    assert_eq!(cell.style.fg, Color::Indexed(1));
}

#[test]
fn copy_ignores_the_page_numbers() {
    assert_eq!(lines("\x1b[1;1;1;2;7;2;1;9$v")[1], "abklmnop");
    assert_eq!(lines("\x1b[1;1;1;2;;2;1$v")[1], "abklmnop");
}

#[test]
fn copy_with_a_bad_source_does_nothing() {
    // esctest2: DECCRA_invalidSourceRectDoesNothing
    assert_eq!(lines("\x1b[2;2;1;1;1;3;3;1$v"), unchanged());
    assert_eq!(lines("\x1b[63\"p\x1b[1;1;2;2;1;3;3;1$v"), unchanged());
}

#[test]
fn copy_ignores_the_margins_out_of_origin_mode() {
    // esctest2: DECCRA_ignoresMargins
    assert_eq!(
        lines("\x1b[?69h\x1b[3;4s\x1b[2;3r\x1b[1;1;1;2;1;4;7;1$v")[3],
        "yz0123ab"
    );
}

#[test]
fn in_origin_mode_copy_counts_from_the_margins_and_stays_inside_them() {
    // esctest2: DECCRA_respectsOriginMode. Margins from row 2, column 2:
    // "jk" and "rs" go two down and four right.
    assert_eq!(
        lines(&format!("{ORIGIN}\x1b[1;1;2;2;1;3;5;1$v")),
        ["abcdefgh", "ijklmnop", "qrstuvwx", "yz012jk5", ""]
    );
    // The second copied line would be below the bottom margin and the
    // third column right of the right margin: neither is written.
    assert_eq!(
        lines(&format!("{ORIGIN}\x1b[1;1;2;3;1;3;7;1$v")),
        ["abcdefgh", "ijklmnop", "qrstuvwx", "yz01234jk", ""]
    );
}

#[test]
fn copy_and_wide_characters() {
    let wide = "\x1b[H\x1b[2K-\u{4e16}-\u{754c}-";
    // A whole one copies whole.
    assert_eq!(
        lines(&format!("{wide}\x1b[1;2;1;3;1;2;1;1$v"))[1],
        "\u{4e16}klmnop"
    );
    // Half of one at the edge of the source copies as a blank.
    assert_eq!(
        lines(&format!("{wide}\x1b[1;3;1;4;1;2;1;1$v"))[1],
        " -klmnop"
    );
    assert_eq!(
        lines(&format!("{wide}\x1b[1;1;1;2;1;2;1;1$v"))[1],
        "- klmnop"
    );
    // Writing over half of one blanks the other half.
    assert_eq!(
        lines(&format!("{wide}\x1b[2;1;2;1;1;1;3;1$v"))[0],
        "- i-\u{754c}-"
    );
    assert_eq!(
        lines(&format!("{wide}\x1b[2;1;2;1;1;1;2;1$v"))[0],
        "-i -\u{754c}-"
    );
}

#[test]
fn nothing_here_moves_the_cursor() {
    // esctest2: DECERA_cursorDoesNotMove, DECSERA_cursorDoesNotMove
    for operation in ["\x1b[2;2;4;4$z", "\x1b[2;2;4;4${", "\x1b[1;1;2;2;1;3;3;1$v"] {
        let term = term(&format!("\x1b[3;4H{operation}"));
        let cursor = term.screen().cursor();
        assert_eq!((cursor.row, cursor.col), (2, 3), "{operation:?}");
    }
}

// --- DECSACE --------------------------------------------------------------------

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

#[test]
fn the_attribute_change_extent_is_kept_and_reported() {
    // esctest2: DECRQSS_DECSACE
    let mut term = term("");
    let ask = "\x1bP$q*x\x1b\\";
    assert_eq!(replies(&mut term, ask), "\x1bP1$r0*x\x1b\\");
    assert_eq!(
        replies(&mut term, &format!("\x1b[2*x{ask}")),
        "\x1bP1$r2*x\x1b\\"
    );
    assert_eq!(
        replies(&mut term, &format!("\x1b[1*x{ask}")),
        "\x1bP1$r1*x\x1b\\"
    );
    assert_eq!(
        replies(&mut term, &format!("\x1b[2*x\x1b[*x{ask}")),
        "\x1bP1$r0*x\x1b\\"
    );
    // A value that is not an extent changes nothing.
    assert_eq!(
        replies(&mut term, &format!("\x1b[2*x\x1b[3*x{ask}")),
        "\x1bP1$r2*x\x1b\\"
    );
}

#[test]
fn the_extent_survives_a_soft_reset_and_not_a_full_one() {
    // As in xterm.
    let mut term = term("\x1b[2*x\x1b[!p");
    let ask = "\x1bP$q*x\x1b\\";
    assert_eq!(replies(&mut term, ask), "\x1bP1$r2*x\x1b\\");
    assert_eq!(
        replies(&mut term, &format!("\x1bc{ask}")),
        "\x1bP1$r0*x\x1b\\"
    );
}

// --- Whatever is asked ------------------------------------------------------------

/// One rectangle operation with any numbers at all.
fn operation() -> impl Strategy<Value = String> {
    let numbers = prop::collection::vec(0u16..14, 0..9);
    (numbers, 0usize..4).prop_map(|(numbers, which)| {
        let list: Vec<String> = numbers.iter().map(u16::to_string).collect();
        let list = list.join(";");
        match which {
            // 9472 is a box-drawing line: a fill character past Latin-1.
            0 => format!("\x1b[9472;{list}$x"),
            1 => format!("\x1b[{list}$z"),
            2 => format!("\x1b[{list}${{"),
            _ => format!("\x1b[{list}$v"),
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(800))]

    /// Whatever rectangles are filled, erased and copied, with or without
    /// margins, origin mode and protection, every two-cell character on
    /// the screen stays whole or goes whole, and nothing moves the cursor.
    #[test]
    fn wide_characters_stay_whole(
        operations in prop::collection::vec(operation(), 1..12),
        origin in any::<bool>(),
        protect in any::<bool>(),
    ) {
        let mut term = Terminal::new(10, 5);
        // Wide and narrow characters at every alignment.
        if protect {
            term.advance(b"\x1b[1\"q");
        }
        term.advance(
            "\u{4e16}\u{754c}a\u{4e16}b\u{754c}\r\na\u{4e16}\u{754c}b\u{4e16}c\r\n\u{4e16}a\u{754c}\u{4e16}\u{754c}\r\nab\u{4e16}cd\u{754c}e\r\n\u{754c}\u{4e16}\u{754c}\u{4e16}\u{754c}\x1b[0\"q"
                .as_bytes(),
        );
        if origin {
            term.advance(b"\x1b[?69h\x1b[2;8s\x1b[2;4r\x1b[?6h");
        }
        term.advance(b"\x1b[2;3H");
        let before = term.screen().cursor();
        for operation in &operations {
            term.advance(operation.as_bytes());
        }
        prop_assert_eq!(term.screen().cursor(), before);
        for index in 0..5 {
            let cells = term.screen().row(index).expect("row").cells();
            prop_assert_eq!(cells.len(), 10);
            for (col, cell) in cells.iter().enumerate() {
                let next = cells.get(col + 1).map(|cell| cell.kind);
                let previous = col.checked_sub(1).map(|col| cells[col].kind);
                match cell.kind {
                    CellKind::Normal => {}
                    CellKind::Wide => prop_assert_eq!(
                        next, Some(CellKind::WideSpacer), "row {} column {}", index, col
                    ),
                    CellKind::WideSpacer => prop_assert_eq!(
                        previous, Some(CellKind::Wide), "row {} column {}", index, col
                    ),
                }
            }
        }
    }
}
