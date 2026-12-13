//! Property tests for the screen model.

use bugtussle_core::Terminal;
use proptest::prelude::*;

/// Terminal output biased toward what exercises the screen: text, wide and
/// combining characters, controls, and well-formed sequences with small
/// parameters, mixed with raw noise.
fn output() -> impl Strategy<Value = Vec<u8>> {
    let text = prop::sample::select(vec![
        "a", "b", "Z", " ", "日", "本", "🙂", "\u{301}", "\u{FE0F}", "\u{FE0E}", "\u{200D}", "🇺",
        "🇸", "👍", "🏽", "☺", "⌚", "─", "é", "\u{1160}", "\u{9BE}",
    ])
    .prop_map(|s| s.as_bytes().to_vec());
    let control =
        prop::sample::select(b"\n\r\t\x08\x07\x0b\x0c\x0e\x0f".to_vec()).prop_map(|b| vec![b]);
    let csi = (
        prop::sample::select(vec!["", "?"]),
        prop::collection::vec(0u16..12, 0..3),
        prop::sample::select(b"ABCDEFGHIJKLMPSTXZ@`abdefghlmrsu".to_vec()),
    )
        .prop_map(|(prefix, params, action)| {
            let params: Vec<String> = params.iter().map(u16::to_string).collect();
            format!("\x1b[{prefix}{}{}", params.join(";"), char::from(action)).into_bytes()
        });
    let modes = prop::sample::select(vec![
        "\x1b[?6h",
        "\x1b[?69h",
        "\x1b[?69l",
        "\x1b[2;5s",
        "\x1b[3;9s",
        "\x1b[?6l",
        "\x1b[?7h",
        "\x1b[?7l",
        "\x1b[4h",
        "\x1b[4l",
        "\x1b[20h",
        "\x1b[?1049h",
        "\x1b[?1049l",
        "\x1b[?47h",
        "\x1b[?47l",
        "\x1b[?1047h",
        "\x1b[?1047l",
        "\x1b[2;4r",
        "\x1b[r",
        "\x1b7",
        "\x1b8",
        "\x1bD",
        "\x1bE",
        "\x1bM",
        "\x1bH",
        "\x1bc",
        "\x1b#8",
        "\x1b(0",
        "\x1b(B",
        "\x1b)0",
        "\x1b[38;5;1m",
        "\x1b[48:2::1:2:3m",
        "\x1b[m",
        "\x1b[3g",
        "\x1b]2;title\x07",
    ])
    .prop_map(|s| s.as_bytes().to_vec());
    let noise = prop::collection::vec(any::<u8>(), 1..6);
    let piece = prop_oneof![6 => text, 2 => control, 4 => csi, 2 => modes, 1 => noise];
    prop::collection::vec(piece, 0..120).prop_map(|pieces| pieces.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// No output panics the screen or leaves it inconsistent, at any size
    /// including the degenerate ones.
    #[test]
    fn any_output_keeps_the_screen_consistent(
        cols in 1usize..14,
        rows in 1usize..7,
        limit in 0usize..5,
        bytes in output(),
    ) {
        let mut term = Terminal::new(cols, rows);
        term.screen_mut().set_scrollback_limit(limit);
        for chunk in bytes.chunks(7) {
            term.advance(chunk);
            if let Err(problem) = term.screen().check_invariants() {
                return Err(TestCaseError::fail(problem));
            }
        }
        prop_assert_eq!(term.screen().cols(), cols);
        prop_assert_eq!(term.screen().rows(), rows);
    }

    /// How the output is split into reads never changes the screen.
    #[test]
    fn chunking_never_changes_the_screen(
        cols in 1usize..14,
        rows in 1usize..7,
        bytes in output(),
        size in 1usize..9,
    ) {
        let mut whole = Terminal::new(cols, rows);
        whole.advance(&bytes);
        let mut pieces = Terminal::new(cols, rows);
        for chunk in bytes.chunks(size) {
            pieces.advance(chunk);
        }
        prop_assert_eq!(whole.screen().lines(), pieces.screen().lines());
        prop_assert_eq!(whole.screen().cursor(), pieces.screen().cursor());
        prop_assert_eq!(whole.screen().pen(), pieces.screen().pen());
    }

    /// Plain ASCII text on a wide enough screen appears exactly as sent.
    #[test]
    fn plain_text_round_trips(text in "[a-zA-Z0-9 .,]{0,40}") {
        let mut term = Terminal::new(60, 2);
        term.advance(text.as_bytes());
        prop_assert_eq!(&term.screen().lines()[0], text.trim_end_matches(' '));
        prop_assert_eq!(term.screen().cursor().col, text.len());
    }
}

/// One cell of the reference model below: which character it belongs to
/// (by position in the printed text), whether it is the right half of a wide
/// character, and the character itself.
type ModelCell = Option<(usize, bool, char)>;

/// An edit of one row at a cursor column, as the model applies it.
#[derive(Debug, Clone, Copy)]
enum RowEdit {
    Delete(usize),
    Insert(usize),
    EraseChars(usize),
    EraseToEnd,
    EraseToStart,
}

impl RowEdit {
    fn sequence(self) -> String {
        match self {
            Self::Delete(n) => format!("\x1b[{n}P"),
            Self::Insert(n) => format!("\x1b[{n}@"),
            Self::EraseChars(n) => format!("\x1b[{n}X"),
            Self::EraseToEnd => "\x1b[K".to_owned(),
            Self::EraseToStart => "\x1b[1K".to_owned(),
        }
    }

    fn apply(self, row: &mut Vec<ModelCell>, col: usize) {
        let cols = row.len();
        match self {
            Self::Delete(n) => {
                let n = n.min(cols - col);
                row.drain(col..col + n);
                row.resize(cols, None);
            }
            Self::Insert(n) => {
                let n = n.min(cols - col);
                row.splice(col..col, std::iter::repeat_n(None, n));
                row.truncate(cols);
            }
            Self::EraseChars(n) => row[col..(col + n).min(cols)].fill(None),
            Self::EraseToEnd => row[col..].fill(None),
            Self::EraseToStart => row[..=col].fill(None),
        }
    }
}

fn row_edit() -> impl Strategy<Value = RowEdit> {
    prop_oneof![
        4 => (1usize..6).prop_map(RowEdit::Delete),
        3 => (1usize..6).prop_map(RowEdit::Insert),
        2 => (1usize..6).prop_map(RowEdit::EraseChars),
        1 => Just(RowEdit::EraseToEnd),
        1 => Just(RowEdit::EraseToStart),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    /// Editing a row never leaves half of a wide character, and never lets
    /// the left half of one character pass for a whole one beside the right
    /// half of another. The model tracks which character each cell came
    /// from, which the screen itself cannot see once cells have moved.
    #[test]
    fn row_edits_keep_only_whole_wide_characters(
        text in prop::collection::vec(prop::sample::select(vec!['a', 'b', 'c', '日', '本', '語']), 0..10),
        edits in prop::collection::vec((row_edit(), 0usize..20), 1..5),
    ) {
        const COLS: usize = 20;
        let mut term = Terminal::new(COLS, 1);
        let mut model: Vec<ModelCell> = Vec::new();
        for (id, &c) in text.iter().enumerate() {
            if c.is_ascii() {
                model.push(Some((id, false, c)));
            } else {
                model.push(Some((id, false, c)));
                model.push(Some((id, true, c)));
            }
        }
        prop_assume!(model.len() < COLS);
        model.resize(COLS, None);
        term.advance(text.iter().collect::<String>().as_bytes());

        for &(edit, col) in &edits {
            term.advance(format!("\x1b[1;{}H{}", col + 1, edit.sequence()).as_bytes());
            edit.apply(&mut model, col);
            // A wide character survives only if both of its own halves are
            // still side by side.
            let before = model.clone();
            let whole = |at: usize| match before[at] {
                None => false,
                Some((_, _, c)) if c.is_ascii() => true,
                Some((id, false, _)) => before.get(at + 1).copied().flatten().is_some_and(|n| n.0 == id && n.1),
                Some((id, true, _)) => at > 0 && before[at - 1].is_some_and(|p| p.0 == id && !p.1),
            };
            for (at, cell) in model.iter_mut().enumerate() {
                if !whole(at) {
                    *cell = None;
                }
            }

            let mut expected = String::new();
            for cell in &model {
                match cell {
                    None => expected.push(' '),
                    Some((_, false, c)) => expected.push(*c),
                    Some((_, true, _)) => {}
                }
            }
            let lines = term.screen().lines();
            prop_assert_eq!(lines[0].trim_end(), expected.trim_end(), "after {:?} at column {}", edit, col);
            prop_assert_eq!(term.screen().check_invariants(), Ok(()));
        }
    }
}
