//! The BugTussle test harness: the machinery that decides whether the
//! terminal is correct.
//!
//! It drives the core directly, with no window, PTY or clock.
//!
//! - [`golden`]: golden screens. A byte stream goes in, an exact, reviewable
//!   text snapshot of the screen comes out and is compared with a stored one.
//!
//! - [`workload`]: benchmark workloads, shared by the instruction-count and
//!   wall-clock benchmark runners.
//!
//! The differential tests against `alacritty_terminal` live in
//! `tests/differential.rs`. The real-app driver and recorded-session replay
//! arrive in T2.

pub mod golden;
pub mod workload;
