//! The Unix pseudo-terminal, tested with real programs: `sh`, `cat`, `stty`
//! and `sleep`, which every Unix system has.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::os::unix::process::ExitStatusExt as _;
use std::time::{Duration, Instant};

use bugtussle_pty::{Command, Error, Output, Pty, Size};

/// Long enough that a loaded CI machine never hits it by accident; tests that
/// pass do not wait for it.
const PATIENCE: Duration = Duration::from_secs(20);

fn sh(script: &str) -> Pty {
    spawn(Command::new("sh").arg("-c").arg(script))
}

fn spawn(command: Command) -> Pty {
    Pty::spawn(&command, Size::cells(80, 24)).expect("spawn")
}

/// Reads until `done` is satisfied by everything read so far.
fn read_until(pty: &Pty, done: impl Fn(&str) -> bool) -> String {
    let deadline = Instant::now() + PATIENCE;
    let mut seen = Vec::new();
    loop {
        let text = String::from_utf8_lossy(&seen).into_owned();
        if done(&text) {
            return text;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        match pty.read(left) {
            Output::Data(bytes) => {
                assert!(!bytes.is_empty(), "an empty read was reported as data");
                seen.extend(bytes);
            }
            Output::TimedOut => panic!("timed out; read so far: {text:?}"),
            Output::Closed => panic!("closed early; read so far: {text:?}"),
        }
    }
}

/// Reads everything up to the end of output.
fn read_to_end(pty: &Pty) -> String {
    let deadline = Instant::now() + PATIENCE;
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match pty.read(left) {
            Output::Data(bytes) => seen.extend(bytes),
            Output::TimedOut => panic!(
                "timed out; read so far: {:?}",
                String::from_utf8_lossy(&seen)
            ),
            Output::Closed => return String::from_utf8_lossy(&seen).into_owned(),
        }
    }
}

#[test]
fn output_arrives_and_then_the_end_is_reported() {
    let mut pty = sh("printf 'hello\\n'");
    // The kernel's terminal layer turns the program's newline into CR LF,
    // which is what a terminal emulator must be given.
    assert_eq!(read_to_end(&pty), "hello\r\n");
    assert!(pty.wait().unwrap().success());
    // The end stays the end.
    assert_eq!(pty.read(Duration::from_millis(10)), Output::Closed);
}

#[test]
fn the_exit_code_is_reported() {
    let mut pty = sh("exit 7");
    assert_eq!(pty.wait().unwrap().code(), Some(7));
    // Asking again gives the same answer and does not wait on a process that
    // has already been collected.
    assert_eq!(pty.wait().unwrap().code(), Some(7));
    assert_eq!(pty.try_wait().unwrap().unwrap().code(), Some(7));
}

#[test]
fn a_running_program_has_no_exit_status_yet() {
    let mut pty = sh("read line");
    assert!(pty.try_wait().unwrap().is_none());
    pty.write_all(b"\n").unwrap();
    assert!(pty.wait().unwrap().success());
}

#[test]
fn the_program_sees_the_size_it_was_started_with() {
    let command = Command::new("stty").arg("size");
    let pty = Pty::spawn(&command, Size::cells(132, 43)).unwrap();
    assert_eq!(read_to_end(&pty), "43 132\r\n");
}

#[test]
fn the_pixel_size_reaches_the_program() {
    // `stty -a` does not print pixels, so the size is read back the way a
    // program would read it: the window-size call on its own terminal.
    let size = Size {
        cols: 100,
        rows: 30,
        pixel_width: 900,
        pixel_height: 540,
    };
    let command = Command::new("python3").arg("-c").arg(
        "import fcntl, struct, termios; \
         print(*struct.unpack('HHHH', fcntl.ioctl(0, termios.TIOCGWINSZ, bytes(8))))",
    );
    let Ok(pty) = Pty::spawn(&command, size) else {
        // No Python on this machine; the cell size is covered above.
        return;
    };
    assert_eq!(read_to_end(&pty), "30 100 900 540\r\n");
}

#[test]
fn a_resize_reaches_the_running_program() {
    // The program reports its size each time it is told the size changed.
    let mut pty = sh("trap 'stty size' WINCH; echo ready; while :; do sleep 0.02; done");
    read_until(&pty, |text| text.contains("ready"));
    pty.resize(Size::cells(100, 30)).unwrap();
    read_until(&pty, |text| text.contains("30 100"));
    assert_eq!(pty.size(), Size::cells(100, 30));
    pty.resize(Size::cells(61, 17)).unwrap();
    read_until(&pty, |text| text.contains("17 61"));
}

#[test]
fn a_size_without_columns_or_rows_is_refused() {
    let command = Command::new("true");
    for (cols, rows) in [(0, 24), (80, 0), (0, 0)] {
        let refused = Pty::spawn(&command, Size::cells(cols, rows));
        assert!(
            matches!(refused, Err(Error::BadSize { .. })),
            "{cols}x{rows}"
        );
    }
    let mut pty = sh("read line");
    assert!(matches!(
        pty.resize(Size::cells(0, 5)),
        Err(Error::BadSize { cols: 0, rows: 5 })
    ));
    // A refused resize changes nothing.
    assert_eq!(pty.size(), Size::cells(80, 24));
}

#[test]
fn input_reaches_the_program_and_is_echoed() {
    let mut pty = spawn(Command::new("cat"));
    pty.write_all(b"abc\n").unwrap();
    // Once from the terminal layer's echo, once from `cat` itself.
    read_until(&pty, |text| text == "abc\r\nabc\r\n");
    // Ctrl+D at the start of a line is end of input.
    pty.write_all(&[0x04]).unwrap();
    assert!(pty.wait().unwrap().success());
}

#[test]
fn the_pseudo_terminal_is_the_programs_controlling_terminal() {
    // `/dev/tty` only opens for a process that has a controlling terminal.
    let pty = sh("echo through-dev-tty > /dev/tty");
    assert_eq!(read_to_end(&pty), "through-dev-tty\r\n");
}

#[test]
fn ctrl_c_interrupts_the_program() {
    // The interrupt character only becomes a signal when the pseudo-terminal
    // is the controlling terminal and the program is in its foreground.
    let mut pty = sh("echo ready; exec sleep 1000");
    read_until(&pty, |text| text.contains("ready"));
    pty.write_all(&[0x03]).unwrap();
    let exit = pty.wait().unwrap();
    assert_eq!(exit.signal(), Some(2), "{exit:?}");
}

#[test]
fn the_terminal_is_named_xterm_256color_with_truecolor() {
    let pty = sh("echo \"$TERM $COLORTERM\"");
    assert_eq!(read_to_end(&pty), "xterm-256color truecolor\r\n");
}

#[test]
fn the_environment_can_be_set_and_cleared() {
    let command = Command::new("sh")
        .args([
            "-c",
            "echo \"[$TERM][$BT_ONE][${BT_TWO-unset}][${HOME-unset}]\"",
        ])
        .env("TERM", "dumb")
        .env("BT_ONE", "first")
        .env("BT_ONE", "second")
        .env("BT_TWO", "set")
        .env_remove("BT_TWO")
        .env_remove("HOME");
    let pty = spawn(command);
    assert_eq!(read_to_end(&pty), "[dumb][second][unset][unset]\r\n");
}

#[test]
fn the_program_starts_in_the_directory_asked_for() {
    let dir = std::env::temp_dir().canonicalize().unwrap();
    let pty = spawn(Command::new("pwd").current_dir(&dir));
    assert_eq!(read_to_end(&pty), format!("{}\r\n", dir.display()));
}

#[test]
fn a_program_that_does_not_exist_is_an_error() {
    let command = Command::new("bugtussle-no-such-program");
    match Pty::spawn(&command, Size::cells(80, 24)) {
        Err(Error::Spawn { program, source }) => {
            assert_eq!(program, "bugtussle-no-such-program");
            assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
        }
        other => panic!("expected a spawn error, got {other:?}"),
    }
}

#[test]
fn backspace_removes_a_whole_character() {
    // Type an accented letter, erase it, press Enter. A line editor that
    // counted bytes would leave half the letter behind.
    let pty = sh("echo ready; read line; printf '[%s]' \"$line\"");
    read_until(&pty, |text| text.contains("ready"));
    pty.write_all("é\u{7f}\n".as_bytes()).unwrap();
    let text = read_to_end(&pty);
    assert!(text.ends_with("[]"), "{text:?}");
}

#[test]
fn hanging_up_lets_the_program_clean_up() {
    let pty = sh("trap 'exit 9' HUP; echo ready; while :; do sleep 0.02; done");
    read_until(&pty, |text| text.contains("ready"));
    let exit = pty.hang_up(PATIENCE).unwrap();
    assert_eq!(exit.code(), Some(9), "{exit:?}");
}

#[test]
fn hanging_up_stops_a_program_that_ignores_it() {
    let pty = sh("trap '' HUP; echo ready; while :; do sleep 0.02; done");
    read_until(&pty, |text| text.contains("ready"));
    let started = Instant::now();
    let exit = pty.hang_up(Duration::from_millis(200)).unwrap();
    assert_eq!(exit.signal(), Some(9), "{exit:?}");
    assert!(started.elapsed() >= Duration::from_millis(200));
    assert!(started.elapsed() < PATIENCE);
}

#[test]
fn writing_after_the_program_has_gone_is_an_error() {
    let mut pty = sh("exit 0");
    pty.wait().unwrap();
    assert_eq!(read_to_end(&pty), "");
    // Linux itself would accept this write and about 20 KiB more, and then
    // make the writer wait for ever.
    assert!(matches!(
        pty.write_all(b"anyone there?\n"),
        Err(Error::Write(_))
    ));
    assert!(matches!(
        pty.write_all(&[b'x'; 100_000]),
        Err(Error::Write(_))
    ));
}

#[test]
fn a_write_waiting_on_a_program_that_exits_gives_up() {
    // The program never reads. The write fills the kernel's buffer and
    // waits; when the program ends, the wait must end too. Raw mode, because
    // the kernel's line editor throws away the excess of an overlong line
    // and would let the write finish.
    let pty = sh("stty raw -echo; echo ready; sleep 0.5");
    read_until(&pty, |text| text.contains("ready"));
    let started = Instant::now();
    assert!(matches!(
        pty.write_all(&[b'x'; 1_000_000]),
        Err(Error::Write(_))
    ));
    assert!(
        started.elapsed() >= Duration::from_millis(300),
        "it did not wait"
    );
    assert!(started.elapsed() < PATIENCE);
}

#[test]
fn a_write_larger_than_the_kernels_buffer_arrives_whole() {
    // Raw mode, so the kernel's line editor neither echoes nor limits line
    // length; then a megabyte, which the kernel takes a few kilobytes at a
    // time while the program reads.
    let megabyte = 1_000_000;
    let mut pty = sh(&format!(
        "stty raw -echo; echo ready; head -c {megabyte} | wc -c"
    ));
    read_until(&pty, |text| text.contains("ready"));
    let bytes: Vec<u8> = (0..megabyte).map(|i| b'a' + (i % 26) as u8).collect();
    pty.write_all(&bytes).unwrap();
    let text = read_to_end(&pty);
    assert_eq!(text.trim(), megabyte.to_string());
    assert!(pty.wait().unwrap().success());
}

#[test]
fn a_flood_waits_for_the_reader_and_loses_nothing() {
    // Two megabytes of numbered lines, far more than the queue and the
    // kernel's buffer hold. The reader starts late and reads slowly at
    // first; every line must still arrive, in order.
    let lines = 250_000;
    let mut pty = sh(&format!(
        "i=0; while [ $i -lt {lines} ]; do echo $i; i=$((i+1)); done"
    ));
    std::thread::sleep(Duration::from_millis(300));
    let text = read_to_end(&pty);
    assert!(pty.wait().unwrap().success());
    let mut expected = 0;
    for line in text.split("\r\n").filter(|line| !line.is_empty()) {
        assert_eq!(line.parse::<u32>().ok(), Some(expected), "after {expected}");
        expected += 1;
    }
    assert_eq!(expected, lines);
}

#[test]
fn dropping_stops_a_flooding_program_promptly() {
    // Nobody reads, so the reader thread is stuck handing over output. The
    // drop must still unstick it, stop the program and collect it.
    let pty = sh("while :; do echo flood flood flood flood flood flood; done");
    let id = pty.process_id();
    std::thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    drop(pty);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!is_running(id));
}

#[test]
fn dropping_stops_a_quiet_program() {
    // The other way a reader thread can be waiting: for output that never
    // comes.
    let pty = sh("exec sleep 1000");
    let id = pty.process_id();
    assert!(is_running(id));
    let started = Instant::now();
    drop(pty);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!is_running(id));
}

#[test]
fn dropping_stops_a_program_that_ignores_the_hang_up() {
    // Closing the terminal is enough to end most programs. This one has
    // asked not to be ended that way, and a drop must not wait on it.
    let pty = sh("trap '' HUP; echo ready; while :; do sleep 0.02; done");
    read_until(&pty, |text| text.contains("ready"));
    let id = pty.process_id();
    let started = Instant::now();
    drop(pty);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!is_running(id));
}

#[test]
fn many_programs_in_a_row_leave_nothing_behind() {
    let before = open_descriptors();
    for round in 0..200 {
        let mut pty = sh("echo hi");
        assert_eq!(read_to_end(&pty), "hi\r\n", "round {round}");
        assert!(pty.wait().unwrap().success());
    }
    // A leaked descriptor per program would show as 200 or more.
    if let (Some(before), Some(after)) = (before, open_descriptors()) {
        assert!(
            after <= before + 8,
            "{before} descriptors before, {after} after"
        );
    }
}

fn is_running(id: u32) -> bool {
    // Signal 0 delivers nothing; it only asks whether the process exists.
    std::process::Command::new("kill")
        .args(["-0", &id.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success()
}

fn open_descriptors() -> Option<usize> {
    Some(std::fs::read_dir("/proc/self/fd").ok()?.count())
}
