//! Headless terminal core for BugTussle.
//!
//! This crate must stay free of window, GPU, font and platform code. The CI job
//! `core-deps` enforces that with `scripts/check-core-deps.sh`.

#![forbid(unsafe_code)]

/// Crate version, exposed so the binary and tests can report it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
