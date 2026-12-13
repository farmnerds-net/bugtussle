//! The BugTussle test harness: the machinery that decides whether the
//! terminal is correct.
//!
//! It drives the core directly, with no window, PTY or clock.
//!
//! - [`golden`]: golden screens. A byte stream goes in, an exact, reviewable
//!   text snapshot of the screen comes out and is compared with a stored one.
//!
//! Differential tests against `alacritty_terminal`, the real-app driver and
//! recorded-session replay arrive later in T1 and in T2.

pub mod golden;
