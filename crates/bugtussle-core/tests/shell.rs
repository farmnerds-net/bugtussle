//! Tests for what the shell reports: its working directory (OSC 7 and
//! OSC 9;9), the marks around prompts and commands (OSC 133), and titles.

// Helper functions in an integration test are test code, but clippy's
// allow-expect-in-tests setting only covers `#[test]` functions themselves.
#![allow(clippy::expect_used)]

use bugtussle_core::Terminal;
use bugtussle_core::screen::{MAX_TITLE_BYTES, MAX_WORKING_DIRECTORY_BYTES, Marks, Screen};
use proptest::prelude::*;

fn term(input: &str) -> Terminal {
    let mut term = Terminal::new(20, 4);
    term.advance(input.as_bytes());
    term
}

fn cwd(input: &str) -> Option<(String, String)> {
    term(input)
        .screen()
        .working_directory()
        .map(|d| (d.host().to_owned(), d.path().to_owned()))
}

fn at(host: &str, path: &str) -> Option<(String, String)> {
    Some((host.to_owned(), path.to_owned()))
}

/// The marks of each row, scrollback first, as short words.
fn marks(screen: &Screen) -> Vec<String> {
    let rows = screen
        .scrollback()
        .chain((0..screen.rows()).filter_map(|row| screen.row(row)));
    rows.map(|row| describe(row.marks())).collect()
}

fn describe(marks: Marks) -> String {
    let mut words = Vec::new();
    if marks.prompt {
        words.push("prompt".to_owned());
    }
    if marks.input {
        words.push("input".to_owned());
    }
    if marks.output {
        words.push("output".to_owned());
    }
    if marks.finished {
        words.push(match marks.exit_status {
            Some(status) => format!("finished={status}"),
            None => "finished".to_owned(),
        });
    }
    words.join(" ")
}

// --- Working directory ----------------------------------------------------------

#[test]
fn the_shell_can_say_where_it_is() {
    assert_eq!(cwd("\x1b]7;file://box/home/me\x07"), at("box", "/home/me"));
    assert_eq!(
        cwd("\x1b]7;file://box/home/me\x1b\\"),
        at("box", "/home/me")
    );
    assert_eq!(cwd("\x1b]7;file:///tmp\x07"), at("", "/tmp"));
    assert_eq!(cwd(""), None);
}

#[test]
fn percent_escapes_are_decoded() {
    assert_eq!(
        cwd("\x1b]7;file://box/home/me/my%20files/caf%C3%A9\x07"),
        at("box", "/home/me/my files/caf\u{e9}")
    );
}

#[test]
fn a_later_report_replaces_an_earlier_one() {
    assert_eq!(
        cwd("\x1b]7;file://box/a\x07\x1b]7;file://box/b\x07"),
        at("box", "/b")
    );
}

#[test]
fn an_empty_report_forgets_the_directory() {
    assert_eq!(cwd("\x1b]7;file://box/a\x07\x1b]7;\x07"), None);
    assert_eq!(cwd("\x1b]7;file://box/a\x07\x1b]7\x07"), None);
}

#[test]
fn a_report_that_cannot_be_understood_changes_nothing() {
    for bad in [
        "/home/me",
        "http://box/home",
        "file://box",
        "file://box/bad%zz",
        "file://box/nul%00",
        "file://box/new%0Aline",
    ] {
        let input = format!("\x1b]7;file://box/good\x07\x1b]7;{bad}\x07");
        assert_eq!(cwd(&input), at("box", "/good"), "{bad:?}");
    }
}

#[test]
fn a_report_at_the_length_limit_is_kept_and_one_byte_more_is_not() {
    let prefix = "file://box/";
    let at_limit = format!(
        "{prefix}{}",
        "d".repeat(MAX_WORKING_DIRECTORY_BYTES - prefix.len())
    );
    assert_eq!(at_limit.len(), MAX_WORKING_DIRECTORY_BYTES);
    let got = cwd(&format!("\x1b]7;{at_limit}\x07")).expect("kept");
    assert_eq!(
        got.1.len(),
        MAX_WORKING_DIRECTORY_BYTES - "file://box".len()
    );
    assert_eq!(cwd(&format!("\x1b]7;{at_limit}d\x07")), None);
}

#[test]
fn windows_shells_report_a_plain_path() {
    // The form Windows Terminal's shell-integration guide gives: PowerShell
    // quotes the path, cmd does not.
    assert_eq!(
        cwd("\x1b]9;9;\"C:\\Users\\me\"\x07"),
        at("", "C:\\Users\\me")
    );
    assert_eq!(cwd("\x1b]9;9;C:\\Users\\me\x1b\\"), at("", "C:\\Users\\me"));
    assert_eq!(
        cwd("\x1b]9;9;\"C:\\Users\\me\\My Files; etc\"\x07"),
        at("", "C:\\Users\\me\\My Files; etc")
    );
    // A later report in either form wins.
    assert_eq!(
        cwd("\x1b]9;9;C:\\a\x07\x1b]7;file://box/b\x07"),
        at("box", "/b")
    );
    assert_eq!(
        cwd("\x1b]7;file://box/b\x07\x1b]9;9;C:\\a\x07"),
        at("", "C:\\a")
    );
}

#[test]
fn other_uses_of_osc_9_are_ignored() {
    // Notifications and progress are for later; they must not be mistaken
    // for a directory.
    for other in [
        "\x1b]9;hello\x07",
        "\x1b]9;4;1;50\x07",
        "\x1b]9;9\x07",
        "\x1b]9;9;\x07",
        "\x1b]9;9;\"\"\x07",
        "\x1b]9;99;C:\\a\x07",
    ] {
        assert_eq!(cwd(other), None, "{other:?}");
    }
}

#[test]
fn a_plain_path_over_the_limit_is_ignored() {
    let long = "d".repeat(MAX_WORKING_DIRECTORY_BYTES + 1);
    assert_eq!(cwd(&format!("\x1b]9;9;{long}\x07")), None);
    let fits = "d".repeat(MAX_WORKING_DIRECTORY_BYTES);
    assert_eq!(cwd(&format!("\x1b]9;9;{fits}\x07")), at("", &fits));
}

#[test]
fn a_full_reset_forgets_the_directory() {
    assert_eq!(cwd("\x1b]7;file://box/a\x07\x1bc"), None);
}

// --- Marks -----------------------------------------------------------------------

#[test]
fn each_letter_marks_the_row_the_cursor_is_on() {
    let t = term("\x1b]133;A\x07$ \x1b]133;B\x07ls\r\n\x1b]133;C\x07out\r\n\x1b]133;D;0\x07");
    assert_eq!(
        marks(t.screen()),
        ["prompt input", "output", "finished=0", ""]
    );
}

#[test]
fn a_whole_session_reads_back_row_by_row() {
    // What a shell with integration sends for two commands, the second one
    // failing, and a third prompt.
    let prompt = |status: &str| format!("\x1b]133;D{status}\x07\x1b]133;A\x07$ \x1b]133;B\x07");
    let mut t = Terminal::new(20, 10);
    t.advance(b"\x1b]133;A\x07$ \x1b]133;B\x07true\r\n\x1b]133;C\x07");
    t.advance(
        format!(
            "{}ls nope\r\n\x1b]133;C\x07ls: no such file\r\n",
            prompt(";0")
        )
        .as_bytes(),
    );
    t.advance(prompt(";2").as_bytes());
    assert_eq!(
        marks(t.screen())[..4],
        [
            "prompt input",
            "prompt input output finished=0",
            "output",
            "prompt input finished=2"
        ]
    );
}

#[test]
fn the_status_is_optional_and_a_bad_one_is_no_status() {
    assert_eq!(marks(term("\x1b]133;D\x07").screen())[0], "finished");
    assert_eq!(marks(term("\x1b]133;D;\x07").screen())[0], "finished");
    assert_eq!(marks(term("\x1b]133;D;oops\x07").screen())[0], "finished");
    assert_eq!(marks(term("\x1b]133;D;-1\x07").screen())[0], "finished=-1");
    assert_eq!(
        marks(term("\x1b]133;D;3221225786\x07").screen())[0],
        "finished=-1073741510"
    );
    // A later finish on the same row replaces the status.
    assert_eq!(
        marks(term("\x1b]133;D;1\x07\x1b]133;D\x07").screen())[0],
        "finished"
    );
}

#[test]
fn options_after_the_letter_are_ignored() {
    // kitty, iTerm2 and others add key=value options this terminal has no
    // use for; the mark itself still counts.
    let t = term(
        "\x1b]133;A;aid=7;cl=m;click_events=1\x07\x1b]133;B;x\x07\
         \x1b]133;C;cmdline_url=ls%20-l\x07\x1b]133;D;0;aid=7\x07",
    );
    assert_eq!(marks(t.screen())[0], "prompt input output finished=0");
}

#[test]
fn anything_else_is_not_a_mark() {
    for other in [
        "\x1b]133\x07",
        "\x1b]133;\x07",
        "\x1b]133;a\x07",
        "\x1b]133;AB\x07",
        "\x1b]133;P;k=i\x07",
        "\x1b]133;N\x07",
        "\x1b]1337;A\x07",
    ] {
        let t = term(other);
        assert!(marks(t.screen()).iter().all(String::is_empty), "{other:?}");
    }
}

#[test]
fn marks_scroll_into_history_with_their_rows() {
    let mut t = Terminal::new(10, 2);
    t.advance(b"\x1b]133;A\x07one\r\ntwo\r\n\x1b]133;C\x07three\r\nfour");
    assert_eq!(marks(t.screen()), ["prompt", "", "output", ""]);
    assert_eq!(t.screen().scrollback().len(), 2);
}

#[test]
fn inserting_and_deleting_lines_move_marks_with_their_rows() {
    let t = term("a\r\n\x1b]133;A\x07b\r\nc\x1b[1;1H\x1b[L");
    assert_eq!(marks(t.screen()), ["", "", "prompt", ""]);
    let t = term("a\r\n\x1b]133;A\x07b\r\nc\x1b[1;1H\x1b[M");
    assert_eq!(marks(t.screen()), ["prompt", "", "", ""]);
}

#[test]
fn clearing_the_screen_clears_the_marks_and_erasing_a_line_does_not() {
    let marked = "\x1b]133;A\x07one\r\n\x1b]133;C\x07two";
    // Erasing within the line: the shell redrawing its prompt.
    let t = term(&format!("{marked}\x1b[1;1H\x1b[2K"));
    assert_eq!(marks(t.screen()), ["prompt", "output", "", ""]);
    // Clear screen (what Ctrl+L sends): everything on it is gone.
    let t = term(&format!("{marked}\x1b[2J"));
    assert_eq!(marks(t.screen()), ["", "", "", ""]);
    // Erase below, from the first row.
    let t = term(&format!("{marked}\x1b[1;1H\x1b[J"));
    assert_eq!(marks(t.screen()), ["prompt", "", "", ""]);
    // A full reset.
    let t = term(&format!("{marked}\x1bc"));
    assert_eq!(marks(t.screen()), ["", "", "", ""]);
}

#[test]
fn the_alternate_screen_keeps_its_own_marks() {
    let t = term("\x1b]133;A\x07p\x1b[?1049h\x1b]133;C\x07x");
    assert_eq!(marks(t.screen())[0], "output");
    let t = term("\x1b]133;A\x07p\x1b[?1049h\x1b]133;C\x07x\x1b[?1049l");
    assert_eq!(marks(t.screen())[0], "prompt");
}

#[test]
fn marks_stay_on_their_line_through_a_reflow() {
    let mut t = Terminal::new(10, 4);
    // A prompt whose command wraps, then its output.
    t.advance(b"\x1b]133;A\x07$ \x1b]133;B\x07echo a long line\r\n\x1b]133;C\x07a long line\r\n");
    assert_eq!(marks(t.screen()), ["prompt input", "", "output", "", ""]);
    t.resize(30, 4);
    assert_eq!(marks(t.screen())[..2], ["prompt input", "output"]);
    t.resize(5, 4);
    let narrow = marks(t.screen());
    assert_eq!(narrow.iter().filter(|m| !m.is_empty()).count(), 2);
    assert_eq!(narrow[0], "prompt input");
    t.resize(10, 4);
    assert_eq!(marks(t.screen()), ["prompt input", "", "output", "", ""]);
}

#[test]
fn a_mark_made_on_the_second_row_of_a_wrapped_line_belongs_to_the_line() {
    let mut t = Terminal::new(6, 3);
    // The line wraps; the mark arrives while the cursor is on its second
    // row. Joined at a wider size, the line has the mark.
    t.advance(b"abcdefgh\x1b]133;C\x07");
    assert_eq!(marks(t.screen()), ["", "output", ""]);
    t.resize(20, 3);
    assert_eq!(marks(t.screen())[0], "output");
    assert_eq!(t.screen().lines()[0].trim_end(), "abcdefgh");
}

#[test]
fn marks_on_both_rows_of_a_wrapped_line_are_joined() {
    let mut t = Terminal::new(6, 3);
    t.advance(b"\x1b]133;A\x07abcdefgh\x1b]133;C\x07");
    assert_eq!(marks(t.screen()), ["prompt", "output", ""]);
    t.resize(20, 3);
    assert_eq!(marks(t.screen())[0], "prompt output");
}

#[test]
fn when_a_line_finished_twice_the_later_status_is_kept() {
    let mut t = Terminal::new(6, 3);
    t.advance(b"\x1b]133;D;1\x07abcdefgh\x1b]133;D;2\x07");
    assert_eq!(marks(t.screen()), ["finished=1", "finished=2", ""]);
    t.resize(20, 3);
    assert_eq!(marks(t.screen())[0], "finished=2");

    // A later row with no finish does not erase the status.
    let mut t = Terminal::new(6, 3);
    t.advance(b"\x1b]133;D;1\x07abcdefgh\x1b]133;C\x07");
    t.resize(20, 3);
    assert_eq!(marks(t.screen())[0], "output finished=1");

    // And a later finish without a status replaces an earlier one with.
    let mut t = Terminal::new(6, 3);
    t.advance(b"\x1b]133;D;1\x07abcdefgh\x1b]133;D\x07");
    t.resize(20, 3);
    assert_eq!(marks(t.screen())[0], "finished");
}

// --- Titles ------------------------------------------------------------------------

#[test]
fn osc_0_sets_title_and_icon_name_and_1_and_2_set_one_each() {
    let t = term("\x1b]0;both\x07");
    assert_eq!(
        (t.screen().title(), t.screen().icon_name()),
        ("both", "both")
    );
    let t = term("\x1b]0;both\x07\x1b]1;icon\x07");
    assert_eq!(
        (t.screen().title(), t.screen().icon_name()),
        ("both", "icon")
    );
    let t = term("\x1b]0;both\x07\x1b]2;title\x07");
    assert_eq!(
        (t.screen().title(), t.screen().icon_name()),
        ("title", "both")
    );
}

#[test]
fn an_icon_name_is_cleaned_and_cut_like_a_title() {
    let long = "x".repeat(MAX_TITLE_BYTES + 100);
    let t = term(&format!("\x1b]1;{long}\x07"));
    assert_eq!(t.screen().icon_name().len(), MAX_TITLE_BYTES);
    // The parser drops C0 controls inside an OSC string; C1 controls and
    // DEL arrive and are removed here.
    let t = term("\x1b]1;a\u{85}b\u{7f}c\x07");
    assert_eq!(t.screen().icon_name(), "abc");
    assert_eq!(term("\x1b]1;icon\x07\x1bc").screen().icon_name(), "");
}

// --- Properties ----------------------------------------------------------------------

proptest! {
    /// Whatever follows OSC 7, 9 or 133, nothing panics, the grid is
    /// untouched, and a directory that is kept is within the limit and has
    /// no control characters.
    #[test]
    fn shell_reports_with_arbitrary_text_are_harmless(
        command in prop::sample::select(vec![7u32, 9, 133]),
        text in prop::collection::vec(
            prop_oneof![
                5 => prop::sample::select(b"file:/%09AaZz;\"\\ABCD-".to_vec()),
                1 => 0x20u8..=0xFF,
            ],
            0..60,
        ),
    ) {
        let mut t = Terminal::new(10, 3);
        t.advance(b"keep");
        let mut input = format!("\x1b]{command};").into_bytes();
        input.extend_from_slice(&text);
        input.push(0x07);
        t.advance(&input);
        prop_assert_eq!(t.screen().check_invariants(), Ok(()));
        let lines = t.screen().lines();
        prop_assert_eq!(lines[0].trim_end(), "keep");
        prop_assert_eq!(t.take_replies(), b"");
        if let Some(directory) = t.screen().working_directory() {
            prop_assert!(directory.path().len() <= MAX_WORKING_DIRECTORY_BYTES);
            prop_assert!(!directory.path().chars().any(char::is_control));
            prop_assert!(!directory.host().chars().any(char::is_control));
            prop_assert!(!directory.path().is_empty());
        }
    }

    /// Lines that each carry some marks keep exactly those marks, in order,
    /// however many of them scroll into history.
    #[test]
    fn every_line_keeps_exactly_its_own_marks(
        lines in prop::collection::vec((any::<bool>(), any::<bool>(), any::<bool>(), prop::option::of(prop::option::of(0i32..256))), 1..30),
        rows in 1usize..6,
    ) {
        let mut t = Terminal::new(12, rows);
        let mut expected = Vec::new();
        for (index, &(prompt, input, output, finished)) in lines.iter().enumerate() {
            if index > 0 {
                t.advance(b"\r\n");
            }
            let mut marks = Marks::default();
            if prompt {
                t.advance(b"\x1b]133;A\x07");
                marks.prompt = true;
            }
            if input {
                t.advance(b"\x1b]133;B\x07");
                marks.input = true;
            }
            t.advance(b"text");
            if output {
                t.advance(b"\x1b]133;C\x07");
                marks.output = true;
            }
            if let Some(status) = finished {
                match status {
                    Some(status) => t.advance(format!("\x1b]133;D;{status}\x07").as_bytes()),
                    None => t.advance(b"\x1b]133;D\x07"),
                }
                marks.finished = true;
                marks.exit_status = status;
            }
            expected.push(describe(marks));
        }
        let mut actual = marks(t.screen());
        actual.truncate(expected.len());
        prop_assert_eq!(actual, expected);
    }
}
