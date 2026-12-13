//! DECRQCRA, the checksum of a rectangle, and XTCHECKSUM, which selects how
//! it is formed. The expected values follow xterm patch 414
//! (`xtermCheckRect` in `screen.c`).

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{
    CHECKSUM_NO_ATTRIBUTES, CHECKSUM_NO_TRIM, CHECKSUM_POSITIVE, CHECKSUM_UNWRITTEN,
    CHECKSUM_WHOLE_CHARACTER, CellKind,
};
use proptest::prelude::*;

/// The form esctest2 asks xterm to be configured with (`checksumExtension:
/// 23`): every cell's character code, blanks as spaces, nothing negated.
const PLAIN: u8 =
    CHECKSUM_POSITIVE | CHECKSUM_NO_ATTRIBUTES | CHECKSUM_NO_TRIM | CHECKSUM_WHOLE_CHARACTER;

/// A 10x4 terminal that answers checksum requests.
fn terminal() -> Terminal {
    let mut term = Terminal::new(10, 4);
    term.screen_mut().set_checksum_reports(true);
    term
}

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

/// Feed `input`, then ask for the checksum of the rectangle `rect` (given
/// as the parameters `top;left;bottom;right`) and return the four digits.
fn sum(term: &mut Terminal, input: &str, rect: &str) -> String {
    let reply = replies(term, &format!("{input}\x1b[1;1;{rect}*y"));
    let digits = reply
        .strip_prefix("\x1bP1!~")
        .and_then(|rest| rest.strip_suffix("\x1b\\"))
        .unwrap_or_else(|| panic!("not a checksum report: {reply:?}"));
    assert_eq!(digits.len(), 4, "{reply:?}");
    digits.to_owned()
}

/// The 16 bits a DEC terminal reports for a sum: negated.
fn negated(value: u32) -> String {
    format!("{:04X}", value.wrapping_neg() & 0xFFFF)
}

// --- Permission ---------------------------------------------------------------

#[test]
fn checksums_are_not_reported_unless_the_application_allows_it() {
    // A one-cell checksum is that cell's character: the report reads the
    // screen back. xterm leaves it off by default as well.
    let mut term = Terminal::new(10, 4);
    assert!(!term.screen().checksum_reports());
    assert_eq!(replies(&mut term, "secret\x1b[1;1;1;1;1;1*y"), "");
    term.screen_mut().set_checksum_reports(true);
    assert_eq!(
        replies(&mut term, "\x1b[1;1;1;1;1;1*y"),
        "\x1bP1!~FF8D\x1b\\"
    );
    term.screen_mut().set_checksum_reports(false);
    assert_eq!(replies(&mut term, "\x1b[1;1;1;1;1;1*y"), "");
}

#[test]
fn a_full_reset_does_not_grant_or_remove_the_permission() {
    let mut term = terminal();
    assert_eq!(
        replies(&mut term, "\x1bc\x1b[7;1;1;1;1;1*y"),
        "\x1bP7!~0000\x1b\\"
    );
    let mut term = Terminal::new(10, 4);
    assert_eq!(replies(&mut term, "\x1bc\x1b[7;1;1;1;1;1*y"), "");
}

// --- The report ---------------------------------------------------------------

#[test]
fn the_report_carries_the_request_id_and_four_hex_digits() {
    let mut term = terminal();
    assert_eq!(
        replies(&mut term, "a\x1b[42;1;1;1;1;1*y"),
        "\x1bP42!~FF9F\x1b\\"
    );
    assert_eq!(
        replies(&mut term, "\x1b[65535;1;1;1;1;1*y"),
        "\x1bP65535!~FF9F\x1b\\"
    );
    // No id at all is id 0.
    assert_eq!(
        replies(&mut term, "\x1b[;1;1;1;1;1*y"),
        "\x1bP0!~FF9F\x1b\\"
    );
}

#[test]
fn a_cell_reports_its_character_negated() {
    let mut term = terminal();
    assert_eq!(sum(&mut term, "a", "1;1;1;1"), negated(0x61));
    assert_eq!(sum(&mut term, "~", "1;2;1;2"), negated(0x7E));
}

#[test]
fn a_rectangle_reports_the_sum_of_its_cells() {
    let mut term = terminal();
    let text = "abc\r\ndef";
    assert_eq!(sum(&mut term, text, "1;1;1;3"), negated(0x61 + 0x62 + 0x63));
    assert_eq!(
        sum(&mut term, "", "1;2;2;3"),
        negated(0x62 + 0x63 + 0x65 + 0x66)
    );
    assert_eq!(sum(&mut term, "", "2;1;2;1"), negated(0x64));
    // The cursor does not matter and is not moved.
    let cursor = term.screen().cursor();
    assert_eq!((cursor.row, cursor.col), (1, 3));
}

#[test]
fn cells_nothing_was_written_to_are_left_out_but_printed_spaces_count() {
    let mut term = terminal();
    assert_eq!(sum(&mut term, "", "1;1;4;10"), "0000");
    assert_eq!(
        sum(&mut term, "a b", "1;1;1;3"),
        negated(0x61 + 0x20 + 0x62)
    );
    assert_eq!(sum(&mut term, "", "1;2;1;2"), negated(0x20));
    // Erasing puts a cell back to "nothing written".
    assert_eq!(sum(&mut term, "\x1b[2K", "1;1;1;3"), "0000");
}

#[test]
fn the_video_attributes_are_added_to_the_character() {
    for (sgr, bits) in [
        ("1", 0x80),
        ("5", 0x40),
        ("7", 0x20),
        ("4", 0x10),
        ("4:3", 0x10),
        ("21", 0x10),
        ("8", 0x08),
        ("1;4;5;7;8", 0xF8),
        // These have no place in DEC's sum.
        ("2", 0),
        ("3", 0),
        ("9", 0),
        ("53", 0),
        ("31;42", 0),
    ] {
        let mut term = terminal();
        let input = format!("\x1b[{sgr}ma");
        assert_eq!(
            sum(&mut term, &input, "1;1;1;1"),
            negated(0x61 + bits),
            "SGR {sgr}"
        );
    }
}

#[test]
fn characters_are_cut_down_to_seven_bits_and_others_count_as_escape() {
    for (text, value) in [
        ("\u{e9}", 0x69),   // é: Latin-1, low seven bits
        ("\u{a0}", 0x1B),   // no-break space
        ("\u{ff}", 0x00),   // ÿ
        ("\u{3b1}", 0x1B),  // α: outside Latin-1
        ("\u{65e5}", 0x1B), // 日, first half
    ] {
        let mut term = terminal();
        assert_eq!(sum(&mut term, text, "1;1;1;1"), negated(value), "{text:?}");
    }
}

#[test]
fn both_halves_of_a_wide_character_count_as_escape() {
    let mut term = terminal();
    assert_eq!(sum(&mut term, "\u{65e5}", "1;1;1;2"), negated(0x1B + 0x1B));
    assert_eq!(
        term.screen().cell(0, 1).map(|cell| cell.kind),
        Some(CellKind::WideSpacer)
    );
    assert_eq!(sum(&mut term, "", "1;2;1;2"), negated(0x1B));
}

#[test]
fn line_drawing_characters_count_as_escape() {
    // Known difference: xterm remembers the byte the program sent and
    // reports that (0x71 for this one). We keep the character it became.
    let mut term = terminal();
    assert_eq!(sum(&mut term, "\x1b(0q", "1;1;1;1"), negated(0x1B));
}

#[test]
fn combining_characters_are_not_in_dec_sums() {
    // xterm adds them to a total it then discards when trimming blanks,
    // which the DEC form always does.
    let mut term = terminal();
    assert_eq!(sum(&mut term, "e\u{301}", "1;1;1;1"), negated(0x65));
}

// --- The rectangle ------------------------------------------------------------

#[test]
fn missing_edges_default_to_the_edges_of_the_screen() {
    let mut term = terminal();
    let text = "ab\r\ncd\x1b[4;10Hz";
    let whole = negated(0x61 + 0x62 + 0x63 + 0x64 + 0x7A);
    assert_eq!(sum(&mut term, text, "1;1;4;10"), whole);
    for request in [
        "\x1b[1;1*y",
        "\x1b[1;1;0;0;0;0*y",
        "\x1b[1;1;;;;*y",
        "\x1b[1;1;1;1;4;10;99*y",
    ] {
        assert_eq!(
            replies(&mut term, request),
            format!("\x1bP1!~{whole}\x1b\\"),
            "{request:?}"
        );
    }
    // Only the bottom given: rows 1 to 1.
    assert_eq!(
        replies(&mut term, "\x1b[1;1;;;1*y"),
        format!("\x1bP1!~{}\x1b\\", negated(0x61 + 0x62))
    );
    // Only the left given: columns 2 to 10.
    assert_eq!(
        replies(&mut term, "\x1b[1;1;;2*y"),
        format!("\x1bP1!~{}\x1b\\", negated(0x62 + 0x64 + 0x7A))
    );
}

#[test]
fn with_two_parameters_or_fewer_they_are_read_as_the_top_and_left() {
    // xterm only skips the id and page when a rectangle follows them.
    let mut term = terminal();
    let text = "ab\r\ncd";
    assert_eq!(
        replies(&mut term, &format!("{text}\x1b[2;2*y")),
        format!("\x1bP2!~{}\x1b\\", negated(0x64))
    );
    assert_eq!(
        replies(&mut term, "\x1b[2*y"),
        format!("\x1bP2!~{}\x1b\\", negated(0x63 + 0x64))
    );
    assert_eq!(
        replies(&mut term, "\x1b[*y"),
        format!("\x1bP0!~{}\x1b\\", negated(0x61 + 0x62 + 0x63 + 0x64))
    );
}

#[test]
fn edges_beyond_the_screen_are_pulled_in() {
    let mut term = terminal();
    let text = "\x1b[4;10Hz";
    assert_eq!(sum(&mut term, text, "4;10;99;99"), negated(0x7A));
    assert_eq!(sum(&mut term, "", "99;99;99;99"), negated(0x7A));
    assert_eq!(sum(&mut term, "", "1;1;65535;65535"), negated(0x7A));
}

#[test]
fn a_rectangle_that_ends_before_it_starts_sums_to_nothing() {
    let mut term = terminal();
    let text = "ab\r\ncd";
    assert_eq!(sum(&mut term, text, "2;1;1;2"), "0000");
    assert_eq!(sum(&mut term, "", "1;2;2;1"), "0000");
    // One row and one column are fine.
    assert_eq!(sum(&mut term, "", "2;2;2;2"), negated(0x64));
}

#[test]
fn in_origin_mode_the_rectangle_is_counted_from_the_margins() {
    let mut term = Terminal::new(10, 6);
    term.screen_mut().set_checksum_reports(true);
    // Rows 1-6 hold a-f in column 1, A-F in column 4.
    let mut text = String::new();
    for (row, (lower, upper)) in ('a'..='f').zip('A'..='F').enumerate() {
        text.push_str(&format!(
            "\x1b[{};1H{lower}\x1b[{};4H{upper}",
            row + 1,
            row + 1
        ));
    }
    // Scroll region rows 3-5, left and right margins columns 4-8, origin.
    text.push_str("\x1b[3;5r\x1b[?69h\x1b[4;8s\x1b[?6h");
    // Row 1, column 1 of the margins is row 3, column 4 of the screen.
    assert_eq!(sum(&mut term, &text, "1;1;1;1"), negated(u32::from('C')));
    assert_eq!(
        sum(&mut term, "", "2;1;3;1"),
        negated(u32::from('D') + u32::from('E'))
    );
    // The far edges default to the margins' too: in origin mode the
    // margins are all the rectangle can reach (xterm's `getMaxRow` and
    // `getMaxCol`), so the "F" on row 6 is not in it.
    assert_eq!(
        replies(&mut term, "\x1b[1;1*y"),
        format!(
            "\x1bP1!~{}\x1b\\",
            negated("CDE".chars().map(u32::from).sum())
        )
    );
    // So do the near edges, and with every edge left out the rectangle is
    // the margins.
    assert_eq!(
        replies(&mut term, "\x1b[1;1;;;;*y"),
        format!(
            "\x1bP1!~{}\x1b\\",
            negated("CDE".chars().map(u32::from).sum())
        )
    );
    // An edge past the margins is pulled in to them: row 4 of the margins
    // would be row 6 of the screen, and becomes row 5.
    assert_eq!(sum(&mut term, "", "4;1;9;9"), negated(u32::from('E')));
    // Out of origin mode the same numbers mean the screen again.
    assert_eq!(
        sum(&mut term, "\x1b[?6l", "1;1;1;1"),
        negated(u32::from('a'))
    );
}

#[test]
fn the_alternate_screen_is_the_one_summed_while_it_shows() {
    let mut term = terminal();
    assert_eq!(
        sum(&mut term, "p\x1b[?1049h\x1b[Hq", "1;1;1;1"),
        negated(u32::from('q'))
    );
    assert_eq!(
        sum(&mut term, "\x1b[?1049l", "1;1;1;1"),
        negated(u32::from('p'))
    );
}

// --- XTCHECKSUM ---------------------------------------------------------------

#[test]
fn the_extension_starts_as_decs_and_a_program_can_select_another() {
    let mut term = terminal();
    assert_eq!(term.screen().checksum_extension(), 0);
    term.advance(b"\x1b[5#y");
    assert_eq!(term.screen().checksum_extension(), 5);
    // Bits that mean nothing are dropped; no parameter is zero.
    term.advance(b"\x1b[65535#y");
    assert_eq!(term.screen().checksum_extension(), 63);
    term.advance(b"\x1b[#y");
    assert_eq!(term.screen().checksum_extension(), 0);
}

#[test]
fn selecting_an_extension_needs_no_permission_but_grants_none() {
    // xterm guards reading the checksum, not choosing its form.
    let mut term = Terminal::new(10, 4);
    term.advance(b"\x1b[1#y");
    assert_eq!(term.screen().checksum_extension(), 1);
    assert_eq!(replies(&mut term, "a\x1b[1;1;1;1;1;1*y"), "");
}

#[test]
fn a_positive_sum_is_not_negated() {
    let mut term = terminal();
    assert_eq!(sum(&mut term, "\x1b[1#yab", "1;1;1;2"), "00C3");
}

#[test]
fn attributes_can_be_left_out() {
    let mut term = terminal();
    let text = "\x1b[3#y\x1b[1;4;5;7;8ma";
    assert_eq!(sum(&mut term, text, "1;1;1;1"), "0061");
    assert_eq!(sum(&mut term, "\x1b[1#y", "1;1;1;1"), "0159");
}

#[test]
fn without_trimming_every_cell_counts_and_blank_ones_are_spaces() {
    let mut term = terminal();
    // "a", an untouched cell, "b": three cells.
    let text = "\x1b[5#ya\x1b[Cb";
    assert_eq!(
        sum(&mut term, text, "1;1;1;3"),
        format!("{:04X}", 0x61 + 0x20 + 0x62)
    );
    assert_eq!(sum(&mut term, "", "1;2;1;2"), "0020");
    assert_eq!(
        sum(&mut term, "", "1;1;4;10"),
        format!("{:04X}", 0x61 + 0x62 + 38 * 0x20)
    );
    // With trimming the untouched cell is not there at all.
    assert_eq!(
        sum(&mut term, "\x1b[1#y", "1;1;1;3"),
        format!("{:04X}", 0x61 + 0x62)
    );
}

#[test]
fn untouched_cells_alone_count_only_first_or_styled() {
    // Bit 3 without bit 2 is xterm's oddest form: an untouched cell is
    // looked at, but dropped as a blank unless it is the very first cell
    // of the rectangle or carries a colour or attribute.
    let mut term = terminal();
    let positive_unwritten = CHECKSUM_POSITIVE | CHECKSUM_UNWRITTEN;
    term.screen_mut().set_checksum_extension(positive_unwritten);
    // Row 1: untouched, "a", untouched. Row 2: an erased cell with a
    // background colour, then untouched.
    let text = "\x1b[Ca\r\n\x1b[41m\x1b[X\x1b[m";
    assert_eq!(
        sum(&mut term, text, "1;1;1;3"),
        format!("{:04X}", 0x20 + 0x61)
    );
    assert_eq!(sum(&mut term, "", "1;2;1;3"), "0061");
    assert_eq!(sum(&mut term, "", "1;3;1;3"), "0020");
    assert_eq!(sum(&mut term, "", "2;1;2;2"), "0020");
    assert_eq!(sum(&mut term, "", "1;2;2;2"), format!("{:04X}", 0x61));
    assert_eq!(sum(&mut term, "", "1;2;2;1"), "0000");
    assert_eq!(
        sum(&mut term, "", "1;1;2;1"),
        format!("{:04X}", 0x20 + 0x20)
    );
}

#[test]
fn only_the_first_row_can_supply_the_first_cell() {
    // The first cell looked at counts even when untouched, but xterm stops
    // looking for it at the end of the rectangle's first row. Here that
    // row is the second half of a wide character, which whole-character
    // sums skip, so the untouched cell below it is not the first.
    let mut term = terminal();
    term.screen_mut()
        .set_checksum_extension(CHECKSUM_POSITIVE | CHECKSUM_UNWRITTEN | CHECKSUM_WHOLE_CHARACTER);
    assert_eq!(sum(&mut term, "\u{65e5}", "1;2;2;2"), "0000");
    // Starting on the untouched cell itself, it is the first.
    assert_eq!(sum(&mut term, "", "2;2;2;2"), "0020");
}

#[test]
fn whole_characters_are_summed_when_asked() {
    let mut term = terminal();
    term.screen_mut().set_checksum_extension(PLAIN);
    assert_eq!(sum(&mut term, "\u{e9}", "1;1;1;1"), "00E9");
    assert_eq!(sum(&mut term, "\r\u{3b1}", "1;1;1;1"), "03B1");
    // A wide character counts once; its second half holds nothing.
    assert_eq!(sum(&mut term, "\r\u{65e5}", "1;1;1;2"), "65E5");
    assert_eq!(sum(&mut term, "", "1;2;1;2"), "0000");
    // Only the low 16 bits of the sum are reported.
    assert_eq!(sum(&mut term, "\r\u{1f600}", "1;1;1;1"), "F600");
    // Line drawing is the character it became.
    assert_eq!(sum(&mut term, "\r\x1b(0q\x1b(B", "1;1;1;1"), "2500");
    // Combining characters stay out.
    assert_eq!(sum(&mut term, "\re\u{301}", "1;1;1;1"), "0065");
}

#[test]
fn combining_characters_are_added_when_untrimmed_and_not_whole() {
    let mut term = terminal();
    term.screen_mut()
        .set_checksum_extension(CHECKSUM_POSITIVE | CHECKSUM_NO_TRIM);
    assert_eq!(
        sum(&mut term, "e\u{301}", "1;1;1;1"),
        format!("{:04X}", 0x65 + 0x301)
    );
}

#[test]
fn a_reset_returns_to_the_form_the_application_chose() {
    let mut term = terminal();
    term.screen_mut().set_checksum_extension(PLAIN);
    assert_eq!(term.screen().checksum_extension(), PLAIN);
    term.advance(b"\x1b[0#y");
    assert_eq!(term.screen().checksum_extension(), 0);
    term.advance(b"\x1bc");
    assert_eq!(term.screen().checksum_extension(), PLAIN);
    // With nothing chosen, a reset returns to DEC's.
    let mut term = terminal();
    term.advance(b"\x1b[7#y\x1bc");
    assert_eq!(term.screen().checksum_extension(), 0);
}

#[test]
fn the_application_can_only_set_bits_that_exist() {
    let mut term = terminal();
    term.screen_mut().set_checksum_extension(0xFF);
    assert_eq!(term.screen().checksum_extension(), 63);
}

// --- Properties ---------------------------------------------------------------

/// Output that fills a small screen with a mix of everything a checksum
/// looks at.
fn content() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            6 => "[a-z ~\u{e9}\u{3b1}\u{65e5}]{1,6}",
            1 => Just("e\u{301}".to_owned()),
            3 => prop::sample::select(vec![
                "\r\n", "\x1b[H", "\x1b[2;3H", "\x1b[4;9H", "\x1b[C", "\x1b[K", "\x1b[1m", "\x1b[4m",
                "\x1b[5m", "\x1b[7m", "\x1b[8m", "\x1b[m", "\x1b[41m", "\x1b[2X", "\x1b[3;1H",
            ])
            .prop_map(str::to_owned),
        ],
        0..30,
    )
    .prop_map(|parts| parts.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    /// In the plain form the report is exactly the sum of the characters
    /// on the screen, read here through the public cell interface.
    #[test]
    fn the_plain_form_is_the_sum_of_the_character_codes(
        text in content(),
        rows in (1usize..=4, 1usize..=4),
        cols in (1usize..=10, 1usize..=10),
    ) {
        let mut term = terminal();
        term.screen_mut().set_checksum_extension(PLAIN);
        let (top, bottom) = (rows.0.min(rows.1), rows.0.max(rows.1));
        let (left, right) = (cols.0.min(cols.1), cols.0.max(cols.1));
        let reported = sum(&mut term, &text, &format!("{top};{left};{bottom};{right}"));
        let mut expected: u32 = 0;
        for row in top - 1..bottom {
            for col in left - 1..right {
                let cell = term.screen().cell(row, col).expect("inside the screen");
                if cell.kind != CellKind::WideSpacer {
                    expected += u32::from(cell.base());
                }
            }
        }
        prop_assert_eq!(reported, format!("{:04X}", expected & 0xFFFF));
    }

    /// In DEC's form and in the plain form, a rectangle's checksum is the
    /// sum of its cells' own checksums: nothing depends on a cell's
    /// neighbours, and no cell is counted twice or missed.
    #[test]
    fn a_rectangle_is_the_sum_of_its_cells(
        text in content(),
        plain in any::<bool>(),
        rows in (1usize..=4, 1usize..=4),
        cols in (1usize..=10, 1usize..=10),
    ) {
        let mut term = terminal();
        if plain {
            term.screen_mut().set_checksum_extension(PLAIN);
        }
        let (top, bottom) = (rows.0.min(rows.1), rows.0.max(rows.1));
        let (left, right) = (cols.0.min(cols.1), cols.0.max(cols.1));
        let whole = sum(&mut term, &text, &format!("{top};{left};{bottom};{right}"));
        let mut cells: u32 = 0;
        for row in top..=bottom {
            for col in left..=right {
                let one = sum(&mut term, "", &format!("{row};{col};{row};{col}"));
                cells += u32::from_str_radix(&one, 16).expect("hex");
            }
        }
        prop_assert_eq!(whole, format!("{:04X}", cells & 0xFFFF));
    }

    /// Asking changes nothing on the screen, whatever is asked.
    #[test]
    fn asking_for_a_checksum_changes_nothing(
        text in content(),
        request in prop::collection::vec(0u16..12, 0..8),
        extension in 0u16..64,
    ) {
        let mut term = terminal();
        term.advance(text.as_bytes());
        term.advance(format!("\x1b[{extension}#y").as_bytes());
        let before = format!("{:?}", term.screen());
        let params: Vec<String> = request.iter().map(u16::to_string).collect();
        let reply = replies(&mut term, &format!("\x1b[{}*y", params.join(";")));
        prop_assert!(reply.starts_with("\x1bP") && reply.ends_with("\x1b\\"), "{:?}", reply);
        prop_assert_eq!(reply.len(), "\x1bP".len() + params.first().map_or(1, String::len) + "!~0000\x1b\\".len());
        // The reply buffer is part of the debug text; it is empty again.
        prop_assert_eq!(before, format!("{:?}", term.screen()));
    }
}
