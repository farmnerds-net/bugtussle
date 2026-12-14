//! The bookkeeping around esctest2, the conformance suite the spec names:
//! reading its log, and holding its results against the lists checked in
//! under `esctest2/`.
//!
//! esctest2 is GPL-2.0. It is run as a program, from a checkout made at test
//! time; none of it is copied here. `tests/esctest2.rs` does the running.
//! This module is the part that can be tested without it.
//!
//! Two lists live beside the pinned commit:
//!
//! - `failing.txt`: tests that fail today. It may only shrink. A test that
//!   fails without being listed fails the run, and so does a listed test
//!   that passes, until it is taken off the list.
//! - `skipped.txt`: tests not run at all, each with its reason. The T2 gate
//!   needs `failing.txt` empty and every line here defensible.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The esctest2 commit the lists were made against.
pub const COMMIT: &str = include_str!("../esctest2/COMMIT");

/// What esctest2 said about each test it ran.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Results {
    /// Tests that passed.
    pub passed: BTreeSet<String>,
    /// Tests that failed, each with the log's account of why.
    pub failed: BTreeMap<String, String>,
    /// Tests esctest2 itself does not expect the terminal to pass (a known
    /// xterm bug, or an option the terminal is not run with), each with
    /// esctest2's stated reason. esctest2 counts these as "known bugs".
    pub excused: BTreeMap<String, String>,
}

impl Results {
    /// Every test that ran.
    pub fn all(&self) -> impl Iterator<Item = &str> {
        self.passed
            .iter()
            .chain(self.failed.keys())
            .chain(self.excused.keys())
            .map(String::as_str)
    }

    /// One line of counts.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "{} passed, {} failed, {} excused by esctest2 itself",
            self.passed.len(),
            self.failed.len(),
            self.excused.len()
        )
    }
}

const RUN: &str = "Run test: ";
const PASSED: &str = "Passed.";
const EXCUSED: &str = "Fails as expected: ";
const LEVEL: &str = "Skipped because terminal lacks requisite capability: ";
const FAILED: &str = "*** TEST ";

/// Reads esctest2's log file.
///
/// # Errors
///
/// When the log is not that of a run that finished: a test without a
/// verdict, no closing summary, or a summary that disagrees with the
/// verdicts. A run cut short must never be mistaken for one with fewer
/// failures.
pub fn parse_log(log: &str) -> Result<Results, String> {
    let mut results = Results::default();
    let mut lines = log.lines().peekable();
    let mut summary = None;
    while let Some(line) = lines.next() {
        if let Some(found) = parse_summary(line) {
            summary = Some(found);
            continue;
        }
        let Some(name) = line.strip_prefix(RUN) else {
            continue;
        };
        let name = name.trim().to_owned();
        // A test may log lines of its own before its verdict. They are
        // passed over, up to the next test or the closing summary: a test
        // that gets that far without a verdict did not finish.
        let mut first = None;
        let verdict = loop {
            let line = lines
                .next_if(|next| !next.starts_with(RUN) && parse_summary(next).is_none())
                .ok_or_else(|| match first {
                    Some(said) => format!("no verdict for {name}; the log says {said:?}"),
                    None => format!("the log ends after starting {name}"),
                })?;
            let is_verdict = line == PASSED
                || [EXCUSED, LEVEL, FAILED]
                    .iter()
                    .any(|start| line.starts_with(start));
            if is_verdict {
                break line;
            }
            first.get_or_insert(line);
        };
        let duplicate = if verdict == PASSED {
            !results.passed.insert(name.clone())
        } else if let Some(reason) = verdict
            .strip_prefix(EXCUSED)
            .or_else(|| verdict.strip_prefix(LEVEL))
        {
            results
                .excused
                .insert(name.clone(), reason.trim().to_owned())
                .is_some()
        } else if verdict.starts_with(FAILED) {
            // The account of the failure runs to the next test or the
            // closing summary.
            let mut why = String::new();
            while let Some(next) =
                lines.next_if(|next| !next.starts_with(RUN) && parse_summary(next).is_none())
            {
                why.push_str(next);
                why.push('\n');
            }
            results
                .failed
                .insert(name.clone(), why.trim().to_owned())
                .is_some()
        } else {
            // The loop above only stops at one of the four.
            return Err(format!("no verdict for {name}; the log says {verdict:?}"));
        };
        if duplicate {
            return Err(format!("{name} is in the log twice"));
        }
    }
    let Some(summary) = summary else {
        return Err("the log has no closing summary: the run did not finish".to_owned());
    };
    let counted = (
        results.passed.len(),
        results.excused.len(),
        results.failed.len(),
    );
    if summary != counted {
        return Err(format!(
            "the closing summary counts {summary:?} (passed, known bugs, failed) but the verdicts add up to {counted:?}"
        ));
    }
    Ok(results)
}

/// Reads the closing line: `*** 3 tests passed, 1 known bug, 2 TESTS FAILED
/// ***`, or the same ending `0 tests failed ***`. Returns the three counts.
fn parse_summary(line: &str) -> Option<(usize, usize, usize)> {
    let inner = line.strip_prefix("*** ")?.strip_suffix(" ***")?;
    let mut parts = inner.split(", ");
    let mut count = |nouns: [&str; 2], tail: &str| {
        let part = parts.next()?.to_ascii_lowercase();
        let (count, rest) = part.split_once(' ')?;
        let rest = nouns
            .iter()
            .find_map(|noun| rest.strip_prefix(noun))?
            .trim_start();
        (rest == tail).then(|| count.parse::<usize>().ok())?
    };
    let passed = count(["tests", "test"], "passed")?;
    let known = count(["known bugs", "known bug"], "")?;
    let failed = count(["tests", "test"], "failed")?;
    parts.next().is_none().then_some((passed, known, failed))
}

/// Reads `failing.txt`: one test name per line, `#` starting a comment.
///
/// # Errors
///
/// When a line is not a single test name, a name is listed twice, or the
/// names are out of order (sorted lists keep diffs small and merges clean).
pub fn parse_failing(text: &str) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    let mut last = String::new();
    for line in content_lines(text) {
        if line.split_whitespace().count() != 1 || !is_test_name(line) {
            return Err(format!("not a test name: {line:?}"));
        }
        if line <= last.as_str() {
            return Err(format!("{line} is out of order or listed twice"));
        }
        line.clone_into(&mut last);
        names.insert(line.to_owned());
    }
    Ok(names)
}

/// Reads `skipped.txt`: a test name, white space, and the reason it is not
/// run. A reason is required.
///
/// # Errors
///
/// When a line has no reason, is not a test name, or repeats one.
pub fn parse_skipped(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut skipped = BTreeMap::new();
    for line in content_lines(text) {
        let (name, reason) = line
            .split_once(char::is_whitespace)
            // Lines arrive trimmed, so what follows the name is not blank.
            .map(|(name, reason)| (name, reason.trim()))
            .ok_or_else(|| format!("a skip needs a reason: {line:?}"))?;
        if !is_test_name(name) {
            return Err(format!("not a test name: {name:?}"));
        }
        if skipped.insert(name.to_owned(), reason.to_owned()).is_some() {
            return Err(format!("{name} is skipped twice"));
        }
    }
    Ok(skipped)
}

fn content_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// `Class.test_name`, in the characters Python allows.
fn is_test_name(name: &str) -> bool {
    let word = |part: &str| {
        !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    name.split_once('.')
        .is_some_and(|(class, test)| word(class) && test.starts_with("test_") && word(test))
}

/// The `--include` pattern that runs everything except the skipped tests.
/// esctest2 searches each `Class.test_name` with it.
#[must_use]
pub fn include_pattern<'a>(skipped: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<String> = skipped
        .into_iter()
        .map(|name| name.replace('.', r"\."))
        .collect();
    if names.is_empty() {
        ".*".to_owned()
    } else {
        format!("^(?!(?:{})$)", names.join("|"))
    }
}

/// How a run stands against the lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comparison {
    /// Tests that failed and are not on the failing list.
    pub new_failures: Vec<String>,
    /// Tests on the failing list that passed: to be taken off it.
    pub now_passing: Vec<String>,
    /// Names on the failing list that esctest2 did not report as failed or
    /// passed: misspelt, removed upstream, excused by esctest2, or skipped
    /// as well as listed.
    pub stale: Vec<String>,
    /// Skipped tests that ran anyway: the skip did not take effect.
    pub skips_that_ran: Vec<String>,
}

impl Comparison {
    /// Whether the run agrees with the lists.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        *self == Self::default()
    }
}

/// Holds a run's results against the two lists.
#[must_use]
pub fn compare(
    results: &Results,
    failing: &BTreeSet<String>,
    skipped: &BTreeMap<String, String>,
) -> Comparison {
    let mut comparison = Comparison::default();
    for name in results.failed.keys() {
        if !failing.contains(name) {
            comparison.new_failures.push(name.clone());
        }
    }
    for name in failing {
        if results.passed.contains(name) {
            comparison.now_passing.push(name.clone());
        } else if !results.failed.contains_key(name) {
            comparison.stale.push(name.clone());
        }
    }
    let ran: BTreeSet<&str> = results.all().collect();
    for name in skipped.keys() {
        if ran.contains(name.as_str()) {
            comparison.skips_that_ran.push(name.clone());
        }
    }
    comparison
}

/// The failing list with the tests that now pass taken off: the only
/// change a run is ever allowed to make to it.
#[must_use]
pub fn shrink(failing_text: &str, now_passing: &[String]) -> String {
    let mut out = String::new();
    for line in failing_text.lines() {
        if !now_passing.iter().any(|name| name == line.trim()) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// A report of a run that disagrees with the lists, for a person to read.
#[must_use]
pub fn report(results: &Results, comparison: &Comparison) -> String {
    let mut out = String::new();
    let mut section = |title: &str, names: &[String]| {
        if !names.is_empty() {
            let _ = writeln!(out, "{title} ({}):", names.len());
            for name in names {
                let _ = writeln!(out, "  {name}");
            }
        }
    };
    section(
        "FAILED and not in esctest2/failing.txt",
        &comparison.new_failures,
    );
    section(
        "Pass now: take them off esctest2/failing.txt (BUGTUSSLE_BLESS=1 does it)",
        &comparison.now_passing,
    );
    section(
        "In esctest2/failing.txt but neither failed nor passed",
        &comparison.stale,
    );
    section(
        "In esctest2/skipped.txt but ran anyway",
        &comparison.skips_that_ran,
    );
    for name in &comparison.new_failures {
        if let Some(why) = results.failed.get(name) {
            // The last lines of a Python traceback say what went wrong.
            let lines: Vec<&str> = why.lines().collect();
            let tail = lines.len().saturating_sub(4);
            let _ = writeln!(out, "\n{name}:");
            for line in lines.get(tail..).unwrap_or_default() {
                let _ = writeln!(out, "  {line}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const LOG: &str = "\
Reading X window info for 0x0
Run test: ATests.test_A_one
Passed.

Run test: ATests.test_A_two
*** TEST ATests.test_A_two FAILED:
Traceback (most recent call last):
  File \"x.py\", line 3, in test_A_two
    AssertEQ(1, 2)
esctypes.TestFailure: Test failed: expected '2' but got '1'


Run test: BTests.test_B_one
Fails as expected: Not supported

EXPECTED FAILURE: Traceback (most recent call last):
Run test: BTests.test_B_two
Skipped because terminal lacks requisite capability: needs level 5

Run test: BTests.test_B_three
Passed.

*** 2 tests passed, 2 known bugs, 1 TEST FAILED ***
Failing tests:
ATests.test_A_two
";

    fn names(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    #[test]
    fn a_finished_log_gives_every_verdict() {
        let results = parse_log(LOG).unwrap();
        assert_eq!(
            results.passed,
            names(&["ATests.test_A_one", "BTests.test_B_three"])
        );
        assert_eq!(results.failed.len(), 1);
        let why = &results.failed["ATests.test_A_two"];
        assert!(why.starts_with("Traceback"), "{why}");
        assert!(why.ends_with("expected '2' but got '1'"), "{why}");
        assert_eq!(results.excused["BTests.test_B_one"], "Not supported");
        assert_eq!(results.excused["BTests.test_B_two"], "needs level 5");
        assert_eq!(results.all().count(), 5);
        assert_eq!(
            results.summary(),
            "2 passed, 1 failed, 2 excused by esctest2 itself"
        );
    }

    #[test]
    fn a_failure_in_the_last_test_does_not_swallow_the_summary() {
        let log = "\
Run test: ATests.test_A_one
*** TEST ATests.test_A_one FAILED:
Traceback (most recent call last):
esctypes.TestFailure: Test failed


*** 0 tests passed, 0 known bugs, 1 TEST FAILED ***
Failing tests:
ATests.test_A_one
";
        let results = parse_log(log).unwrap();
        assert_eq!(
            results.failed["ATests.test_A_one"],
            "Traceback (most recent call last):\nesctypes.TestFailure: Test failed"
        );
    }

    #[test]
    fn the_closing_summary_is_read_in_all_its_spellings() {
        for (line, counts) in [
            (
                "*** 315 tests passed, 44 known bugs, 281 TESTS FAILED ***",
                (315, 44, 281),
            ),
            (
                "*** 1 test passed, 1 known bug, 1 TEST FAILED ***",
                (1, 1, 1),
            ),
            (
                "*** 640 tests passed, 0 known bugs, 0 tests failed ***",
                (640, 0, 0),
            ),
            (
                "*** 2 tests passed, 1 known bug, 1 test failed ***",
                (2, 1, 1),
            ),
        ] {
            assert_eq!(parse_summary(line), Some(counts), "{line}");
        }
        for line in [
            "*** TEST ATests.test_A_two FAILED:",
            "*** 3 tests passed ***",
            "*** x tests passed, 1 known bug, 1 TEST FAILED ***",
            "*** 3 tests passed, 1 known bug, 1 TEST FAILED, 4 more ***",
            "*** 3 tests failed, 1 known bug, 1 TEST FAILED ***",
            "3 tests passed, 1 known bug, 1 TEST FAILED",
        ] {
            assert_eq!(parse_summary(line), None, "{line}");
        }
    }

    #[test]
    fn a_test_may_log_lines_of_its_own_before_its_verdict() {
        // ChangeSpecialColor_Multiple2 logs what it read.
        let chatty = LOG.replacen("Passed.", "Read: ;1;rgb:8080/0000/0000\nPassed.", 1);
        assert_eq!(parse_log(&chatty), parse_log(LOG));
        assert!(parse_log(LOG).is_ok());
        // Before a failure too.
        let chatty = LOG.replacen("*** TEST ATests", "Read: x\n*** TEST ATests", 1);
        assert_eq!(parse_log(&chatty), parse_log(LOG));
    }

    #[test]
    fn a_log_that_was_cut_short_is_refused() {
        // No summary: the run died, or was stopped, before the end.
        let cut = &LOG[..LOG.find("*** 2 tests").unwrap()];
        assert!(parse_log(cut).unwrap_err().contains("did not finish"));
        // A test started and nothing after it.
        let cut = &LOG[..LOG.find("Passed.").unwrap()];
        assert!(parse_log(cut).unwrap_err().contains("ends after starting"));
        // A test started and something else where its verdict belongs.
        let odd = LOG.replacen("Passed.", "Segmentation fault", 1);
        assert!(parse_log(&odd).unwrap_err().contains("no verdict"));
        assert!(parse_log("").is_err());
    }

    #[test]
    fn a_summary_that_disagrees_with_the_verdicts_is_refused() {
        let odd = LOG.replace("*** 2 tests passed", "*** 3 tests passed");
        assert!(parse_log(&odd).unwrap_err().contains("add up to"));
        let odd = LOG.replace("1 TEST FAILED", "0 tests failed");
        assert!(parse_log(&odd).is_err());
    }

    #[test]
    fn a_test_reported_twice_is_refused() {
        let twice = LOG.replacen(
            "Run test: BTests.test_B_three",
            "Run test: ATests.test_A_one",
            1,
        );
        assert!(parse_log(&twice).unwrap_err().contains("twice"));
    }

    #[test]
    fn the_failing_list_is_names_in_order() {
        let text = "# why\n\nATests.test_A_one\n  ATests.test_A_two  \nBTests.test_B_one\n";
        assert_eq!(
            parse_failing(text).unwrap(),
            names(&[
                "ATests.test_A_one",
                "ATests.test_A_two",
                "BTests.test_B_one"
            ])
        );
        assert_eq!(parse_failing("# nothing fails\n").unwrap(), names(&[]));
        for bad in [
            "BTests.test_B_one\nATests.test_A_one\n",
            "ATests.test_A_one\nATests.test_A_one\n",
            "ATests.test_A_one some words\n",
            "ATests\n",
            "ATests.A_one\n",
            "ATests.test_A-one\n",
            ".test_A_one\n",
        ] {
            assert!(parse_failing(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn every_skip_needs_a_reason() {
        let text = "# header\nATests.test_A_one  outside the spec's v1 tiers\nBTests.test_B_one\tneeds X11\n";
        let skipped = parse_skipped(text).unwrap();
        assert_eq!(skipped["ATests.test_A_one"], "outside the spec's v1 tiers");
        assert_eq!(skipped["BTests.test_B_one"], "needs X11");
        for bad in [
            "ATests.test_A_one\n",
            "ATests.test_A_one   \n",
            "not-a-name with a reason\n",
            "ATests.test_A_one first\nATests.test_A_one second\n",
        ] {
            assert!(parse_skipped(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_include_pattern_leaves_out_exactly_the_skipped_tests() {
        assert_eq!(include_pattern([]), ".*");
        assert_eq!(
            include_pattern(["ATests.test_A_one", "BTests.test_B"]),
            r"^(?!(?:ATests\.test_A_one|BTests\.test_B)$)"
        );
    }

    #[test]
    fn a_run_that_matches_the_lists_is_clean() {
        let results = parse_log(LOG).unwrap();
        let comparison = compare(&results, &names(&["ATests.test_A_two"]), &BTreeMap::new());
        assert!(comparison.is_clean(), "{comparison:?}");
        assert_eq!(report(&results, &comparison), "");
    }

    #[test]
    fn a_failure_that_is_not_listed_is_reported_with_its_reason() {
        let results = parse_log(LOG).unwrap();
        let comparison = compare(&results, &names(&[]), &BTreeMap::new());
        assert_eq!(comparison.new_failures, ["ATests.test_A_two"]);
        assert!(!comparison.is_clean());
        let report = report(&results, &comparison);
        assert!(
            report.contains("FAILED and not in esctest2/failing.txt (1):\n  ATests.test_A_two")
        );
        assert!(report.contains("expected '2' but got '1'"), "{report}");
    }

    #[test]
    fn a_listed_test_that_passes_must_come_off_the_list() {
        let results = parse_log(LOG).unwrap();
        let failing = names(&["ATests.test_A_one", "ATests.test_A_two"]);
        let comparison = compare(&results, &failing, &BTreeMap::new());
        assert_eq!(comparison.now_passing, ["ATests.test_A_one"]);
        assert!(comparison.new_failures.is_empty());
        assert!(!comparison.is_clean());
        assert!(report(&results, &comparison).contains("Pass now"));
    }

    #[test]
    fn a_listed_name_that_did_not_fail_or_pass_is_stale() {
        let results = parse_log(LOG).unwrap();
        // One name esctest2 never ran, one it excused.
        let failing = names(&["ATests.test_A_two", "BTests.test_B_one", "ZTests.test_gone"]);
        let comparison = compare(&results, &failing, &BTreeMap::new());
        assert_eq!(comparison.stale, ["BTests.test_B_one", "ZTests.test_gone"]);
    }

    #[test]
    fn a_skipped_test_that_ran_is_reported() {
        let results = parse_log(LOG).unwrap();
        let skipped = parse_skipped("ATests.test_A_one reason\nZTests.test_gone reason\n").unwrap();
        let comparison = compare(&results, &names(&["ATests.test_A_two"]), &skipped);
        assert_eq!(comparison.skips_that_ran, ["ATests.test_A_one"]);
    }

    #[test]
    fn shrinking_only_removes_tests_that_now_pass() {
        let text = "# header\nATests.test_A_one\n# a note\nATests.test_A_two\nBTests.test_B_one\n";
        let shrunk = shrink(text, &["ATests.test_A_two".to_owned()]);
        assert_eq!(
            shrunk,
            "# header\nATests.test_A_one\n# a note\nBTests.test_B_one\n"
        );
        assert_eq!(shrink(text, &[]), text);
        // A name that is not there changes nothing: shrinking cannot add.
        assert_eq!(shrink(text, &["CTests.test_C".to_owned()]), text);
    }

    #[test]
    fn the_pinned_commit_is_a_full_hash() {
        assert_eq!(COMMIT.len(), 40, "{COMMIT:?}");
        assert!(COMMIT.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
    }
}
