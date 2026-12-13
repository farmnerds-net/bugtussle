//! A real program running on a real pseudo-terminal, shown on our terminal
//! core with no window: the driver behind the real-app scripts and the
//! conformance suites.
//!
//! A [`Session`] is the smallest complete terminal: it starts the program,
//! feeds everything the program writes to the core, and sends the core's
//! replies (cursor position reports and the like) back to the program. A
//! test types with [`Session::send`], waits with [`Session::wait_for`] for
//! the screen it expects, and then compares the screen.
//!
//! Nothing here sleeps for a fixed time and hopes: every wait is for
//! something observable, with a deadline, and a missed deadline reports the
//! screen as it was.

use std::process::ExitStatus;
use std::time::{Duration, Instant};

use bugtussle_core::Terminal;
use bugtussle_pty::{Command, Output, Pty, Size};

use crate::golden::snapshot;

/// What can go wrong while driving a program.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// The pseudo-terminal failed.
    #[error(transparent)]
    Pty(#[from] bugtussle_pty::Error),
    /// The awaited thing did not happen in time.
    #[error("timed out after {waited:?} waiting for {what}; the screen was:\n{screen}")]
    TimedOut {
        /// What was awaited, in the caller's words.
        what: String,
        /// How long was waited.
        waited: Duration,
        /// The full snapshot of the terminal when the wait gave up.
        screen: String,
    },
    /// The program ended while something was still awaited from it.
    #[error("the program ended while waiting for {what}; the screen was:\n{screen}")]
    Ended {
        /// What was awaited, in the caller's words.
        what: String,
        /// The full snapshot of the terminal when the program ended.
        screen: String,
    },
}

/// A program on a pseudo-terminal, connected to a terminal core.
#[derive(Debug)]
pub struct Session {
    pty: Pty,
    terminal: Terminal,
    /// Whether the program's side of the pseudo-terminal has closed.
    ended: bool,
    /// Bytes received from the program so far.
    received: u64,
}

impl Session {
    /// Starts `command` on a terminal of `cols` by `rows`.
    ///
    /// # Errors
    ///
    /// [`SessionError::Pty`] when the program cannot be started.
    pub fn start(command: &Command, cols: u16, rows: u16) -> Result<Self, SessionError> {
        Ok(Self {
            pty: Pty::spawn(command, Size::cells(cols, rows))?,
            terminal: Terminal::new(usize::from(cols), usize::from(rows)),
            ended: false,
            received: 0,
        })
    }

    /// The terminal as it stands. It only changes inside the waiting
    /// methods, so what a test reads here cannot shift under it.
    #[must_use]
    pub fn terminal(&self) -> &Terminal {
        &self.terminal
    }

    /// The terminal, for settings a test wants changed.
    pub fn terminal_mut(&mut self) -> &mut Terminal {
        &mut self.terminal
    }

    /// The visible lines of the screen, trailing blanks trimmed.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.terminal.screen().lines()
    }

    /// Whether any visible line contains `text`.
    #[must_use]
    pub fn shows(&self, text: &str) -> bool {
        self.lines().iter().any(|line| line.contains(text))
    }

    /// Bytes received from the program so far.
    #[must_use]
    pub fn received(&self) -> u64 {
        self.received
    }

    /// Whether the program's output has ended.
    #[must_use]
    pub fn has_ended(&self) -> bool {
        self.ended
    }

    /// Sends bytes to the program as if typed.
    ///
    /// # Errors
    ///
    /// [`SessionError::Pty`] when the program has gone.
    pub fn send(&mut self, bytes: &[u8]) -> Result<(), SessionError> {
        Ok(self.pty.write_all(bytes)?)
    }

    /// Changes the terminal's size and tells the program.
    ///
    /// # Errors
    ///
    /// [`SessionError::Pty`] when the size is refused.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), SessionError> {
        self.pty.resize(Size::cells(cols, rows))?;
        self.terminal.resize(usize::from(cols), usize::from(rows));
        Ok(())
    }

    /// Takes the program's next output, if any arrives within `timeout`,
    /// shows it on the terminal and answers what it asked. Returns whether
    /// anything arrived.
    ///
    /// # Errors
    ///
    /// [`SessionError::Pty`] when a reply cannot be delivered to a program
    /// that is still there.
    pub fn pump(&mut self, timeout: Duration) -> Result<bool, SessionError> {
        if self.ended {
            return Ok(false);
        }
        match self.pty.read(timeout) {
            Output::Data(bytes) => {
                self.received += bytes.len() as u64;
                self.terminal.advance(&bytes);
                let replies = self.terminal.take_replies();
                if !replies.is_empty() {
                    // A program may ask a question and exit without waiting
                    // for the answer. That is its business, not a failure
                    // of the session.
                    match self.pty.write_all(&replies) {
                        Ok(()) | Err(bugtussle_pty::Error::Write(_)) => {}
                        Err(other) => return Err(other.into()),
                    }
                }
                Ok(true)
            }
            Output::TimedOut => Ok(false),
            Output::Closed => {
                self.ended = true;
                Ok(false)
            }
        }
    }

    /// Keeps the session running until `ready` says the terminal is in the
    /// awaited state. `what` names that state for the error message.
    ///
    /// # Errors
    ///
    /// [`SessionError::TimedOut`] when `timeout` passes first and
    /// [`SessionError::Ended`] when the program ends first, each with the
    /// screen as it was.
    pub fn wait_for(
        &mut self,
        what: &str,
        timeout: Duration,
        mut ready: impl FnMut(&Terminal) -> bool,
    ) -> Result<(), SessionError> {
        let started = Instant::now();
        loop {
            if ready(&self.terminal) {
                return Ok(());
            }
            if self.ended {
                return Err(SessionError::Ended {
                    what: what.to_owned(),
                    screen: snapshot(&self.terminal),
                });
            }
            let left = timeout.saturating_sub(started.elapsed());
            if left.is_zero() {
                return Err(SessionError::TimedOut {
                    what: what.to_owned(),
                    waited: timeout,
                    screen: snapshot(&self.terminal),
                });
            }
            self.pump(left)?;
        }
    }

    /// Waits until some visible line contains `text`.
    ///
    /// # Errors
    ///
    /// As [`Session::wait_for`].
    pub fn wait_for_text(&mut self, text: &str, timeout: Duration) -> Result<(), SessionError> {
        self.wait_for(&format!("the text {text:?}"), timeout, |terminal| {
            terminal
                .screen()
                .lines()
                .iter()
                .any(|line| line.contains(text))
        })
    }

    /// Waits until the program has written nothing for `quiet`: the way to
    /// wait for a redraw to finish when nothing on the screen marks its end.
    /// Prefer [`Session::wait_for`] when something does.
    ///
    /// # Errors
    ///
    /// [`SessionError::TimedOut`] when the program is still writing after
    /// `timeout`.
    pub fn settle(&mut self, quiet: Duration, timeout: Duration) -> Result<(), SessionError> {
        let started = Instant::now();
        while !self.ended {
            if started.elapsed() >= timeout {
                return Err(SessionError::TimedOut {
                    what: format!("output to stop for {quiet:?}"),
                    waited: timeout,
                    screen: snapshot(&self.terminal),
                });
            }
            if !self.pump(quiet)? && !self.ended {
                break;
            }
        }
        Ok(())
    }

    /// Shows everything the program still writes, until it ends, and
    /// returns how it ended.
    ///
    /// # Errors
    ///
    /// [`SessionError::TimedOut`] when the program is still running after
    /// `timeout`.
    pub fn wait_for_exit(&mut self, timeout: Duration) -> Result<ExitStatus, SessionError> {
        let started = Instant::now();
        while !self.ended {
            let left = timeout.saturating_sub(started.elapsed());
            if left.is_zero() {
                return Err(SessionError::TimedOut {
                    what: "the program to end".to_owned(),
                    waited: timeout,
                    screen: snapshot(&self.terminal),
                });
            }
            self.pump(left)?;
        }
        // The output has ended, so every process that had the terminal open
        // has gone and this does not wait long.
        Ok(self.pty.wait()?)
    }
}
