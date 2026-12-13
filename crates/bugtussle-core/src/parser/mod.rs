//! The escape-sequence parser.
//!
//! This is Paul Williams' state machine for DEC-compatible terminals
//! (<https://vt100.net/emu/dec_ansi_parser>), the design the spec names. It
//! turns a stream of bytes from a program into a stream of events: print this
//! character, execute this control, dispatch this sequence. It keeps no
//! screen state and makes no decisions about what a sequence means; the
//! screen model does that by implementing [`Perform`].
//!
//! The parser never allocates per byte, never panics on any input and can be
//! fed input in pieces of any size: splitting the same bytes differently
//! never changes the events produced.
//!
//! # Where this differs from the published state machine
//!
//! The published machine describes 8-bit DEC terminals. BugTussle is a UTF-8
//! terminal, so:
//!
//! - **Text is UTF-8.** In the ground state, bytes `0x80..=0xFF` are decoded
//!   as UTF-8. Each maximal invalid subsequence becomes one U+FFFD, the same
//!   rule `String::from_utf8_lossy` uses.
//! - **No 8-bit C1 controls.** Bytes `0x80..=0x9F` are UTF-8 continuation
//!   bytes, not controls. The seven-bit forms (`ESC [` for CSI and so on) are
//!   the only way to start a sequence. C1 code points that arrive *encoded*
//!   as UTF-8 (U+0080 to U+009F) are dropped: they are neither printed nor
//!   executed.
//! - **Colons separate subparameters** in CSI sequences, as in
//!   `CSI 38:2::255:0:0 m`. The published machine sends a colon to the
//!   "CSI ignore" state.
//! - **BEL ends an OSC string**, as in xterm, as well as the standard ST
//!   (`ESC \`).
//! - **CAN and SUB cancel an OSC string** without dispatching it. An OSC
//!   longer than [`MAX_OSC_LEN`] is dropped whole.
//! - **Bytes `0x80..=0xFF` inside an escape or control sequence are
//!   ignored.** Inside OSC and DCS strings they are passed through as data.

mod params;

pub use params::{MAX_PARAMS, Params, ParamsIter};

/// The most intermediate bytes one sequence may carry, counting a private
/// marker (`<`, `=`, `>` or `?`). A sequence with more is flagged `ignore`.
pub const MAX_INTERMEDIATES: usize = 4;

/// The longest OSC string, in bytes, that will be dispatched. Longer strings
/// are dropped whole, so a hostile program cannot make the terminal buffer
/// without bound.
pub const MAX_OSC_LEN: usize = 1 << 20;

/// Once an OSC string has been handled, its buffer is released if it grew
/// beyond this many bytes, so one large string does not pin memory.
const OSC_KEEP_CAPACITY: usize = 4096;

/// The events the parser produces.
///
/// Every method has an empty default, so an implementation handles only what
/// it cares about.
///
/// In the dispatch methods, `intermediates` holds the sequence's private
/// marker, if any (`?` in `CSI ? 25 h`), followed by its intermediate bytes
/// (the space in `CSI 2 SP q`). When `ignore` is `true` the sequence was
/// malformed or overflowed a limit and must not be acted on; it is still
/// reported so that the receiver can log it.
pub trait Perform {
    /// Draw a character at the cursor.
    fn print(&mut self, _c: char) {}

    /// Act on a C0 control such as LF, CR, BS, HT or BEL.
    fn execute(&mut self, _byte: u8) {}

    /// An escape sequence, such as `ESC 7` or `ESC ( 0`, ended with `byte`.
    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, _byte: u8) {}

    /// A control sequence, such as `CSI 1 ; 2 H`, ended with `action`.
    fn csi_dispatch(
        &mut self,
        _params: &Params,
        _intermediates: &[u8],
        _ignore: bool,
        _action: u8,
    ) {
    }

    /// An operating system command. `data` is everything between `ESC ]` and
    /// the terminator, uninterpreted. `bell_terminated` records whether the
    /// string ended with BEL rather than ST, so that a reply can end the same
    /// way.
    fn osc_dispatch(&mut self, _data: &[u8], _bell_terminated: bool) {}

    /// A device control string has started. Its data follows in [`put`]
    /// calls and ends with [`unhook`].
    ///
    /// [`put`]: Perform::put
    /// [`unhook`]: Perform::unhook
    fn hook(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _action: u8) {}

    /// One byte of device control string data.
    fn put(&mut self, _byte: u8) {}

    /// The device control string has ended, normally or by cancellation.
    fn unhook(&mut self) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Escape,
    EscapeIntermediate,
    CsiEntry,
    CsiParam,
    CsiIntermediate,
    CsiIgnore,
    DcsEntry,
    DcsParam,
    DcsIntermediate,
    DcsPassthrough,
    DcsIgnore,
    OscString,
    SosPmApcString,
}

/// Why a state is being left early.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leave {
    /// ESC arrived: the start of ST, or of a new sequence.
    Escape,
    /// CAN or SUB arrived.
    Cancel,
}

/// The escape-sequence parser. See the [module documentation](self).
#[derive(Debug, Clone)]
pub struct Parser {
    state: State,

    params: Params,
    /// The parameter value being accumulated.
    param: u16,
    /// Whether any digit or separator has been seen in this sequence.
    param_seen: bool,
    /// Whether the value being accumulated follows a colon.
    param_is_sub: bool,
    /// Whether the value being accumulated has had a digit yet.
    param_given: bool,

    intermediates: [u8; MAX_INTERMEDIATES],
    intermediate_len: usize,
    /// The sequence overflowed a limit and must not be acted on.
    ignoring: bool,

    osc: Vec<u8>,
    osc_overflow: bool,

    /// Continuation bytes still expected for the UTF-8 character in progress.
    utf8_need: u8,
    /// The code point accumulated so far.
    utf8_cp: u32,
    /// The inclusive range the next continuation byte must fall in.
    utf8_lo: u8,
    utf8_hi: u8,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    /// A parser in the ground state.
    pub fn new() -> Self {
        Self {
            state: State::Ground,
            params: Params::new(),
            param: 0,
            param_seen: false,
            param_is_sub: false,
            param_given: false,
            intermediates: [0; MAX_INTERMEDIATES],
            intermediate_len: 0,
            ignoring: false,
            osc: Vec::new(),
            osc_overflow: false,
            utf8_need: 0,
            utf8_cp: 0,
            utf8_lo: 0x80,
            utf8_hi: 0xBF,
        }
    }

    /// Whether the parser is between sequences, with no partial character or
    /// sequence pending.
    pub fn is_ground(&self) -> bool {
        self.state == State::Ground && self.utf8_need == 0
    }

    /// Feed bytes to the parser, reporting events to `performer`.
    pub fn advance<P: Perform + ?Sized>(&mut self, performer: &mut P, bytes: &[u8]) {
        for &byte in bytes {
            self.advance_byte(performer, byte);
        }
    }

    fn advance_byte<P: Perform + ?Sized>(&mut self, p: &mut P, byte: u8) {
        if self.state == State::Ground {
            self.ground(p, byte);
            return;
        }

        // Transitions that apply in every state other than ground.
        match byte {
            0x18 | 0x1A => {
                self.leave(p, Leave::Cancel);
                self.state = State::Ground;
                p.execute(byte);
                return;
            }
            0x1B => {
                self.leave(p, Leave::Escape);
                self.enter_escape();
                return;
            }
            _ => {}
        }

        match self.state {
            // Handled above; listed so the match is exhaustive.
            State::Ground => {}

            State::Escape => match byte {
                0x00..=0x1F => p.execute(byte),
                0x20..=0x2F => {
                    self.collect(byte);
                    self.state = State::EscapeIntermediate;
                }
                b'P' => {
                    self.clear();
                    self.state = State::DcsEntry;
                }
                b'X' | b'^' | b'_' => self.state = State::SosPmApcString,
                b'[' => {
                    self.clear();
                    self.state = State::CsiEntry;
                }
                b']' => {
                    self.osc.clear();
                    self.osc_overflow = false;
                    self.state = State::OscString;
                }
                0x30..=0x7E => self.dispatch_esc(p, byte),
                _ => {}
            },

            State::EscapeIntermediate => match byte {
                0x00..=0x1F => p.execute(byte),
                0x20..=0x2F => self.collect(byte),
                0x30..=0x7E => self.dispatch_esc(p, byte),
                _ => {}
            },

            State::CsiEntry => match byte {
                0x00..=0x1F => p.execute(byte),
                0x20..=0x2F => {
                    self.collect(byte);
                    self.state = State::CsiIntermediate;
                }
                0x30..=0x3B => {
                    self.param_byte(byte);
                    self.state = State::CsiParam;
                }
                0x3C..=0x3F => {
                    self.collect(byte);
                    self.state = State::CsiParam;
                }
                0x40..=0x7E => self.dispatch_csi(p, byte),
                _ => {}
            },

            State::CsiParam => match byte {
                0x00..=0x1F => p.execute(byte),
                0x20..=0x2F => {
                    self.collect(byte);
                    self.state = State::CsiIntermediate;
                }
                0x30..=0x3B => self.param_byte(byte),
                0x3C..=0x3F => self.state = State::CsiIgnore,
                0x40..=0x7E => self.dispatch_csi(p, byte),
                _ => {}
            },

            State::CsiIntermediate => match byte {
                0x00..=0x1F => p.execute(byte),
                0x20..=0x2F => self.collect(byte),
                0x30..=0x3F => self.state = State::CsiIgnore,
                0x40..=0x7E => self.dispatch_csi(p, byte),
                _ => {}
            },

            State::CsiIgnore => match byte {
                0x00..=0x1F => p.execute(byte),
                0x40..=0x7E => self.state = State::Ground,
                _ => {}
            },

            State::DcsEntry => match byte {
                0x20..=0x2F => {
                    self.collect(byte);
                    self.state = State::DcsIntermediate;
                }
                b':' => self.state = State::DcsIgnore,
                0x30..=0x3B => {
                    self.param_byte(byte);
                    self.state = State::DcsParam;
                }
                0x3C..=0x3F => {
                    self.collect(byte);
                    self.state = State::DcsParam;
                }
                0x40..=0x7E => self.hook(p, byte),
                _ => {}
            },

            State::DcsParam => match byte {
                0x20..=0x2F => {
                    self.collect(byte);
                    self.state = State::DcsIntermediate;
                }
                b':' | 0x3C..=0x3F => self.state = State::DcsIgnore,
                0x30..=0x3B => self.param_byte(byte),
                0x40..=0x7E => self.hook(p, byte),
                _ => {}
            },

            State::DcsIntermediate => match byte {
                0x20..=0x2F => self.collect(byte),
                0x30..=0x3F => self.state = State::DcsIgnore,
                0x40..=0x7E => self.hook(p, byte),
                _ => {}
            },

            State::DcsPassthrough => match byte {
                0x7F => {}
                _ => p.put(byte),
            },

            State::DcsIgnore | State::SosPmApcString => {}

            State::OscString => match byte {
                0x07 => {
                    self.finish_osc(p, true);
                    self.state = State::Ground;
                }
                0x00..=0x1F => {}
                _ => {
                    if self.osc.len() < MAX_OSC_LEN {
                        self.osc.push(byte);
                    } else {
                        self.osc_overflow = true;
                    }
                }
            },
        }
    }

    /// The ground state: text and C0 controls.
    fn ground<P: Perform + ?Sized>(&mut self, p: &mut P, byte: u8) {
        if self.utf8_need > 0 {
            if (self.utf8_lo..=self.utf8_hi).contains(&byte) {
                self.utf8_cp = (self.utf8_cp << 6) | u32::from(byte & 0x3F);
                self.utf8_need -= 1;
                self.utf8_lo = 0x80;
                self.utf8_hi = 0xBF;
                if self.utf8_need == 0 {
                    self.print_decoded(p);
                }
                return;
            }
            // The character in progress was cut short. It becomes one
            // replacement character and this byte is handled afresh.
            self.utf8_need = 0;
            p.print(char::REPLACEMENT_CHARACTER);
        }

        match byte {
            0x1B => self.enter_escape(),
            0x00..=0x1F => p.execute(byte),
            0x20..=0x7E => p.print(char::from(byte)),
            0x7F => {}
            0xC2..=0xDF => self.start_utf8(1, byte & 0x1F, 0x80, 0xBF),
            0xE0 => self.start_utf8(2, byte & 0x0F, 0xA0, 0xBF),
            0xE1..=0xEC | 0xEE..=0xEF => self.start_utf8(2, byte & 0x0F, 0x80, 0xBF),
            0xED => self.start_utf8(2, byte & 0x0F, 0x80, 0x9F),
            0xF0 => self.start_utf8(3, byte & 0x07, 0x90, 0xBF),
            0xF1..=0xF3 => self.start_utf8(3, byte & 0x07, 0x80, 0xBF),
            0xF4 => self.start_utf8(3, byte & 0x07, 0x80, 0x8F),
            // A stray continuation byte, an overlong lead (C0, C1) or a lead
            // beyond U+10FFFF (F5 and up).
            _ => p.print(char::REPLACEMENT_CHARACTER),
        }
    }

    fn start_utf8(&mut self, need: u8, bits: u8, lo: u8, hi: u8) {
        self.utf8_need = need;
        self.utf8_cp = u32::from(bits);
        self.utf8_lo = lo;
        self.utf8_hi = hi;
    }

    fn print_decoded<P: Perform + ?Sized>(&mut self, p: &mut P) {
        // C1 controls encoded as UTF-8 are dropped; see the module docs.
        if (0x80..=0x9F).contains(&self.utf8_cp) {
            return;
        }
        // The range checks on lead and continuation bytes make every decoded
        // value a valid scalar, so the fallback is never taken in practice.
        p.print(char::from_u32(self.utf8_cp).unwrap_or(char::REPLACEMENT_CHARACTER));
    }

    fn enter_escape(&mut self) {
        self.clear();
        self.state = State::Escape;
    }

    /// Run the exit action of the current state when ESC, CAN or SUB cuts it
    /// short.
    fn leave<P: Perform + ?Sized>(&mut self, p: &mut P, why: Leave) {
        match self.state {
            State::OscString => match why {
                // ESC here is normally the first half of ST.
                Leave::Escape => self.finish_osc(p, false),
                Leave::Cancel => self.discard_osc(),
            },
            State::DcsPassthrough => p.unhook(),
            _ => {}
        }
    }

    fn finish_osc<P: Perform + ?Sized>(&mut self, p: &mut P, bell_terminated: bool) {
        if !self.osc_overflow {
            p.osc_dispatch(&self.osc, bell_terminated);
        }
        self.discard_osc();
    }

    fn discard_osc(&mut self) {
        self.osc_overflow = false;
        if self.osc.capacity() > OSC_KEEP_CAPACITY {
            self.osc = Vec::new();
        } else {
            self.osc.clear();
        }
    }

    /// Forget the parameters and intermediates of the previous sequence.
    fn clear(&mut self) {
        self.params.clear();
        self.param = 0;
        self.param_seen = false;
        self.param_is_sub = false;
        self.param_given = false;
        self.intermediate_len = 0;
        self.ignoring = false;
    }

    fn collect(&mut self, byte: u8) {
        if self.intermediate_len == MAX_INTERMEDIATES {
            self.ignoring = true;
        } else {
            self.intermediates[self.intermediate_len] = byte;
            self.intermediate_len += 1;
        }
    }

    /// A digit, `;` or `:` inside a parameter string.
    fn param_byte(&mut self, byte: u8) {
        self.param_seen = true;
        match byte {
            b';' => {
                self.push_param();
                self.param_is_sub = false;
            }
            b':' => {
                self.push_param();
                self.param_is_sub = true;
            }
            _ => {
                let digit = u16::from(byte.wrapping_sub(b'0'));
                self.param = self.param.saturating_mul(10).saturating_add(digit);
                self.param_given = true;
            }
        }
    }

    fn push_param(&mut self) {
        if !self
            .params
            .push(self.param, self.param_is_sub, self.param_given)
        {
            self.ignoring = true;
        }
        self.param = 0;
        self.param_given = false;
    }

    /// Store the last parameter, which has no separator after it.
    fn finish_params(&mut self) {
        if self.param_seen {
            self.push_param();
        }
    }

    fn dispatch_esc<P: Perform + ?Sized>(&mut self, p: &mut P, byte: u8) {
        self.state = State::Ground;
        p.esc_dispatch(
            &self.intermediates[..self.intermediate_len],
            self.ignoring,
            byte,
        );
    }

    fn dispatch_csi<P: Perform + ?Sized>(&mut self, p: &mut P, action: u8) {
        self.finish_params();
        self.state = State::Ground;
        p.csi_dispatch(
            &self.params,
            &self.intermediates[..self.intermediate_len],
            self.ignoring,
            action,
        );
    }

    fn hook<P: Perform + ?Sized>(&mut self, p: &mut P, action: u8) {
        self.finish_params();
        self.state = State::DcsPassthrough;
        p.hook(
            &self.params,
            &self.intermediates[..self.intermediate_len],
            self.ignoring,
            action,
        );
    }
}
