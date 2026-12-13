//! Changing the rendition of what is already on the screen: DECCARA
//! (`CSI Pt;Pl;Pb;Pr;Ps.. $ r`) sets and clears attributes, DECRARA
//! (`.. $ t`) toggles them, and DECSACE (`CSI Ps * x`) says whether the
//! four numbers name a rectangle or the two ends of a stream of text.
//! Checked against xterm patch 414 (`ScrnMarkRectangle` in `screen.c`).

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{Color, Style, Underline};

/// Four lines of eight letters on a screen of 10 by 5: the last two
/// columns and the last line have never been written.
const TEXT: &str = "abcdefgh\r\nijklmnop\r\nqrstuvwx\r\nyz012345";
const RECTANGLE: &str = "\x1b[2*x";

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(10, 5);
    term.advance(TEXT.as_bytes());
    term.advance(input.as_bytes());
    term
}

/// The screen with `#` where `marked` holds for a cell's style and `.`
/// elsewhere.
fn map(term: &Terminal, marked: impl Fn(&Style) -> bool) -> Vec<String> {
    (0..5)
        .map(|row| {
            let cells = term.screen().row(row).expect("row").cells();
            cells
                .iter()
                .map(|cell| if marked(&cell.style) { '#' } else { '.' })
                .collect()
        })
        .collect()
}

fn bold(input: &str) -> Vec<String> {
    map(&term(input), |style| style.bold)
}

const NONE: [&str; 5] = [
    "..........",
    "..........",
    "..........",
    "..........",
    "..........",
];

// --- Rectangle or stream --------------------------------------------------------

#[test]
fn in_rectangle_mode_the_numbers_are_a_rectangle() {
    // esctest2: DECCARA_RectangleTests.test_DECCARA_basic
    assert_eq!(
        bold(&format!("{RECTANGLE}\x1b[2;3;3;5;1$r")),
        [
            "..........",
            "..###.....",
            "..###.....",
            "..........",
            ".........."
        ]
    );
}

#[test]
fn in_stream_mode_they_are_the_first_and_last_character() {
    // esctest2: DECCARA_StreamTests.test_DECCARA_basic. From row 2 column
    // 3 to row 3 column 5, as the text runs: the rest of the first line
    // and the start of the last. Only written cells take part.
    assert_eq!(
        bold("\x1b[2;3;3;5;1$r"),
        [
            "..........",
            "..######..",
            "#####.....",
            "..........",
            ".........."
        ]
    );
    // Lines in between are taken whole.
    assert_eq!(
        bold("\x1b[1;7;3;7;1$r"),
        [
            "......##..",
            "########..",
            "#######...",
            "..........",
            ".........."
        ]
    );
    // On one line it is the same as the rectangle.
    assert_eq!(bold("\x1b[2;3;2;5;1$r")[1], "..###.....");
}

#[test]
fn stream_is_what_the_terminal_starts_with_and_what_0_and_1_select() {
    let stream = [
        "..........",
        "..######..",
        "#####.....",
        "..........",
        "..........",
    ];
    for extent in ["", "\x1b[*x", "\x1b[0*x", "\x1b[1*x", "\x1b[2*x\x1b[1*x"] {
        assert_eq!(
            bold(&format!("{extent}\x1b[2;3;3;5;1$r")),
            stream,
            "{extent:?}"
        );
    }
}

#[test]
fn cells_never_written_are_skipped_in_a_stream_and_made_blanks_in_a_rectangle() {
    // esctest2: DECCARA_unoccupiedCells, both classes. Columns 9 and 10.
    let stream = term("\x1b[1;7;2;10;1$r");
    assert_eq!(map(&stream, |style| style.bold)[0], "......##..");
    assert!(stream.screen().row(0).expect("row 0").cells()[8].is_unwritten());

    let rectangle = term(&format!("{RECTANGLE}\x1b[1;7;2;10;1$r"));
    assert_eq!(map(&rectangle, |style| style.bold)[0], "......####");
    let cell = &rectangle.screen().row(0).expect("row 0").cells()[8];
    assert_eq!((cell.base(), cell.is_unwritten()), (' ', false));
}

#[test]
fn a_rectangle_with_no_attributes_still_writes_its_blanks() {
    // xterm's rectangle mode turns the cells nothing was written to into
    // blanks before looking at the attributes, so it does so even when
    // there are none to apply.
    let term = term(&format!("{RECTANGLE}\x1b[1;9;1;10$r"));
    assert!(!term.screen().row(0).expect("row 0").cells()[9].is_unwritten());
    assert_eq!(map(&term, |style| style.bold), NONE);
}

// --- Which attributes -------------------------------------------------------------

#[test]
fn deccara_sets_the_five_attributes_it_knows() {
    // esctest2: DECCARA_supportedAttributes
    let term = term("\x1b[1;1;1;8;1;4;5;7;8$r");
    let style = term.screen().row(0).expect("row 0").cells()[3].style;
    assert!(style.bold && style.blink && style.inverse && style.hidden);
    assert_eq!(style.underline, Underline::Single);
}

#[test]
fn deccara_clears_them_with_the_sgr_numbers_for_off() {
    let on = "\x1b[H\x1b[1;4;5;7;8mabcdefgh\x1b[m";
    for (off, cleared) in [(22, 0), (24, 1), (25, 2), (27, 3), (28, 4)] {
        let term = term(&format!("{on}\x1b[1;1;1;8;{off}$r"));
        let style = term.screen().row(0).expect("row 0").cells()[3].style;
        let attributes = [
            style.bold,
            style.underline != Underline::None,
            style.blink,
            style.inverse,
            style.hidden,
        ];
        for (index, set) in attributes.iter().enumerate() {
            assert_eq!(*set, index != cleared, "{off} and attribute {index}");
        }
    }
}

#[test]
fn deccara_0_clears_bold_underline_blink_and_inverse_and_nothing_else() {
    // esctest2: DECCARA_SGRZeroResets. xterm's "SGR mask" is those four.
    let on = "\x1b[H\x1b[1;3;4;5;7;8;9;31;42mabcdefgh\x1b[m";
    let term = term(&format!("{on}\x1b[1;1;1;8;0$r"));
    let style = term.screen().row(0).expect("row 0").cells()[3].style;
    assert!(!style.bold && !style.blink && !style.inverse);
    assert_eq!(style.underline, Underline::None);
    assert!(style.hidden && style.italic && style.strikethrough);
    assert_eq!((style.fg, style.bg), (Color::Indexed(1), Color::Indexed(2)));
}

#[test]
fn attributes_are_applied_in_the_order_given() {
    // esctest2: DECCARA_attributeSetAndReset
    assert_eq!(bold("\x1b[1;1;1;8;1;22$r"), NONE);
    assert_eq!(bold("\x1b[1;1;1;8;22;1$r")[0], "########..");
    assert_eq!(bold("\x1b[1;1;1;8;1;0$r"), NONE);
}

#[test]
fn numbers_that_are_not_one_of_these_do_nothing() {
    let numbers = "2;3;6;9;21;23;26;29;31;39;53;99";
    for operation in ["$r", "$t"] {
        // Nothing is set on plain text.
        let plain = term(&format!("\x1b[1;1;1;8;{numbers}{operation}"));
        let style = plain.screen().row(0).expect("row 0").cells()[3].style;
        assert_eq!(style, Style::default(), "{operation}");
        // And nothing is cleared from text that has everything.
        let on = "\x1b[H\x1b[1;3;4;5;7;8;9;31mabcdefgh\x1b[m";
        let before = term(on).screen().row(0).expect("row 0").cells()[3].style;
        let after = term(&format!("{on}\x1b[1;1;1;8;{numbers}{operation}"));
        let style = after.screen().row(0).expect("row 0").cells()[3].style;
        assert_eq!(style, before, "{operation}");
    }
}

#[test]
fn with_no_attribute_given_nothing_changes() {
    // xterm applies what it is given and is given nothing: not even the
    // "0" a missing parameter usually stands for.
    let on = "\x1b[H\x1b[1mabcdefgh\x1b[m";
    assert_eq!(bold(&format!("{on}\x1b[1;1;1;8$r"))[0], "########..");
    assert_eq!(bold(&format!("{on}\x1b[1;1;1;8;$r"))[0], "########..");
    // An empty place in the list is skipped; what follows it still counts.
    assert_eq!(bold("\x1b[1;1;1;8;;1$r")[0], "########..");
    // A written 0 is something.
    assert_eq!(bold(&format!("{on}\x1b[1;1;1;8;0$r")), NONE);
}

#[test]
fn setting_underline_keeps_the_kind_there_is() {
    let term = term("\x1b[H\x1b[4:3mab\x1b[mcd\x1b[1;1;1;4;4$r");
    let cells = term.screen().row(0).expect("row 0").cells();
    assert_eq!(cells[0].style.underline, Underline::Curly);
    assert_eq!(cells[2].style.underline, Underline::Single);
}

#[test]
fn the_characters_colours_and_other_attributes_stay() {
    let term = term("\x1b[H\x1b[3;35;46mab\x1b[m\x1b[1;1;1;2;1$r");
    let cell = &term.screen().row(0).expect("row 0").cells()[0];
    assert_eq!(cell.base(), 'a');
    assert!(cell.style.bold && cell.style.italic);
    assert_eq!(
        (cell.style.fg, cell.style.bg),
        (Color::Indexed(5), Color::Indexed(6))
    );
    assert_eq!(term.screen().lines()[0], "abcdefgh");
}

// --- DECRARA --------------------------------------------------------------------

#[test]
fn decrara_toggles() {
    // esctest2: DECRARA_basic. "ab" bold, "cd" not: after toggling bold on
    // all four it is the other way round.
    let on = "\x1b[H\x1b[1mab\x1b[mcd";
    assert_eq!(bold(&format!("{on}\x1b[1;1;1;4;1$t"))[0], "..##......");
    // Twice is no change.
    assert_eq!(bold(&format!("{on}\x1b[1;1;1;4;1;1$t"))[0], "##........");
}

#[test]
fn decrara_toggles_each_of_the_five() {
    // esctest2: DECRARA_supportedAttributes
    let term = term("\x1b[H\x1b[1;5mab\x1b[m\x1b[1;1;1;2;1;4;5;7;8$t");
    let style = term.screen().row(0).expect("row 0").cells()[0].style;
    assert!(!style.bold && !style.blink && style.inverse && style.hidden);
    assert_eq!(style.underline, Underline::Single);
}

#[test]
fn decrara_0_toggles_bold_underline_blink_and_inverse() {
    // esctest2: DECRARA_SGRZeroResets
    let term = term("\x1b[H\x1b[1;4;8mab\x1b[m\x1b[1;1;1;2;0$t");
    let style = term.screen().row(0).expect("row 0").cells()[0].style;
    assert!(!style.bold && style.blink && style.inverse);
    assert_eq!(style.underline, Underline::None);
    // Hidden is not one of the four.
    assert!(style.hidden);
}

#[test]
fn decrara_has_no_numbers_for_off() {
    let on = "\x1b[H\x1b[1;4;5;7;8mabcdefgh\x1b[m";
    let term = term(&format!("{on}\x1b[1;1;1;8;22;24;25;27;28$t"));
    let style = term.screen().row(0).expect("row 0").cells()[3].style;
    assert!(style.bold && style.blink && style.inverse && style.hidden);
    assert_eq!(style.underline, Underline::Single);
}

#[test]
fn toggling_underline_turns_any_kind_off_and_none_into_single() {
    let term = term("\x1b[H\x1b[4:3mab\x1b[mcd\x1b[1;1;1;4;4$t");
    let cells = term.screen().row(0).expect("row 0").cells();
    assert_eq!(cells[0].style.underline, Underline::None);
    assert_eq!(cells[2].style.underline, Underline::Single);
}

#[test]
fn decrara_follows_the_extent_too() {
    assert_eq!(
        map(&term("\x1b[2;3;3;5;7$t"), |style| style.inverse),
        [
            "..........",
            "..######..",
            "#####.....",
            "..........",
            ".........."
        ]
    );
    assert_eq!(
        map(&term(&format!("{RECTANGLE}\x1b[2;3;3;5;7$t")), |style| {
            style.inverse
        }),
        [
            "..........",
            "..###.....",
            "..###.....",
            "..........",
            ".........."
        ]
    );
}

// --- The rectangle ----------------------------------------------------------------

/// Left and right margins at columns 2 to 7, top and bottom at rows 2 to
/// 4, and origin mode.
const ORIGIN: &str = "\x1b[?69h\x1b[2;7s\x1b[2;4r\x1b[?6h";

#[test]
fn with_no_rectangle_it_is_the_whole_screen() {
    // esctest2: DECCARA_defaultArgs
    for extent in ["", RECTANGLE] {
        let map = bold(&format!("{extent}\x1b[;;;;1$r"));
        assert_eq!(&map[0][..8], "########", "{extent:?}");
        assert_eq!(&map[3][..8], "########", "{extent:?}");
    }
}

#[test]
fn a_rectangle_that_ends_before_it_starts_changes_nothing() {
    // esctest2: DECCARA_invalidRectDoesNothing. In a stream too: a last
    // column left of the first is refused even on different lines.
    for extent in ["", RECTANGLE] {
        assert_eq!(
            bold(&format!("{extent}\x1b[3;3;2;2;1$r")),
            NONE,
            "{extent:?}"
        );
        assert_eq!(
            bold(&format!("{extent}\x1b[1;7;3;2;1$r")),
            NONE,
            "{extent:?}"
        );
        assert_eq!(
            bold(&format!("{extent}\x1b[4;1;1;8;1$t")),
            NONE,
            "{extent:?}"
        );
    }
}

#[test]
fn it_is_cut_off_at_the_edge_of_the_screen() {
    // esctest2: DECCARA_overlyLargeSourceClippedToScreenSize
    assert_eq!(
        bold(&format!("{RECTANGLE}\x1b[4;7;99;99;1$r")),
        [
            "..........",
            "..........",
            "..........",
            "......####",
            "......####"
        ]
    );
}

#[test]
fn the_margins_do_not_matter_out_of_origin_mode() {
    // esctest2: DECCARA_ignoresMargins
    assert_eq!(
        bold(&format!(
            "\x1b[?69h\x1b[3;4s\x1b[2;3r{RECTANGLE}\x1b[1;1;4;2;1$r"
        )),
        [
            "##........",
            "##........",
            "##........",
            "##........",
            ".........."
        ]
    );
}

#[test]
fn in_origin_mode_the_rectangle_counts_from_the_margins_and_stays_inside() {
    // esctest2: DECCARA_respectsOriginMode, DECCARA_outsideMarginsInOriginMode
    assert_eq!(
        bold(&format!("{ORIGIN}{RECTANGLE}\x1b[1;1;2;2;1$r")),
        [
            "..........",
            ".##.......",
            ".##.......",
            "..........",
            ".........."
        ]
    );
    assert_eq!(
        bold(&format!("{ORIGIN}{RECTANGLE}\x1b[3;5;9;9;1$r")),
        [
            "..........",
            "..........",
            "..........",
            ".....##...",
            ".........."
        ]
    );
}

#[test]
fn in_origin_mode_a_stream_still_runs_along_whole_lines() {
    // The two ends are placed by the margins; between them the stream is
    // the lines of the screen, as in xterm.
    assert_eq!(
        bold(&format!("{ORIGIN}\x1b[1;3;3;3;1$r")),
        [
            "..........",
            "...#####..",
            "########..",
            "####......",
            ".........."
        ]
    );
}

#[test]
fn both_need_level_4() {
    assert_eq!(bold("\x1b[63\"p\x1b[1;1;2;2;1$r"), NONE);
    assert_eq!(bold("\x1b[63\"p\x1b[1;1;2;2;1$t"), NONE);
    assert_eq!(bold("\x1b[64\"p\x1b[1;1;1;2;1$t")[0], "##........");
}

#[test]
fn neither_moves_the_cursor_or_takes_a_pending_wrap() {
    for operation in ["\x1b[1;1;4;8;1$r", "\x1b[1;1;4;8;1$t"] {
        let mut term = term(&format!("\x1b[5;1H0123456789{operation}"));
        let cursor = term.screen().cursor();
        assert_eq!((cursor.row, cursor.col, cursor.pending_wrap), (4, 9, true));
        term.advance(b"Z");
        assert_eq!(term.screen().lines()[4], "Z", "{operation:?}");
    }
}
