//! The Unix pseudo-terminal: Linux now, macOS in T7.
//!
//! A pseudo-terminal is a pair of devices. The program gets the "slave" end
//! as its standard input, output and error and as its controlling terminal;
//! we keep the "master" end, where its output arrives and where we write its
//! input.

use std::os::fd::OwnedFd;
use std::os::unix::process::CommandExt as _;
use std::process::{Child, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{Mode, OFlags};
use rustix::io::Errno;
use rustix::pipe::{PipeFlags, pipe_with};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{InputModes, OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};

use crate::{Command, Error, Output, Size};

/// Bytes asked of the kernel per read. Linux hands over at most 4 KiB of
/// pseudo-terminal output per read today; the rest is room for kernels that
/// give more.
const READ_BYTES: usize = 64 * 1024;

/// Reads the queue holds before the reader waits for the consumer. While it
/// waits it is not reading, the kernel's buffer fills, and the program's
/// writes block: that is the flow control that keeps a flood from growing
/// memory here.
const QUEUED_READS: usize = 64;

/// How often [`Pty::hang_up`] looks to see whether the program has ended.
const HANG_UP_POLL: Duration = Duration::from_millis(5);

#[derive(Debug)]
pub(crate) struct Pty {
    /// Our end of the pseudo-terminal, shared with the reader thread. The
    /// program's terminal hangs up when the last copy is closed.
    master: Option<Arc<OwnedFd>>,
    /// The writing end of a pipe nothing is ever written to. Closing it is
    /// how the reader thread is told to stop.
    stop: Option<OwnedFd>,
    output: Option<Receiver<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
    child: Child,
    exit: Option<ExitStatus>,
}

impl Pty {
    pub(crate) fn spawn(command: &Command, size: Size) -> Result<Self, Error> {
        let open = |errno: Errno| Error::Open(errno.into());

        // Linux can open the master close-on-exec in one step. Elsewhere the
        // flag does not exist for this call, and a child started by another
        // thread in the gap could inherit the descriptor; macOS gets its own
        // answer in T7.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let flags = OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC;
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let flags = OpenptFlags::RDWR | OpenptFlags::NOCTTY;

        let master = openpt(flags).map_err(open)?;
        grantpt(&master).map_err(open)?;
        unlockpt(&master).map_err(open)?;
        let name = ptsname(&master, Vec::new()).map_err(open)?;
        let slave = rustix::fs::open(
            &name,
            OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(open)?;

        // The size is set before the program exists, so it never sees a
        // terminal of the wrong size.
        tcsetwinsize(&slave, winsize(size)).map_err(open)?;

        // Tell the kernel's line editor that input is UTF-8, so Backspace at
        // a plain `read` removes a whole character and not one byte of it.
        let mut settings = tcgetattr(&slave).map_err(open)?;
        settings.input_modes |= InputModes::IUTF8;
        tcsetattr(&slave, OptionalActions::Now, &settings).map_err(open)?;

        let spawn = |source: std::io::Error| Error::Spawn {
            program: command.program.clone(),
            source,
        };
        let mut process = std::process::Command::new(&command.program);
        process.args(&command.args);
        for (name, value) in &command.env {
            match value {
                Some(value) => process.env(name, value),
                None => process.env_remove(name),
            };
        }
        if let Some(dir) = &command.cwd {
            process.current_dir(dir);
        }
        process
            .stdin(Stdio::from(slave.try_clone().map_err(spawn)?))
            .stdout(Stdio::from(slave.try_clone().map_err(spawn)?))
            .stderr(Stdio::from(slave));
        // SAFETY: the closure runs in the child between fork and exec, where
        // only async-signal-safe work is allowed because other threads'
        // locks may be held forever. It makes two direct system calls,
        // `setsid` and an `ioctl`, allocates nothing and takes no lock;
        // turning a failure into an `io::Error` only copies an integer.
        #[allow(unsafe_code)]
        unsafe {
            process.pre_exec(|| {
                // A new session, so the program is not tied to the terminal
                // this process was started from; then the pseudo-terminal,
                // already in place as standard input, becomes the session's
                // controlling terminal. That is what makes Ctrl+C reach the
                // program and `/dev/tty` open.
                rustix::process::setsid()?;
                rustix::process::ioctl_tiocsctty(rustix::stdio::stdin())?;
                Ok(())
            });
        }
        let child = process.spawn().map_err(spawn)?;
        // `process` still holds our copies of the slave end. While any copy
        // is open the master never reports that the program has gone.
        drop(process);

        // Writes must be able to give up. A blocking write to a terminal
        // whose program has gone, or has stopped reading, would wait for
        // ever once the kernel's buffer is full; see `write_all`.
        rustix::io::ioctl_fionbio(&master, true).map_err(open)?;

        let (stop_read, stop) = pipe_with(PipeFlags::CLOEXEC).map_err(open)?;
        let master = Arc::new(master);
        let (queue, output) = sync_channel(QUEUED_READS);
        let reader = {
            let master = Arc::clone(&master);
            std::thread::Builder::new()
                .name("pty reader".into())
                .spawn(move || read_loop(&master, &stop_read, &queue))
                .map_err(Error::Open)?
        };

        Ok(Self {
            master: Some(master),
            stop: Some(stop),
            output: Some(output),
            reader: Some(reader),
            child,
            exit: None,
        })
    }

    pub(crate) fn read(&self, timeout: Duration) -> Output {
        let Some(output) = &self.output else {
            return Output::Closed;
        };
        match output.recv_timeout(timeout) {
            Ok(bytes) => Output::Data(bytes),
            Err(RecvTimeoutError::Timeout) => Output::TimedOut,
            Err(RecvTimeoutError::Disconnected) => Output::Closed,
        }
    }

    pub(crate) fn write_all(&self, mut bytes: &[u8]) -> Result<(), Error> {
        let gone = || Error::Write(std::io::ErrorKind::BrokenPipe.into());
        let master = self.master.as_ref().ok_or_else(gone)?;
        // Linux does not refuse a write to a terminal nobody has open any
        // more. It accepts about 20 KiB into a buffer nobody will read and
        // then makes the writer wait, measured on Linux 6.18. So the
        // question "has everyone gone?" is asked first, and asked again
        // every time the buffer is full.
        let mut wait = Duration::ZERO;
        while !bytes.is_empty() {
            if hung_up_or_writable(master, wait)? {
                return Err(gone());
            }
            match rustix::io::write(master, bytes) {
                Ok(written) => {
                    bytes = bytes.get(written..).unwrap_or_default();
                    wait = Duration::ZERO;
                }
                // The buffer is full: wait until the program has read some
                // of it or has gone.
                Err(Errno::AGAIN) => wait = Duration::MAX,
                Err(Errno::INTR) => {}
                Err(errno) => return Err(Error::Write(errno.into())),
            }
        }
        Ok(())
    }

    pub(crate) fn resize(&self, size: Size) -> Result<(), Error> {
        let closed = || Error::Resize(std::io::ErrorKind::BrokenPipe.into());
        let master = self.master.as_ref().ok_or_else(closed)?;
        // The kernel sends the program SIGWINCH when the size changes.
        tcsetwinsize(master, winsize(size)).map_err(|errno| Error::Resize(errno.into()))
    }

    pub(crate) fn process_id(&self) -> u32 {
        self.child.id()
    }

    pub(crate) fn try_wait(&mut self) -> Result<Option<ExitStatus>, Error> {
        if self.exit.is_none() {
            self.exit = self.child.try_wait().map_err(Error::Wait)?;
        }
        Ok(self.exit)
    }

    pub(crate) fn wait(&mut self) -> Result<ExitStatus, Error> {
        if let Some(exit) = self.exit {
            return Ok(exit);
        }
        let exit = self.child.wait().map_err(Error::Wait)?;
        self.exit = Some(exit);
        Ok(exit)
    }

    pub(crate) fn kill(&mut self) -> Result<(), Error> {
        if self.try_wait()?.is_some() {
            return Ok(());
        }
        self.child.kill().map_err(Error::Kill)
    }

    pub(crate) fn hang_up(mut self, grace: Duration) -> Result<ExitStatus, Error> {
        // Closing the last copy of the master is the hang-up: the kernel
        // sends SIGHUP to the session's leader, as it does when a terminal
        // window closes.
        self.close();
        let deadline = Instant::now() + grace;
        loop {
            if let Some(exit) = self.try_wait()? {
                return Ok(exit);
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(HANG_UP_POLL);
        }
        self.kill()?;
        self.wait()
    }

    /// Stops the reader thread and closes our end of the pseudo-terminal.
    fn close(&mut self) {
        // Order matters. With the queue's receiver gone a reader waiting to
        // hand over output fails and stops; with the pipe closed a reader
        // waiting for output wakes and stops. Only then is its copy of the
        // master gone, and ours is the last.
        self.output = None;
        self.stop = None;
        if let Some(reader) = self.reader.take() {
            // The reader does not panic; if it somehow did, there is nothing
            // to do about it here.
            let _ = reader.join();
        }
        self.master = None;
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.close();
        // Not leaving the program running, and not leaving a zombie: both
        // would pile up in a test run that starts hundreds of programs.
        if self.exit.is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Waits up to `wait` for the master to take more input. Returns whether
/// every process that had the other side open has gone.
fn hung_up_or_writable(master: &OwnedFd, wait: Duration) -> Result<bool, Error> {
    let timeout = if wait == Duration::MAX {
        None
    } else {
        Some(Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        })
    };
    loop {
        let mut fds = [PollFd::new(master, PollFlags::OUT)];
        match poll(&mut fds, timeout.as_ref()) {
            Ok(_) => {
                let [fd] = &fds;
                return Ok(fd.revents().intersects(PollFlags::HUP | PollFlags::ERR));
            }
            Err(Errno::INTR) => {}
            Err(errno) => return Err(Error::Write(errno.into())),
        }
    }
}

fn winsize(size: Size) -> Winsize {
    Winsize {
        ws_row: size.rows,
        ws_col: size.cols,
        ws_xpixel: size.pixel_width,
        ws_ypixel: size.pixel_height,
    }
}

/// Moves the program's output into the queue until the program's side has
/// gone, the consumer has gone, or `stop` is closed.
fn read_loop(master: &OwnedFd, stop: &OwnedFd, queue: &SyncSender<Vec<u8>>) {
    let mut buffer = vec![0_u8; READ_BYTES];
    loop {
        let mut wait = [
            PollFd::new(master, PollFlags::IN),
            PollFd::new(stop, PollFlags::IN),
        ];
        match poll(&mut wait, None) {
            Ok(_) => {}
            Err(Errno::INTR) => continue,
            Err(_) => return,
        }
        let [output, stop] = &wait;
        if !stop.revents().is_empty() {
            return;
        }
        if output.revents().is_empty() {
            continue;
        }
        match rustix::io::read(master, buffer.as_mut_slice()) {
            // macOS reports the end as an empty read.
            Ok(0) => return,
            Ok(count) => {
                let bytes = buffer.get(..count).unwrap_or_default().to_vec();
                if queue.send(bytes).is_err() {
                    return;
                }
            }
            Err(Errno::INTR | Errno::AGAIN) => {}
            // Linux reports the end as EIO once every process that had the
            // other side open has gone and the output has been read.
            Err(_) => return,
        }
    }
}
