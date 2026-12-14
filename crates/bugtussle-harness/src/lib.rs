//! The BugTussle test harness: the machinery that decides whether the
//! terminal is correct.
//!
//! Most of it drives the core directly, with no window, PTY or clock.
//!
//! - [`golden`]: golden screens. A byte stream goes in, an exact, reviewable
//!   text snapshot of the screen comes out and is compared with a stored one.
//!
//! - [`workload`]: benchmark workloads, shared by the instruction-count and
//!   wall-clock benchmark runners.
//!
//! - [`esctest2`]: the bookkeeping around the esctest2 conformance suite:
//!   reading its log and holding the results against the checked-in lists.
//!
//! - [`session`]: a real program on a real pseudo-terminal, shown on the
//!   core with no window. The driver behind the real-app scripts and the
//!   conformance suites.
//!
//! - [`apps`]: the real-app scripts. A program in an empty home directory,
//!   scripted keystrokes, and a stored screen to compare with after each
//!   step.
//!
//! The differential tests against `alacritty_terminal` live in
//! `tests/differential.rs`. Recorded-session replay arrives later in T2.

pub mod apps;
pub mod esctest2;
pub mod golden;
pub mod session;
pub mod workload;
