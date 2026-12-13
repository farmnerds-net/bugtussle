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
use bugtussle_core::screen::MAX_PENDING_REPLY_BYTES;
use libfuzzer_sys::fuzz_target;

const MAX_COLS: u8 = 48;
const MAX_ROWS: u8 = 14;

fn check(term: &Terminal, what: &str) {
    if let Err(problem) = term.screen().check_invariants() {
        panic!("after {what}: {problem}");
    }
    assert!(term.screen().replies().len() <= MAX_PENDING_REPLY_BYTES);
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
                let replies = term.take_replies();
                assert!(
                    replies
                        .iter()
                        .all(|&b| b == 0x1B || (0x20..0x7F).contains(&b))
                );
                rest = tail;
            }
            // A resize command cut short by the end of the input.
            [0xFF, ..] | [] => break,
            [_, tail @ ..] => rest = tail,
        }
    }
    check(&term, "the whole script");
});
