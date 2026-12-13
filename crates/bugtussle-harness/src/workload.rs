//! Benchmark workloads: fixed byte streams that stand in for what real
//! programs send, and the code that runs each one against the core.
//!
//! Two benchmark runners share them. The instruction-count runner
//! (`bench-ir`, driven by `scripts/bench.sh`) is what CI gates on, because
//! instruction counts do not depend on how busy a shared runner is. The
//! wall-clock runner (`benches/wallclock.rs`, criterion) is for a quiet
//! machine.
//!
//! Every workload is generated from a fixed seed, so it is the same bytes on
//! every machine and in every run. A test pins each stream's hash: a
//! workload is part of the measurement, and changing one silently would make
//! the numbers before and after incomparable.
//!
//! The scenario names follow the ones terminal benchmarks commonly use
//! (plain scrolling text, dense coloured cells, cursor motion, scrolling
//! inside a region, a full-screen repaint). The generators are our own.

use std::fmt::Write as _;
use std::hint::black_box;

use bugtussle_core::Terminal;
use bugtussle_core::parser::{Params, Parser, Perform};

/// Screen width every screen workload runs at.
pub const COLS: usize = 120;
/// Screen height every screen workload runs at.
pub const ROWS: usize = 40;
/// Each stream is generated until it reaches at least this many bytes.
pub const TARGET_BYTES: usize = 256 * 1024;

/// What a workload measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The parser alone, with a performer that only counts events.
    Parser,
    /// Parser and screen model together: bytes in, screen updated.
    Screen,
    /// Resizing a terminal whose scrollback is already full of text. Filling
    /// it is preparation and is not measured.
    Reflow,
}

/// One benchmark workload.
#[derive(Debug, Clone, Copy)]
pub struct Workload {
    /// Stable name, used in reports and to compare runs.
    pub name: &'static str,
    /// One line on what real-world output this stands in for.
    pub about: &'static str,
    /// What is measured.
    pub kind: Kind,
    build: fn() -> Vec<u8>,
}

/// Every workload, in report order.
pub const ALL: &[Workload] = &[
    Workload {
        name: "parser/plain",
        about: "plain ASCII text in lines, like a log file",
        kind: Kind::Parser,
        build: plain,
    },
    Workload {
        name: "parser/sgr",
        about: "text with a colour change before every word",
        kind: Kind::Parser,
        build: sgr,
    },
    Workload {
        name: "parser/utf8",
        about: "text in two-, three- and four-byte UTF-8",
        kind: Kind::Parser,
        build: utf8,
    },
    Workload {
        name: "parser/osc",
        about: "hyperlinks, titles and shell marks around short text",
        kind: Kind::Parser,
        build: osc,
    },
    Workload {
        name: "screen/plain_scroll",
        about: "plain text scrolling off the top, like `cat` of a log file",
        kind: Kind::Screen,
        build: plain,
    },
    Workload {
        name: "screen/sgr_scroll",
        about: "coloured text scrolling, like a build log or `ls --color`",
        kind: Kind::Screen,
        build: sgr,
    },
    Workload {
        name: "screen/unicode_scroll",
        about: "wide characters, combining marks and emoji sequences, scrolling",
        kind: Kind::Screen,
        build: unicode,
    },
    Workload {
        name: "screen/long_lines",
        about: "lines far wider than the screen, wrapping",
        kind: Kind::Screen,
        build: long_lines,
    },
    Workload {
        name: "screen/dense_cells",
        about: "every cell repainted with its own colours",
        kind: Kind::Screen,
        build: dense_cells,
    },
    Workload {
        name: "screen/cursor_motion",
        about: "a cursor jump before every character",
        kind: Kind::Screen,
        build: cursor_motion,
    },
    Workload {
        name: "screen/scroll_region",
        about: "scrolling, inserting and deleting lines inside a region",
        kind: Kind::Screen,
        build: scroll_region,
    },
    Workload {
        name: "screen/alt_repaint",
        about: "a full-screen program redrawing on the alternate screen",
        kind: Kind::Screen,
        build: alt_repaint,
    },
    Workload {
        name: "screen/hyperlinks",
        about: "every word its own hyperlink, like `ls --hyperlink`",
        kind: Kind::Screen,
        build: hyperlinks,
    },
    Workload {
        name: "screen/resize_reflow",
        about: "ten resizes of a terminal with a few thousand lines of history",
        kind: Kind::Reflow,
        build: reflow_text,
    },
];

/// The sizes the reflow workload resizes through, as columns by rows. It
/// ends at the size it started at.
pub const REFLOW_SIZES: &[(usize, usize)] =
    &[(100, 40), (80, 24), (60, 50), (132, 43), (COLS, ROWS)];

/// How many times the reflow workload goes through [`REFLOW_SIZES`].
pub const REFLOW_ROUNDS: usize = 2;

/// Look a workload up by name.
pub fn find(name: &str) -> Option<&'static Workload> {
    ALL.iter().find(|w| w.name == name)
}

/// A workload with its unmeasured preparation done.
#[derive(Debug, Clone)]
pub struct Prepared {
    kind: Kind,
    input: Vec<u8>,
    terminal: Terminal,
}

impl Workload {
    /// The workload's byte stream.
    pub fn input(&self) -> Vec<u8> {
        (self.build)()
    }

    /// Do everything that is not measured: generate the stream, create the
    /// terminal and, for a reflow workload, fill it with text.
    pub fn prepare(&self) -> Prepared {
        let input = self.input();
        let mut terminal = Terminal::new(COLS, ROWS);
        if self.kind == Kind::Reflow {
            terminal.advance(&input);
        }
        Prepared {
            kind: self.kind,
            input,
            terminal,
        }
    }
}

impl Prepared {
    /// Number of input bytes, for throughput figures.
    pub fn bytes(&self) -> usize {
        self.input.len()
    }

    /// The measured part. Returns the terminal it ran against (untouched for
    /// a parser workload) and a number that depends on the work done, so the
    /// work cannot be optimised away and a test can tell it happened.
    pub fn execute(self) -> (Terminal, u64) {
        let Prepared {
            kind,
            input,
            mut terminal,
        } = self;
        let input = black_box(input);
        let witness = match kind {
            Kind::Parser => {
                let mut parser = Parser::new();
                let mut counter = Counter::default();
                parser.advance(&mut counter, &input);
                counter.events
            }
            Kind::Screen => {
                terminal.advance(&input);
                screen_witness(&terminal)
            }
            Kind::Reflow => {
                for _ in 0..REFLOW_ROUNDS {
                    for &(cols, rows) in REFLOW_SIZES {
                        terminal.resize(cols, rows);
                    }
                }
                screen_witness(&terminal)
            }
        };
        (terminal, black_box(witness))
    }
}

fn screen_witness(terminal: &Terminal) -> u64 {
    let screen = terminal.screen();
    let cursor = screen.cursor();
    ((screen.scrollback().len() as u64) << 32) | ((cursor.row as u64) << 16) | cursor.col as u64
}

/// A performer that counts events and makes each one's payload observable,
/// so the parser has to produce it.
#[derive(Default)]
struct Counter {
    events: u64,
}

impl Perform for Counter {
    fn print(&mut self, c: char) {
        black_box(c);
        self.events += 1;
    }

    fn execute(&mut self, byte: u8) {
        black_box(byte);
        self.events += 1;
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
        black_box((intermediates, ignore, byte));
        self.events += 1;
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        black_box((params.flat(), intermediates, ignore, action));
        self.events += 1;
    }

    fn osc_dispatch(&mut self, data: &[u8], bell_terminated: bool) {
        black_box((data, bell_terminated));
        self.events += 1;
    }

    fn hook(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        black_box((params.flat(), intermediates, ignore, action));
        self.events += 1;
    }

    fn put(&mut self, byte: u8) {
        black_box(byte);
        self.events += 1;
    }

    fn unhook(&mut self) {
        self.events += 1;
    }
}

/// FNV-1a, 64-bit. Used to pin each workload's bytes in a test.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

/// xorshift64*: small, fast, and the same on every machine. Nothing here
/// needs statistical quality, only a fixed, varied sequence.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number in `0..n`. `n` must not be zero.
    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 33) as usize % n
    }

    /// A number in `lo..=hi`.
    fn between(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.below(hi - lo + 1)
    }

    fn pick<'a, T: ?Sized>(&mut self, items: &[&'a T]) -> &'a T {
        items[self.below(items.len())]
    }
}

const WORDS: &[&str] = &[
    "the",
    "build",
    "finished",
    "in",
    "warning",
    "error",
    "unused",
    "variable",
    "at",
    "src/main.rs",
    "compiling",
    "linking",
    "running",
    "target/release",
    "tests",
    "passed",
    "failed",
    "ignored",
    "0",
    "17",
    "4096",
    "ok",
    "note:",
    "help:",
    "-->",
    "=",
    "fn",
    "let",
    "mut",
    "cache",
    "request",
    "GET",
    "/index.html",
    "200",
    "404",
    "ms",
    "connection",
    "closed",
    "by",
    "peer",
    "retrying",
    "timeout",
    "2026-12-13T05:57:53Z",
    "INFO",
    "DEBUG",
    "worker",
    "thread",
    "started",
    "queue",
    "depth",
];

/// Append words separated by spaces until the line is about `width`
/// characters long.
fn words_line(rng: &mut Rng, out: &mut String, width: usize) {
    let start = out.len();
    loop {
        out.push_str(rng.pick(WORDS));
        if out.len() - start >= width {
            return;
        }
        out.push(' ');
    }
}

fn plain() -> Vec<u8> {
    let mut rng = Rng::new(1);
    let mut out = String::with_capacity(TARGET_BYTES + 256);
    while out.len() < TARGET_BYTES {
        let width = rng.between(20, 110);
        words_line(&mut rng, &mut out, width);
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn push_sgr(rng: &mut Rng, out: &mut String) {
    match rng.below(6) {
        0 => out.push_str("\x1b[0m"),
        1 => {
            let _ = write!(out, "\x1b[{}m", rng.between(30, 37));
        }
        2 => {
            let _ = write!(
                out,
                "\x1b[1;{};{}m",
                rng.between(90, 97),
                rng.between(40, 47)
            );
        }
        3 => {
            let _ = write!(out, "\x1b[38;5;{}m", rng.below(256));
        }
        4 => {
            let _ = write!(
                out,
                "\x1b[38;2;{};{};{}m",
                rng.below(256),
                rng.below(256),
                rng.below(256)
            );
        }
        _ => {
            let _ = write!(out, "\x1b[4:3;58:5:{}m", rng.below(256));
        }
    }
}

fn sgr() -> Vec<u8> {
    let mut rng = Rng::new(2);
    let mut out = String::with_capacity(TARGET_BYTES + 256);
    while out.len() < TARGET_BYTES {
        let words = rng.between(3, 14);
        for _ in 0..words {
            push_sgr(&mut rng, &mut out);
            out.push_str(rng.pick(WORDS));
            out.push(' ');
        }
        out.push_str("\x1b[0m\r\n");
    }
    out.into_bytes()
}

/// A character from `lo..=hi`. The ranges used below contain no surrogates
/// or unassigned gaps that matter to the parser, which only decodes.
fn char_in(rng: &mut Rng, lo: u32, hi: u32) -> char {
    let code = lo + rng.below((hi - lo + 1) as usize) as u32;
    char::from_u32(code).unwrap_or('?')
}

fn utf8() -> Vec<u8> {
    let mut rng = Rng::new(3);
    let mut out = String::with_capacity(TARGET_BYTES + 256);
    while out.len() < TARGET_BYTES {
        let chars = rng.between(10, 60);
        for _ in 0..chars {
            let c = match rng.below(8) {
                0 => ' ',
                1 => char_in(&mut rng, 0x00C0, 0x00FF),
                2 => char_in(&mut rng, 0x0391, 0x03A1),
                3 => char_in(&mut rng, 0x0410, 0x044F),
                4 | 5 => char_in(&mut rng, 0x4E00, 0x9FFF),
                6 => char_in(&mut rng, 0xAC00, 0xD7A3),
                _ => char_in(&mut rng, 0x1F600, 0x1F64F),
            };
            out.push(c);
        }
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn osc() -> Vec<u8> {
    let mut rng = Rng::new(4);
    let mut out = String::with_capacity(TARGET_BYTES + 256);
    let mut line = 0u32;
    while out.len() < TARGET_BYTES {
        line += 1;
        let _ = write!(out, "\x1b]133;A\x07$ \x1b]133;B\x07");
        match rng.below(3) {
            0 => {
                let _ = write!(out, "\x1b]0;job {line}: {}\x07", rng.pick(WORDS));
            }
            1 => {
                let _ = write!(out, "\x1b]7;file://host/home/user/project/{line}\x1b\\");
            }
            _ => {}
        }
        let links = rng.between(1, 4);
        for _ in 0..links {
            let _ = write!(
                out,
                "\x1b]8;id={};https://example.com/{}/{}\x1b\\{}\x1b]8;;\x1b\\ ",
                rng.below(1000),
                rng.pick(WORDS),
                rng.below(100_000),
                rng.pick(WORDS),
            );
        }
        out.push_str("\x1b]133;D;0\x07\r\n");
    }
    out.into_bytes()
}

/// Whole grapheme clusters of each shape the screen treats differently.
const CLUSTERS: &[&str] = &[
    "e\u{301}",
    "a\u{308}\u{304}",
    "\u{65E5}",
    "\u{672C}",
    "\u{8A9E}",
    "\u{D55C}",
    "\u{AE00}",
    "\u{2764}\u{FE0F}",
    "\u{1F469}\u{200D}\u{1F4BB}",
    "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
    "\u{1F1FA}\u{1F1F8}",
    "\u{1F44D}\u{1F3FD}",
    "\u{1F600}",
    "\u{0915}\u{094D}\u{0937}",
];

fn unicode() -> Vec<u8> {
    let mut rng = Rng::new(5);
    let mut out = String::with_capacity(TARGET_BYTES + 256);
    while out.len() < TARGET_BYTES {
        let items = rng.between(8, 50);
        for _ in 0..items {
            if rng.below(3) == 0 {
                out.push_str(rng.pick(WORDS));
            } else {
                out.push_str(rng.pick(CLUSTERS));
            }
            if rng.below(2) == 0 {
                out.push(' ');
            }
        }
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn long_lines() -> Vec<u8> {
    let mut rng = Rng::new(6);
    let mut out = String::with_capacity(TARGET_BYTES + 4096);
    while out.len() < TARGET_BYTES {
        let width = rng.between(500, 3000);
        words_line(&mut rng, &mut out, width);
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn dense_cells() -> Vec<u8> {
    let mut rng = Rng::new(7);
    let mut out = String::with_capacity(TARGET_BYTES + 128 * 1024);
    while out.len() < TARGET_BYTES {
        out.push_str("\x1b[H");
        for _ in 0..COLS * ROWS {
            let glyph = char::from(b'!' + rng.below(94) as u8);
            let _ = write!(
                out,
                "\x1b[38;5;{};48;5;{}m{glyph}",
                rng.below(256),
                rng.below(256)
            );
        }
    }
    out.push_str("\x1b[0m");
    out.into_bytes()
}

fn cursor_motion() -> Vec<u8> {
    let mut rng = Rng::new(8);
    let mut out = String::with_capacity(TARGET_BYTES + 64);
    while out.len() < TARGET_BYTES {
        let glyph = char::from(b'!' + rng.below(94) as u8);
        let _ = write!(
            out,
            "\x1b[{};{}H{glyph}",
            rng.between(1, ROWS),
            rng.between(1, COLS)
        );
    }
    out.into_bytes()
}

fn scroll_region() -> Vec<u8> {
    let mut rng = Rng::new(9);
    let mut out = String::with_capacity(TARGET_BYTES + 512);
    let (top, bottom) = (5, ROWS - 5);
    let _ = write!(out, "\x1b[{top};{bottom}r");
    while out.len() < TARGET_BYTES {
        match rng.below(8) {
            // A pager scrolling forward: a new line at the bottom margin.
            0..=3 => {
                let _ = write!(out, "\x1b[{bottom};1H\n\r");
                let width = rng.between(10, 100);
                words_line(&mut rng, &mut out, width);
            }
            // Scrolling back: reverse index at the top margin.
            4 => {
                let _ = write!(out, "\x1b[{top};1H\x1bM");
                let width = rng.between(10, 100);
                words_line(&mut rng, &mut out, width);
            }
            // An editor opening and closing lines in the middle.
            5 => {
                let _ = write!(
                    out,
                    "\x1b[{};1H\x1b[{}L",
                    rng.between(top, bottom),
                    rng.between(1, 4)
                );
                let width = rng.between(10, 60);
                words_line(&mut rng, &mut out, width);
            }
            6 => {
                let _ = write!(
                    out,
                    "\x1b[{};1H\x1b[{}M",
                    rng.between(top, bottom),
                    rng.between(1, 4)
                );
            }
            _ => {
                let _ = write!(
                    out,
                    "\x1b[{}S\x1b[{}T",
                    rng.between(1, 3),
                    rng.between(1, 3)
                );
            }
        }
    }
    out.push_str("\x1b[r");
    out.into_bytes()
}

fn alt_repaint() -> Vec<u8> {
    let mut rng = Rng::new(10);
    let mut out = String::with_capacity(TARGET_BYTES + 16 * 1024);
    out.push_str("\x1b[?1049h\x1b[?25l");
    let mut frame = 0u32;
    while out.len() < TARGET_BYTES {
        frame += 1;
        // A reverse-video title bar, padded to the full width.
        let _ = write!(
            out,
            "\x1b[H\x1b[7m frame {frame:<width$}\x1b[0m",
            width = COLS - 7
        );
        for row in 2..ROWS {
            let _ = write!(
                out,
                "\x1b[{row};1H\x1b[K\x1b[2m{:>4} \x1b[0m",
                frame + row as u32
            );
            let segments = rng.between(1, 6);
            for _ in 0..segments {
                let _ = write!(out, "\x1b[38;5;{}m", rng.below(256));
                let width = rng.between(4, 14);
                words_line(&mut rng, &mut out, width);
                out.push(' ');
            }
            out.push_str("\x1b[0m");
        }
        let _ = write!(out, "\x1b[{ROWS};1H\x1b[K\x1b[1m:\x1b[0m");
    }
    out.push_str("\x1b[?25h\x1b[?1049l");
    out.into_bytes()
}

fn hyperlinks() -> Vec<u8> {
    let mut rng = Rng::new(12);
    let mut out = String::with_capacity(TARGET_BYTES + 512);
    let mut file = 0u32;
    while out.len() < TARGET_BYTES {
        let names = rng.between(3, 9);
        for _ in 0..names {
            file += 1;
            let name = rng.pick(WORDS);
            let _ = write!(
                out,
                "\x1b]8;;file://host/home/user/project/{file}/{name}\x1b\\{name}\x1b]8;;\x1b\\  "
            );
        }
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn reflow_text() -> Vec<u8> {
    let mut rng = Rng::new(11);
    let mut out = String::with_capacity(TARGET_BYTES + 512);
    while out.len() < TARGET_BYTES {
        match rng.below(10) {
            // Mostly short lines, as in a shell session.
            0..=5 => {
                let width = rng.between(1, 70);
                words_line(&mut rng, &mut out, width);
            }
            // Some that wrap at the starting width, and so are rejoined and
            // rewrapped at every other width.
            6 | 7 => {
                let width = rng.between(130, 400);
                words_line(&mut rng, &mut out, width);
            }
            // Some with wide characters and clusters.
            8 => {
                let items = rng.between(5, 60);
                for _ in 0..items {
                    out.push_str(rng.pick(CLUSTERS));
                }
            }
            // And blank lines.
            _ => {}
        }
        out.push_str("\r\n");
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_findable() {
        for (i, w) in ALL.iter().enumerate() {
            assert!(
                ALL[..i].iter().all(|other| other.name != w.name),
                "duplicate workload name {}",
                w.name
            );
            assert_eq!(find(w.name).map(|found| found.name), Some(w.name));
        }
        assert!(find("no/such").is_none());
    }

    #[test]
    fn streams_reach_the_target_size_without_overshooting_far() {
        for w in ALL {
            let len = w.input().len();
            assert!(len >= TARGET_BYTES, "{} is only {len} bytes", w.name);
            assert!(len < TARGET_BYTES * 2, "{} is {len} bytes", w.name);
        }
    }

    #[test]
    fn streams_are_valid_utf8() {
        // The generators build strings, so this holds by construction; the
        // test is here so a future byte-level generator has to say so.
        for w in ALL {
            assert!(std::str::from_utf8(&w.input()).is_ok(), "{}", w.name);
        }
    }

    /// The exact bytes of each workload. If this fails, a workload changed:
    /// instruction counts before and after are no longer comparable. Update
    /// the hash in the same PR and say so in `docs/DECISIONS.md`.
    #[test]
    fn streams_are_pinned() {
        let expected: &[(&str, u64)] = &[
            ("parser/plain", 0x4F250A5EC7FBB899),
            ("parser/sgr", 0x2F957D653B530D56),
            ("parser/utf8", 0x43C47744C7510E88),
            ("parser/osc", 0xB60CD3B91C4D1708),
            ("screen/plain_scroll", 0x4F250A5EC7FBB899),
            ("screen/sgr_scroll", 0x2F957D653B530D56),
            ("screen/unicode_scroll", 0x28AABE1462735085),
            ("screen/long_lines", 0x8F5FD597C08EB299),
            ("screen/dense_cells", 0x015907D15FD4CA2F),
            ("screen/cursor_motion", 0xCC28CA4F7091081D),
            ("screen/scroll_region", 0x0F7B2879249FD44F),
            ("screen/alt_repaint", 0x2502400322F3A9F8),
            ("screen/hyperlinks", 0x7D0E3388C5A021DA),
            ("screen/resize_reflow", 0x16331B5D2CFC4A57),
        ];
        let actual: Vec<(&str, u64)> = ALL.iter().map(|w| (w.name, fnv1a(&w.input()))).collect();
        if std::env::var_os("BUGTUSSLE_PRINT_HASHES").is_some() {
            for (name, hash) in &actual {
                println!("            (\"{name}\", {hash:#018X}),");
            }
        }
        assert_eq!(actual, expected);
    }

    #[test]
    fn parser_workloads_produce_events_and_end_in_ground() {
        for w in ALL.iter().filter(|w| w.kind == Kind::Parser) {
            let prepared = w.prepare();
            let bytes = prepared.bytes() as u64;
            let (_, events) = prepared.execute();
            assert!(events > 1000, "{}: only {events} events", w.name);
            assert!(
                events <= bytes,
                "{}: {events} events from {bytes} bytes",
                w.name
            );

            let mut parser = Parser::new();
            parser.advance(&mut Counter::default(), &w.input());
            assert!(parser.is_ground(), "{} ends inside a sequence", w.name);
        }
    }

    #[test]
    fn screen_workloads_leave_a_consistent_screen() {
        for w in ALL.iter().filter(|w| w.kind != Kind::Parser) {
            let (terminal, _) = w.prepare().execute();
            let screen = terminal.screen();
            assert_eq!(screen.check_invariants(), Ok(()), "{}", w.name);
            assert_eq!((screen.cols(), screen.rows()), (COLS, ROWS), "{}", w.name);
            assert!(
                !screen.is_alternate(),
                "{} ends on the alternate screen",
                w.name
            );
            // The repaint workload draws on the alternate screen and then
            // leaves it, so the primary screen it ends on is blank. What it
            // drew is checked in the next test.
            if w.name != "screen/alt_repaint" {
                assert!(
                    screen.lines().iter().any(|line| !line.trim().is_empty()),
                    "{} leaves a blank screen",
                    w.name
                );
            }
        }
    }

    #[test]
    fn the_repaint_workload_fills_the_alternate_screen() {
        let Some(w) = find("screen/alt_repaint") else {
            panic!("the repaint workload is missing");
        };
        let input = w.input();
        let leave = b"\x1b[?25h\x1b[?1049l";
        let Some(body) = input.strip_suffix(leave) else {
            panic!("the repaint workload does not end by leaving the alternate screen");
        };
        let mut terminal = Terminal::new(COLS, ROWS);
        terminal.advance(body);
        let screen = terminal.screen();
        assert!(screen.is_alternate());
        for (row, line) in screen.lines().iter().enumerate() {
            assert!(!line.trim().is_empty(), "row {row} is blank");
        }
    }

    #[test]
    fn scrolling_workloads_fill_scrollback() {
        for name in [
            "screen/plain_scroll",
            "screen/sgr_scroll",
            "screen/unicode_scroll",
            "screen/long_lines",
        ] {
            let Some(w) = find(name) else {
                panic!("{name} is missing");
            };
            let (terminal, _) = w.prepare().execute();
            assert!(
                terminal.screen().scrollback().len() > 1000,
                "{name}: scrollback has {} lines",
                terminal.screen().scrollback().len()
            );
        }
    }

    #[test]
    fn the_hyperlink_workload_links_its_words_and_scrolls() {
        let Some(w) = find("screen/hyperlinks") else {
            panic!("the hyperlink workload is missing");
        };
        let (terminal, _) = w.prepare().execute();
        let screen = terminal.screen();
        // Most of each line is OSC 8, so there are fewer lines than in the
        // text workloads, but still far more than a screenful.
        assert!(
            screen.scrollback().len() > 300,
            "{} lines",
            screen.scrollback().len()
        );
        let (mut words, mut linked) = (0, 0);
        for row in screen.scrollback() {
            for cell in row.cells() {
                if !cell.is_blank() {
                    words += 1;
                    linked += usize::from(cell.link().is_some());
                }
            }
        }
        assert!(words > 10_000, "only {words} cells of text");
        assert_eq!(linked, words, "every cell of a word is in a link");
    }

    #[test]
    fn workloads_that_stay_on_screen_do_not_scroll_into_history() {
        // If one of these scrolled, it would be measuring scrollback pushes
        // rather than what its name says.
        for name in [
            "screen/dense_cells",
            "screen/cursor_motion",
            "screen/alt_repaint",
        ] {
            let Some(w) = find(name) else {
                panic!("{name} is missing");
            };
            let (terminal, _) = w.prepare().execute();
            assert_eq!(terminal.screen().scrollback().len(), 0, "{name}");
        }
    }

    #[test]
    fn every_reflow_step_changes_the_width_and_the_last_restores_it() {
        // A step to the width the terminal already has would do no reflow,
        // and the workload would measure less than its name says.
        let mut width = COLS;
        for _ in 0..REFLOW_ROUNDS {
            for &(cols, _) in REFLOW_SIZES {
                assert_ne!(cols, width, "a reflow step keeps the width at {width}");
                width = cols;
            }
        }
        assert_eq!(REFLOW_SIZES.last(), Some(&(COLS, ROWS)));
    }

    #[test]
    fn reflow_changes_nothing_once_it_returns_to_the_starting_size() {
        let Some(w) = find("screen/resize_reflow") else {
            panic!("the reflow workload is missing");
        };
        let prepared = w.prepare();
        let text = |t: &Terminal| -> String {
            // Joined logical lines: wrapped rows run together, so the same
            // document reads the same at any width.
            let mut all = String::new();
            let screen = t.screen();
            let rows = screen
                .scrollback()
                .chain((0..screen.rows()).filter_map(|r| screen.row(r)));
            for row in rows {
                all.push_str(&row.text());
                if !row.is_wrapped() {
                    all.push('\n');
                }
            }
            all.trim_end().to_owned()
        };
        let before = text(&prepared.terminal);
        let (after, _) = prepared.execute();
        assert_eq!(text(&after), before);
        assert!(before.lines().count() > 2000, "too little text to reflow");
    }
}
