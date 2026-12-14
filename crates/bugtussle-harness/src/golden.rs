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
use bugtussle_core::screen::{
    CellKind, Color, Hyperlink, Modes, Protection, Rgb, Row, Screen, Selection, Special, Style,
    Underline, WindowInfo,
};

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
    /// Answer checksum requests (DECRQCRA), which are refused by default.
    pub checksum_reports: bool,
    /// Allow window operations, refused by default, and give the terminal
    /// the window [`GOLDEN_WINDOW`] to report on.
    pub window_ops: bool,
    /// Answer title and icon-name reports, which are refused by default.
    pub title_reports: bool,
    /// What happens, in order: output from the program, and resizes.
    pub steps: Vec<Step>,
}

/// The window a case with `window ops` has: 800x500 pixels of text in
/// 10x20 pixel cells, 30 and 40 pixels in from the corner of a 1920x1080
/// screen, with a frame of 4 pixels at the sides and 24 above.
pub const GOLDEN_WINDOW: WindowInfo = WindowInfo {
    iconified: false,
    position: (30, 40),
    text_position: (34, 64),
    window_size: (808, 528),
    text_size: (800, 500),
    screen_size: (1920, 1080),
    cell_size: (10, 20),
};

/// One event in a golden case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The program writes these bytes.
    Output(Vec<u8>),
    /// The window is resized to this many columns and rows.
    Resize {
        /// New width in cells.
        cols: usize,
        /// New height in cells.
        rows: usize,
    },
}

impl Case {
    /// Parse a case file.
    ///
    /// The header is one directive per line, with `#` starting a comment:
    /// `size COLSxROWS` (required), `ambiguous wide`, `scrollback LINES`,
    /// `checksum reports`, `window ops`, `title reports`. A
    /// line holding only `---` ends the header. Everything after it is the
    /// input, in the notation [`parse_steps`] reads.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut size = None;
        let mut ambiguous_wide = false;
        let mut scrollback = None;
        let mut checksum_reports = false;
        let mut window_ops = false;
        let mut title_reports = false;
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
            } else if line == "checksum reports" {
                checksum_reports = true;
            } else if line == "window ops" {
                window_ops = true;
            } else if line == "title reports" {
                title_reports = true;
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
            checksum_reports,
            window_ops,
            title_reports,
            steps: parse_steps(&text[consumed..])?,
        })
    }

    /// Run the case and return the terminal it leaves behind.
    pub fn run(&self) -> Terminal {
        let mut term = Terminal::new(self.cols, self.rows);
        term.screen_mut().set_ambiguous_wide(self.ambiguous_wide);
        term.screen_mut()
            .set_checksum_reports(self.checksum_reports);
        if self.window_ops {
            term.screen_mut().set_window_ops(true);
            term.screen_mut().set_window_info(Some(GOLDEN_WINDOW));
        }
        term.screen_mut().set_title_reports(self.title_reports);
        if let Some(limit) = self.scrollback {
            term.screen_mut().set_scrollback_limit(limit);
        }
        for step in &self.steps {
            match step {
                Step::Output(bytes) => term.advance(bytes),
                Step::Resize { cols, rows } => term.resize(*cols, *rows),
            }
        }
        term
    }
}

/// Read up to the closing brace of `\u{...}` or `\R{...}`.
fn braced(chars: &mut std::str::Chars<'_>) -> Result<String, String> {
    let mut inside = String::new();
    for c in chars {
        if c == '}' {
            return Ok(inside);
        }
        inside.push(c);
    }
    Err(format!("no closing brace after {{{inside}"))
}

/// Turn the input section of a case file into steps.
///
/// Line breaks in the file are ignored, so input can be laid out freely.
/// Everything else is literal UTF-8 except these escapes: `\e` (ESC), `\n`,
/// `\r`, `\t`, `\a` (BEL), `\b` (BS), `\\`, `\xHH` (one byte), `\u{HEX}`
/// (one character) and `\R{COLSxROWS}`, which is not output at all but a
/// resize of the window at that point.
pub fn parse_steps(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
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
                    let digits = braced(&mut chars)?;
                    let c = u32::from_str_radix(&digits, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .ok_or_else(|| format!("bad escape \\u{{{digits}}}"))?;
                    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                }
                Some('R') => {
                    if chars.next() != Some('{') {
                        return Err("bad resize: \\R must be followed by {".to_owned());
                    }
                    let size = braced(&mut chars)?;
                    let parsed = size.split_once('x').and_then(|(cols, rows)| {
                        Some((cols.parse::<usize>().ok()?, rows.parse::<usize>().ok()?))
                    });
                    let Some((cols, rows)) = parsed.filter(|&(cols, rows)| cols > 0 && rows > 0)
                    else {
                        return Err(format!("bad resize \\R{{{size}}}, expected COLSxROWS"));
                    };
                    if !out.is_empty() {
                        steps.push(Step::Output(std::mem::take(&mut out)));
                    }
                    steps.push(Step::Resize { cols, rows });
                }
                Some(other) => return Err(format!("unknown escape \\{other}")),
                None => return Err("input ends in the middle of an escape".to_owned()),
            },
            other => out.extend_from_slice(other.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    if !out.is_empty() {
        steps.push(Step::Output(out));
    }
    Ok(steps)
}

/// Turn escape notation into bytes. Like [`parse_steps`], for input that
/// must not contain a resize.
pub fn unescape(text: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    for step in parse_steps(text)? {
        match step {
            Step::Output(mut output) => bytes.append(&mut output),
            Step::Resize { .. } => return Err("a resize is not allowed here".to_owned()),
        }
    }
    Ok(bytes)
}

/// Bytes in the notation case files use, so a reply can be read in a diff:
/// `\e` for ESC, `\\` for a backslash, `\xHH` for anything else that is not
/// printable ASCII.
pub fn escape(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        match byte {
            0x1B => out.push_str("\\e"),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7E => out.push(char::from(byte)),
            _ => {
                let _ = write!(out, "\\x{byte:02x}");
            }
        }
    }
    out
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
        (style.protected, "protected"),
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
        (
            "left-right-margins",
            modes.left_right_margins,
            defaults.left_right_margins,
        ),
        (
            "allow-column-mode",
            modes.allow_column_mode,
            defaults.allow_column_mode,
        ),
        ("132-columns", modes.column_132, defaults.column_132),
        (
            "keep-on-column-change",
            modes.keep_on_column_change,
            defaults.keep_on_column_change,
        ),
        (
            "keyboard-locked",
            modes.keyboard_locked,
            defaults.keyboard_locked,
        ),
        ("send-receive", modes.send_receive, defaults.send_receive),
        ("smooth-scroll", modes.smooth_scroll, defaults.smooth_scroll),
        (
            "backarrow-sends-backspace",
            modes.backarrow_sends_backspace,
            defaults.backarrow_sends_backspace,
        ),
        (
            "tab-wraps-first",
            modes.tab_wraps_first,
            defaults.tab_wraps_first,
        ),
        ("reverse-wrap", modes.reverse_wrap, defaults.reverse_wrap),
        (
            "reverse-wrap-extended",
            modes.reverse_wrap_extended,
            defaults.reverse_wrap_extended,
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
    let marks = row.marks();
    for (set, word) in [
        (marks.prompt, "prompt"),
        (marks.input, "input"),
        (marks.output, "output"),
    ] {
        if set {
            let _ = write!(out, " {word}");
        }
    }
    if marks.finished {
        match marks.exit_status {
            Some(status) => {
                let _ = write!(out, " finished={status}");
            }
            None => out.push_str(" finished"),
        }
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

/// A hyperlink as the snapshot shows it: the id if the program gave one,
/// then the address.
fn describe_link(link: &Hyperlink) -> String {
    match link.id() {
        Some(id) => format!("id={id} {}", link.uri()),
        None => link.uri().to_owned(),
    }
}

/// Runs of cells in the same hyperlink. Links are numbered in the order
/// they first appear, so one link seen in two places shows one number, and
/// two links to the same address with no id show two.
fn push_links(out: &mut String, label: &str, row: &Row, seen: &mut Vec<Hyperlink>) {
    let cells = row.cells();
    let mut start = 0;
    while start < cells.len() {
        let link = cells[start].link();
        let mut end = start;
        while end + 1 < cells.len() && cells[end + 1].link() == link {
            end += 1;
        }
        if let Some(link) = link {
            let number = match seen.iter().position(|known| known == link) {
                Some(index) => index + 1,
                None => {
                    seen.push(link.clone());
                    seen.len()
                }
            };
            let range = if start == end {
                start.to_string()
            } else {
                format!("{start}-{end}")
            };
            let _ = writeln!(out, "{label}: {range} #{number} {}", describe_link(link));
        }
        start = end + 1;
    }
}

/// The colours a program has changed from the theme's, as
/// `index=#rrggbb`, then `fg=`, `bg=` and `cursor=`.
fn changed_colors(screen: &Screen) -> String {
    let palette = screen.palette();
    let theme = palette.theme();
    let mut parts = Vec::new();
    let mut push = |name: &str, now: Rgb, themed: Rgb| {
        if now != themed {
            parts.push(format!("{name}=#{:02x}{:02x}{:02x}", now.r, now.g, now.b));
        }
    };
    for index in 0..=255u8 {
        push(
            &index.to_string(),
            palette.color(index),
            theme.indexed(index),
        );
    }
    push("fg", palette.foreground(), theme.foreground);
    push("bg", palette.background(), theme.background);
    push("cursor", palette.cursor(), theme.cursor);
    // The special colours are the text colour until a program sets them.
    let special = [
        ("bold", Special::Bold),
        ("underline", Special::Underline),
        ("blink", Special::Blink),
        ("reverse", Special::Reverse),
        ("italic", Special::Italic),
    ];
    for (name, which) in special {
        push(name, palette.special(which), palette.foreground());
    }
    parts.join(" ")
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
    let (left, right) = screen.margins();
    if (left, right) == (0, screen.cols() - 1) {
        let _ = writeln!(out, "region {top}-{bottom}");
    } else {
        let _ = writeln!(out, "region {top}-{bottom} columns {left}-{right}");
    }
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
    if !screen.icon_name().is_empty() && screen.icon_name() != screen.title() {
        let _ = writeln!(out, "icon {:?}", screen.icon_name());
    }
    if let Some(directory) = screen.working_directory() {
        let _ = writeln!(
            out,
            "cwd host={:?} path={:?}",
            directory.host(),
            directory.path()
        );
    }
    if screen.bell_count() > 0 {
        let _ = writeln!(out, "bells {}", screen.bell_count());
    }
    if screen.conformance_level() != 5 {
        let _ = writeln!(out, "level {}", screen.conformance_level());
    }
    match screen.protection() {
        Protection::Off => {}
        Protection::Dec => out.push_str("protection dec\n"),
        Protection::Iso => out.push_str("protection iso\n"),
    }
    if screen.title_modes() != 0 {
        let _ = writeln!(out, "title-modes {}", screen.title_modes());
    }
    if screen.keyboard_flags() != 0 || !screen.keyboard_flag_stack().is_empty() {
        let pushed: Vec<String> = screen
            .keyboard_flag_stack()
            .iter()
            .map(u8::to_string)
            .collect();
        let _ = writeln!(
            out,
            "keyboard {}{}",
            screen.keyboard_flags(),
            if pushed.is_empty() {
                String::new()
            } else {
                format!(" over {}", pushed.join(","))
            }
        );
    }
    if screen.pending_window_requests().len() > 0 {
        let requests: Vec<String> = screen
            .pending_window_requests()
            .map(|request| format!("{request:?}"))
            .collect();
        let _ = writeln!(out, "window-requests {}", requests.join(", "));
    }
    if screen.checksum_extension() != 0 {
        let _ = writeln!(out, "checksum-extension {}", screen.checksum_extension());
    }
    if screen.cursor_style() != 0 {
        let _ = writeln!(out, "cursor-style {}", screen.cursor_style());
    }
    if let Some(link) = screen.hyperlink() {
        let _ = writeln!(out, "link {}", describe_link(link));
    }
    let clipboard: Vec<String> = screen
        .pending_clipboard_writes()
        .map(|(selection, data)| {
            let name = match selection {
                Selection::Clipboard => "clipboard",
                Selection::Primary => "primary",
            };
            format!("{name}=\"{}\"", escape(data))
        })
        .collect();
    if !clipboard.is_empty() {
        let _ = writeln!(out, "clipboard {}", clipboard.join(" "));
    }
    let colors = changed_colors(screen);
    if !colors.is_empty() {
        let _ = writeln!(out, "colors {colors}");
    }
    if !screen.replies().is_empty() {
        let _ = writeln!(out, "replies {}", escape(screen.replies()));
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
    let mut links = String::new();
    let mut seen_links = Vec::new();
    for (index, row) in scrollback.iter().enumerate() {
        let label = format!("sb{index}");
        push_styles(&mut styles, &label, row);
        push_clusters(&mut clusters, &label, row);
        push_links(&mut links, &label, row, &mut seen_links);
    }
    for (index, row) in rows.iter().enumerate() {
        let label = index.to_string();
        push_styles(&mut styles, &label, row);
        push_clusters(&mut clusters, &label, row);
        push_links(&mut links, &label, row, &mut seen_links);
    }
    if !styles.is_empty() {
        out.push_str("--- styles\n");
        out.push_str(&styles);
    }
    if !clusters.is_empty() {
        out.push_str("--- clusters\n");
        out.push_str(&clusters);
    }
    if !links.is_empty() {
        out.push_str("--- links\n");
        out.push_str(&links);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Case, Step, escape, parse_steps, snapshot, unescape};

    #[test]
    fn unescape_handles_every_escape() {
        assert_eq!(
            unescape(r"a\e[1m\n\r\t\a\b\\\x00\xff\u{e9}\u{1F642}é").unwrap(),
            b"a\x1b[1m\n\r\t\x07\x08\\\x00\xff\xc3\xa9\xf0\x9f\x99\x82\xc3\xa9"
        );
    }

    #[test]
    fn escape_is_readable_and_round_trips() {
        let bytes = b"\x1b[1;2R\x1bP>|a\\b\x1b\\\x00\xff ";
        assert_eq!(escape(bytes), r"\e[1;2R\eP>|a\\b\e\\\x00\xff ");
        assert_eq!(unescape(&escape(bytes)).unwrap(), bytes);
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
        let case = Case::parse(
            "# a comment\nsize 12x3\nambiguous wide\nscrollback 5\nchecksum reports\n---\nhi\\n",
        )
        .unwrap();
        assert!(case.checksum_reports);
        assert!(!case.window_ops && !case.title_reports);
        let allowing = Case::parse("size 12x3\nwindow ops\ntitle reports\n---\n").unwrap();
        assert!(allowing.window_ops && allowing.title_reports);
        assert!(!Case::parse("size 12x3\n---\n").unwrap().checksum_reports);
        assert_eq!((case.cols, case.rows), (12, 3));
        assert!(case.ambiguous_wide);
        assert_eq!(case.scrollback, Some(5));
        assert_eq!(case.steps, [Step::Output(b"hi\n".to_vec())]);
    }

    #[test]
    fn resizes_split_the_output_into_steps() {
        assert_eq!(
            parse_steps(r"ab\R{20x5}cd\R{3x1}").unwrap(),
            [
                Step::Output(b"ab".to_vec()),
                Step::Resize { cols: 20, rows: 5 },
                Step::Output(b"cd".to_vec()),
                Step::Resize { cols: 3, rows: 1 },
            ]
        );
        for bad in [r"\R20x5", r"\R{20}", r"\R{0x5}", r"\R{axb}", r"\R{20x5"] {
            assert!(parse_steps(bad).is_err(), "{bad:?} should be rejected");
        }
        assert!(unescape(r"ab\R{20x5}").is_err());
        // An escape that never closes its brace is an error, not "to the end".
        assert!(unescape(r"\u{41").is_err());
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
