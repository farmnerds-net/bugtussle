//! BugTussle PTY layer: starts a program on a pseudo-terminal and moves bytes
//! between it and the terminal.
//!
//! One [`Pty`] is one program and the pseudo-terminal it runs on. Its output
//! is read on a thread of its own and handed over through a bounded queue
//! ([`Pty::read`]), so a program that floods output is slowed down by the
//! operating system and never grows memory here or blocks the caller (spec,
//! trap "Never let the PTY block the window").
//!
//! The Unix PTY is in place. ConPTY on Windows is the next piece of T2; until
//! then [`Pty::spawn`] returns [`Error::Unsupported`] there.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::Duration;

#[cfg(unix)]
#[path = "unix.rs"]
mod imp;

#[cfg(not(unix))]
#[path = "unsupported.rs"]
mod imp;

/// The size of a terminal: its grid in cells and, when known, its drawing
/// area in pixels. Programs that draw images ask for the pixel size; zero
/// means unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    /// Columns of cells.
    pub cols: u16,
    /// Rows of cells.
    pub rows: u16,
    /// Width of the drawing area in pixels, or zero when unknown.
    pub pixel_width: u16,
    /// Height of the drawing area in pixels, or zero when unknown.
    pub pixel_height: u16,
}

impl Size {
    /// A size in cells with the pixel size unknown.
    #[must_use]
    pub const fn cells(cols: u16, rows: u16) -> Self {
        Self {
            cols,
            rows,
            pixel_width: 0,
            pixel_height: 0,
        }
    }

    fn check(self) -> Result<Self, Error> {
        if self.cols == 0 || self.rows == 0 {
            return Err(Error::BadSize {
                cols: self.cols,
                rows: self.rows,
            });
        }
        Ok(self)
    }
}

/// The program to start and the surroundings it starts in.
///
/// `TERM` is `xterm-256color` and `COLORTERM` is `truecolor` unless the
/// caller sets them: a terminal name of our own would break every remote
/// host that lacks its terminfo entry (spec, trap "Don't invent a TERM
/// name"). Everything else is inherited from this process.
#[derive(Debug, Clone)]
pub struct Command {
    program: OsString,
    args: Vec<OsString>,
    env: Vec<(OsString, Option<OsString>)>,
    cwd: Option<PathBuf>,
}

impl Command {
    /// A command that runs `program`, found on `PATH` when it is not a path.
    pub fn new(program: impl AsRef<OsStr>) -> Self {
        Self {
            program: program.as_ref().to_owned(),
            args: Vec::new(),
            env: vec![
                ("TERM".into(), Some("xterm-256color".into())),
                ("COLORTERM".into(), Some("truecolor".into())),
            ],
            cwd: None,
        }
    }

    /// Adds one argument.
    #[must_use]
    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    /// Adds several arguments.
    #[must_use]
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(args.into_iter().map(|arg| arg.as_ref().to_owned()));
        self
    }

    /// Sets an environment variable for the program. A later call for the
    /// same name wins.
    #[must_use]
    pub fn env(mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.env
            .push((name.as_ref().to_owned(), Some(value.as_ref().to_owned())));
        self
    }

    /// Removes an environment variable the program would otherwise inherit.
    #[must_use]
    pub fn env_remove(mut self, name: impl AsRef<OsStr>) -> Self {
        self.env.push((name.as_ref().to_owned(), None));
        self
    }

    /// Sets the directory the program starts in.
    #[must_use]
    pub fn current_dir(mut self, dir: impl AsRef<Path>) -> Self {
        self.cwd = Some(dir.as_ref().to_owned());
        self
    }

    /// The program to run.
    #[must_use]
    pub fn program(&self) -> &OsStr {
        &self.program
    }
}

/// What can go wrong with a pseudo-terminal.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The operating system would not give us a pseudo-terminal.
    #[error("could not open a pseudo-terminal: {0}")]
    Open(#[source] std::io::Error),
    /// The program could not be started.
    #[error("could not start {program:?}: {source}")]
    Spawn {
        /// The program that was asked for.
        program: OsString,
        /// Why it did not start.
        #[source]
        source: std::io::Error,
    },
    /// A size with no columns or no rows.
    #[error("a terminal of {cols} columns by {rows} rows is not usable")]
    BadSize {
        /// Columns asked for.
        cols: u16,
        /// Rows asked for.
        rows: u16,
    },
    /// The new size could not be set.
    #[error("could not resize the pseudo-terminal: {0}")]
    Resize(#[source] std::io::Error),
    /// Input could not be delivered to the program.
    #[error("could not write to the pseudo-terminal: {0}")]
    Write(#[source] std::io::Error),
    /// The program's exit could not be collected.
    #[error("could not wait for the program: {0}")]
    Wait(#[source] std::io::Error),
    /// The program could not be stopped.
    #[error("could not stop the program: {0}")]
    Kill(#[source] std::io::Error),
    /// This platform's pseudo-terminal is not written yet.
    #[error("pseudo-terminals are not implemented on this platform yet")]
    Unsupported,
}

/// The result of one [`Pty::read`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// Bytes the program wrote, in order. Never empty.
    Data(Vec<u8>),
    /// Nothing arrived within the time allowed.
    TimedOut,
    /// Everything the program wrote has been read and nothing more can come:
    /// every process on the pseudo-terminal has gone.
    Closed,
}

/// A program running on a pseudo-terminal.
///
/// Dropping it stops the program at once. [`Pty::hang_up`] is the polite
/// ending: it closes the terminal the way closing a window does and gives
/// the program time to finish.
#[derive(Debug)]
pub struct Pty {
    inner: imp::Pty,
    size: Size,
}

impl Pty {
    /// Starts `command` on a new pseudo-terminal of the given size.
    ///
    /// # Errors
    ///
    /// [`Error::BadSize`] for a size with no columns or rows, [`Error::Open`]
    /// when no pseudo-terminal can be had, [`Error::Spawn`] when the program
    /// cannot be started.
    pub fn spawn(command: &Command, size: Size) -> Result<Self, Error> {
        let size = size.check()?;
        Ok(Self {
            inner: imp::Pty::spawn(command, size)?,
            size,
        })
    }

    /// Waits up to `timeout` for the program's next output.
    pub fn read(&self, timeout: Duration) -> Output {
        self.inner.read(timeout)
    }

    /// Sends bytes to the program as if typed.
    ///
    /// Waits while the program is not reading and the operating system's
    /// buffer is full, so a caller that must stay responsive writes from a
    /// thread it can spare. A program that reads nothing while its own
    /// output goes unread can never be written to: keep reading.
    ///
    /// # Errors
    ///
    /// [`Error::Write`] once every process on the pseudo-terminal has gone,
    /// including when that happens while this call is waiting.
    pub fn write_all(&self, bytes: &[u8]) -> Result<(), Error> {
        self.inner.write_all(bytes)
    }

    /// Tells the program its terminal has a new size.
    ///
    /// # Errors
    ///
    /// [`Error::BadSize`] for a size with no columns or rows,
    /// [`Error::Resize`] when the operating system refuses.
    pub fn resize(&mut self, size: Size) -> Result<(), Error> {
        let size = size.check()?;
        self.inner.resize(size)?;
        self.size = size;
        Ok(())
    }

    /// The size the program was last told.
    #[must_use]
    pub fn size(&self) -> Size {
        self.size
    }

    /// The operating system's id for the program.
    #[must_use]
    pub fn process_id(&self) -> u32 {
        self.inner.process_id()
    }

    /// The program's exit status if it has ended, without waiting.
    ///
    /// # Errors
    ///
    /// [`Error::Wait`] when the operating system cannot say.
    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>, Error> {
        self.inner.try_wait()
    }

    /// Waits for the program to end. Output is still read meanwhile, but a
    /// program that writes more than the queue holds will wait for
    /// [`Pty::read`], so drain the output first when there may be a lot.
    ///
    /// # Errors
    ///
    /// [`Error::Wait`] when the exit cannot be collected.
    pub fn wait(&mut self) -> Result<ExitStatus, Error> {
        self.inner.wait()
    }

    /// Stops the program at once. It gets no chance to clean up.
    ///
    /// # Errors
    ///
    /// [`Error::Kill`] when the operating system refuses.
    pub fn kill(&mut self) -> Result<(), Error> {
        self.inner.kill()
    }

    /// Closes the terminal the way closing a window does, waits up to
    /// `grace` for the program to end by itself, and stops it if it has not.
    /// Output not yet read is discarded.
    ///
    /// # Errors
    ///
    /// [`Error::Wait`] or [`Error::Kill`] when the program can neither be
    /// collected nor stopped.
    pub fn hang_up(self, grace: Duration) -> Result<ExitStatus, Error> {
        self.inner.hang_up(grace)
    }
}
