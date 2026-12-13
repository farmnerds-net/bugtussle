//! BugTussle terminal core.
//!
//! Everything a terminal *is*, with nothing a terminal *runs on*: the escape
//! sequence parser, the screen model, scrollback, modes, selection, reflow
//! and the input encoder. This crate has no window, GPU, font or operating
//! system dependency, so it can be tested without a screen and embedded in
//! other projects. CI enforces that rule by checking this crate's dependency
//! tree against `allowed-deps.txt` (see `scripts/check-deps.sh`).
//!
//! Milestone T1, in progress: the [`parser`], the character [`width`] table
//! and the [`screen`] model are here. Resizing with reflow and the reports a
//! terminal sends back to programs follow.

pub mod parser;
pub mod screen;
pub mod term;
pub mod width;

pub use term::Terminal;

/// The crate version, as recorded in the workspace manifest.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn version_is_semver_shaped() {
        let parts: Vec<&str> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "version {VERSION} is not MAJOR.MINOR.PATCH");
        for part in parts {
            assert!(
                part.parse::<u32>().is_ok(),
                "non-numeric version part in {VERSION}"
            );
        }
    }
}
