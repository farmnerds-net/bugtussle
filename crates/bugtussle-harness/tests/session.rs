//! The headless session, tested with `sh`: a real program on a real
//! pseudo-terminal, shown on the core.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::time::{Duration, Instant};

use bugtussle_harness::session::{Session, SessionError};
use bugtussle_pty::Command;

/// Long enough that a loaded CI machine never hits it by accident; tests that
/// pass do not wait for it.
const PATIENCE: Duration = Duration::from_secs(20);

fn sh(script: &str) -> Session {
    let command = Command::new("sh").arg("-c").arg(script);
    Session::start(&command, 80, 24).expect("start")
}

#[test]
fn the_programs_output_appears_on_the_screen() {
    let mut session = sh("printf 'hello\\nworld'; read line");
    session.wait_for_text("world", PATIENCE).unwrap();
    assert_eq!(session.lines()[..2], ["hello", "world"]);
    assert!(session.shows("hello"));
    assert!(!session.shows("goodbye"));
    assert_eq!(session.received(), 12, "hello CR LF world");
    let cursor = session.terminal().screen().cursor();
    assert_eq!((cursor.row, cursor.col), (1, 5));
}

#[test]
fn the_terminals_replies_reach_the_program() {
    // The program asks where the cursor is, reads the six bytes of the
    // answer, and prints them with the escape character made visible.
    let mut session = sh("stty raw -echo; printf 'abc\\033[6n'; \
         reply=$(dd bs=1 count=6 2>/dev/null); stty sane; \
         printf '\\n[%s]\\n' \"$(printf %s \"$reply\" | tr '\\033' E)\"; read line");
    session.wait_for_text("]", PATIENCE).unwrap();
    assert!(session.shows("[E[1;4R]"), "{:?}", session.lines());
}

#[test]
fn a_program_that_asks_and_leaves_is_not_an_error() {
    // The question arrives, and by the time the answer is written the
    // program may be gone.
    for _ in 0..20 {
        let mut session = sh("printf 'asked\\033[6n'");
        let exit = session.wait_for_exit(PATIENCE).unwrap();
        assert!(exit.success());
        assert!(session.shows("asked"));
    }
}

#[test]
fn typing_reaches_the_program() {
    let mut session = sh("read line; echo \"got <$line>\"; read line");
    session.send(b"some words\n").unwrap();
    session.wait_for_text("got <some words>", PATIENCE).unwrap();
    // The kernel echoed the typing on the line above.
    assert_eq!(session.lines()[..2], ["some words", "got <some words>"]);
}

#[test]
fn a_resize_changes_the_terminal_and_tells_the_program() {
    let mut session = sh("trap 'stty size' WINCH; echo ready; while :; do sleep 0.02; done");
    session.wait_for_text("ready", PATIENCE).unwrap();
    session.resize(100, 30).unwrap();
    session.wait_for_text("30 100", PATIENCE).unwrap();
    let screen = session.terminal().screen();
    assert_eq!((screen.cols(), screen.rows()), (100, 30));
}

#[test]
fn a_wait_that_times_out_reports_what_was_on_the_screen() {
    let mut session = sh("echo something else; read line");
    let started = Instant::now();
    let error = session
        .wait_for_text("never printed", Duration::from_millis(300))
        .unwrap_err();
    assert!(started.elapsed() >= Duration::from_millis(300));
    match &error {
        SessionError::TimedOut {
            what,
            waited,
            screen,
        } => {
            assert_eq!(what, "the text \"never printed\"");
            assert_eq!(*waited, Duration::from_millis(300));
            assert!(screen.contains("something else"), "{screen}");
        }
        other => panic!("expected a timeout, got {other:?}"),
    }
    // The message a failing test prints carries the screen too.
    assert!(error.to_string().contains("something else"));
}

#[test]
fn a_wait_cut_short_by_the_programs_end_says_so() {
    let mut session = sh("echo last words");
    let started = Instant::now();
    let error = session
        .wait_for_text("never printed", PATIENCE)
        .unwrap_err();
    assert!(
        started.elapsed() < PATIENCE,
        "it waited out the whole timeout"
    );
    match error {
        SessionError::Ended { what, screen } => {
            assert_eq!(what, "the text \"never printed\"");
            assert!(screen.contains("last words"), "{screen}");
        }
        other => panic!("expected the end of the program, got {other:?}"),
    }
    assert!(session.has_ended());
}

#[test]
fn something_already_on_the_screen_is_found_after_the_program_ends() {
    let mut session = sh("echo here already");
    session.wait_for_exit(PATIENCE).unwrap();
    session
        .wait_for_text("here already", Duration::ZERO)
        .unwrap();
}

#[test]
fn waiting_for_the_exit_shows_everything_first() {
    let mut session = sh("i=0; while [ $i -lt 5000 ]; do echo line $i; i=$((i+1)); done; exit 3");
    let exit = session.wait_for_exit(PATIENCE).unwrap();
    assert_eq!(exit.code(), Some(3));
    // The last line printed is on the screen, with the cursor below it.
    assert_eq!(session.lines()[22], "line 4999");
    assert_eq!(session.terminal().screen().scrollback().len(), 4977);
    assert!(session.has_ended());
    // Nothing more happens, and asking is harmless.
    assert!(!session.pump(Duration::from_millis(10)).unwrap());
}

#[test]
fn waiting_for_the_exit_of_a_program_that_stays_times_out() {
    let mut session = sh("echo still here; read line");
    let error = session
        .wait_for_exit(Duration::from_millis(200))
        .unwrap_err();
    match error {
        SessionError::TimedOut { what, screen, .. } => {
            assert_eq!(what, "the program to end");
            assert!(screen.contains("still here"));
        }
        other => panic!("expected a timeout, got {other:?}"),
    }
}

#[test]
fn settling_waits_for_the_output_to_pause() {
    // The second half comes far later than the pause being waited for.
    let mut session = sh("printf first; sleep 30; printf second");
    let started = Instant::now();
    session
        .settle(Duration::from_millis(200), PATIENCE)
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(15));
    assert_eq!(session.lines()[0], "first");
}

#[test]
fn settling_on_a_program_that_never_pauses_times_out() {
    let mut session = sh("while :; do echo more; done");
    let error = session
        .settle(Duration::from_millis(200), Duration::from_millis(600))
        .unwrap_err();
    assert!(
        matches!(&error, SessionError::TimedOut { what, .. } if what.contains("output to stop")),
        "{error:?}"
    );
}

#[test]
fn settling_returns_when_the_program_ends() {
    let mut session = sh("echo done");
    session.settle(Duration::from_secs(5), PATIENCE).unwrap();
    assert!(session.has_ended());
    assert_eq!(session.lines()[0], "done");
}

#[test]
fn a_program_that_cannot_be_started_is_an_error() {
    let command = Command::new("bugtussle-no-such-program");
    let error = Session::start(&command, 80, 24).unwrap_err();
    assert!(matches!(
        error,
        SessionError::Pty(bugtussle_pty::Error::Spawn { .. })
    ));
}
