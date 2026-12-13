//! Runs every golden case in `golden/` and compares its snapshot with the
//! stored one. See `golden/README.md`.

// Helper functions in an integration test are test code, but clippy's
// allow-expect-in-tests setting only covers `#[test]` functions themselves.
#![allow(clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use bugtussle_harness::golden::{Case, snapshot};

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("golden")
}

fn names_with_extension(extension: &str) -> BTreeSet<String> {
    std::fs::read_dir(golden_dir())
        .expect("the golden directory exists")
        .map(|entry| entry.expect("a readable directory entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == extension))
        .map(|path| {
            path.file_stem()
                .expect("a file name")
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

#[test]
fn golden_screens() {
    let bless = std::env::var_os("BUGTUSSLE_BLESS").is_some();
    let cases = names_with_extension("in");
    let snapshots = names_with_extension("snap");
    assert!(!cases.is_empty(), "no golden cases found");

    let mut failures = Vec::new();
    for name in &cases {
        let input_path = golden_dir().join(format!("{name}.in"));
        let snapshot_path = golden_dir().join(format!("{name}.snap"));
        let text = std::fs::read_to_string(&input_path).expect("a readable case file");
        let case = match Case::parse(&text) {
            Ok(case) => case,
            Err(problem) => {
                failures.push(format!("{name}: bad case file: {problem}"));
                continue;
            }
        };
        let term = case.run();
        if let Err(problem) = term.screen().check_invariants() {
            failures.push(format!("{name}: screen invariant broken: {problem}"));
            continue;
        }
        let actual = snapshot(&term);

        if bless {
            std::fs::write(&snapshot_path, &actual).expect("a writable snapshot file");
            continue;
        }
        let Ok(expected) = std::fs::read_to_string(&snapshot_path) else {
            failures.push(format!(
                "{name}: no stored snapshot. Review the output, then run with BUGTUSSLE_BLESS=1"
            ));
            continue;
        };
        // Compare by lines so a checkout with CRLF line endings still passes.
        let expected_lines: Vec<&str> = expected.lines().collect();
        let actual_lines: Vec<&str> = actual.lines().collect();
        if expected_lines != actual_lines {
            let first = expected_lines
                .iter()
                .zip(&actual_lines)
                .position(|(e, a)| e != a)
                .unwrap_or(expected_lines.len().min(actual_lines.len()));
            failures.push(format!(
                "{name}: differs from line {}\n    stored: {}\n    now:    {}",
                first + 1,
                expected_lines.get(first).unwrap_or(&"<end of snapshot>"),
                actual_lines.get(first).unwrap_or(&"<end of snapshot>"),
            ));
        }
    }

    for orphan in snapshots.difference(&cases) {
        failures.push(format!("{orphan}: snapshot without a case file"));
    }

    assert!(
        failures.is_empty(),
        "{} of {} golden cases failed:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}
