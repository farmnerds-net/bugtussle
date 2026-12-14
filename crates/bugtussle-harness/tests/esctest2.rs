//! Runs esctest2, the conformance suite the spec names, against the core:
//! the suite's Python program on a pseudo-terminal, our terminal on the
//! other end, no window.
//!
//! The suite is GPL-2.0 and is not in this repository. The test needs a
//! checkout at the commit pinned in `esctest2/COMMIT`, named by the
//! `ESCTEST2_DIR` environment variable; CI makes one. See
//! `esctest2/README.md`.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use std::path::Path;
use std::time::Duration;

use bugtussle_core::screen::{
    CHECKSUM_NO_ATTRIBUTES, CHECKSUM_NO_TRIM, CHECKSUM_POSITIVE, CHECKSUM_WHOLE_CHARACTER, Rgb,
    Theme,
};
use bugtussle_harness::esctest2::{
    COMMIT, compare, include_pattern, parse_failing, parse_log, parse_skipped, report, shrink,
};
use bugtussle_harness::session::{ModelWindow, Session};
use bugtussle_pty::Command;

/// The suite takes well under a minute when everything answers. Each report
/// a failing test waits for in vain costs a second, so a bad day is longer.
const PATIENCE: Duration = Duration::from_secs(20 * 60);

/// A message GitHub shows on the check run. The agent building this project
/// cannot read CI logs, only these.
fn annotate(level: &str, message: &str) {
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        let mut message: String = message.chars().take(30_000).collect();
        message = message
            .replace('%', "%25")
            .replace('\r', "%0D")
            .replace('\n', "%0A");
        println!("::{level} title=esctest2::{message}");
    }
}

#[test]
#[ignore = "needs an esctest2 checkout named by ESCTEST2_DIR; CI runs it. See esctest2/README.md"]
fn esctest2_agrees_with_the_lists() {
    let suite = std::env::var("ESCTEST2_DIR")
        .expect("set ESCTEST2_DIR to a checkout of esctest2; see esctest2/README.md");
    let head = std::process::Command::new("git")
        .args(["-C", &suite, "rev-parse", "HEAD"])
        .output()
        .expect("run git");
    assert_eq!(
        String::from_utf8_lossy(&head.stdout).trim(),
        COMMIT,
        "the esctest2 checkout in {suite} is not at the pinned commit"
    );

    let lists = Path::new(env!("CARGO_MANIFEST_DIR")).join("esctest2");
    let failing_path = lists.join("failing.txt");
    let failing_text = std::fs::read_to_string(&failing_path).expect("read failing.txt");
    let failing = parse_failing(&failing_text).expect("failing.txt");
    let skipped_text =
        std::fs::read_to_string(lists.join("skipped.txt")).expect("read skipped.txt");
    let skipped = parse_skipped(&skipped_text).expect("skipped.txt");

    let log_path =
        std::env::temp_dir().join(format!("bugtussle-esctest2-{}.log", std::process::id()));
    // For working on one group of tests: ESCTEST2_ONLY=<regex> runs just
    // the tests it matches and prints why each failure failed. Such a run
    // proves nothing about the lists, so it ends by failing.
    let only = std::env::var("ESCTEST2_ONLY").ok();
    let include = only
        .clone()
        .unwrap_or_else(|| include_pattern(skipped.keys().map(String::as_str)));
    let command = Command::new("python3")
        .arg("esctest.py")
        .arg("--expected-terminal=xterm")
        // The xterm whose source the core was checked against, with its
        // default margin behaviour (esctest2 assumes another default from
        // patch 413 on; xterm's own default is still 7).
        .arg("--xterm-version=414")
        .arg("--xterm-margin-opts=7")
        .arg(format!("--logfile={}", log_path.display()))
        .arg(format!("--include={include}"))
        // The session below allows window operations and gives them a
        // window, so esctest2 is told to expect them to work. Without this
        // it expects the tests that need them to fail, and counts a pass
        // as an error.
        .args(["--options", "xtermWinopsEnabled"])
        .arg("--no-print-logs")
        .current_dir(Path::new(&suite).join("esctest"));
    // esctest2 sets the terminal to 80 columns by 25 rows before each test.
    let mut session = Session::start(&command, 80, 25).expect("start esctest2");
    // esctest2 resizes, moves and iconifies the window and reads titles
    // back. The app refuses all of that by default; here the session plays
    // an application that allows it, with a window to operate on.
    session.open_window(ModelWindow::default());
    // It also writes the clipboard and reads it back (OSC 52). Reading is
    // off by default too.
    session.open_clipboards();
    let screen = session.terminal_mut().screen_mut();
    // The suite takes the text and background colours to be xterm's own
    // defaults, black on white: before each test it sets them to exactly
    // that, and one test expects a reset to bring the same colours back.
    screen.set_theme(Theme {
        foreground: Rgb::new(0x00, 0x00, 0x00),
        background: Rgb::new(0xff, 0xff, 0xff),
        ..Theme::default()
    });
    screen.set_title_reports(true);
    // The suite reads the screen through checksum reports, in the form its
    // README has xterm configured for (`checksumExtension: 23`).
    screen.set_checksum_reports(true);
    screen.set_checksum_extension(
        CHECKSUM_POSITIVE | CHECKSUM_NO_ATTRIBUTES | CHECKSUM_NO_TRIM | CHECKSUM_WHOLE_CHARACTER,
    );
    let exit = session
        .wait_for_exit(PATIENCE)
        .expect("esctest2 runs to the end");
    assert!(
        exit.success(),
        "esctest2 ended with {exit:?}; the screen:\n{}",
        session.lines().join("\n")
    );

    let log = std::fs::read_to_string(&log_path).expect("read the esctest2 log");
    let _ = std::fs::remove_file(&log_path);
    let results = parse_log(&log).expect("the esctest2 log");
    let summary = format!(
        "{}; {} skipped by esctest2/skipped.txt; {} on esctest2/failing.txt",
        results.summary(),
        skipped.len(),
        failing.len()
    );
    println!("esctest2: {summary}");
    annotate("notice", &summary);

    if let Some(only) = only {
        for (name, why) in &results.failed {
            let listed = if failing.contains(name) {
                "listed"
            } else {
                "NOT LISTED"
            };
            let lines: Vec<&str> = why.lines().collect();
            let tail = lines.len().saturating_sub(6);
            println!("\n{name} ({listed}):");
            for line in lines.get(tail..).unwrap_or_default() {
                println!("  {line}");
            }
        }
        panic!("ESCTEST2_ONLY={only}: a partial run, for reading; it is never a pass");
    }

    let comparison = compare(&results, &failing, &skipped);
    if comparison.is_clean() {
        return;
    }
    // Taking tests that now pass off the list is the one change a run may
    // make to it. A new failure is never written down from here.
    let only_progress = comparison.new_failures.is_empty()
        && comparison.stale.is_empty()
        && comparison.skips_that_ran.is_empty();
    if only_progress && std::env::var_os("BUGTUSSLE_BLESS").is_some() {
        std::fs::write(
            &failing_path,
            shrink(&failing_text, &comparison.now_passing),
        )
        .expect("write failing.txt");
        println!(
            "esctest2: took {} test(s) that now pass off failing.txt",
            comparison.now_passing.len()
        );
        return;
    }
    let report = report(&results, &comparison);
    annotate("error", &report);
    panic!("esctest2 disagrees with the lists ({summary}):\n{report}");
}
