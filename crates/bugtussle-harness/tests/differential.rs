//! Differential tests: the same bytes fed to BugTussle's core and to
//! `alacritty_terminal`, with everything both keep compared: the visible
//! text, the cursor, each cell's colours and attributes, hyperlinks, and the
//! lines that have scrolled into the history.
//!
//! Neither terminal is the reference (xterm is), so a disagreement is a
//! question, not a verdict. Each one is triaged as `theirs` (Alacritty
//! differs from xterm), `deliberate` (we differ on purpose, with the decision
//! recorded) or a bug of ours, which gets fixed rather than listed. The
//! triage list is `differential/triage.txt`.

// Helper functions in an integration test are test code, but clippy's
// allow-in-tests settings only cover `#[test]` functions themselves.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use alacritty_terminal::Term;
use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::vte::ansi::{Color as TheirColor, NamedColor, Processor};
use bugtussle_core::Terminal;
use bugtussle_core::screen::{CellKind, Color, Row, Underline};
use bugtussle_harness::golden::{Case, Step};

/// What both terminals can be asked for and compared on.
#[derive(Debug, Clone, PartialEq, Eq)]
struct View {
    /// Each visible row as text, trailing blanks removed.
    lines: Vec<String>,
    /// Cursor row and column, counted from 0.
    cursor: (usize, usize),
    /// Whether the alternate screen is showing.
    alternate: bool,
    /// For each visible row, the style of each cell as text, empty for the
    /// default style and `None` where there is nothing to compare (the
    /// right half of a wide character). Blink and overline are left out,
    /// because Alacritty does not keep them.
    styles: Vec<Vec<Option<String>>>,
    /// For each visible row, the address of the hyperlink each cell is in,
    /// in the same form.
    links: Vec<Vec<Option<String>>>,
    /// The lines that have scrolled off the top, oldest first, as text.
    history: Vec<String>,
    /// Cells left empty because a wide character did not fit in the last
    /// column, as (row, column). Only Alacritty marks them.
    skipped: Vec<(usize, usize)>,
}

/// Line the two views up on what can be compared.
///
/// When a wide character does not fit in the last column, the two terminals
/// style the cell it leaves empty differently (rule G14 in the triage
/// list). Where Alacritty still marks such a cell, its style and its
/// hyperlink are left out on both sides.
fn aligned(mut ours: View, mut theirs: View) -> (View, View) {
    for (row, col) in std::mem::take(&mut theirs.skipped) {
        for view in [&mut ours, &mut theirs] {
            for cells in [&mut view.styles, &mut view.links] {
                if let Some(cell) = cells.get_mut(row).and_then(|r| r.get_mut(col)) {
                    *cell = None;
                }
            }
        }
    }
    (ours, theirs)
}

/// Describe a row as runs of equal, non-empty keys: `0-3:bold 7:fg=1`.
/// `None` is a column with nothing to compare (the right half of a wide
/// character); it neither starts nor breaks a run.
fn runs(keys: &[Option<String>]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut open: Option<(usize, usize, &str)> = None;
    for (col, key) in keys.iter().enumerate() {
        let Some(key) = key else { continue };
        match &mut open {
            Some((_, end, current)) if *current == key.as_str() => *end = col,
            _ => {
                if let Some((start, end, current)) = open.take() {
                    out.push(run(start, end, current));
                }
                if !key.is_empty() {
                    open = Some((col, col, key));
                }
            }
        }
    }
    if let Some((start, end, current)) = open {
        out.push(run(start, end, current));
    }
    out.join(" ")
}

fn run(start: usize, end: usize, key: &str) -> String {
    if start == end {
        format!("{start}:{key}")
    } else {
        format!("{start}-{end}:{key}")
    }
}

fn our_color(color: Color) -> Option<String> {
    match color {
        Color::Default => None,
        Color::Indexed(index) => Some(index.to_string()),
        Color::Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
    }
}

fn their_color(color: TheirColor) -> Option<String> {
    match color {
        TheirColor::Named(NamedColor::Foreground | NamedColor::Background) => None,
        TheirColor::Named(name) if (name as usize) < 16 => Some((name as usize).to_string()),
        TheirColor::Named(name) => Some(format!("{name:?}")),
        TheirColor::Indexed(index) => Some(index.to_string()),
        TheirColor::Spec(rgb) => Some(format!("#{:02x}{:02x}{:02x}", rgb.r, rgb.g, rgb.b)),
    }
}

/// One cell's style as text, in a fixed order so two cells in the same
/// style give the same text. Empty for the default style.
#[allow(clippy::too_many_arguments)]
fn style_key(
    fg: Option<String>,
    bg: Option<String>,
    underline: &str,
    underline_color: Option<String>,
    flags: [(bool, &str); 6],
) -> String {
    let mut parts = Vec::new();
    if let Some(fg) = fg {
        parts.push(format!("fg={fg}"));
    }
    if let Some(bg) = bg {
        parts.push(format!("bg={bg}"));
    }
    if !underline.is_empty() {
        parts.push(format!("underline={underline}"));
    }
    if let Some(color) = underline_color {
        parts.push(format!("underline-color={color}"));
    }
    for (set, name) in flags {
        if set {
            parts.push(name.to_owned());
        }
    }
    parts.join(",")
}

fn our_styles(row: &Row) -> (Vec<Option<String>>, Vec<Option<String>>) {
    let mut styles = Vec::new();
    let mut links = Vec::new();
    for cell in row.cells() {
        if cell.kind == CellKind::WideSpacer {
            styles.push(None);
            links.push(None);
            continue;
        }
        let style = cell.style;
        let underline = match style.underline {
            Underline::None => "",
            Underline::Single => "single",
            Underline::Double => "double",
            Underline::Curly => "curly",
            Underline::Dotted => "dotted",
            Underline::Dashed => "dashed",
        };
        styles.push(Some(style_key(
            our_color(style.fg),
            our_color(style.bg),
            underline,
            our_color(style.underline_color),
            [
                (style.bold, "bold"),
                (style.dim, "dim"),
                (style.italic, "italic"),
                (style.inverse, "inverse"),
                (style.hidden, "hidden"),
                (style.strikethrough, "strike"),
            ],
        )));
        links.push(Some(
            cell.link().map(|l| l.uri().to_owned()).unwrap_or_default(),
        ));
    }
    (styles, links)
}

fn ours(cols: usize, rows: usize, steps: &[Step]) -> View {
    let mut term = Terminal::new(cols, rows);
    for step in steps {
        match step {
            Step::Output(bytes) => term.advance(bytes),
            Step::Resize { cols, rows } => term.resize(*cols, *rows),
        }
    }
    let screen = term.screen();
    let (styles, links) = (0..screen.rows())
        .filter_map(|row| screen.row(row))
        .map(our_styles)
        .unzip();
    View {
        lines: screen.lines(),
        cursor: (screen.cursor().row, screen.cursor().col),
        alternate: screen.is_alternate(),
        styles,
        links,
        // While the alternate screen is showing, Alacritty only exposes that
        // screen's grid, which has no history. The primary screen's history
        // can be compared once the program is back on it.
        history: if screen.is_alternate() {
            Vec::new()
        } else {
            screen
                .scrollback()
                .map(|row| row.text().trim_end().to_owned())
                .collect()
        },
        skipped: Vec::new(),
    }
}

fn theirs(cols: usize, rows: usize, steps: &[Step]) -> View {
    let config = Config {
        scrolling_history: 10_000,
        ..Config::default()
    };
    let mut term = Term::new(config, &TermSize::new(cols, rows), VoidListener);
    let mut parser: Processor = Processor::new();
    for step in steps {
        match step {
            Step::Output(bytes) => {
                parser.advance(&mut term, bytes);
                // Alacritty holds output back while a synchronized update is
                // open; release it so both sides have processed everything.
                parser.stop_sync(&mut term);
            }
            Step::Resize { cols, rows } => term.resize(TermSize::new(*cols, *rows)),
        }
    }
    let grid = term.grid();
    let mut skipped = Vec::new();
    let mut read = |line: i32| {
        let mut text = String::new();
        let mut styles = Vec::new();
        let mut links = Vec::new();
        for col in 0..grid.columns() {
            let cell = &grid[Line(line)][Column(col)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                styles.push(None);
                links.push(None);
                continue;
            }
            let flags = cell.flags;
            let underline = if flags.contains(Flags::UNDERLINE) {
                "single"
            } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
                "double"
            } else if flags.contains(Flags::UNDERCURL) {
                "curly"
            } else if flags.contains(Flags::DOTTED_UNDERLINE) {
                "dotted"
            } else if flags.contains(Flags::DASHED_UNDERLINE) {
                "dashed"
            } else {
                ""
            };
            styles.push(Some(style_key(
                their_color(cell.fg),
                their_color(cell.bg),
                underline,
                cell.underline_color().and_then(their_color),
                [
                    (flags.contains(Flags::BOLD), "bold"),
                    (flags.contains(Flags::DIM), "dim"),
                    (flags.contains(Flags::ITALIC), "italic"),
                    (flags.contains(Flags::INVERSE), "inverse"),
                    (flags.contains(Flags::HIDDEN), "hidden"),
                    (flags.contains(Flags::STRIKEOUT), "strike"),
                ],
            )));
            links.push(Some(
                cell.hyperlink()
                    .map(|l| l.uri().to_owned())
                    .unwrap_or_default(),
            ));
            // The cell left empty at the end of a line because a wide
            // character did not fit has no text of its own.
            if flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                if let Ok(row) = usize::try_from(line) {
                    skipped.push((row, col));
                }
                continue;
            }
            // Alacritty stores the tab character in the cell a tab started
            // from, for copying. On screen it is a blank.
            text.push(if cell.c == '\t' { ' ' } else { cell.c });
            text.extend(cell.zerowidth().unwrap_or_default());
        }
        text.truncate(text.trim_end_matches(' ').len());
        (text, styles, links)
    };
    let (mut lines, mut styles, mut links) = (Vec::new(), Vec::new(), Vec::new());
    for row in 0..grid.screen_lines() {
        let (text, style, link) = read(row as i32);
        lines.push(text);
        styles.push(style);
        links.push(link);
    }
    let history = (1..=grid.history_size())
        .rev()
        .map(|back| read(-(back as i32)).0)
        .collect();
    let point = grid.cursor.point;
    View {
        lines,
        cursor: (usize::try_from(point.line.0).unwrap_or(0), point.column.0),
        alternate: term.mode().contains(TermMode::ALT_SCREEN),
        styles,
        links,
        history,
        skipped,
    }
}

fn harness_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// The golden corpus: name and parsed case, sorted by name.
fn corpus() -> BTreeMap<String, Case> {
    let mut cases = BTreeMap::new();
    for entry in std::fs::read_dir(harness_dir().join("golden")).expect("the golden directory") {
        let path = entry.expect("a directory entry").path();
        if path.extension().is_some_and(|e| e == "in") {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).expect("a readable case");
            cases.insert(name, Case::parse(&text).expect("a valid case"));
        }
    }
    cases
}

fn describe(ours: &View, theirs: &View) -> String {
    let mut out = String::new();
    if ours.cursor != theirs.cursor {
        out.push_str(&format!(
            "    cursor: ours {:?}, theirs {:?}\n",
            ours.cursor, theirs.cursor
        ));
    }
    if ours.alternate != theirs.alternate {
        out.push_str(&format!(
            "    alternate screen: ours {}, theirs {}\n",
            ours.alternate, theirs.alternate
        ));
    }
    for (row, (a, b)) in ours.lines.iter().zip(&theirs.lines).enumerate() {
        if a != b {
            out.push_str(&format!(
                "    row {row}: ours {a:?}\n           theirs {b:?}\n"
            ));
        }
    }
    for (what, a, b) in [
        ("styles of row", &ours.styles, &theirs.styles),
        ("links of row", &ours.links, &theirs.links),
    ] {
        for (row, (a, b)) in a.iter().zip(b).enumerate() {
            if a != b {
                out.push_str(&format!(
                    "    {what} {row}: ours {:?}\n           theirs {:?}\n",
                    runs(a),
                    runs(b)
                ));
            }
        }
    }
    if ours.history != theirs.history {
        out.push_str(&format!(
            "    history: ours {} lines, theirs {}\n",
            ours.history.len(),
            theirs.history.len()
        ));
        let different = ours
            .history
            .iter()
            .zip(&theirs.history)
            .enumerate()
            .find(|(_, (a, b))| a != b);
        if let Some((index, (a, b))) = different {
            out.push_str(&format!(
                "    history line {index}: ours {a:?}\n           theirs {b:?}\n"
            ));
        }
    }
    if ours.lines.len() != theirs.lines.len() {
        out.push_str(&format!(
            "    rows: ours {}, theirs {}\n",
            ours.lines.len(),
            theirs.lines.len()
        ));
    }
    out
}

/// The numbers of the generator rules: `// G<n>:` comments in this file and
/// `G<n> |` entries in the triage list.
fn rule_numbers(text: &str, before: &str, after: &str) -> Vec<u32> {
    let mut numbers: Vec<u32> = text
        .lines()
        .filter_map(|line| {
            let rest = line.trim_start().strip_prefix(before)?;
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            rest[digits.len()..]
                .starts_with(after)
                .then(|| digits.parse().ok())?
        })
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

/// Every rule the generator uses to steer around a known disagreement has a
/// triage entry, and every such entry has a rule.
#[test]
fn generator_rules_match_the_triage_list() {
    let in_code = rule_numbers(include_str!("differential.rs"), "// G", ":");
    let listed: Vec<u32> = triage()
        .keys()
        .filter_map(|name| name.strip_prefix('G')?.parse().ok())
        .collect();
    let mut listed = listed;
    listed.sort_unstable();
    assert!(!in_code.is_empty());
    assert_eq!(
        in_code, listed,
        "rules in the code against rules in triage.txt"
    );
}

/// The triage list: case name to (verdict, reason).
fn triage() -> BTreeMap<String, (String, String)> {
    let path = harness_dir().join("differential/triage.txt");
    let text = std::fs::read_to_string(&path).expect("the triage list");
    let mut entries = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.splitn(3, '|').map(str::trim).collect();
        let [name, verdict, reason] = fields[..] else {
            panic!("bad triage line: {line:?}");
        };
        assert!(
            matches!(verdict, "theirs" | "deliberate"),
            "{name}: verdict must be `theirs` or `deliberate`, not {verdict:?}. \
             A bug of ours is fixed, not listed."
        );
        assert!(
            reason.len() >= 20,
            "{name}: the reason is too short to be a reason"
        );
        let previous = entries.insert(name.to_owned(), (verdict.to_owned(), reason.to_owned()));
        assert!(previous.is_none(), "{name}: listed twice");
    }
    entries
}

/// Every golden case either produces the same screen in both terminals or
/// is in the triage list with a verdict and a reason. A listed case that
/// now agrees is an error too, so the list cannot go stale.
#[test]
fn golden_corpus_agrees_or_is_triaged() {
    let triage = triage();
    let corpus = corpus();
    let mut problems = Vec::new();
    let mut compared = 0;
    for (name, case) in &corpus {
        // Alacritty has no ambiguous-width setting, and reflow on resize is
        // each terminal's own design (ours is in docs/DECISIONS.md), so
        // those cases have nothing to compare.
        let comparable = !case.ambiguous_wide
            && !case
                .steps
                .iter()
                .any(|step| matches!(step, Step::Resize { .. }));
        if !comparable {
            if triage.contains_key(name) {
                problems.push(format!("{name}: listed, but it is not a comparable case"));
            }
            continue;
        }
        compared += 1;
        let (a, b) = aligned(
            ours(case.cols, case.rows, &case.steps),
            theirs(case.cols, case.rows, &case.steps),
        );
        match (a == b, triage.get(name)) {
            (true, None) | (false, Some(_)) => {}
            (true, Some(_)) => problems.push(format!(
                "{name}: listed as a disagreement, but the two terminals now agree. \
                 Remove it from differential/triage.txt"
            )),
            (false, None) => problems.push(format!(
                "{name}: the terminals disagree and the case is not triaged:\n{}",
                describe(&a, &b)
            )),
        }
    }
    for name in triage.keys() {
        let generator_rule = name
            .strip_prefix('G')
            .is_some_and(|n| n.parse::<u32>().is_ok());
        if !generator_rule && !corpus.contains_key(name) {
            problems.push(format!("{name}: listed, but there is no such golden case"));
        }
    }
    assert!(compared >= 40, "only {compared} cases were compared");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

mod generated {
    use super::{Step, aligned, describe, ours, theirs};
    use bugtussle_core::Terminal;
    use proptest::prelude::*;

    /// What the rules in [`stream`] need to know about a piece of output.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Kind {
        /// Printed text.
        Text,
        /// Moves the cursor along its row or to an absolute position: CR,
        /// BS, CUF, CUB, CHA, CUP, VPA.
        Move,
        /// Moves the cursor up or down relative to where it is: CUU, CUD,
        /// CNL, CPL.
        Vertical,
        /// Erases or shifts cells within a line or the screen: ED, EL, ECH,
        /// ICH.
        Edit,
        /// DCH, with the number of characters it asks to delete.
        DeleteChars(usize),
        /// Inserts or deletes whole lines: IL, DL.
        Lines,
        /// Sets the scroll region to rows 2 to 4.
        Region,
        /// `4h`: insert mode on.
        InsertMode,
        /// DECSC or DECRC: save or restore the cursor.
        SaveRestore,
        /// CHA: move to a column of the current row.
        Column,
        /// `?6h` or `?6l`: set or reset origin mode.
        Origin,
        /// `?1049h`: switch to the alternate screen.
        EnterAlternate,
        /// `?1049l`: switch back to the primary screen.
        LeaveAlternate,
        /// Everything else: line feed, tab, index, modes, styles, save and
        /// restore, scrolling.
        Other,
    }

    #[derive(Debug, Clone)]
    struct Piece {
        bytes: Vec<u8>,
        kind: Kind,
    }

    fn piece(kind: Kind, text: impl Into<Vec<u8>>) -> Piece {
        Piece {
            bytes: text.into(),
            kind,
        }
    }

    fn fixed(kind: Kind, choices: &[&'static str]) -> impl Strategy<Value = Piece> + use<> {
        prop::sample::select(choices.to_vec()).prop_map(move |text| piece(kind, text))
    }

    /// Pieces built from sequences both terminals implement.
    fn pieces() -> impl Strategy<Value = Vec<Piece>> {
        // G11: autowrap is never turned off, so `?7l` is not in any list
        // below.
        let text = prop_oneof![
            8 => "[a-z]{1,6}".prop_map(|text| piece(Kind::Text, text)),
            2 => Just(piece(Kind::Text, " ")),
            2 => Just(piece(Kind::Text, "日")),
            1 => Just(piece(Kind::Text, "e\u{301}")),
        ];
        let control = prop_oneof![
            fixed(Kind::Move, &["\r", "\r\n", "\x08"]),
            fixed(Kind::Other, &["\n", "\t"]),
        ];
        let csi = (
            prop::collection::vec(0u16..9, 0..3),
            prop::sample::select(b"ABCDEFGHKLMPSTX@dfm".to_vec()),
        )
            .prop_map(|(params, action)| {
                let first = params.first().copied().unwrap_or(0);
                let kind = match action {
                    b'A' | b'B' | b'E' | b'F' => Kind::Vertical,
                    b'C' | b'D' | b'H' | b'd' | b'f' => Kind::Move,
                    b'G' => Kind::Column,
                    b'K' | b'X' | b'@' => Kind::Edit,
                    b'P' => Kind::DeleteChars(usize::from(first.max(1))),
                    b'L' | b'M' => Kind::Lines,
                    _ => Kind::Other,
                };
                let params: Vec<String> = params.iter().map(u16::to_string).collect();
                piece(
                    kind,
                    format!("\x1b[{}{}", params.join(";"), char::from(action)),
                )
            });
        let any = prop_oneof![
            12 => text,
            4 => control,
            8 => csi,
            6 => fixed(
                Kind::Other,
                &[
                    "\x1b[m", "\x1b[1m", "\x1b[2m", "\x1b[3m", "\x1b[4m", "\x1b[7m", "\x1b[8m",
                    "\x1b[9m", "\x1b[22m", "\x1b[23m", "\x1b[24m", "\x1b[27m", "\x1b[28m",
                    "\x1b[29m", "\x1b[31m", "\x1b[42m", "\x1b[39m", "\x1b[49m", "\x1b[93m",
                    "\x1b[104m", "\x1b[38;5;200m", "\x1b[48;5;17m", "\x1b[38;2;1;2;3m",
                    "\x1b[48;2;4;5;6m", "\x1b[4:0m", "\x1b[4:2m", "\x1b[4:3m", "\x1b[4:4m",
                    "\x1b[4:5m", "\x1b[58;5;9m", "\x1b[58;2;7;8;9m", "\x1b[59m", "\x1b[1;3;31m",
                    "\x1b[38:5:100m", "\x1b[38:2::10:20:30m", "\x1b[38:2:10:20:30m",
                ],
            ),
            2 => fixed(
                Kind::Other,
                &["\x1b]8;;http://x\x07", "\x1b]8;id=a;http://y\x1b\\", "\x1b]8;;\x07"],
            ),
            2 => fixed(Kind::Edit, &["\x1b[J", "\x1b[0J", "\x1b[2J"]),
            1 => fixed(Kind::Region, &["\x1b[2;4r"]),
            1 => fixed(Kind::Origin, &["\x1b[?6h", "\x1b[?6l"]),
            1 => fixed(Kind::InsertMode, &["\x1b[4h"]),
            1 => fixed(Kind::SaveRestore, &["\x1b7", "\x1b8"]),
            1 => fixed(Kind::EnterAlternate, &["\x1b[?1049h"]),
            1 => fixed(Kind::LeaveAlternate, &["\x1b[?1049l"]),
            4 => fixed(
                Kind::Other,
                &[
                    "\x1b[r", "\x1b[4l", "\x1bD", "\x1bE", "\x1bM", "\x1b[I", "\x1bH",
                    "\x1b[g",
                ],
            ),
        ];
        prop::collection::vec(any, 0..60)
    }

    /// Join the pieces into one stream, steering around the disagreements
    /// already triaged in `differential/triage.txt` under "Generated
    /// streams". Our own terminal tracks the state the rules depend on.
    fn stream(cols: usize, rows: usize, pieces: &[Piece]) -> Vec<u8> {
        let mut term = Terminal::new(cols, rows);
        let mut out = Vec::new();
        let has_wide = pieces.iter().any(|piece| piece.bytes == "日".as_bytes());
        let uses_origin = pieces.iter().any(|piece| piece.kind == Kind::Origin);
        for piece in pieces {
            let screen = term.screen();
            let pending = screen.cursor().pending_wrap;
            let alternate = screen.is_alternate();
            let origin = screen.modes().origin;
            let region_set = screen.scroll_region() != (0, rows - 1);
            let room = cols - screen.cursor().col;
            let mut bytes = piece.bytes.clone();
            match piece.kind {
                Kind::Text => {}
                // G10: CHA while origin mode is on.
                Kind::Column if origin => continue,
                // G1: anything but text or a cursor move while a wrap is
                // pending.
                Kind::Move | Kind::Column => {}
                _ if pending => continue,
                // G8: erasing, inserting or deleting cells in a stream that
                // prints wide characters.
                Kind::Edit | Kind::DeleteChars(_) | Kind::InsertMode if has_wide => continue,
                // G9: saving and restoring the cursor in a stream that uses
                // origin mode.
                Kind::SaveRestore | Kind::EnterAlternate | Kind::LeaveAlternate if uses_origin => {
                    continue;
                }
                // G2: a scroll region that would be one line tall once its
                // bottom is clamped to the screen.
                Kind::Region if rows < 3 => continue,
                // G13: DL on the first row of the primary screen.
                Kind::Lines if screen.cursor().row == 0 && !alternate && bytes.ends_with(b"M") => {
                    continue;
                }
                // G3: IL and DL return the cursor to the first column.
                Kind::Lines => bytes.push(b'\r'),
                // G4: DCH asked to delete more than the rest of the line.
                Kind::DeleteChars(count) if count > room => continue,
                // G5: `?1049h` on the alternate screen, or `?1049l` on the
                // primary.
                Kind::EnterAlternate if alternate => continue,
                Kind::LeaveAlternate if !alternate => continue,
                // G7: setting or resetting origin mode homes the cursor.
                Kind::Origin => bytes.extend_from_slice(b"\x1b[H"),
                // G6: relative vertical moves stop at the scroll region.
                Kind::Vertical if region_set => continue,
                _ => {}
            }
            term.advance(&bytes);
            out.extend_from_slice(&bytes);
        }
        out
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(3000))]

        /// Streams of sequences both terminals implement produce the same
        /// text, cursor, cell styles and history. Any disagreement is new
        /// and needs a verdict.
        #[test]
        fn generated_streams_agree(cols in 2usize..20, rows in 1usize..8, pieces in pieces()) {
            let bytes = stream(cols, rows, &pieces);
            let steps = [Step::Output(bytes.clone())];
            let (mut a, mut b) = aligned(ours(cols, rows, &steps), theirs(cols, rows, &steps));
            // G12: erase display 2 moves the screen into the history in
            // Alacritty. The histories of a stream that sends it are not
            // compared.
            if bytes.windows(4).any(|window| window == b"\x1b[2J") {
                a.history.clear();
                b.history.clear();
            }
            // G14: the style and hyperlink of the cell left empty when a
            // wide character does not fit in the last column. Alacritty's
            // mark on that cell is removed again when the character is
            // overwritten, so the cell cannot always be told apart: in a
            // stream that prints wide characters, styles and hyperlinks are
            // not compared at all.
            if pieces.iter().any(|piece| piece.bytes == "日".as_bytes()) {
                for view in [&mut a, &mut b] {
                    view.styles.clear();
                    view.links.clear();
                }
            }
            prop_assert!(
                a == b,
                "{}x{} {}\n{}",
                cols,
                rows,
                bugtussle_harness::golden::escape(&bytes),
                describe(&a, &b)
            );
        }
    }
}

#[test]
#[ignore = "exploration helper: BUGTUSSLE_PROBE='COLSxROWS|escaped input'"]
fn probe() {
    let spec = std::env::var("BUGTUSSLE_PROBE").expect("BUGTUSSLE_PROBE");
    for one in spec.split("||") {
        let (size, input) = one.split_once('|').expect("size|input");
        let (cols, rows) = size.split_once('x').expect("COLSxROWS");
        let (cols, rows) = (cols.parse().unwrap(), rows.parse().unwrap());
        let steps = bugtussle_harness::golden::parse_steps(input).expect("valid input");
        let (a, b) = aligned(ours(cols, rows, &steps), theirs(cols, rows, &steps));
        println!("{size} {input}\n  ours   {a:?}\n  theirs {b:?}");
    }
}
