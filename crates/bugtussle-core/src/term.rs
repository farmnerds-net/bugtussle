//! A parser and a screen wired together.

use crate::input::KeyEvent;
use crate::parser::Parser;
use crate::screen::Screen;

/// A headless terminal: bytes in, screen state out.
///
/// This is the whole core in one value. It has no window, no PTY and no
/// clock, which is what lets the test harness drive it directly.
#[derive(Debug, Clone)]
pub struct Terminal {
    parser: Parser,
    screen: Screen,
}

impl Terminal {
    /// A terminal with a blank screen of `cols` by `rows` cells.
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            parser: Parser::new(),
            screen: Screen::new(cols, rows),
        }
    }

    /// Feed output from a program to the terminal.
    pub fn advance(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.screen, bytes);
    }

    /// Change the size of the screen, reflowing its text. See
    /// [`Screen::resize`].
    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.screen.resize(cols, rows);
    }

    /// Take the replies the terminal owes the program: answers to the
    /// queries in the output fed so far. The host writes them to the
    /// program's input.
    pub fn take_replies(&mut self) -> Vec<u8> {
        self.screen.take_replies()
    }

    /// What `event` sends to the program: the bytes for the host to write
    /// to the program's input, encoded for the modes the program has set.
    /// With send/receive mode (SRM) reset they are also shown on this
    /// terminal, which is local echo.
    pub fn key(&mut self, event: &KeyEvent) -> Vec<u8> {
        let bytes = self.screen.encode_key(event);
        if !self.screen.modes().send_receive {
            self.advance(&bytes);
        }
        bytes
    }

    /// The screen.
    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    /// The screen, for changing settings.
    pub fn screen_mut(&mut self) -> &mut Screen {
        &mut self.screen
    }
}
