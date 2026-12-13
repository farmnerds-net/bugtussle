//! Golden screens: a byte stream in, an exact screen out.
//!
//! A case is a small text file (`golden/<name>.in`) holding a screen size and
//! the bytes a program would write. Running it produces a snapshot: a text
//! rendering of everything the screen model knows (the grid, the cursor, the
//! pen, modes, styles, grapheme clusters, scrollback). The snapshot is
//! compared with the stored `golden/<name>.snap`.
//!
//! The formats are described in `golden/README.md`. Snapshots are meant to be
//! read by a person in a diff, so they are plain text with one fact per line.

use std::fmt::Write as _;

use bugtussle_core::Terminal;
use bugtussle_core::screen::{CellKind, Color, Modes, Row, Style, Underline};

/// One golden case: a screen and the bytes to feed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    /// Screen width in cells.
    pub cols: usize,
    /// Screen height in cells.
    pub rows: usize,
    /// Treat East Asian ambiguous characters as two cells wide.
    pub ambiguous_wide: bool,
    /// Scrollback limit, when the case sets one.
    pub scrollback: Option<usize>,
    /// The bytes the program writes.
    pub input: Vec<u8>,
}

impl Case {
    /// Parse a case file.
    ///
    /// The header is one directive per line, with `#` starting a comment:
    /// `size COLSxROWS` (required), `ambiguous wide`, `scrollback LINES`. A
    /// line holding only `---` ends the header. Everything after it is the
    /// input, in the escape notation [`unescape`] reads.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut size = None;
        let mut ambiguous_wide = false;
        let mut scrollback = None;
        let mut lines = text.split_inclusive('\n');
        let mut consumed = 0;
        let mut ended = false;
        for raw in lines.by_ref() {
            consumed += raw.len();
            let line = raw.trim();
            if line == "---" {
                ended = true;
                break;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("size ") {
                let (cols, rows) = rest
                    .split_once('x')
                    .ok_or_else(|| format!("bad size {rest:?}, expected COLSxROWS"))?;
                let parse = |value: &str| {
                    value
                        .trim()
                        .parse::<usize>()
                        .map_err(|err| format!("bad size {rest:?}: {err}"))
                };
                size = Some((parse(cols)?, parse(rows)?));
            } else if line == "ambiguous wide" {
                ambiguous_wide = true;
            } else if let Some(rest) = line.strip_prefix("scrollback ") {
                scrollback = Some(
                    rest.trim()
                        .parse::<usize>()
                        .map_err(|err| format!("bad scrollback {rest:?}: {err}"))?,
                );
            } else {
                return Err(format!("unknown header line {line:?}"));
            }
        }
        if !ended {
            return Err("no `---` line ending the header".to_owned());
        }
        let (cols, rows) = size.ok_or("no `size COLSxROWS` line")?;
        if cols == 0 || rows == 0 {
            return Err("size must be at least 1x1".to_owned());
        }
        Ok(Self {
            cols,
            rows,
            ambiguous_wide,
            scrollback,
            input: unescape(&text[consumed..])?,
        })
    }

    /// Run the case and return the terminal it leaves behind.
    pub fn run(&self) -> Terminal {
        let mut term = Terminal::new(self.cols, self.rows);
        term.screen_mut().set_ambiguous_wide(self.ambiguous_wide);
        if let Some(limit) = self.scrollback {
            term.screen_mut().set_scrollback_limit(limit);
        }
        term.advance(&self.input);
        term
    }
}

/// Turn the escape notation of a case file into bytes.
///
/// Line breaks in the file are ignored, so input can be laid out freely.
/// Everything else is literal UTF-8 except these escapes: `\e` (ESC), `\n`,
/// `\r`, `\t`, `\a` (BEL), `\b` (BS), `\\`, `\xHH` (one byte) and `\u{HEX}`
/// (one character).
pub fn unescape(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\n' | '\r' => {}
            '\\' => match chars.next() {
                Some('e') => out.push(0x1B),
                Some('n') => out.push(b'\n'),
                Some('r') => out.push(b'\r'),
                Some('t') => out.push(b'\t'),
                Some('a') => out.push(0x07),
                Some('b') => out.push(0x08),
                Some('\\') => out.push(b'\\'),
                Some('x') => {
                    let digits: String = chars.by_ref().take(2).collect();
                    let byte = u8::from_str_radix(&digits, 16)
                        .ok()
                        .filter(|_| digits.len() == 2)
                        .ok_or_else(|| format!("bad escape \\x{digits}"))?;
                    out.push(byte);
                }
                Some('u') => {
                    if chars.next() != Some('{') {
                        return Err("bad escape: \\u must be followed by {".to_owned());
                    }
                    let digits: String = chars.by_ref().take_while(|&c| c != '}').collect();
                    let c = u32::from_str_radix(&digits, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .ok_or_else(|| format!("bad escape \\u{{{digits}}}"))?;
                    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                Some(other) => return Err(format!("unknown escape \\{other}")),
                None => return Err("input ends in the middle of an escape".to_owned()),
            },
            other => out.extend_from_slice(other.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    Ok(out)
}

fn color(color: Color) -> String {
    match color {
        Color::Default => "default".to_owned(),
        Color::Indexed(index) => index.to_string(),
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
    }
}

/// A style as words, in a fixed order; `default` when nothing is set.
fn describe_style(style: &Style) -> String {
    let mut parts: Vec<String> = Vec::new();
    if style.fg != Color::Default {
        parts.push(format!("fg={}", color(style.fg)));
    }
    if style.bg != Color::Default {
        parts.push(format!("bg={}", color(style.bg)));
    }
    if style.underline_color != Color::Default {
        parts.push(format!("underline-colour={}", color(style.underline_color)));
    }
    let underline = match style.underline {
        Underline::None => None,
        Underline::Single => Some("underline"),
        Underline::Double => Some("underline=double"),
        Underline::Curly => Some("underline=curly"),
        Underline::Dotted => Some("underline=dotted"),
        Underline::Dashed => Some("underline=dashed"),
    };
    let flags = [
        (underline.is_some(), underline.unwrap_or_default()),
        (style.bold, "bold"),
        (style.dim, "dim"),
        (style.italic, "italic"),
        (style.blink, "blink"),
        (style.inverse, "inverse"),
        (style.hidden, "hidden"),
        (style.strikethrough, "strikethrough"),
        (style.overline, "overline"),
    ];
    parts.extend(
        flags
            .iter()
            .filter(|(set, _)| *set)
            .map(|(_, name)| (*name).to_owned()),
    );
    if parts.is_empty() {
        "default".to_owned()
    } else {
        parts.join(" ")
    }
}

/// The modes that differ from their power-on values: `+name` for one that is
/// on, `-name` for one that is off.
fn describe_modes(modes: &Modes) -> String {
    let defaults = Modes::default();
    let all = [
        ("autowrap", modes.autowrap, defaults.autowrap),
        ("origin", modes.origin, defaults.origin),
        ("insert", modes.insert, defaults.insert),
        (
            "linefeed-newline",
            modes.linefeed_newline,
            defaults.linefeed_newline,
        ),
        (
            "cursor-visible",
            modes.cursor_visible,
            defaults.cursor_visible,
        ),
        ("cursor-blink", modes.cursor_blink, defaults.cursor_blink),
        (
            "application-cursor-keys",
            modes.application_cursor_keys,
            defaults.application_cursor_keys,
        ),
        (
            "application-keypad",
            modes.application_keypad,
            defaults.application_keypad,
        ),
        ("reverse-video", modes.reverse_video, defaults.reverse_video),
        ("focus-events", modes.focus_events, defaults.focus_events),
        (
            "bracketed-paste",
            modes.bracketed_paste,
            defaults.bracketed_paste,
        ),
        (
            "synchronized-output",
            modes.synchronized_output,
            defaults.synchronized_output,
        ),
        ("mouse-x10", modes.mouse_x10, defaults.mouse_x10),
        ("mouse-normal", modes.mouse_normal, defaults.mouse_normal),
        (
            "mouse-button-event",
            modes.mouse_button_event,
            defaults.mouse_button_event,
        ),
        (
            "mouse-any-event",
            modes.mouse_any_event,
            defaults.mouse_any_event,
        ),
        ("mouse-sgr", modes.mouse_sgr, defaults.mouse_sgr),
        (
            "alternate-scroll",
            modes.alternate_scroll,
            defaults.alternate_scroll,
        ),
    ];
    let changed: Vec<String> = all
        .iter()
        .filter(|(_, value, default)| value != default)
        .map(|(name, value, _)| format!("{}{name}", if *value { '+' } else { '-' }))
        .collect();
    if changed.is_empty() {
        "default".to_owned()
    } else {
        changed.join(" ")
    }
}

fn push_row(out: &mut String, row: &Row) {
    out.push('|');
    for cell in row.cells() {
        cell.push_text(out);
    }
    out.push('|');
    if row.is_wrapped() {
        out.push_str(" wrapped");
    }
    out.push('\n');
}

/// Runs of cells with the same non-default style, one per line.
fn push_styles(out: &mut String, label: &str, row: &Row) {
    let cells = row.cells();
    let mut start = 0;
    while start < cells.len() {
        let style = cells[start].style;
        let mut end = start;
        while end + 1 < cells.len() && cells[end + 1].style == style {
            end += 1;
        }
        if style != Style::default() {
            let range = if start == end {
                start.to_string()
            } else {
                format!("{start}-{end}")
            };
            let _ = writeln!(out, "{label}: {range} {}", describe_style(&style));
        }
        start = end + 1;
    }
}

/// Cells holding more than one character, spelled out as code points.
fn push_clusters(out: &mut String, label: &str, row: &Row) {
    for (col, cell) in row.cells().iter().enumerate() {
        if cell.kind == CellKind::WideSpacer || cell.extra().is_empty() {
            continue;
        }
        let codes: Vec<String> = cell
            .text()
            .chars()
            .map(|c| format!("U+{:04X}", u32::from(c)))
            .collect();
        let _ = writeln!(out, "{label},{col}: {}", codes.join(" "));
    }
}

/// Render everything the screen model knows as reviewable text.
pub fn snapshot(term: &Terminal) -> String {
    let screen = term.screen();
    let mut out = String::new();

    let _ = writeln!(out, "size {}x{}", screen.cols(), screen.rows());
    let cursor = screen.cursor();
    let _ = writeln!(
        out,
        "cursor {},{}{}",
        cursor.row,
        cursor.col,
        if cursor.pending_wrap {
            " pending-wrap"
        } else {
            ""
        }
    );
    let _ = writeln!(out, "pen {}", describe_style(&screen.pen()));
    let (top, bottom) = screen.scroll_region();
    let _ = writeln!(out, "region {top}-{bottom}");
    let _ = writeln!(out, "modes {}", describe_modes(screen.modes()));
    let tabs: Vec<String> = screen.tab_stops().map(|col| col.to_string()).collect();
    let _ = writeln!(
        out,
        "tabs {}",
        if tabs.is_empty() {
            "none".to_owned()
        } else {
            tabs.join(",")
        }
    );
    if screen.is_alternate() {
        out.push_str("screen alternate\n");
    }
    if !screen.title().is_empty() {
        let _ = writeln!(out, "title {:?}", screen.title());
    }
    if screen.bell_count() > 0 {
        let _ = writeln!(out, "bells {}", screen.bell_count());
    }

    let scrollback: Vec<&Row> = screen.scrollback().collect();
    if !scrollback.is_empty() {
        let _ = writeln!(out, "--- scrollback ({})", scrollback.len());
        for row in &scrollback {
            push_row(&mut out, row);
        }
    }

    out.push_str("--- screen\n");
    let rows: Vec<&Row> = (0..screen.rows())
        .filter_map(|row| screen.row(row))
        .collect();
    for row in &rows {
        push_row(&mut out, row);
    }

    let mut styles = String::new();
    let mut clusters = String::new();
    for (index, row) in scrollback.iter().enumerate() {
        let label = format!("sb{index}");
        push_styles(&mut styles, &label, row);
        push_clusters(&mut clusters, &label, row);
    }
    for (index, row) in rows.iter().enumerate() {
        let label = index.to_string();
        push_styles(&mut styles, &label, row);
        push_clusters(&mut clusters, &label, row);
    }
    if !styles.is_empty() {
        out.push_str("--- styles\n");
        out.push_str(&styles);
    }
    if !clusters.is_empty() {
        out.push_str("--- clusters\n");
        out.push_str(&clusters);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Case, snapshot, unescape};

    #[test]
    fn unescape_handles_every_escape() {
        assert_eq!(
            unescape(r"a\e[1m\n\r\t\a\b\\\x00\xff\u{e9}\u{1F642}é").unwrap(),
            b"a\x1b[1m\n\r\t\x07\x08\\\x00\xff\xc3\xa9\xf0\x9f\x99\x82\xc3\xa9"
        );
    }

    #[test]
    fn unescape_ignores_line_breaks_but_keeps_spaces() {
        assert_eq!(unescape("a \r\n b\n").unwrap(), b"a  b");
    }

    #[test]
    fn unescape_rejects_bad_escapes() {
        for bad in [
            r"\q",
            r"\x1",
            r"\xzz",
            r"\uzz",
            r"\u{d800}",
            r"\u{zz}",
            "\\",
        ] {
            assert!(unescape(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn case_parses_header_and_input() {
        let case = Case::parse("# a comment\nsize 12x3\nambiguous wide\nscrollback 5\n---\nhi\\n")
            .unwrap();
        assert_eq!((case.cols, case.rows), (12, 3));
        assert!(case.ambiguous_wide);
        assert_eq!(case.scrollback, Some(5));
        assert_eq!(case.input, b"hi\n");
    }

    #[test]
    fn case_rejects_bad_headers() {
        for bad in [
            "---\nhi",
            "size 10x3\nhi",
            "size 10\n---\n",
            "size 0x3\n---\n",
            "size 10x3\ncolour yes\n---\n",
            "size 10x3\nscrollback many\n---\n",
        ] {
            assert!(Case::parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn snapshot_of_a_small_screen() {
        let case = Case::parse("size 6x2\n---\n\\e[1;31mhi\\e[m e\\u{301}\\e]2;t\\a\\a").unwrap();
        assert_eq!(
            snapshot(&case.run()),
            "size 6x2\n\
             cursor 0,4\n\
             pen default\n\
             region 0-1\n\
             modes default\n\
             tabs none\n\
             title \"t\"\n\
             bells 1\n\
             --- screen\n\
             |hi e\u{301}  |\n\
             |      |\n\
             --- styles\n\
             0: 0-1 fg=1 bold\n\
             --- clusters\n\
             0,3: U+0065 U+0301\n"
        );
    }
}
