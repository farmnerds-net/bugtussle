//! Protected characters: text a program marks so that erasing leaves it.
//!
//! There are two ways to mark it and they differ in which erases respect
//! the mark. DEC's (DECSCA, `CSI Ps " q`) is respected by the selective
//! erases, DECSED (`CSI ? J`) and DECSEL (`CSI ? K`), and by nothing else.
//! ISO's (SPA and EPA, `ESC V` and `ESC W`) is respected by the ordinary
//! erases too: ED, EL and ECH. Whichever was used last decides for every
//! marked character on the screen, because xterm keeps one mark per cell
//! and one terminal-wide note of the kind. Checked against xterm patch 414
//! (`do_erase_display`, `do_erase_line`, `do_erase_char`, `ClearInLine2`
//! in `util.c`).

#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(10, 4);
    term.advance(input.as_bytes());
    term
}

fn lines(input: &str) -> Vec<String> {
    term(input).screen().lines()
}

fn replies(term: &mut Terminal, input: &str) -> String {
    term.advance(input.as_bytes());
    String::from_utf8(term.take_replies()).expect("replies are ASCII")
}

/// Three lines, "abcde", "fghij", "klmno", with the middle letter of each
/// protected the DEC way, and the cursor on the "h".
const DEC: &str =
    "ab\x1b[1\"qc\x1b[0\"qde\r\nfg\x1b[1\"qh\x1b[0\"qij\r\nkl\x1b[1\"qm\x1b[0\"qno\x1b[2;3H";
/// The same with the ISO marks.
const ISO: &str = "ab\x1bVc\x1bWde\r\nfg\x1bVh\x1bWij\r\nkl\x1bVm\x1bWno\x1b[2;3H";
/// The same with nothing protected.
const PLAIN: &str = "abcde\r\nfghij\r\nklmno\x1b[2;3H";

// --- Selective erase with nothing protected is erase -----------------------------

#[test]
fn selective_erase_in_line_erases_like_el_when_nothing_is_protected() {
    // esctest2: DECSEL_Default, DECSEL_0, DECSEL_1, DECSEL_2
    assert_eq!(lines(&format!("{PLAIN}\x1b[?K"))[1], "fg");
    assert_eq!(lines(&format!("{PLAIN}\x1b[?0K"))[1], "fg");
    assert_eq!(lines(&format!("{PLAIN}\x1b[?1K"))[1], "   ij");
    assert_eq!(lines(&format!("{PLAIN}\x1b[?2K"))[1], "");
    // Only its own line.
    assert_eq!(lines(&format!("{PLAIN}\x1b[?2K"))[0], "abcde");
    assert_eq!(lines(&format!("{PLAIN}\x1b[?2K"))[2], "klmno");
}

#[test]
fn selective_erase_in_display_erases_like_ed_when_nothing_is_protected() {
    // esctest2: DECSED_Default, DECSED_0, DECSED_1, DECSED_2
    assert_eq!(lines(&format!("{PLAIN}\x1b[?J")), ["abcde", "fg", "", ""]);
    assert_eq!(lines(&format!("{PLAIN}\x1b[?0J")), ["abcde", "fg", "", ""]);
    assert_eq!(
        lines(&format!("{PLAIN}\x1b[?1J")),
        ["", "   ij", "klmno", ""]
    );
    assert_eq!(lines(&format!("{PLAIN}\x1b[?2J")), ["", "", "", ""]);
}

#[test]
fn selective_erases_ignore_the_scrolling_region_and_leave_the_cursor() {
    // esctest2: DECSED_*_WithScrollRegion, DECSEL_IgnoresScrollRegion
    let region = "\x1b[2;3r\x1b[?69h\x1b[2;4s\x1b[2;3H";
    assert_eq!(lines(&format!("{PLAIN}{region}\x1b[?2J")), ["", "", "", ""]);
    assert_eq!(lines(&format!("{PLAIN}{region}\x1b[?2K"))[1], "");
    let term = term(&format!("{PLAIN}\x1b[?2J"));
    let cursor = term.screen().cursor();
    assert_eq!((cursor.row, cursor.col), (1, 2));
}

#[test]
fn selective_erase_3_clears_the_scrollback_as_ed_3_does() {
    // xterm sends both through the same code.
    let mut term = term("1\r\n2\r\n3\r\n4\r\n5\r\n6");
    assert_eq!(term.screen().scrollback().len(), 2);
    term.advance(b"\x1b[?3J");
    assert_eq!(term.screen().scrollback().len(), 0);
    assert_eq!(term.screen().lines(), ["3", "4", "5", "6"]);
}

#[test]
fn selective_erases_with_an_unknown_parameter_do_nothing() {
    assert_eq!(
        lines(&format!("{PLAIN}\x1b[?4J")),
        ["abcde", "fghij", "klmno", ""]
    );
    assert_eq!(
        lines(&format!("{PLAIN}\x1b[?3K")),
        ["abcde", "fghij", "klmno", ""]
    );
}

// --- DEC protection ---------------------------------------------------------------

#[test]
fn selective_erase_in_line_leaves_dec_protected_characters() {
    // esctest2: DECSEL_*_Protection
    assert_eq!(lines(&format!("{DEC}\x1b[?K"))[1], "fgh");
    assert_eq!(lines(&format!("{DEC}\x1b[?1K"))[1], "  hij");
    assert_eq!(lines(&format!("{DEC}\x1b[?2K"))[1], "  h");
    assert_eq!(lines(&format!("{DEC}\x1b[1;1H\x1b[?K"))[0], "  c");
}

#[test]
fn selective_erase_in_display_leaves_dec_protected_characters() {
    // esctest2: DECSED_*_Protection
    assert_eq!(lines(&format!("{DEC}\x1b[?J")), ["abcde", "fgh", "  m", ""]);
    assert_eq!(
        lines(&format!("{DEC}\x1b[?1J")),
        ["  c", "  hij", "klmno", ""]
    );
    assert_eq!(lines(&format!("{DEC}\x1b[?2J")), ["  c", "  h", "  m", ""]);
}

#[test]
fn ordinary_erases_do_not_respect_dec_protection() {
    assert_eq!(lines(&format!("{DEC}\x1b[2J")), ["", "", "", ""]);
    assert_eq!(lines(&format!("{DEC}\x1b[J")), ["abcde", "fg", "", ""]);
    assert_eq!(lines(&format!("{DEC}\x1b[1J")), ["", "   ij", "klmno", ""]);
    assert_eq!(lines(&format!("{DEC}\x1b[2K"))[1], "");
    assert_eq!(lines(&format!("{DEC}\x1b[K"))[1], "fg");
    assert_eq!(lines(&format!("{DEC}\x1b[1K"))[1], "   ij");
    assert_eq!(lines(&format!("{DEC}\x1b[3X"))[1], "fg");
}

#[test]
fn decsca_0_and_2_and_no_parameter_all_end_protection() {
    // esctest2: DECSED_DECSCA_2
    for off in ["\x1b[0\"q", "\x1b[2\"q", "\x1b[\"q"] {
        let text = format!("\x1b[1\"qab{off}cd\x1b[?2J");
        assert_eq!(lines(&text)[0], "ab", "{off:?}");
    }
}

#[test]
fn decsca_with_another_parameter_changes_nothing() {
    assert_eq!(lines("\x1b[1\"qab\x1b[3\"qcd\x1b[?2J")[0], "abcd");
    assert_eq!(lines("ab\x1b[3\"qcd\x1b[?2J")[0], "");
}

#[test]
fn sgr_0_does_not_end_protection() {
    // The mark is not a rendition: xterm's SGR 0 leaves it.
    assert_eq!(
        lines("\x1b[1\"q\x1b[1mab\x1b[mcd\x1b[0mef\x1b[?2J")[0],
        "abcdef"
    );
}

#[test]
fn an_erased_cell_is_no_longer_protected() {
    // ED erases the DEC-protected "ab"; what is written there next is as
    // protected as the pen says, which is not at all.
    assert_eq!(lines("\x1b[1\"qab\x1b[0\"q\x1b[2J\x1b[Hxy\x1b[?2J")[0], "");
}

#[test]
fn printing_over_a_protected_character_replaces_it() {
    assert_eq!(lines("\x1b[1\"qabc\x1b[0\"q\x1b[Hx\x1b[?2J")[0], " bc");
}

#[test]
fn deleting_and_inserting_move_protected_characters_like_any_others() {
    // DCH deletes the protected "a"; ICH pushes protected text along.
    assert_eq!(lines("\x1b[1\"qabc\x1b[0\"qde\x1b[H\x1b[P")[0], "bcde");
    assert_eq!(
        lines("\x1b[1\"qabc\x1b[0\"qde\x1b[H\x1b[2@\x1b[?2J")[0],
        "  abc"
    );
}

#[test]
fn protection_travels_with_scrolled_text() {
    assert_eq!(
        lines("\x1b[2;1H\x1b[1\"qab\x1b[0\"qcd\x1b[S\x1b[?2J")[0],
        "ab"
    );
    assert_eq!(lines("\x1b[1\"qab\x1b[0\"qcd\x1b[2T\x1b[?2J")[2], "ab");
}

#[test]
fn a_protected_wide_character_stays_whole() {
    let text = "\x1b[1\"q\u{4e16}\x1b[0\"qab";
    assert_eq!(lines(&format!("{text}\x1b[?2J"))[0], "\u{4e16}");
    // Asked to erase only its left half, or only its right.
    assert_eq!(lines(&format!("{text}\x1b[1;1H\x1b[?1K"))[0], "\u{4e16}ab");
    assert_eq!(lines(&format!("{text}\x1b[1;2H\x1b[?K"))[0], "\u{4e16}");
}

// --- ISO protection ---------------------------------------------------------------

#[test]
fn ordinary_erases_leave_iso_protected_characters() {
    // esctest2: ED_respectsISOProtection, EL_respectsISOProtection,
    // ECH_respectsISOProtection
    assert_eq!(lines(&format!("{ISO}\x1b[J")), ["abcde", "fgh", "  m", ""]);
    assert_eq!(
        lines(&format!("{ISO}\x1b[1J")),
        ["  c", "  hij", "klmno", ""]
    );
    assert_eq!(lines(&format!("{ISO}\x1b[2J")), ["  c", "  h", "  m", ""]);
    assert_eq!(lines(&format!("{ISO}\x1b[K"))[1], "fgh");
    assert_eq!(lines(&format!("{ISO}\x1b[1K"))[1], "  hij");
    assert_eq!(lines(&format!("{ISO}\x1b[2K"))[1], "  h");
    assert_eq!(lines(&format!("{ISO}\x1b[2;1H\x1b[5X"))[1], "  h");
}

#[test]
fn erase_characters_carries_on_past_a_protected_one() {
    // Five from the "g": g, (h stays), i, j, and one blank.
    assert_eq!(lines(&format!("{ISO}\x1b[2;2H\x1b[5X"))[1], "f h");
    // Two from the "g" stop short of the "i".
    assert_eq!(lines(&format!("{ISO}\x1b[2;2H\x1b[2X"))[1], "f hij");
}

#[test]
fn selective_erases_leave_iso_protected_characters_too() {
    assert_eq!(lines(&format!("{ISO}\x1b[?2J")), ["  c", "  h", "  m", ""]);
    assert_eq!(lines(&format!("{ISO}\x1b[?2K"))[1], "  h");
}

#[test]
fn erase_scrollback_is_not_stopped_by_protection() {
    let mut term = term("\x1bV1\r\n2\r\n3\r\n4\r\n5\r\n6");
    assert_eq!(term.screen().scrollback().len(), 2);
    term.advance(b"\x1b[3J");
    assert_eq!(term.screen().scrollback().len(), 0);
}

// --- One kind for the whole screen -----------------------------------------------

#[test]
fn the_kind_used_last_decides_for_every_protected_character() {
    // "ab" marked the DEC way; then the ISO marks are used for "cd". Now
    // ED leaves both.
    assert_eq!(
        lines("\x1b[1\"qab\x1b[0\"q--\x1bVcd\x1bW--\x1b[2J")[0],
        "ab  cd"
    );
    // The other way round: "ab" marked the ISO way, then DECSCA is used.
    // Now ED takes both, and the selective erase leaves both.
    let text = "\x1bVab\x1bW--\x1b[1\"qcd\x1b[0\"q--";
    assert_eq!(lines(&format!("{text}\x1b[2J"))[0], "");
    assert_eq!(lines(&format!("{text}\x1b[?2J"))[0], "ab  cd");
}

#[test]
fn ending_iso_protection_with_decsca_also_changes_the_kind() {
    // DECSCA of any kind says "DEC": the ISO-marked "ab" is then fair game
    // for ED.
    assert_eq!(lines("\x1bVab\x1b[0\"q\x1b[2J")[0], "");
    // EPA does not: it only ends the marking.
    assert_eq!(lines("\x1bVab\x1bWcd\x1b[2J")[0], "ab");
}

#[test]
fn before_any_marking_nothing_is_protected() {
    assert_eq!(lines("ab\x1b[2J")[0], "");
    assert_eq!(lines("ab\x1b[?2J")[0], "");
}

#[test]
fn erasing_an_empty_screen_does_not_switch_protection_off() {
    // xterm forgets the kind of protection when a whole-screen erase finds
    // nothing protected, to make later erases quicker, while the pen stays
    // protected: the "X" written next is marked and yet erased. Here the X
    // stays.
    assert_eq!(lines("\x1b[1\"q\x1b[?2JX\x1b[?2J")[0], "X");
    assert_eq!(lines("\x1bV\x1b[2JX\x1b[2J")[0], "X");
}

// --- The line's wrap, the pending wrap ----------------------------------------------

#[test]
fn a_protected_erase_to_the_end_of_the_line_still_ends_its_wrap() {
    let wrapped = term("\x1bVab\x1bWcdefghijkl");
    assert!(wrapped.screen().row(0).expect("row 0").is_wrapped());
    let erased = term("\x1bVab\x1bWcdefghijkl\x1b[1;3H\x1b[K");
    assert!(!erased.screen().row(0).expect("row 0").is_wrapped());
    assert_eq!(erased.screen().lines()[0], "ab");
    // Even when every cell to the end is protected and stays.
    let kept = term("\x1bVabcdefghijkl\x1b[1;3H\x1b[K");
    assert!(!kept.screen().row(0).expect("row 0").is_wrapped());
    assert_eq!(kept.screen().lines()[0], "abcdefghij");
}

#[test]
fn a_protected_erase_drops_the_pending_wrap() {
    let mut term = term("\x1bVabcdefghij\x1b[K");
    assert!(!term.screen().cursor().pending_wrap);
    term.advance(b"X");
    assert_eq!(term.screen().lines()[0], "abcdefghiX");
    assert_eq!(term.screen().lines()[1], "");
}

// --- Saving, resets, reports ----------------------------------------------------------

#[test]
fn saving_the_cursor_saves_whether_the_pen_protects() {
    // xterm's DECSC keeps the mark with the rendition.
    assert_eq!(lines("\x1b[1\"q\x1b7\x1b[0\"qab\x1b8cd\x1b[?2J")[0], "cd");
    assert_eq!(lines("\x1b7\x1b[1\"qab\x1b8\x1b[3Gcd\x1b[?2J")[0], "ab");
}

#[test]
fn a_soft_reset_ends_protection_of_both_kinds() {
    // esctest2: DECSTR_DECSCA. The pen stops marking, and what was marked
    // is no longer kept.
    assert_eq!(lines("\x1b[1\"q\x1b[!pX\x1b[?2J")[0], "");
    assert_eq!(lines("\x1b[1\"qab\x1b[!p\x1b[?2J")[0], "");
    assert_eq!(lines("\x1bVab\x1b[!pcd\x1b[2J")[0], "");
}

#[test]
fn a_full_reset_ends_protection() {
    assert_eq!(lines("\x1b[1\"q\x1bcX\x1b[?2J")[0], "");
    assert_eq!(lines("\x1bV\x1bcX\x1b[2J")[0], "");
}

#[test]
fn the_setting_is_reported() {
    // esctest2: DECRQSS_DECSCA
    let mut term = term("");
    assert_eq!(replies(&mut term, "\x1bP$q\"q\x1b\\"), "\x1bP1$r0\"q\x1b\\");
    assert_eq!(
        replies(&mut term, "\x1b[1\"q\x1bP$q\"q\x1b\\"),
        "\x1bP1$r1\"q\x1b\\"
    );
    assert_eq!(
        replies(&mut term, "\x1b[2\"q\x1bP$q\"q\x1b\\"),
        "\x1bP1$r0\"q\x1b\\"
    );
}

#[test]
fn the_report_is_about_dec_protection_only() {
    // With the ISO marks in use xterm answers 0, protected pen or not.
    let mut term = term("\x1bV");
    assert_eq!(replies(&mut term, "\x1bP$q\"q\x1b\\"), "\x1bP1$r0\"q\x1b\\");
}

#[test]
fn a_cell_says_whether_it_is_protected() {
    let term = term("\x1b[1\"qa\x1b[0\"qb");
    let row = term.screen().row(0).expect("row 0");
    assert!(row.cells()[0].style.protected);
    assert!(!row.cells()[1].style.protected);
    assert!(!row.cells()[2].style.protected);
}

#[test]
fn a_checksum_counts_protection_as_an_attribute() {
    // xterm adds 4 for a protected cell: "a" is 0x61, so 0x65, negated.
    let mut term = term("\x1b[1\"qa\x1b[0\"qa");
    term.screen_mut().set_checksum_reports(true);
    let protected = replies(&mut term, "\x1b[1;1;1;1;1;1*y");
    let plain = replies(&mut term, "\x1b[2;1;1;2;1;2*y");
    assert_eq!(protected, "\x1bP1!~FF9B\x1b\\");
    assert_eq!(plain, "\x1bP2!~FF9F\x1b\\");
}
