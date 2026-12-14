//! The bookkeeping of a real-app script, tested with `sh`: what is stored,
//! what is compared, and what counts as going wrong.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::time::Duration;

use bugtussle_harness::apps::{Sandbox, Script};

/// A script whose program prints `text` and waits for a line.
fn script(home: &Sandbox, text: &str, bless: bool) -> Script {
    let command = home
        .command("sh")
        .args(["-c", &format!("printf '{text}'; read line")]);
    Script::start("printer", &home.path().join("stored"), &command, 20, 4)
        .unwrap()
        .blessing(bless)
}

/// Runs the one-step script and returns how it ended.
fn one_step(home: &Sandbox, text: &str, bless: bool) -> Result<(), String> {
    let mut script = script(home, text, bless);
    script.wait_for(text).unwrap();
    script.check("01-printed");
    script.keys("\\r").unwrap();
    script.finish()
}

#[test]
fn a_blessed_screen_is_stored_and_then_compared() {
    let home = Sandbox::new("script-stored").unwrap();
    one_step(&home, "hello", true).unwrap();
    let stored = std::fs::read_to_string(home.path().join("stored/printer/01-printed.snap"))
        .expect("the screen was stored");
    assert!(stored.contains("|hello               |"), "{stored}");
    // The same program passes against it, and blessing changed nothing.
    one_step(&home, "hello", false).unwrap();
}

#[test]
fn a_screen_that_differs_fails_and_shows_both() {
    let home = Sandbox::new("script-differs").unwrap();
    one_step(&home, "hello", true).unwrap();
    let error = one_step(&home, "howdy", false).unwrap_err();
    assert!(error.contains("printer: 1 thing(s) went wrong"), "{error}");
    assert!(
        error.contains("step \"01-printed\": differs from line"),
        "{error}"
    );
    assert!(error.contains("stored: |hello               |"), "{error}");
    assert!(error.contains("now:    |howdy               |"), "{error}");
    // The stored screen is not touched by a failing run.
    let stored =
        std::fs::read_to_string(home.path().join("stored/printer/01-printed.snap")).unwrap();
    assert!(stored.contains("hello"));
}

#[test]
fn a_stored_screen_that_stops_short_fails_at_the_line_it_stops_at() {
    let home = Sandbox::new("script-short").unwrap();
    one_step(&home, "hello", true).unwrap();
    let path = home.path().join("stored/printer/01-printed.snap");
    let stored = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<&str> = stored.lines().collect();
    let kept = lines.len() - 1;
    std::fs::write(&path, lines[..kept].join("\n")).unwrap();
    let error = one_step(&home, "hello", false).unwrap_err();
    assert!(
        error.contains(&format!("differs from line {}\n", kept + 1)),
        "{error}"
    );
    assert!(
        error.contains("stored: <end of the stored screen>"),
        "{error}"
    );
}

#[test]
fn a_step_with_no_stored_screen_fails_and_stores_nothing() {
    let home = Sandbox::new("script-missing").unwrap();
    let error = one_step(&home, "hello", false).unwrap_err();
    assert!(
        error.contains("step \"01-printed\": no stored screen"),
        "{error}"
    );
    assert!(error.contains("|hello               |"), "{error}");
    assert!(!home.path().join("stored/printer/01-printed.snap").exists());
}

#[test]
fn a_stored_screen_no_step_checks_fails() {
    let home = Sandbox::new("script-orphan").unwrap();
    one_step(&home, "hello", true).unwrap();
    std::fs::write(home.path().join("stored/printer/02-gone.snap"), "old").unwrap();
    let error = one_step(&home, "hello", false).unwrap_err();
    assert!(
        error.contains("stored screen \"02-gone\" is checked by no step"),
        "{error}"
    );
    // Blessing does not make it right either: the file has to go.
    assert!(one_step(&home, "hello", true).is_err());
}

#[test]
fn checking_a_step_twice_fails() {
    let home = Sandbox::new("script-twice").unwrap();
    let mut script = script(&home, "hello", true);
    script.wait_for("hello").unwrap();
    script.check("01-printed");
    script.check("01-printed");
    script.keys("\\r").unwrap();
    let error = script.finish().unwrap_err();
    assert!(
        error.contains("step \"01-printed\" is checked twice"),
        "{error}"
    );
}

#[test]
fn a_program_that_does_not_end_fails() {
    let home = Sandbox::new("script-stays").unwrap();
    let mut script = script(&home, "hello", true).patience(Duration::from_millis(300));
    script.wait_for("hello").unwrap();
    // Nothing is typed, so the program is still waiting for its line.
    let error = script.finish().unwrap_err();
    assert!(error.contains("the program did not end"), "{error}");
}

#[test]
fn waiting_for_text_to_go() {
    let home = Sandbox::new("script-gone").unwrap();
    // "busy" is printed, and wiped when a line is typed.
    let command = home.command("sh").args([
        "-c",
        "printf busy; read line; printf '\\033[H\\033[2Jdone'; read line",
    ]);
    let mut script = Script::start("gone", &home.path().join("stored"), &command, 20, 4)
        .unwrap()
        .blessing(true)
        .patience(Duration::from_millis(500));
    script.wait_for("busy").unwrap();
    // It is still there: the wait gives up and says what it waited for.
    let error = script.wait_until_gone("busy").unwrap_err();
    assert!(error.contains("the text \"busy\" to go"), "{error}");
    script.keys("\\r").unwrap();
    script.wait_until_gone("busy").unwrap();
    assert!(script.session().shows("done"));
    script.keys("\\r").unwrap();
    script.finish().unwrap();
}

#[test]
fn every_failure_is_reported_not_only_the_first() {
    let home = Sandbox::new("script-all").unwrap();
    let mut script = script(&home, "hello", false);
    script.wait_for("hello").unwrap();
    script.check("01-printed");
    script.check("02-again");
    script.fail("something the script saw for itself");
    script.keys("\\r").unwrap();
    let error = script.finish().unwrap_err();
    assert!(error.contains("printer: 3 thing(s) went wrong"), "{error}");
    assert!(
        error.contains("something the script saw for itself"),
        "{error}"
    );
}

#[test]
fn the_sandbox_is_the_programs_home_and_goes_away() {
    let home = Sandbox::new("script-home").unwrap();
    let path = home.path().to_owned();
    home.write("deep/er/file.txt", "contents").unwrap();
    let command = home.command("sh").args([
        "-c",
        "cat deep/er/file.txt; echo; echo \"$HOME\"; echo \"${EDITOR-unset} ${LANG}\"; read line",
    ]);
    let mut script = Script::start("home", &path.join("stored"), &command, 100, 6)
        .unwrap()
        .blessing(true);
    script.wait_for("unset C.UTF-8").unwrap();
    let lines = script.session().lines();
    assert_eq!(lines[0], "contents");
    assert_eq!(lines[1], path.to_string_lossy());
    script.keys("\\r").unwrap();
    script.finish().unwrap();
    drop(home);
    assert!(!path.exists());
}

#[test]
fn a_program_that_is_not_installed_cannot_start() {
    let home = Sandbox::new("script-absent").unwrap();
    let command = home.command("no-such-program-anywhere");
    assert!(Script::start("absent", home.path(), &command, 20, 4).is_err());
}
