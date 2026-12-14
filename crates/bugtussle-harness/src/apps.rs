//! Real-app scripts: a real program on a real pseudo-terminal, typed at
//! with scripted keystrokes and compared screen by screen.
//!
//! A [`Script`] is a [`Session`] plus bookkeeping. The test types with
//! [`Script::keys`], waits for something it can see, and then calls
//! [`Script::check`], which renders everything the terminal knows (the same
//! snapshot the golden screens use) and compares it with the stored
//! `apps/<script>/<nn>-<step>.snap`. `BUGTUSSLE_BLESS=1` stores what it sees
//! instead; a stored screen is only blessed after a person, or the agent,
//! has read it and found it right.
//!
//! Programs differ from machine to machine in ways that have nothing to do
//! with the terminal: their configuration, the user's name, the clock. A
//! [`Sandbox`] gives each script an empty home directory and a fixed
//! environment, and a script only shows what it put there itself. The
//! snapshots are stored from the versions CI installs, named in
//! `apps/README.md`.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bugtussle_core::input::{Key, KeyEvent, Modifiers};
use bugtussle_pty::Command;

use crate::golden::{snapshot, unescape};
use crate::session::{Session, SessionError};

/// How long a script waits for a program to show something before giving
/// up. Programs answer in milliseconds; this only has to outlast a loaded
/// CI machine.
pub const PATIENCE: Duration = Duration::from_secs(20);

/// How long a program must write nothing for its redraw to count as done.
pub const QUIET: Duration = Duration::from_millis(250);

/// Environment variables a script must not inherit: each changes what one
/// of the programs shows or how it starts.
const INHERITED: &[&str] = &[
    "COLUMNS",
    "EDITOR",
    "FZF_DEFAULT_COMMAND",
    "FZF_DEFAULT_OPTS",
    "GIT_CONFIG_GLOBAL",
    "GIT_DIR",
    "GIT_EDITOR",
    "GIT_PAGER",
    "GIT_WORK_TREE",
    "HTOPRC",
    "LANGUAGE",
    "LESS",
    "LESSOPEN",
    "LESSCLOSE",
    "LINES",
    "MANOPT",
    "MANPAGER",
    "MANPATH",
    "MANWIDTH",
    "NO_COLOR",
    "NVIM",
    "NVIM_APPNAME",
    "PAGER",
    "TMUX",
    "TMUX_PANE",
    "VIM",
    "VIMINIT",
    "VIMRUNTIME",
    "VISUAL",
];

/// An empty home directory for one script, removed when it goes out of
/// scope.
#[derive(Debug)]
pub struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    /// Makes an empty directory of its own for the script called `name`.
    ///
    /// # Errors
    ///
    /// When the directory cannot be made.
    pub fn new(name: &str) -> std::io::Result<Self> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.subsec_nanos());
        let root =
            std::env::temp_dir().join(format!("bugtussle-{name}-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    /// The directory: the program's home and the directory it starts in.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.root
    }

    /// Writes a file in the sandbox, making its directories, and returns
    /// its path.
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn write(&self, name: &str, contents: &str) -> std::io::Result<PathBuf> {
        let path = self.root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, contents)?;
        Ok(path)
    }

    /// A command for `program` that starts in the sandbox with a fixed
    /// environment: the sandbox as home, a UTF-8 locale with English
    /// messages, UTC, and none of the variables that configure the
    /// programs the scripts run. `TERM` and `COLORTERM` are what the
    /// pseudo-terminal sets for every program.
    #[must_use]
    pub fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program)
            .current_dir(&self.root)
            .env("HOME", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join(".config"))
            .env("XDG_DATA_HOME", self.root.join(".local/share"))
            .env("XDG_STATE_HOME", self.root.join(".local/state"))
            .env("XDG_CACHE_HOME", self.root.join(".cache"))
            .env("TMUX_TMPDIR", &self.root)
            .env("LANG", "C.UTF-8")
            .env("LC_ALL", "C.UTF-8")
            .env("TZ", "UTC")
            .env("SHELL", "/bin/sh")
            .env("USER", "tester")
            .env("LOGNAME", "tester");
        for name in INHERITED {
            command = command.env_remove(name);
        }
        command
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        // Nothing to do about a directory that will not go: it is in the
        // system's temporary directory.
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// One real-app script as it runs: the session, and what has gone wrong so
/// far. A check that fails does not stop the script, so one run shows every
/// screen that differs.
#[derive(Debug)]
pub struct Script {
    name: String,
    directory: PathBuf,
    session: Session,
    steps: BTreeSet<String>,
    failures: Vec<String>,
    bless: bool,
    patience: Duration,
}

impl Script {
    /// Starts `command` on a terminal of `cols` by `rows` as the script
    /// called `name`, whose stored screens are in `directory`.
    ///
    /// # Errors
    ///
    /// [`SessionError::Pty`] when the program cannot be started, which is
    /// what a program that is not installed looks like.
    pub fn start(
        name: &str,
        directory: &Path,
        command: &Command,
        cols: u16,
        rows: u16,
    ) -> Result<Self, SessionError> {
        Ok(Self {
            name: name.to_owned(),
            directory: directory.join(name),
            session: Session::start(command, cols, rows)?,
            steps: BTreeSet::new(),
            failures: Vec::new(),
            bless: std::env::var_os("BUGTUSSLE_BLESS").is_some(),
            patience: PATIENCE,
        })
    }

    /// Says whether screens are stored instead of compared, which
    /// `BUGTUSSLE_BLESS` otherwise decides.
    #[must_use]
    pub fn blessing(mut self, bless: bool) -> Self {
        self.bless = bless;
        self
    }

    /// Says how long the script waits for anything, in place of
    /// [`PATIENCE`].
    #[must_use]
    pub fn patience(mut self, patience: Duration) -> Self {
        self.patience = patience;
        self
    }

    /// The session, for anything the script wants to look at or do itself.
    pub fn session(&mut self) -> &mut Session {
        &mut self.session
    }

    /// Types `keys`, written as in the golden cases: `\e` for Escape, `\r`
    /// for Enter, `\xNN` for any byte.
    ///
    /// # Errors
    ///
    /// When `keys` is not written that way, or the program has gone.
    pub fn keys(&mut self, keys: &str) -> Result<(), String> {
        let bytes = unescape(keys)?;
        self.session
            .send(&bytes)
            .map_err(|error| format!("{}: typing {keys:?}: {error}", self.name))
    }

    /// Presses `key` with `mods` held: the program is sent what the
    /// terminal's key encoder makes of it, as a window would send it.
    ///
    /// # Errors
    ///
    /// When the program has gone.
    pub fn press(&mut self, key: Key, mods: Modifiers) -> Result<(), String> {
        self.session
            .key(&KeyEvent::press(key).with(mods))
            .map_err(|error| format!("{}: pressing {key:?}: {error}", self.name))
    }

    /// Waits until some line of the screen contains `text`, and then for
    /// the program to finish drawing.
    ///
    /// # Errors
    ///
    /// When the text does not appear or the program does not stop writing,
    /// with the screen as it was.
    pub fn wait_for(&mut self, text: &str) -> Result<(), String> {
        self.session
            .wait_for_text(text, self.patience)
            .and_then(|()| self.session.settle(QUIET, self.patience))
            .map_err(|error| format!("{}: {error}", self.name))
    }

    /// Waits until no line of the screen contains `text` any more, and
    /// then for the program to finish drawing.
    ///
    /// # Errors
    ///
    /// When the text stays or the program does not stop writing, with the
    /// screen as it was.
    pub fn wait_until_gone(&mut self, text: &str) -> Result<(), String> {
        let patience = self.patience;
        self.session
            .wait_for(&format!("the text {text:?} to go"), patience, |terminal| {
                !terminal
                    .screen()
                    .lines()
                    .iter()
                    .any(|line| line.contains(text))
            })
            .and_then(|()| self.session.settle(QUIET, patience))
            .map_err(|error| format!("{}: {error}", self.name))
    }

    /// Waits for the program to finish drawing, when nothing on the screen
    /// marks that it has.
    ///
    /// # Errors
    ///
    /// When the program does not stop writing.
    pub fn settle(&mut self) -> Result<(), String> {
        self.session
            .settle(QUIET, self.patience)
            .map_err(|error| format!("{}: {error}", self.name))
    }

    /// Compares the screen with the stored one for `step`, or stores it
    /// when blessing. Step names are file names: lower-case words joined
    /// by hyphens, with a number in front to keep them in order.
    pub fn check(&mut self, step: &str) {
        if !self.steps.insert(step.to_owned()) {
            self.failures
                .push(format!("step {step:?} is checked twice"));
            return;
        }
        let actual = snapshot(self.session.terminal());
        let path = self.directory.join(format!("{step}.snap"));
        if self.bless {
            let stored = std::fs::create_dir_all(&self.directory)
                .and_then(|()| std::fs::write(&path, &actual));
            if let Err(error) = stored {
                self.failures
                    .push(format!("step {step:?}: cannot store the screen: {error}"));
            }
            return;
        }
        let Ok(expected) = std::fs::read_to_string(&path) else {
            self.failures.push(format!(
                "step {step:?}: no stored screen. Read this one, then run with \
                 BUGTUSSLE_BLESS=1 if it is right:\n{actual}"
            ));
            return;
        };
        // By lines, so a checkout with CRLF line endings still passes.
        let expected: Vec<&str> = expected.lines().collect();
        let now: Vec<&str> = actual.lines().collect();
        if expected != now {
            let first = expected
                .iter()
                .zip(&now)
                .position(|(stored, seen)| stored != seen)
                .unwrap_or(expected.len().min(now.len()));
            self.failures.push(format!(
                "step {step:?}: differs from line {}\n    stored: {}\n    now:    {}\n\
                 the whole screen now:\n{actual}",
                first + 1,
                expected.get(first).unwrap_or(&"<end of the stored screen>"),
                now.get(first).unwrap_or(&"<end of the screen>"),
            ));
        }
    }

    /// Records that something the script looked at itself was wrong.
    pub fn fail(&mut self, what: &str) {
        self.failures.push(what.to_owned());
    }

    /// Ends the script: the program must have ended by itself within the
    /// usual patience, every stored screen must have been checked, and no
    /// check may have failed.
    ///
    /// # Errors
    ///
    /// Everything that went wrong, as one message.
    pub fn finish(mut self) -> Result<(), String> {
        if let Err(error) = self.session.wait_for_exit(self.patience) {
            self.failures
                .push(format!("the program did not end: {error}"));
        }
        // A stored screen no step checks is a step that was renamed or
        // removed without its file.
        if let Ok(entries) = std::fs::read_dir(&self.directory) {
            for entry in entries.flatten() {
                let path = entry.path();
                let stem = path.file_stem().map(|stem| stem.to_string_lossy());
                let is_snapshot = path.extension().is_some_and(|e| e == "snap");
                if let Some(stem) = stem
                    && is_snapshot
                    && !self.steps.contains(stem.as_ref())
                {
                    self.failures
                        .push(format!("stored screen {stem:?} is checked by no step"));
                }
            }
        }
        if self.failures.is_empty() {
            return Ok(());
        }
        let mut message = format!("{}: {} thing(s) went wrong", self.name, self.failures.len());
        for failure in &self.failures {
            let _ = write!(message, "\n- {failure}");
        }
        Err(message)
    }
}
