//! The real-app scripts: real programs on a real pseudo-terminal, typed at
//! and compared screen by screen with the stored screens in `apps/`. See
//! `apps/README.md` for the programs, their versions and how to bless.
//!
//! They are ignored by default because they need the programs installed;
//! CI installs them and runs every script. A program that is missing fails
//! its script: nothing here is skipped quietly.

#![cfg(unix)]
// Helper functions in an integration test are test code, but clippy's
// allow-expect-in-tests setting only covers `#[test]` functions themselves.
#![allow(clippy::expect_used)]

use std::path::Path;

use bugtussle_core::input::{Key, Modifiers};
use bugtussle_harness::apps::{Sandbox, Script};
use bugtussle_pty::Command;

/// A message GitHub shows on the check run. The agent building this project
/// cannot read CI logs, only these.
fn annotate(script: &str, message: &str) {
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        let mut message: String = message.chars().take(30_000).collect();
        message = message
            .replace('%', "%25")
            .replace('\r', "%0D")
            .replace('\n', "%0A");
        println!("::error title=app script {script}::{message}");
    }
}

fn sandbox(name: &str) -> Sandbox {
    Sandbox::new(name).expect("a temporary directory can be made")
}

fn start(name: &str, command: &Command, cols: u16, rows: u16) -> Script {
    let stored = Path::new(env!("CARGO_MANIFEST_DIR")).join("apps");
    match Script::start(name, &stored, command, cols, rows) {
        Ok(script) => script,
        Err(error) => {
            let message = format!("{name}: cannot start the program: {error}");
            annotate(name, &message);
            panic!("{message}");
        }
    }
}

/// Runs the steps of a script and ends it. Any failure, from a step or
/// from the end, fails the test with everything that went wrong.
fn run(name: &str, mut script: Script, steps: impl FnOnce(&mut Script) -> Result<(), String>) {
    if let Err(error) = steps(&mut script) {
        script.fail(&error);
    }
    if let Err(message) = script.finish() {
        annotate(name, &message);
        panic!("{message}");
    }
}

const RUST_FILE: &str = "\
// A small file to edit.
fn main() {
    let name = \"BugTussle\";
    println!(\"hello from {name}\");
}
";

#[test]
#[ignore = "needs vim installed; CI runs it. See apps/README.md"]
fn vim_edits_a_file() {
    let name = "vim";
    let home = sandbox(name);
    home.write("hello.rs", RUST_FILE).expect("a file");
    // No vimrc, no viminfo, no swap file: nothing of the machine's shows.
    let command = home
        .command("vim")
        .args(["-u", "NONE", "-i", "NONE", "-N", "-n", "hello.rs"]);
    let script = start(name, &command, 60, 16);
    run(name, script, |vim| {
        vim.wait_for("\"hello.rs\" 5L")?;
        vim.check("01-opened");

        vim.keys(":syntax on\\r:set number laststatus=2 ruler\\r")?;
        vim.wait_for("hello.rs ")?;
        vim.check("02-syntax-and-status-line");

        // Escape ends the insert once vim has waited to see that no key
        // code follows it; the mode line says when.
        vim.keys("3Go    let unused = 1;\\e")?;
        vim.wait_for("let unused")?;
        vim.wait_until_gone("-- INSERT --")?;
        vim.check("03-a-line-inserted");

        vim.keys(":vsplit\\r")?;
        vim.settle()?;
        vim.check("04-split-in-two");

        // The keys themselves, as the terminal encodes them: vim has set
        // application cursor keys, so they go as SS3 sequences.
        vim.press(Key::Up, Modifiers::NONE)?;
        vim.press(Key::Up, Modifiers::NONE)?;
        vim.press(Key::End, Modifiers::NONE)?;
        vim.wait_for("2,11")?;
        vim.press(Key::PageDown, Modifiers::NONE)?;
        vim.settle()?;
        vim.check("05-moved-with-the-keys");

        vim.keys(":q!\\r:q!\\r")?;
        Ok(())
    });
}

/// A hundred numbered lines, the fortieth long enough to need more than one
/// row.
fn numbered_lines() -> String {
    let mut text = String::new();
    for number in 1..=100 {
        if number == 40 {
            text.push_str("line 40 is a long one: ");
            text.push_str(&"word ".repeat(20));
            text.push('\n');
        } else {
            text.push_str(&format!("line {number}\n"));
        }
    }
    text
}

#[test]
#[ignore = "needs less installed; CI runs it. See apps/README.md"]
fn less_pages_through_a_file() {
    let name = "less";
    let home = sandbox(name);
    home.write("lines.txt", &numbered_lines()).expect("a file");
    let command = home.command("less").arg("lines.txt");
    let script = start(name, &command, 40, 12);
    run(name, script, |less| {
        less.wait_for("lines.txt")?;
        less.check("01-first-page");

        less.press(Key::PageDown, Modifiers::NONE)?;
        less.wait_for("line 22")?;
        less.check("02-second-page");

        less.keys("/line 4\\r")?;
        less.wait_for("line 41")?;
        less.check("03-search-highlights");

        less.press(Key::End, Modifiers::NONE)?;
        less.wait_for("(END)")?;
        less.check("04-end-of-file");

        less.keys("q")?;
        Ok(())
    });
}

const MAN_PAGE: &str = r#".TH BUGTUSSLE\-TEST 1 "2026-01-01" "BugTussle" "Test Manual"
.SH NAME
bugtussle\-test \- a page to read in a terminal
.SH SYNOPSIS
.B bugtussle\-test
[\fB\-v\fR]
.I file
.SH DESCRIPTION
The page has
.B bold words
and
.I underlined words
so that both styles reach the screen.
.PP
A second paragraph follows, long enough to be wrapped by the formatter
to the width of the terminal it is shown on, whatever that width is.
.SH OPTIONS
.TP
.B \-v
Say more.
"#;

#[test]
#[ignore = "needs man-db and groff installed; CI runs it. See apps/README.md"]
fn man_shows_a_page() {
    let name = "man";
    let home = sandbox(name);
    home.write("bugtussle-test.1", MAN_PAGE).expect("a file");
    let command = home.command("man").args(["-l", "bugtussle-test.1"]);
    let script = start(name, &command, 60, 14);
    run(name, script, |man| {
        // At this width less shows only the end of its prompt.
        man.wait_for("line 1 (press h for help")?;
        man.check("01-top-of-the-page");

        man.keys("G")?;
        man.wait_for("(END)")?;
        man.check("02-end-of-the-page");

        man.keys("q")?;
        Ok(())
    });
}

/// Makes a small repository in the sandbox, the same on every machine:
/// fixed names, dates and contents, so the commit ids are fixed too.
fn repository(home: &Sandbox) {
    let git = |arguments: &[&str], date: &str| {
        let status = std::process::Command::new("git")
            .args(arguments)
            .current_dir(home.path())
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", home.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "A Tester")
            .env("GIT_AUTHOR_EMAIL", "tester@example.com")
            .env("GIT_COMMITTER_NAME", "A Tester")
            .env("GIT_COMMITTER_EMAIL", "tester@example.com")
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .env("TZ", "UTC")
            .output()
            .expect("git runs");
        assert!(
            status.status.success(),
            "git {arguments:?} failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    };
    let start = "2026-01-01T00:00:00Z";
    git(
        &["init", "-q", "--object-format=sha1", "-b", "main", "."],
        start,
    );
    for number in 1..=9 {
        let mut text = String::new();
        for line in 1..=number {
            text.push_str(&format!("line {line} of the notes\n"));
        }
        home.write("notes.txt", &text).expect("a file");
        let date = format!("2026-01-0{number}T12:00:00Z");
        git(&["add", "notes.txt"], &date);
        git(
            &[
                "commit",
                "-q",
                "-m",
                &format!("Add line {number} to the notes"),
            ],
            &date,
        );
    }
    home.write(
        "notes.txt",
        "line 1 of the notes\nline two of the notes, reworded\nline 3 of the notes\n",
    )
    .expect("a file");
}

#[test]
#[ignore = "needs git and less installed; CI runs it. See apps/README.md"]
fn git_log_in_its_pager() {
    let name = "git-log";
    let home = sandbox(name);
    repository(&home);
    let command =
        home.command("git")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["log", "--graph", "--decorate"]);
    let script = start(name, &command, 64, 16);
    run(name, script, |git| {
        git.wait_for("Add line 9")?;
        git.check("01-newest-commits");

        git.keys("G")?;
        git.wait_for("(END)")?;
        git.check("02-oldest-commit");

        git.keys("q")?;
        Ok(())
    });
}

#[test]
#[ignore = "needs git and less installed; CI runs it. See apps/README.md"]
fn git_diff_in_its_pager() {
    let name = "git-diff";
    let home = sandbox(name);
    repository(&home);
    let command = home
        .command("git")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["diff"]);
    let script = start(name, &command, 64, 12);
    run(name, script, |git| {
        git.wait_for("+line two of the notes")?;
        git.check("01-coloured-diff");

        git.keys("G")?;
        git.wait_for("(END)")?;
        git.check("02-end-of-the-diff");

        git.keys("q")?;
        Ok(())
    });
}

#[test]
#[ignore = "needs fzf installed; CI runs it. See apps/README.md"]
fn fzf_filters_a_list() {
    let name = "fzf";
    let home = sandbox(name);
    home.write(
        "fruit.txt",
        "apple\nbanana\ncherry\ndamson\nelderberry\nfig\ngrape\n",
    )
    .expect("a file");
    // The shell stays after fzf so that what fzf printed can be seen.
    let command = home
        .command("sh")
        .args(["-c", "fzf < fruit.txt; echo \"chosen: $?\"; read line"]);
    let script = start(name, &command, 40, 12);
    run(name, script, |fzf| {
        fzf.wait_for("7/7")?;
        fzf.check("01-the-whole-list");

        fzf.keys("an")?;
        fzf.wait_for("2/7")?;
        fzf.check("02-filtered");

        // Up to the other match and back down again.
        fzf.press(Key::Up, Modifiers::NONE)?;
        fzf.settle()?;
        fzf.check("02b-one-up");
        fzf.press(Key::Down, Modifiers::NONE)?;
        fzf.settle()?;

        fzf.press(Key::Enter, Modifiers::NONE)?;
        fzf.wait_for("chosen: 0")?;
        fzf.check("03-back-in-the-shell");

        fzf.keys("\\r")?;
        Ok(())
    });
}

#[test]
#[ignore = "needs Neovim installed; CI runs it. See apps/README.md"]
fn neovim_edits_a_file() {
    let name = "nvim";
    let home = sandbox(name);
    home.write("hello.rs", RUST_FILE).expect("a file");
    // The shell stays after Neovim so that what it leaves behind can be
    // seen.
    let command = home
        .command("sh")
        .args(["-c", "nvim --clean -n hello.rs; echo left; read line"]);
    let script = start(name, &command, 60, 16);
    run(name, script, |nvim| {
        // Neovim's status line shows the position once the file is drawn.
        nvim.wait_for("1,1")?;
        nvim.check("01-opened");

        // Neovim asks whether the terminal has the kitty keyboard protocol
        // and turns on its first flag, so Escape goes as `CSI 27 u`.
        nvim.keys(":set number\\r3Go    let unused = 1;")?;
        nvim.wait_for("let unused")?;
        nvim.press(Key::Escape, Modifiers::NONE)?;
        nvim.wait_until_gone("-- INSERT --")?;
        nvim.check("02-a-line-inserted");

        nvim.keys(":split\\r")?;
        nvim.settle()?;
        nvim.check("03-split-in-two");

        // Control+W as `CSI 119 ; 5 u`, then j: to the window below; and
        // Control+Home, to its first line.
        nvim.press(Key::Char('w'), Modifiers::CTRL)?;
        nvim.keys("j")?;
        nvim.press(Key::Home, Modifiers::CTRL)?;
        nvim.wait_for("1,23")?;
        nvim.check("04-the-window-below");

        nvim.keys(":qa!\\r")?;
        nvim.wait_for("left")?;
        nvim.check("05-back-in-the-shell");
        nvim.press(Key::Enter, Modifiers::NONE)?;
        Ok(())
    });
}

/// A tmux with nothing of the machine's or the moment's in it: no host
/// name and no clock in the status line, a shell that is not a login shell
/// (whose prompt would depend on who runs the script), and windows that
/// keep the names they are given instead of following what runs in them.
const TMUX_CONF: &str = "\
set -g status-left \"[bt] \"
set -g status-right \"\"
set -g default-command \"exec env PS1='$ ' /bin/sh\"
set -g history-limit 500
set -g automatic-rename off
set -g allow-rename off
";

#[test]
#[ignore = "needs tmux installed; CI runs it. See apps/README.md"]
fn tmux_splits_scrolls_back_and_nests() {
    let name = "tmux";
    let home = sandbox(name);
    home.write("tmux.conf", TMUX_CONF).expect("a file");
    // Each tmux gets a socket of its own in the sandbox, so no server of
    // the machine's is touched and none is left behind.
    let command = home.command("tmux").env("PS1", "$ ").args([
        "-f",
        "tmux.conf",
        "-L",
        "outer",
        "new-session",
        "-n",
        "outer",
    ]);
    let script = start(name, &command, 72, 20);
    run(name, script, |tmux| {
        tmux.wait_for("[bt] 0:outer")?;
        tmux.keys("echo first pane\\r")?;
        tmux.wait_for("first pane")?;
        tmux.check("01-one-pane");

        // Prefix, then % for a pane to the right.
        tmux.keys("\\x02%")?;
        tmux.wait_for("│")?;
        tmux.keys("seq 1 120\\r")?;
        tmux.wait_for("120")?;
        tmux.check("02-two-panes");

        // Copy mode and a page up: the scrollback of the right-hand pane.
        // tmux shows the time the top line was written next to the
        // position, so this screen is looked at here and not stored.
        tmux.keys("\\x02[")?;
        tmux.wait_for("[0/103]")?;
        tmux.press(Key::PageUp, Modifiers::NONE)?;
        tmux.wait_for("[17/103]")?;
        let lines = tmux.session().lines();
        let right_pane: Vec<&str> = lines
            .iter()
            .take(19)
            .map(|line| {
                line.split('│')
                    .nth(1)
                    .unwrap_or("")
                    .split(' ')
                    .next()
                    .unwrap_or("")
            })
            .collect();
        let expected: Vec<String> = (86..=104).map(|number| number.to_string()).collect();
        if right_pane != expected {
            tmux.fail(&format!(
                "after a page up the right-hand pane should show 86 to 104, and shows {right_pane:?}"
            ));
        }
        tmux.keys("q")?;
        tmux.settle()?;

        // A tmux inside the pane, with its own status line above the
        // outer one.
        tmux.keys("clear; env -u TMUX tmux -f tmux.conf -L inner new-session -n inner\\r")?;
        tmux.wait_for("[bt] 0:inner")?;
        tmux.keys("echo nested\\r")?;
        tmux.wait_for("nested")?;
        tmux.check("04-nested");

        // The prefix twice reaches the inner one. tmux drops what is typed
        // in the same breath as a key that opens its prompt or copy mode
        // (it does so on a bare pseudo-terminal too), so the command is
        // typed once the prompt is there.
        tmux.keys("\\x02\\x02:")?;
        tmux.settle()?;
        tmux.keys("kill-server\\r")?;
        tmux.wait_for("[server exited]")?;
        tmux.check("05-inner-gone");

        tmux.keys("\\x02:")?;
        tmux.settle()?;
        tmux.keys("kill-server\\r")?;
        Ok(())
    });
}

#[test]
#[ignore = "needs htop installed; CI runs it. See apps/README.md"]
fn htop_draws_its_meters_and_table() {
    // What htop shows is the machine it runs on, so nothing is stored: the
    // parts of its screen that are always there are looked for instead.
    let name = "htop";
    let home = sandbox(name);
    let command = home.command("htop");
    let script = start(name, &command, 80, 24);
    run(name, script, |htop| {
        htop.wait_for("F10Quit")?;
        let terminal = htop.session().terminal();
        let screen = terminal.screen();
        let lines = screen.lines();
        let mut wrong = Vec::new();

        for part in ["Tasks:", "Load average:", "Mem[", "Swp["] {
            if !lines.iter().take(10).any(|line| line.contains(part)) {
                wrong.push(format!("no {part:?} among the meters"));
            }
        }
        // The table's heading is one bar of colour across the screen.
        match lines
            .iter()
            .position(|line| line.contains("PID") && line.contains("Command"))
        {
            None => wrong.push("no heading with PID and Command".to_owned()),
            Some(row) => {
                let plain = (0..screen.cols())
                    .filter_map(|col| screen.cell(row, col))
                    .filter(|cell| cell.style.bg == Default::default() && !cell.style.inverse)
                    .count();
                if plain != 0 {
                    wrong.push(format!(
                        "{plain} cell(s) of the table heading have no background colour"
                    ));
                }
            }
        }
        // The last line is the function keys: the key in the default
        // colours, its label on a coloured background.
        let last = screen.rows() - 1;
        let bar = &lines[last];
        if !(bar.starts_with("F1Help") && bar.contains("F10Quit")) {
            wrong.push(format!("the last line is not the function keys: {bar:?}"));
        }
        let key = screen.cell(last, 0).map(|cell| cell.style.bg);
        let label = screen.cell(last, 2).map(|cell| cell.style.bg);
        if key == label {
            wrong.push("the function key and its label have the same background".to_owned());
        }
        if !screen.is_alternate() {
            wrong.push("htop is not on the alternate screen".to_owned());
        }
        if screen.modes().cursor_visible {
            wrong.push("the cursor is showing".to_owned());
        }

        htop.keys("q")?;
        if wrong.is_empty() {
            Ok(())
        } else {
            Err(wrong.join("; "))
        }
    });
}
