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
use bugtussle_core::input::KeyEvent;
use bugtussle_core::screen::{
    Dimension, Fullscreen, Maximize, Selection, WindowInfo, WindowRequest,
};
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

/// One thing that happened in a recorded session. The events of a
/// recording, in order, are everything the terminal core was given and
/// everything it said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Bytes the program wrote, as one piece shown on the terminal.
    Output(Vec<u8>),
    /// Bytes the terminal answered with, sent back to the program.
    Reply(Vec<u8>),
    /// Bytes the test typed.
    Typed(Vec<u8>),
    /// The terminal changed size, by the test's doing or the program's.
    Resize {
        /// The new width in cells.
        cols: u16,
        /// The new height in cells.
        rows: u16,
    },
}

/// The window a session pretends to have once it is given one: enough of a
/// window for programs to move, resize and ask about. There are no pixels
/// behind it; the numbers are bookkeeping, kept the way an application
/// with a real window would keep them.
///
/// The text area is always a whole number of cells. The window is the text
/// area plus a frame, on a screen of fixed size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelWindow {
    /// One cell in pixels: width, height.
    pub cell: (u16, u16),
    /// The frame around the text area in pixels: at each side, and above
    /// (below there is as much as at the sides).
    pub frame: (u16, u16),
    /// The screen in pixels: width, height.
    pub screen: (u16, u16),
    /// The window's corner on the screen.
    pub position: (u16, u16),
    /// Whether the window is shrunk to its icon.
    pub iconified: bool,
    /// The size in cells to go back to when a maximised or full-screen
    /// window is restored: columns, rows.
    restore: Option<(u16, u16)>,
}

impl Default for ModelWindow {
    fn default() -> Self {
        Self {
            cell: (10, 20),
            frame: (4, 24),
            screen: (1920, 1080),
            position: (100, 100),
            iconified: false,
            restore: None,
        }
    }
}

impl ModelWindow {
    /// The most columns and rows the screen has room for.
    fn largest(&self) -> (u16, u16) {
        let fit = |screen: u16, cell: u16| (screen / cell.max(1)).max(1);
        (
            fit(self.screen.0, self.cell.0),
            fit(self.screen.1, self.cell.1),
        )
    }

    /// What the core is told about the window at a given size in cells.
    fn info(&self, cols: u16, rows: u16) -> WindowInfo {
        let text = (
            cols.saturating_mul(self.cell.0),
            rows.saturating_mul(self.cell.1),
        );
        let (side, top) = self.frame;
        WindowInfo {
            iconified: self.iconified,
            position: self.position,
            text_position: (
                self.position.0.saturating_add(side),
                self.position.1.saturating_add(top),
            ),
            window_size: (
                text.0.saturating_add(side.saturating_mul(2)),
                text.1.saturating_add(top).saturating_add(side),
            ),
            text_size: text,
            screen_size: self.screen,
            cell_size: self.cell,
        }
    }
}

/// A program on a pseudo-terminal, connected to a terminal core.
#[derive(Debug)]
pub struct Session {
    pty: Pty,
    terminal: Terminal,
    /// The pretend window, when the session has been given one.
    window: Option<ModelWindow>,
    /// The pretend clipboards, when the session has been given them: the
    /// clipboard and the primary selection.
    clipboards: Option<[Vec<u8>; 2]>,
    /// Whether the program's side of the pseudo-terminal has closed.
    ended: bool,
    /// Bytes received from the program so far.
    received: u64,
    /// What has happened since [`Session::record`], when recording.
    recording: Option<Vec<Event>>,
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
            window: None,
            clipboards: None,
            ended: false,
            received: 0,
            recording: None,
        })
    }

    /// Starts recording what happens, from now on. Recording again starts
    /// over.
    pub fn record(&mut self) {
        self.recording = Some(Vec::new());
    }

    /// What has happened since [`Session::record`], in order; empty when
    /// the session is not recording.
    #[must_use]
    pub fn recording(&self) -> &[Event] {
        self.recording.as_deref().unwrap_or(&[])
    }

    /// Everything the program has written since [`Session::record`], as
    /// one stream.
    #[must_use]
    pub fn recorded_output(&self) -> Vec<u8> {
        let mut all = Vec::new();
        for event in self.recording() {
            if let Event::Output(bytes) = event {
                all.extend_from_slice(bytes);
            }
        }
        all
    }

    fn note(&mut self, event: Event) {
        if let Some(events) = &mut self.recording {
            events.push(event);
        }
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

    /// Gives the session a window and lets programs operate it: from here
    /// on the session plays the application, carrying out what programs
    /// ask (resizing the terminal and telling the program, moving,
    /// maximising, iconifying) and keeping the core informed, so that its
    /// reports are true. Without this, window operations are refused, as
    /// they are by default in the app.
    pub fn open_window(&mut self, window: ModelWindow) {
        self.window = Some(window);
        self.terminal.screen_mut().set_window_ops(true);
        self.tell_the_core();
    }

    /// Gives the session clipboards and lets programs read them: from here
    /// on what a program writes with OSC 52 is kept, and what it asks for
    /// is answered from what is kept. Without this a program can write
    /// (nothing collects it) and cannot read, as in the app by default.
    pub fn open_clipboards(&mut self) {
        self.clipboards = Some([Vec::new(), Vec::new()]);
        self.terminal.screen_mut().set_clipboard_read(true);
    }

    /// What the pretend clipboard holds, if the session has clipboards.
    #[must_use]
    pub fn clipboard(&self, selection: Selection) -> Option<&[u8]> {
        let held = self.clipboards.as_ref()?;
        held.get(selection as usize).map(Vec::as_slice)
    }

    /// Plays the application's part for clipboards: collects writes and
    /// answers reads.
    fn serve_clipboards(&mut self) {
        let Some(held) = &mut self.clipboards else {
            return;
        };
        let screen = self.terminal.screen_mut();
        for write in screen.take_clipboard_writes() {
            if let Some(slot) = held.get_mut(write.selection as usize) {
                *slot = write.data;
            }
        }
        for request in screen.take_clipboard_requests() {
            let data = held
                .get(request.selection() as usize)
                .map_or(&[][..], Vec::as_slice);
            screen.answer_clipboard_request(&request, data);
        }
    }

    /// The pretend window, if the session has one.
    #[must_use]
    pub fn window(&self) -> Option<&ModelWindow> {
        self.window.as_ref()
    }

    fn size(&self) -> (u16, u16) {
        let size = self.pty.size();
        (size.cols, size.rows)
    }

    fn tell_the_core(&mut self) {
        let (cols, rows) = self.size();
        let info = self.window.map(|window| window.info(cols, rows));
        self.terminal.screen_mut().set_window_info(info);
    }

    /// Carries out one thing a program asked of the window.
    fn apply(&mut self, request: WindowRequest) -> Result<(), SessionError> {
        let Some(mut window) = self.window else {
            return Ok(());
        };
        let (cols, rows) = self.size();
        let (most_cols, most_rows) = window.largest();
        let mut target = (cols, rows);
        match request {
            WindowRequest::Iconify => window.iconified = true,
            WindowRequest::Deiconify => window.iconified = false,
            WindowRequest::Move { x, y } => window.position = (x, y),
            WindowRequest::ResizeCells { rows: r, cols: c } => {
                let pick = |asked: Dimension, now: u16, most: u16| match asked {
                    Dimension::Keep => now,
                    Dimension::Screen => most,
                    Dimension::To(cells) => cells,
                };
                target = (pick(c, cols, most_cols), pick(r, rows, most_rows));
            }
            WindowRequest::ResizePixels { height, width } => {
                let pick = |asked: Dimension, now: u16, most: u16, cell: u16| match asked {
                    Dimension::Keep => now,
                    Dimension::Screen => most,
                    Dimension::To(pixels) => pixels / cell.max(1),
                };
                target = (
                    pick(width, cols, most_cols, window.cell.0),
                    pick(height, rows, most_rows, window.cell.1),
                );
            }
            WindowRequest::Maximize(how) => {
                target = match how {
                    Maximize::Restore => window.restore.take().unwrap_or(target),
                    Maximize::Both => (most_cols, most_rows),
                    Maximize::Vertically => (cols, most_rows),
                    Maximize::Horizontally => (most_cols, rows),
                };
                if how != Maximize::Restore && window.restore.is_none() {
                    window.restore = Some((cols, rows));
                }
            }
            WindowRequest::Fullscreen(how) => {
                let enter = match how {
                    Fullscreen::On => true,
                    Fullscreen::Off => false,
                    Fullscreen::Toggle => window.restore.is_none(),
                };
                if enter {
                    if window.restore.is_none() {
                        window.restore = Some((cols, rows));
                    }
                    target = (most_cols, most_rows);
                } else {
                    target = window.restore.take().unwrap_or(target);
                }
            }
            // Nothing to show for these without a real window.
            WindowRequest::Raise | WindowRequest::Lower | WindowRequest::Refresh => {}
        }
        self.window = Some(window);
        // A window cannot be smaller than a cell or larger than the screen.
        let target = (target.0.clamp(1, most_cols), target.1.clamp(1, most_rows));
        if target == (cols, rows) {
            self.tell_the_core();
            Ok(())
        } else {
            self.resize(target.0, target.1)
        }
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
        self.pty.write_all(bytes)?;
        self.note(Event::Typed(bytes.to_vec()));
        Ok(())
    }

    /// Presses a key: sends the program what the terminal's key encoder
    /// makes of `event` under the modes the program has set.
    ///
    /// # Errors
    ///
    /// [`SessionError::Pty`] when the program has gone.
    pub fn key(&mut self, event: &KeyEvent) -> Result<(), SessionError> {
        let bytes = self.terminal.key(event);
        if bytes.is_empty() {
            Ok(())
        } else {
            self.send(&bytes)
        }
    }

    /// Changes the terminal's size and tells the program.
    ///
    /// # Errors
    ///
    /// [`SessionError::Pty`] when the size is refused.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), SessionError> {
        self.pty.resize(Size::cells(cols, rows))?;
        self.terminal.resize(usize::from(cols), usize::from(rows));
        self.tell_the_core();
        self.note(Event::Resize { cols, rows });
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
                if self.window.is_some() {
                    // A program may resize the window and ask for its size
                    // in one breath. Everything that asks for a resize ends
                    // in `t` (a window operation), `h` or `l` (132-column
                    // mode), `c` (a full reset out of it) or `|` (lines
                    // per screen), so the output is shown up to each of
                    // those and what was asked is carried out before the
                    // rest is looked at.
                    for piece in bytes.split_inclusive(|byte| b"thlc|".contains(byte)) {
                        self.terminal.advance(piece);
                        self.note(Event::Output(piece.to_vec()));
                        for request in self.terminal.screen_mut().take_window_requests() {
                            self.apply(request)?;
                        }
                    }
                } else {
                    self.terminal.advance(&bytes);
                    self.note(Event::Output(bytes));
                }
                self.serve_clipboards();
                let replies = self.terminal.take_replies();
                if !replies.is_empty() {
                    self.note(Event::Reply(replies.clone()));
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
