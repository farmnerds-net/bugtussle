//! Tests for OSC 8 hyperlinks. The behaviour is that of "Hyperlinks in
//! terminal emulators" by Egmont Koblinger, the description every terminal
//! with the feature follows. Where it is silent, the choice made is noted.

// Helper functions in an integration test are test code, but clippy's
// allow-expect-in-tests setting only covers `#[test]` functions themselves.
#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{CellKind, Hyperlink, MAX_LINK_ID_BYTES, MAX_LINK_URI_BYTES, Screen};
use proptest::prelude::*;

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(20, 4);
    term.advance(input.as_bytes());
    term
}

fn link(screen: &Screen, row: usize, col: usize) -> Option<&Hyperlink> {
    screen.cell(row, col).expect("cell exists").link()
}

/// The link address of each cell in a row, `-` for none, joined by spaces,
/// with trailing unlinked cells left off.
fn row_links(screen: &Screen, row: usize) -> String {
    let mut all: Vec<&str> = (0..screen.cols())
        .map(|col| link(screen, row, col).map_or("-", Hyperlink::uri))
        .collect();
    while all.last() == Some(&"-") {
        all.pop();
    }
    all.join(" ")
}

// --- Opening and closing ------------------------------------------------------

#[test]
fn text_between_open_and_close_is_a_link() {
    let t = term("a\x1b]8;;http://x\x1b\\bc\x1b]8;;\x1b\\d");
    assert_eq!(row_links(t.screen(), 0), "- http://x http://x");
    assert_eq!(t.screen().lines()[0].trim_end(), "abcd");
    assert!(t.screen().hyperlink().is_none());
}

#[test]
fn either_terminator_works() {
    let t = term("\x1b]8;;http://x\x07a\x1b]8;;\x07b");
    assert_eq!(row_links(t.screen(), 0), "http://x");
}

#[test]
fn the_open_link_is_visible_until_closed() {
    let t = term("\x1b]8;id=k;http://x\x07a");
    let open = t.screen().hyperlink().expect("a link is open");
    assert_eq!((open.uri(), open.id()), ("http://x", Some("k")));
}

#[test]
fn one_link_can_follow_another_without_a_close() {
    let t = term("\x1b]8;;http://x\x07a\x1b]8;;http://y\x07b\x1b]8;;\x07");
    assert_eq!(row_links(t.screen(), 0), "http://x http://y");
}

#[test]
fn closing_when_nothing_is_open_is_fine() {
    let t = term("\x1b]8;;\x07a");
    assert_eq!(row_links(t.screen(), 0), "");
}

#[test]
fn the_address_is_everything_after_the_second_semicolon() {
    let t = term("\x1b]8;;https://example.com/a;b?c=d:e;f\x07a");
    assert_eq!(row_links(t.screen(), 0), "https://example.com/a;b?c=d:e;f");
}

#[test]
fn a_sequence_without_both_separators_is_not_a_hyperlink_command() {
    // The link that was open stays open.
    for junk in [
        "\x1b]8\x07",
        "\x1b]8;\x07",
        "\x1b]8;id=1\x07",
        "\x1b]8;http://y\x07",
    ] {
        let t = term(&format!("\x1b]8;;http://x\x07a{junk}b"));
        assert_eq!(row_links(t.screen(), 0), "http://x http://x", "{junk:?}");
    }
}

// --- Which cells belong together -----------------------------------------------

#[test]
fn the_same_id_and_address_are_one_link_wherever_they_are() {
    let t = term("\x1b]8;id=k;http://x\x07a\x1b]8;;\x07 \x1b]8;id=k;http://x\x07b");
    let s = t.screen();
    assert_eq!(link(s, 0, 0).and_then(Hyperlink::id), Some("k"));
    assert_eq!(link(s, 0, 0), link(s, 0, 2));
    assert!(link(s, 0, 1).is_none());
}

#[test]
fn the_same_id_with_another_address_is_another_link() {
    let t = term("\x1b]8;id=k;http://x\x07a\x1b]8;id=k;http://y\x07b");
    assert_ne!(link(t.screen(), 0, 0), link(t.screen(), 0, 1));
}

#[test]
fn without_an_id_each_run_is_its_own_link() {
    // VTE's rule: cells printed in one OSC 8 run belong together, and a
    // second run to the same address is a separate link.
    let t = term("\x1b]8;;http://x\x07ab\x1b]8;;\x07\x1b]8;;http://x\x07c");
    let s = t.screen();
    assert_eq!(link(s, 0, 0), link(s, 0, 1));
    assert_ne!(link(s, 0, 0), link(s, 0, 2));
    assert_eq!(link(s, 0, 2).map(Hyperlink::uri), Some("http://x"));
    assert_eq!(link(s, 0, 0).and_then(Hyperlink::id), None);
}

#[test]
fn an_empty_id_is_no_id() {
    let t = term("\x1b]8;id=;http://x\x07a\x1b]8;id=;http://x\x07b");
    let s = t.screen();
    assert_eq!(link(s, 0, 0).and_then(Hyperlink::id), None);
    assert_ne!(link(s, 0, 0), link(s, 0, 1));
}

#[test]
fn the_id_is_found_among_other_parameters() {
    let t = term("\x1b]8;foo=bar:id=k:baz=1;http://x\x07a\x1b]8;xid=n;http://y\x07b");
    let s = t.screen();
    assert_eq!(link(s, 0, 0).and_then(Hyperlink::id), Some("k"));
    // `xid` is not `id`.
    assert_eq!(link(s, 0, 1).and_then(Hyperlink::id), None);
}

// --- What is refused ------------------------------------------------------------

#[test]
fn an_address_at_the_limit_is_kept_and_one_byte_more_is_not() {
    let at_limit = format!("http://x/{}", "a".repeat(MAX_LINK_URI_BYTES - 9));
    assert_eq!(at_limit.len(), MAX_LINK_URI_BYTES);
    let t = term(&format!("\x1b]8;;{at_limit}\x07a"));
    assert_eq!(
        link(t.screen(), 0, 0).map(Hyperlink::uri),
        Some(at_limit.as_str())
    );

    let t = term(&format!("\x1b]8;;{at_limit}a\x07a"));
    assert!(link(t.screen(), 0, 0).is_none());
}

#[test]
fn an_id_over_the_limit_is_dropped_but_the_link_is_kept() {
    let id = "i".repeat(MAX_LINK_ID_BYTES);
    let t = term(&format!(
        "\x1b]8;id={id};http://x\x07a\x1b]8;id={id}i;http://x\x07b"
    ));
    let s = t.screen();
    assert_eq!(link(s, 0, 0).and_then(Hyperlink::id), Some(id.as_str()));
    assert_eq!(
        link(s, 0, 1).map(|l| (l.uri(), l.id())),
        Some(("http://x", None))
    );
}

#[test]
fn an_address_that_is_not_printable_ascii_is_not_a_link() {
    // The description requires bytes 32 to 126 and leaves the rest
    // undefined. Refused here: the address is shown to the user as the
    // link's target, so it must not hold look-alike or invisible characters.
    for address in [
        "http://ex\u{e4}mple.com",
        "http://x/\u{202e}gpj.exe",
        "http://x/\u{7f}",
    ] {
        let t = term(&format!("\x1b]8;;{address}\x07a"));
        assert!(link(t.screen(), 0, 0).is_none(), "{address:?}");
    }
}

#[test]
fn a_refused_address_closes_the_link_that_was_open() {
    // Otherwise the text after it would look like part of the old link.
    let t = term("\x1b]8;;http://x\x07a\x1b]8;;http://\u{e4}\x07b");
    assert_eq!(row_links(t.screen(), 0), "http://x");
    assert!(t.screen().hyperlink().is_none());
}

// --- Cells -------------------------------------------------------------------------

#[test]
fn both_halves_of_a_wide_character_are_in_the_link() {
    let t = term("\x1b]8;;http://x\x07\u{65E5}\x1b]8;;\x07");
    let s = t.screen();
    assert_eq!(s.cell(0, 1).map(|c| c.kind), Some(CellKind::WideSpacer));
    assert_eq!(row_links(s, 0), "http://x http://x");
    assert_eq!(s.check_invariants(), Ok(()));
}

#[test]
fn a_flag_built_from_two_characters_stays_in_one_link() {
    // The second regional indicator widens the cell the first one made.
    let t = term("\x1b]8;;http://x\x07\u{1F1FA}\u{1F1F8}\x1b]8;;\x07");
    assert_eq!(row_links(t.screen(), 0), "http://x http://x");
    assert_eq!(t.screen().check_invariants(), Ok(()));
}

#[test]
fn a_combining_mark_joins_its_cell_and_takes_that_cells_link() {
    // The mark arrives after the link closed; the cell it joins is linked.
    let t = term("\x1b]8;;http://x\x07e\x1b]8;;\x07");
    let mut t = t;
    t.advance("\u{301}z".as_bytes());
    let s = t.screen();
    assert_eq!(s.cell(0, 0).map(|c| c.text()), Some("e\u{301}".to_owned()));
    assert_eq!(row_links(s, 0), "http://x");
}

#[test]
fn erasing_removes_the_link_from_the_erased_cells() {
    let linked = "\x1b]8;;http://x\x07abcdef\x1b]8;;\x07";
    // Erase characters, erase to end of line, erase the screen.
    let t = term(&format!("{linked}\x1b[1;2H\x1b[2X"));
    assert_eq!(
        row_links(t.screen(), 0),
        "http://x - - http://x http://x http://x"
    );
    let t = term(&format!("{linked}\x1b[1;3H\x1b[K"));
    assert_eq!(row_links(t.screen(), 0), "http://x http://x");
    let t = term(&format!("{linked}\x1b[2J"));
    assert_eq!(row_links(t.screen(), 0), "");
}

#[test]
fn erasing_while_a_link_is_open_does_not_link_the_blanks() {
    let t = term("\x1b]8;;http://x\x07\x1b[2J\x1b[K\x1b[5Xa");
    assert_eq!(row_links(t.screen(), 0), "http://x");
}

#[test]
fn printing_over_a_link_replaces_it() {
    let t = term("\x1b]8;;http://x\x07abc\x1b]8;;\x07\x1b[1;2HZ");
    assert_eq!(row_links(t.screen(), 0), "http://x - http://x");
}

#[test]
fn inserting_and_deleting_move_links_with_their_cells() {
    let linked = "a\x1b]8;;http://x\x07bc\x1b]8;;\x07d";
    let t = term(&format!("{linked}\x1b[1;1H\x1b[2@"));
    assert_eq!(row_links(t.screen(), 0), "- - - http://x http://x");
    let t = term(&format!("{linked}\x1b[1;1H\x1b[2P"));
    assert_eq!(row_links(t.screen(), 0), "http://x");
}

#[test]
fn a_link_scrolls_into_history_with_its_line() {
    let mut t = Terminal::new(10, 2);
    t.advance(b"\x1b]8;;http://x\x07ab\x1b]8;;\x07\r\n\r\n\r\n");
    let first = t.screen().scrollback().next().expect("a line scrolled off");
    assert_eq!(
        first.cells()[1].link().map(Hyperlink::uri),
        Some("http://x")
    );
}

#[test]
fn a_link_survives_reflow() {
    let mut t = Terminal::new(10, 3);
    t.advance(b"12345678\x1b]8;id=k;http://x\x07abcd\x1b]8;;\x07!");
    let before: Vec<Option<Hyperlink>> = (0..2)
        .flat_map(|row| (0..10).map(move |col| (row, col)))
        .map(|(row, col)| link(t.screen(), row, col).cloned())
        .collect();
    assert_eq!(before.iter().filter(|l| l.is_some()).count(), 4);

    t.resize(6, 4);
    let s = t.screen();
    assert_eq!(s.lines()[1].trim_end(), "78abcd");
    assert_eq!(row_links(s, 1), "- - http://x http://x http://x http://x");
    assert_eq!(s.check_invariants(), Ok(()));

    t.resize(10, 3);
    let after: Vec<Option<Hyperlink>> = (0..2)
        .flat_map(|row| (0..10).map(move |col| (row, col)))
        .map(|(row, col)| link(t.screen(), row, col).cloned())
        .collect();
    assert_eq!(after, before);
}

// --- What ends a link, and what does not ---------------------------------------------

#[test]
fn resetting_the_text_style_does_not_close_the_link() {
    // The link is not an SGR attribute: SGR 0 leaves it, as in VTE and
    // alacritty.
    let t = term("\x1b]8;;http://x\x07a\x1b[0mb\x1b[1;31mc");
    assert_eq!(row_links(t.screen(), 0), "http://x http://x http://x");
}

#[test]
fn a_full_reset_closes_the_link() {
    let t = term("\x1b]8;;http://x\x07a\x1bcb");
    assert_eq!(row_links(t.screen(), 0), "");
    assert!(t.screen().hyperlink().is_none());
}

#[test]
fn the_link_is_saved_and_restored_with_the_cursor() {
    // The description calls the link an attribute like colour; those are
    // saved by DECSC. alacritty does the same.
    let t = term("\x1b]8;;http://x\x07\x1b7\x1b]8;;\x07a\x1b8b");
    // `a` is printed with the link closed; DECRC puts the cursor back on
    // top of it with the link open again.
    assert_eq!(row_links(t.screen(), 0), "http://x");
    assert_eq!(t.screen().lines()[0].trim_end(), "b");

    let t = term("\x1b7\x1b]8;;http://x\x07a\x1b8b");
    assert_eq!(row_links(t.screen(), 0), "");
    assert!(t.screen().hyperlink().is_none());
}

#[test]
fn restoring_a_cursor_that_was_never_saved_closes_the_link() {
    let t = term("\x1b]8;;http://x\x07\x1b8a");
    assert_eq!(row_links(t.screen(), 0), "");
}

#[test]
fn a_full_screen_program_cannot_leave_its_link_open_behind_it() {
    // `?1049` saves the cursor on the way in and restores it on the way
    // out, and the link goes with it.
    let t = term("\x1b[?1049h\x1b]8;;http://x\x07in\x1b[?1049lout");
    assert_eq!(row_links(t.screen(), 0), "");
    assert_eq!(t.screen().lines()[0].trim_end(), "out");
}

// --- Properties -------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Step {
    Open(Option<u8>, u8),
    Close,
    Print(String),
    Other(&'static str),
    Resize(usize, usize),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (prop::option::of(0u8..3), 0u8..3).prop_map(|(id, uri)| Step::Open(id, uri)),
        2 => Just(Step::Close),
        6 => "[a-c \u{65E5}\u{301}]{1,5}".prop_map(Step::Print),
        4 => prop::sample::select(vec![
            "\r\n", "\x1b[K", "\x1b[1K", "\x1b[2J", "\x1b[2X", "\x1b[2@", "\x1b[2P", "\x1b[L",
            "\x1b[M", "\x1b[H", "\x1b[2;3H", "\x1b7", "\x1b8", "\x1b[0m", "\x1b[?1049h",
            "\x1b[?1049l", "\x1bc", "\x1b[3b", "\x1bM", "\x1b[4h", "\x1b[4l", "\x1b]8;;\u{e4}\x07",
            "\x1b]8;x\x07",
        ]).prop_map(Step::Other),
        1 => (1usize..12, 1usize..5).prop_map(|(c, r)| Step::Resize(c, r)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    /// Whatever a program does with links, the screen stays consistent (the
    /// check covers links: both halves of a wide character in the same
    /// link, no erased cell in a link, nothing kept that should have been
    /// refused), and the only addresses on screen are ones that were sent.
    #[test]
    fn links_never_leave_the_screen_inconsistent(
        steps in prop::collection::vec(step(), 0..60),
        size in (1usize..12, 1usize..5),
    ) {
        let mut t = Terminal::new(size.0, size.1);
        for step in &steps {
            match step {
                Step::Open(id, uri) => {
                    let id = id.map(|n| format!("id=k{n}")).unwrap_or_default();
                    t.advance(format!("\x1b]8;{id};http://h/{uri}\x07").as_bytes());
                }
                Step::Close => t.advance(b"\x1b]8;;\x07"),
                Step::Print(text) => t.advance(text.as_bytes()),
                Step::Other(text) => t.advance(text.as_bytes()),
                Step::Resize(cols, rows) => t.resize(*cols, *rows),
            }
            prop_assert_eq!(t.screen().check_invariants(), Ok(()));
        }
        let screen = t.screen();
        let rows = screen.scrollback().chain((0..screen.rows()).filter_map(|r| screen.row(r)));
        for row in rows {
            for cell in row.cells() {
                if let Some(link) = cell.link() {
                    prop_assert!(["http://h/0", "http://h/1", "http://h/2"].contains(&link.uri()));
                    prop_assert!(link.id().is_none_or(|id| ["k0", "k1", "k2"].contains(&id)));
                }
            }
        }
    }

    /// On one line with no wrapping or editing, each character is in exactly
    /// the link that was open when it was printed.
    #[test]
    fn each_character_gets_the_link_open_when_it_was_printed(
        pieces in prop::collection::vec((prop::option::of(0u8..3), "[a-z]{1,3}"), 1..8),
    ) {
        let mut t = Terminal::new(40, 2);
        let mut expected: Vec<Option<String>> = Vec::new();
        for (uri, text) in &pieces {
            match uri {
                Some(n) => t.advance(format!("\x1b]8;;http://h/{n}\x07").as_bytes()),
                None => t.advance(b"\x1b]8;;\x07"),
            }
            t.advance(text.as_bytes());
            expected.extend(text.chars().map(|_| uri.map(|n| format!("http://h/{n}"))));
        }
        let actual: Vec<Option<String>> = (0..expected.len())
            .map(|col| link(t.screen(), 0, col).map(|l| l.uri().to_owned()))
            .collect();
        prop_assert_eq!(actual, expected);
    }
}
