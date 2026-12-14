//! The headless session, tested with `sh`: a real program on a real
//! pseudo-terminal, shown on the core.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::time::{Duration, Instant};

use bugtussle_core::Terminal;
use bugtussle_core::input::{Key, KeyEvent, Modifiers};
use bugtussle_core::screen::{Selection, WindowInfo};
use bugtussle_harness::golden::snapshot;
use bugtussle_harness::session::{Event, ModelWindow, Session, SessionError};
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

// --- The pretend window -----------------------------------------------------------

/// A session with a window, running `script`. The script can wait for the
/// size it asked for with `await_size ROWS COLS`.
fn windowed(script: &str) -> Session {
    let prelude = "await_size() { until [ \"$(stty size)\" = \"$1 $2\" ]; do sleep 0.02; done; }";
    let mut session = sh(&format!("{prelude}; {script}"));
    session.open_window(ModelWindow::default());
    session
}

fn size(session: &Session) -> (usize, usize) {
    let screen = session.terminal().screen();
    (screen.cols(), screen.rows())
}

#[test]
fn without_a_window_a_resize_request_is_ignored() {
    let mut session = sh("printf '\\033[8;30;100t'; echo asked; read line");
    session.wait_for_text("asked", PATIENCE).unwrap();
    assert_eq!(size(&session), (80, 24));
    assert!(session.window().is_none());
}

#[test]
fn a_program_can_resize_the_window_in_cells() {
    let mut session =
        windowed("printf '\\033[8;30;100t'; await_size 30 100; echo resized; read line");
    session.wait_for_text("resized", PATIENCE).unwrap();
    assert_eq!(size(&session), (100, 30));
    // The core was told, so its reports are true.
    let info = session.terminal().screen().window_info().unwrap();
    assert_eq!(info.text_size, (1000, 600));
    assert_eq!(info.window_size, (1008, 628));
}

#[test]
fn a_size_asked_for_right_after_a_resize_is_the_new_size() {
    // Both sequences arrive in one write. The answer must be from after
    // the resize, as it would be from a terminal that resizes at once.
    let mut session = windowed(
        "stty raw -echo; printf '\\033[8;30;100t\\033[18t'; \
         reply=$(dd bs=1 count=11 2>/dev/null); stty sane; \
         printf '\\n[%s]\\n' \"$(printf %s \"$reply\" | tr '\\033' E)\"; read line",
    );
    session.wait_for_text("]", PATIENCE).unwrap();
    assert!(session.shows("[E[8;30;100t]"), "{:?}", session.lines());
}

#[test]
fn switching_to_132_columns_resizes_before_the_next_question() {
    // DECCOLM asks the application for 132 columns. The size asked for in
    // the same write is answered from after the change, and a full reset
    // goes back to 80 the same way.
    let mut session = windowed(
        "stty raw -echo; printf '\\033[?40h\\033[?3h\\033[18t'; \
         wide=$(dd bs=1 count=11 2>/dev/null); \
         printf '\\033c\\033[18t'; \
         narrow=$(dd bs=1 count=10 2>/dev/null); stty sane; \
         printf '[%s][%s]\\n' \"$(printf %s \"$wide\" | tr '\\033' E)\" \"$(printf %s \"$narrow\" | tr '\\033' E)\"; read line",
    );
    session.wait_for_text("]", PATIENCE).unwrap();
    assert!(
        session.shows("[E[8;24;132t][E[8;24;80t]"),
        "{:?}",
        session.lines()
    );
    assert_eq!(size(&session), (80, 24));
}

#[test]
fn setting_the_lines_per_screen_resizes_before_the_next_question() {
    // DECSNLS ends in `|`, not in a letter. The size asked for in the same
    // write is answered from after the change.
    let mut session = windowed(
        "stty raw -echo; printf '\\033[30*|\\033[18t'; \
         tall=$(dd bs=1 count=10 2>/dev/null); stty sane; \
         printf '[%s]\\n' \"$(printf %s \"$tall\" | tr '\\033' E)\"; read line",
    );
    session.wait_for_text("]", PATIENCE).unwrap();
    assert!(session.shows("[E[8;30;80t]"), "{:?}", session.lines());
    assert_eq!(size(&session), (80, 30));
}

#[test]
fn parts_of_a_size_can_be_kept_or_taken_from_the_screen() {
    // Rows left out: kept. Columns zero: as many as the screen holds,
    // 1920 pixels of 10-pixel cells.
    let mut session = windowed("printf '\\033[8;;0t'; await_size 24 192; echo wide; read line");
    session.wait_for_text("wide", PATIENCE).unwrap();
    assert_eq!(size(&session), (192, 24));
}

#[test]
fn a_program_can_resize_the_window_in_pixels() {
    // 415 pixels of 20-pixel rows is 20 rows and a bit; 905 of 10-pixel
    // columns is 90 and a bit. The text area is whole cells.
    let mut session =
        windowed("printf '\\033[4;415;905t'; await_size 20 90; echo resized; read line");
    session.wait_for_text("resized", PATIENCE).unwrap();
    assert_eq!(size(&session), (90, 20));
}

#[test]
fn a_request_larger_than_the_screen_stops_at_the_screen() {
    let mut session = windowed("printf '\\033[8;999;999t'; await_size 54 192; echo big; read line");
    session.wait_for_text("big", PATIENCE).unwrap();
    assert_eq!(size(&session), (192, 54));
}

#[test]
fn a_request_smaller_than_a_cell_stops_at_one_cell() {
    // Five pixels is less than one cell either way. A terminal of no rows
    // or columns cannot exist, and asking for one must not end the session.
    let mut session = windowed("printf '\\033[4;5;5t'; await_size 1 1; printf x; read line");
    session
        .wait_for("one cell holding an x", PATIENCE, |terminal| {
            terminal.screen().lines() == ["x"]
        })
        .unwrap();
    assert_eq!(size(&session), (1, 1));
}

#[test]
fn maximising_and_restoring_come_back_to_the_size_before() {
    let mut session = windowed(
        "printf '\\033[9;1t'; await_size 54 192; echo max; \
         printf '\\033[9;0t'; await_size 24 80; echo back; \
         printf '\\033[9;2t'; await_size 54 80; echo tall; \
         printf '\\033[9;0t'; await_size 24 80; echo again; \
         printf '\\033[9;3t'; await_size 24 192; echo broad; \
         printf '\\033[10;0t'; await_size 24 80; echo left; \
         printf '\\033[10;2t'; await_size 54 192; echo full; \
         printf '\\033[10;2t'; await_size 24 80; echo toggled; read line",
    );
    for word in [
        "max", "back", "tall", "again", "broad", "left", "full", "toggled",
    ] {
        session.wait_for_text(word, PATIENCE).unwrap();
    }
    assert_eq!(size(&session), (80, 24));
}

#[test]
fn moving_and_iconifying_change_what_the_core_reports() {
    let mut session = windowed(
        "printf '\\033[3;7;9t\\033[2t'; echo moved; read line; printf '\\033[1t'; echo shown; read line",
    );
    session.wait_for_text("moved", PATIENCE).unwrap();
    let info: WindowInfo = session.terminal().screen().window_info().unwrap();
    assert_eq!(info.position, (7, 9));
    assert_eq!(info.text_position, (11, 33));
    assert!(info.iconified);
    assert_eq!(session.window().unwrap().position, (7, 9));
    session.send(b"\n").unwrap();
    session.wait_for_text("shown", PATIENCE).unwrap();
    assert!(!session.terminal().screen().window_info().unwrap().iconified);
}

#[test]
fn a_resize_from_the_test_keeps_the_core_informed_too() {
    let mut session = windowed("read line");
    session.resize(120, 40).unwrap();
    let info = session.terminal().screen().window_info().unwrap();
    assert_eq!(info.text_size, (1200, 800));
}

// --- The pretend clipboards ---------------------------------------------------------

#[test]
fn a_program_can_write_the_clipboard_and_read_it_back() {
    // "aGVsbG8=" is "hello" and "Ynll" is "bye". The program writes one and
    // reads it back, then the other, and prints both answers with the
    // escape and bell made visible. Each answer is what was last written.
    let mut session = sh("stty raw -echo; \
         printf '\\033]52;c;aGVsbG8=\\007\\033]52;c;?\\007'; \
         first=$(dd bs=1 count=16 2>/dev/null); \
         printf '\\033]52;c;Ynll\\007\\033]52;c;?\\007'; \
         second=$(dd bs=1 count=12 2>/dev/null); stty sane; \
         printf '\\n[%s][%s]\\n' \"$(printf %s \"$first\" | tr '\\033\\007' 'EB')\" \"$(printf %s \"$second\" | tr '\\033\\007' 'EB')\"; read line");
    session.open_clipboards();
    session.wait_for_text("]", PATIENCE).unwrap();
    assert!(
        session.shows("[E]52;c;aGVsbG8=B][E]52;c;YnllB]"),
        "{:?}",
        session.lines()
    );
    assert_eq!(session.clipboard(Selection::Clipboard), Some(&b"bye"[..]));
    assert_eq!(session.clipboard(Selection::Primary), Some(&b""[..]));
}

#[test]
fn without_clipboards_a_read_gets_no_answer() {
    let mut session =
        sh("printf '\\033]52;c;aGVsbG8=\\007\\033]52;c;?\\007'; echo asked; read line");
    session.wait_for_text("asked", PATIENCE).unwrap();
    assert_eq!(session.clipboard(Selection::Clipboard), None);
    assert_eq!(session.lines()[0], "asked", "no reply was echoed");
}

// --- Keys -------------------------------------------------------------------------

/// A program that sets `modes`, then shows the next `count` bytes it reads
/// with escape made visible as `E`.
fn key_reader(modes: &str, count: usize) -> Session {
    sh(&format!(
        "stty raw -echo; printf '{modes}ready'; \
         keys=$(dd bs=1 count={count} 2>/dev/null); stty sane; \
         printf '\\n[%s]\\n' \"$(printf %s \"$keys\" | tr '\\033' E)\"; read line"
    ))
}

#[test]
fn a_key_is_sent_as_the_terminal_encodes_it() {
    let mut session = key_reader("", 3);
    session.wait_for_text("ready", PATIENCE).unwrap();
    session.key(&KeyEvent::press(Key::Up)).unwrap();
    session.wait_for_text("]", PATIENCE).unwrap();
    assert!(session.shows("[E[A]"), "{:?}", session.lines());
}

#[test]
fn a_key_follows_the_modes_the_program_set() {
    // The program turned on application cursor keys before reading.
    let mut session = key_reader("\\033[?1h", 3);
    session.wait_for_text("ready", PATIENCE).unwrap();
    session.key(&KeyEvent::press(Key::Up)).unwrap();
    session.wait_for_text("]", PATIENCE).unwrap();
    assert!(session.shows("[EOA]"), "{:?}", session.lines());
}

#[test]
fn a_program_that_asks_for_the_kitty_protocol_gets_its_keys_that_way() {
    // The program pushes the disambiguate flag before reading; Escape then
    // arrives as a sequence it can tell from the start of any other.
    let mut session = key_reader("\\033[>1u", 5);
    session.wait_for_text("ready", PATIENCE).unwrap();
    assert_eq!(session.terminal().screen().keyboard_flags(), 1);
    session.key(&KeyEvent::press(Key::Escape)).unwrap();
    session.wait_for_text("]", PATIENCE).unwrap();
    assert!(session.shows("[E[27u]"), "{:?}", session.lines());
}

#[test]
fn a_key_that_sends_nothing_is_not_an_error_and_a_key_is_recorded_as_typing() {
    let mut session = key_reader("", 1);
    session.wait_for_text("ready", PATIENCE).unwrap();
    session.record();
    session.key(&KeyEvent::press(Key::CapsLock)).unwrap();
    assert!(session.recording().is_empty());
    session
        .key(&KeyEvent::press(Key::Char('x')).with(Modifiers::SHIFT))
        .unwrap();
    assert_eq!(session.recording()[0], Event::Typed(b"X".to_vec()));
    session.wait_for_text("[X]", PATIENCE).unwrap();
}

// --- Recording ----------------------------------------------------------------

/// A program that prints, asks where the cursor is, reads the answer, waits
/// for a line and a resize, and prints again.
const TALKATIVE: &str = "stty raw -echo; printf 'abc\\033[6n'; \
     reply=$(dd bs=1 count=6 2>/dev/null); stty sane; trap 'echo resized' WINCH; \
     echo asked; read line; echo \"got $line\"; while :; do sleep 0.02; done";

fn talk(session: &mut Session) {
    session.wait_for_text("asked", PATIENCE).unwrap();
    session.send(b"x\n").unwrap();
    session.wait_for_text("got x", PATIENCE).unwrap();
    session.resize(60, 10).unwrap();
    session.wait_for_text("resized", PATIENCE).unwrap();
}

#[test]
fn a_recording_holds_what_happened_in_order() {
    let mut session = sh(TALKATIVE);
    session.record();
    talk(&mut session);
    let events = session.recording();

    let replies: Vec<&Event> = events
        .iter()
        .filter(|event| matches!(event, Event::Reply(_)))
        .collect();
    assert_eq!(replies, [&Event::Reply(b"\x1b[1;4R".to_vec())]);
    let typed: Vec<&Event> = events
        .iter()
        .filter(|event| matches!(event, Event::Typed(_)))
        .collect();
    assert_eq!(typed, [&Event::Typed(b"x\n".to_vec())]);
    let resizes: Vec<&Event> = events
        .iter()
        .filter(|event| matches!(event, Event::Resize { .. }))
        .collect();
    assert_eq!(resizes, [&Event::Resize { cols: 60, rows: 10 }]);

    // The answer comes right after the output that asked, the typing
    // before its echo, and the resize before what the program says to it.
    let position = |wanted: &dyn Fn(&Event) -> bool| events.iter().position(wanted).unwrap();
    let output_with = |text: &'static [u8]| {
        move |event: &Event| {
            matches!(event, Event::Output(bytes)
                if bytes.windows(text.len()).any(|window| window == text))
        }
    };
    let asked = position(&output_with(b"\x1b[6n"));
    assert_eq!(
        asked + 1,
        position(&|event| matches!(event, Event::Reply(_)))
    );
    assert!(position(&|event| matches!(event, Event::Typed(_))) < position(&output_with(b"got x")));
    assert!(
        position(&|event| matches!(event, Event::Resize { .. }))
            < position(&output_with(b"resized"))
    );

    // Every byte the program wrote is in it, and nothing else.
    let output = session.recorded_output();
    assert_eq!(output.len() as u64, session.received());
    assert!(output.starts_with(b"abc\x1b[6n"));
}

#[test]
fn a_recording_replayed_into_a_fresh_terminal_gives_the_same_screen_and_replies() {
    // What the recording is for: the core, given the same output and the
    // same resizes, ends on the same screen and has said the same things.
    let mut session = sh(TALKATIVE);
    session.record();
    talk(&mut session);

    let mut replay = Terminal::new(80, 24);
    let mut said = Vec::new();
    let mut recorded = Vec::new();
    for event in session.recording() {
        match event {
            Event::Output(bytes) => {
                replay.advance(bytes);
                said.extend(replay.take_replies());
            }
            Event::Resize { cols, rows } => {
                replay.resize(usize::from(*cols), usize::from(*rows));
            }
            Event::Reply(bytes) => recorded.extend_from_slice(bytes),
            Event::Typed(_) => {}
        }
    }
    assert_eq!(snapshot(&replay), snapshot(session.terminal()));
    assert_eq!(said, recorded);
}

#[test]
fn nothing_is_recorded_until_asked_and_recording_again_starts_over() {
    let mut session = sh("echo one; read line; echo two; read line");
    session.wait_for_text("one", PATIENCE).unwrap();
    assert!(session.recording().is_empty());
    assert!(session.recorded_output().is_empty());

    session.record();
    session.send(b"\n").unwrap();
    session.wait_for_text("two", PATIENCE).unwrap();
    let output = session.recorded_output();
    assert!(output.ends_with(b"two\r\n"), "{output:?}");
    assert!(!output.starts_with(b"one"), "{output:?}");

    session.record();
    assert!(session.recording().is_empty());
}

#[test]
fn a_resize_the_program_asked_for_is_recorded_between_the_pieces_of_its_output() {
    // The program resizes the window and writes on, in one breath: the
    // recording has the output up to the request, the resize, and the rest,
    // so a replay resizes at the same point.
    let mut session = windowed("printf 'before\\033[8;10;40tafter'; read line");
    session.record();
    session.wait_for_text("after", PATIENCE).unwrap();
    let events = session.recording();
    let resize = events
        .iter()
        .position(|event| matches!(event, Event::Resize { cols: 40, rows: 10 }))
        .expect("the resize is recorded");
    let before: Vec<u8> = events[..resize]
        .iter()
        .filter_map(|event| match event {
            Event::Output(bytes) => Some(bytes.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(before.ends_with(b"\x1b[8;10;40t"), "{before:?}");
    assert_eq!(session.recorded_output().len() as u64, session.received());
}
