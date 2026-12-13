//! Fuzz the whole headless terminal: parser, screen model, replies, and
//! resizes mixed into the output.
//!
//! The input is read as a small script. The first three bytes choose the
//! screen size and the scrollback limit. After that, bytes are program
//! output, except that `0xFF c r` resizes the screen and `0xFE` collects the
//! pending replies. (Neither byte can appear in valid UTF-8, so nothing a
//! real program prints is lost by giving them a meaning here.)
//!
//! Whatever the script, the terminal must not panic, hang or grow without
//! bound, and the screen must stay internally consistent.

#![no_main]

use bugtussle_core::Terminal;
use bugtussle_core::parser::{Params, Parser, Perform};
use bugtussle_core::screen::{MAX_PENDING_REPLY_BYTES, MAX_WINDOW_REQUESTS, WindowInfo};
use libfuzzer_sys::fuzz_target;

const MAX_COLS: u8 = 48;
const MAX_ROWS: u8 = 14;

fn check(term: &Terminal, what: &str) {
    if let Err(problem) = term.screen().check_invariants() {
        panic!("after {what}: {problem}");
    }
    assert!(term.screen().replies().len() <= MAX_PENDING_REPLY_BYTES);
    // At most one write waits for each of the two clipboards.
    assert!(term.screen().pending_clipboard_writes().count() <= 2);
    assert!(term.screen().pending_window_requests().len() <= MAX_WINDOW_REQUESTS);
}

/// Checks that the replies are whole control sequences and nothing else.
/// Replies are written to the program's input, so anything that is not a
/// sequence would arrive as typed text.
#[derive(Default)]
struct ReplyChecker {
    in_string: bool,
}

fn printable(byte: u8) -> bool {
    (0x20..0x7F).contains(&byte)
}

impl Perform for ReplyChecker {
    fn print(&mut self, c: char) {
        panic!("a reply contains the text {c:?}");
    }

    fn execute(&mut self, byte: u8) {
        panic!("a reply contains the control character {byte:#04x}");
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, byte: u8) {
        // The only escape sequence in a reply is the string terminator.
        assert!(intermediates.is_empty() && byte == b'\\' && !self.in_string);
    }

    fn csi_dispatch(&mut self, _params: &Params, _intermediates: &[u8], ignore: bool, _action: u8) {
        assert!(!ignore && !self.in_string);
    }

    fn osc_dispatch(&mut self, data: &[u8], _bell_terminated: bool) {
        // An OSC reply ends the way its question did, so it may end in BEL.
        // The parser has already taken the terminator off; what is left
        // must be text with no control character in it. A reported title
        // may hold any other character, so this is not limited to ASCII.
        let text = std::str::from_utf8(data).expect("an OSC reply is UTF-8");
        assert!(!self.in_string && !text.chars().any(char::is_control));
    }

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], ignore: bool, _action: u8) {
        assert!(!ignore && !self.in_string);
        self.in_string = true;
    }

    fn put(&mut self, byte: u8) {
        assert!(self.in_string && printable(byte));
    }

    fn unhook(&mut self) {
        self.in_string = false;
    }
}

fn check_replies(replies: &[u8]) {
    let mut parser = Parser::new();
    let mut checker = ReplyChecker::default();
    parser.advance(&mut checker, replies);
    assert!(
        parser.is_ground() && !checker.in_string,
        "a reply was cut short"
    );
}

fuzz_target!(|data: &[u8]| {
    let [cols, rows, limit, script @ ..] = data else {
        return;
    };
    let mut term = Terminal::new(
        usize::from(cols % MAX_COLS) + 1,
        usize::from(rows % MAX_ROWS) + 1,
    );
    term.screen_mut()
        .set_scrollback_limit(usize::from(limit % 16));
    // Half the runs let programs read the clipboard, so that path and its
    // replies are exercised too. It is off by default.
    term.screen_mut().set_clipboard_read(limit & 0x80 != 0);
    // Likewise checksum reports, which read the screen back and are off by
    // default.
    term.screen_mut().set_checksum_reports(limit & 0x40 != 0);
    // And window operations and title reports, with a window to report on.
    // The window's numbers come from the input, zero-sized cells included.
    if limit & 0x20 != 0 {
        let screen = term.screen_mut();
        screen.set_window_ops(true);
        screen.set_title_reports(true);
        screen.set_window_info(Some(WindowInfo {
            iconified: limit & 0x10 != 0,
            position: (u16::from(*cols), u16::from(*rows)),
            text_position: (u16::from(*rows), u16::from(*cols)),
            window_size: (u16::from(*cols) * 100, u16::from(*rows) * 100),
            text_size: (u16::from(*cols) * 90, u16::from(*rows) * 90),
            screen_size: (u16::from(*cols) * 257, u16::from(*rows) * 257),
            cell_size: (u16::from(*cols % 16), u16::from(*rows % 32)),
        }));
    }

    let mut rest = script;
    while !rest.is_empty() {
        let end = rest
            .iter()
            .position(|&byte| byte >= 0xFE)
            .unwrap_or(rest.len());
        if end > 0 {
            term.advance(&rest[..end]);
            check(&term, "output");
        }
        match &rest[end..] {
            [0xFF, cols, rows, tail @ ..] => {
                term.resize(
                    usize::from(cols % MAX_COLS) + 1,
                    usize::from(rows % MAX_ROWS) + 1,
                );
                check(&term, "a resize");
                rest = tail;
            }
            [0xFE, tail @ ..] => {
                // Play the application: collect clipboard writes, and
                // answer clipboard questions with whatever comes next in
                // the input.
                let _ = term.screen_mut().take_window_requests();
                let _ = term.screen_mut().take_clipboard_writes();
                for request in term.screen_mut().take_clipboard_requests() {
                    let answer = &tail[..tail.len().min(48)];
                    term.screen_mut().answer_clipboard_request(&request, answer);
                }
                check_replies(&term.take_replies());
                rest = tail;
            }
            // A resize command cut short by the end of the input.
            [0xFF, ..] | [] => break,
            [_, tail @ ..] => rest = tail,
        }
    }
    check(&term, "the whole script");
    check_replies(term.screen().replies());
});
