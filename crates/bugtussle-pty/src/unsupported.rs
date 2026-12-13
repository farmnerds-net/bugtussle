//! Stand-in for platforms whose pseudo-terminal is not written yet. Nothing
//! can be started, so no value of [`Pty`] ever exists and the other methods
//! cannot be reached.

use std::convert::Infallible;
use std::process::ExitStatus;
use std::time::Duration;

use crate::{Command, Error, Output, Size};

#[derive(Debug)]
pub(crate) struct Pty {
    never: Infallible,
}

impl Pty {
    pub(crate) fn spawn(_command: &Command, _size: Size) -> Result<Self, Error> {
        Err(Error::Unsupported)
    }

    pub(crate) fn read(&self, _timeout: Duration) -> Output {
        match self.never {}
    }

    pub(crate) fn write_all(&self, _bytes: &[u8]) -> Result<(), Error> {
        match self.never {}
    }

    pub(crate) fn resize(&self, _size: Size) -> Result<(), Error> {
        match self.never {}
    }

    pub(crate) fn process_id(&self) -> u32 {
        match self.never {}
    }

    pub(crate) fn try_wait(&mut self) -> Result<Option<ExitStatus>, Error> {
        match self.never {}
    }

    pub(crate) fn wait(&mut self) -> Result<ExitStatus, Error> {
        match self.never {}
    }

    pub(crate) fn kill(&mut self) -> Result<(), Error> {
        match self.never {}
    }

    pub(crate) fn hang_up(self, _grace: Duration) -> Result<ExitStatus, Error> {
        match self.never {}
    }
}
