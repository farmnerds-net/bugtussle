//! Tests for the character-width table.
//!
//! `every_code_point_matches_the_unicode_data_files` is the spec's "Unicode
//! width table" layer of the judge: it re-reads the Unicode data files,
//! derives each code point's class a second way (per-code-point lookups in
//! priority order, where `build.rs` paints ranges in layers) and compares
//! all 1,112,064 scalar values.
//!
//! `disagreements_with_unicode_width_are_the_listed_ones` keeps the list of
//! known disagreements with a common `wcwidth` implementation under review:
//! the list is a checked-in file, so any change to it shows up in a PR.

// Helper functions in an integration test are test code, but clippy's
// allow-unwrap-in-tests setting only covers `#[test]` functions themselves.
#![allow(clippy::unwrap_used)]

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use bugtussle_core::width::{
    UNICODE_VERSION, WidthClass, char_width, is_variation_base, width_class,
};
use unicode_width::UnicodeWidthChar;

fn data_file(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("unicode")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

fn hex(text: &str) -> u32 {
    u32::from_str_radix(text.trim(), 16).unwrap()
}

/// `(start, end, value)` triples from a `XXXX..YYYY ; Value # comment` file.
fn ranges(text: &str) -> Vec<(u32, u32, String)> {
    text.lines()
        .filter_map(|line| {
            let data = line.split('#').next().unwrap().trim();
            let (range, value) = data.split_once(';')?;
            let (start, end) = match range.split_once("..") {
                Some((start, end)) => (hex(start), hex(end)),
                None => (hex(range), hex(range)),
            };
            Some((start, end, value.trim().to_owned()))
        })
        .collect()
}

struct Reference {
    category: HashMap<u32, String>,
    category_ranges: Vec<(u32, u32, String)>,
    east_asian: Vec<(u32, u32, String)>,
    emoji_presentation: HashSet<u32>,
    prepended: HashSet<u32>,
    hangul_v_or_t: HashSet<u32>,
}

impl Reference {
    fn load() -> Self {
        let mut category = HashMap::new();
        let mut category_ranges = Vec::new();
        let mut first = None;
        for line in data_file("UnicodeData.txt").lines() {
            let fields: Vec<&str> = line.split(';').collect();
            let code = hex(fields[0]);
            if fields[1].ends_with(", First>") {
                first = Some(code);
            } else if fields[1].ends_with(", Last>") {
                category_ranges.push((first.take().unwrap(), code, fields[2].to_owned()));
            } else {
                category.insert(code, fields[2].to_owned());
            }
        }

        let mut emoji_presentation = HashSet::new();
        for (start, end, value) in ranges(&data_file("emoji-data.txt")) {
            if value == "Emoji_Presentation" {
                emoji_presentation.extend(start..=end);
            }
        }

        let mut prepended = HashSet::new();
        for (start, end, value) in ranges(&data_file("PropList.txt")) {
            if value == "Prepended_Concatenation_Mark" {
                prepended.extend(start..=end);
            }
        }

        let mut hangul_v_or_t = HashSet::new();
        for (start, end, value) in ranges(&data_file("HangulSyllableType.txt")) {
            if value == "V" || value == "T" {
                hangul_v_or_t.extend(start..=end);
            }
        }

        Self {
            prepended,
            hangul_v_or_t,
            category,
            category_ranges,
            east_asian: ranges(&data_file("EastAsianWidth.txt")),
            emoji_presentation,
        }
    }

    fn category(&self, cp: u32) -> &str {
        if let Some(category) = self.category.get(&cp) {
            return category;
        }
        self.category_ranges
            .iter()
            .find(|(start, end, _)| (*start..=*end).contains(&cp))
            .map_or("Cn", |(_, _, category)| category)
    }

    fn east_asian(&self, cp: u32) -> &str {
        let index = self.east_asian.partition_point(|(_, end, _)| *end < cp);
        match self.east_asian.get(index) {
            Some((start, _, value)) if *start <= cp => value,
            _ => "N",
        }
    }

    /// The documented rules, applied highest priority first.
    fn class(&self, cp: u32) -> WidthClass {
        if self.hangul_v_or_t.contains(&cp) {
            return WidthClass::Zero;
        }
        match self.category(cp) {
            "Mn" | "Me" | "Cc" => return WidthClass::Zero,
            "Cf" if cp != 0xAD && !self.prepended.contains(&cp) => return WidthClass::Zero,
            _ => {}
        }
        let regional_indicator = (0x1F1E6..=0x1F1FF).contains(&cp);
        if self.emoji_presentation.contains(&cp) && !regional_indicator {
            return WidthClass::Wide;
        }
        match self.east_asian(cp) {
            "W" | "F" => WidthClass::Wide,
            "A" => WidthClass::Ambiguous,
            _ => WidthClass::Narrow,
        }
    }
}

#[test]
fn every_code_point_matches_the_unicode_data_files() {
    let reference = Reference::load();
    let mut mismatches = Vec::new();
    let mut checked = 0u32;
    for cp in 0..=0x10_FFFF {
        let Some(c) = char::from_u32(cp) else {
            continue; // surrogates are not characters
        };
        checked += 1;
        let (ours, expected) = (width_class(c), reference.class(cp));
        if ours != expected {
            mismatches.push(format!(
                "U+{cp:04X}: table {ours:?}, data files {expected:?}"
            ));
        }
    }
    assert_eq!(checked, 1_112_064);
    assert!(
        mismatches.is_empty(),
        "{} mismatches, first few: {:#?}",
        mismatches.len(),
        &mismatches[..mismatches.len().min(10)]
    );
}

#[test]
fn unicode_version_matches_the_data_files() {
    let header = data_file("EastAsianWidth.txt");
    let first_line = header.lines().next().unwrap();
    assert_eq!(
        first_line,
        format!("# EastAsianWidth-{UNICODE_VERSION}.txt")
    );
    // All six files must come from the same release. UnicodeData.txt has no
    // header, so it is covered by being replaced together with the others.
}

#[test]
fn well_known_characters() {
    use WidthClass::{Ambiguous, Narrow, Wide, Zero};
    let cases = [
        ('a', Narrow),
        (' ', Narrow),
        ('~', Narrow),
        ('é', Ambiguous), // Latin-1 letters are ambiguous in East Asian Width
        ('א', Narrow),
        ('\u{0600}', Narrow),    // prepended concatenation mark: visible
        ('\u{00AD}', Ambiguous), // soft hyphen: visible, unlike other Cf
        ('─', Ambiguous),        // box drawing
        ('°', Ambiguous),
        ('α', Ambiguous),
        ('日', Wide),
        ('한', Wide),
        ('ａ', Wide), // fullwidth Latin
        ('🙂', Wide),
        ('⌚', Wide),  // Emoji_Presentation in the BMP
        ('🇺', Narrow), // a regional indicator alone; a pair is a flag
        ('✓', Narrow),
        ('☺', Narrow),        // text presentation by default
        ('\u{0301}', Zero),   // combining acute
        ('\u{200B}', Zero),   // zero width space
        ('\u{200D}', Zero),   // zero width joiner
        ('\u{FE0F}', Zero),   // VS16
        ('\u{FE0E}', Zero),   // VS15
        ('\u{1F3FB}', Wide),  // skin tone modifier, standalone
        ('\u{1160}', Zero),   // Hangul medial filler
        ('\u{11A8}', Zero),   // Hangul final consonant
        ('\u{D7C7}', Narrow), // unassigned, between the jamo ranges
        ('\u{1100}', Wide),   // Hangul leading consonant
        ('\u{3099}', Zero),   // combining dakuten: Mn wins over W
        ('\0', Zero),
        ('\u{7F}', Zero),
        ('\u{85}', Zero),
        ('\u{2028}', Narrow),    // line separator: xterm gives it a cell
        ('\u{E000}', Ambiguous), // private use
        ('\u{10FFFF}', Narrow),  // unassigned
    ];
    for (c, expected) in cases {
        assert_eq!(width_class(c), expected, "U+{:04X}", u32::from(c));
    }
}

#[test]
fn ambiguous_width_follows_the_setting() {
    assert_eq!(char_width('─', false), 1);
    assert_eq!(char_width('─', true), 2);
    assert_eq!(char_width('a', true), 1);
    assert_eq!(char_width('日', false), 2);
    assert_eq!(char_width('\u{0301}', true), 0);
}

#[test]
fn printable_ascii_is_narrow() {
    for byte in 0x20u8..0x7F {
        assert_eq!(width_class(char::from(byte)), WidthClass::Narrow);
    }
}

#[test]
fn variation_bases_match_the_data_file() {
    let mut expected = HashSet::new();
    for line in data_file("emoji-variation-sequences.txt").lines() {
        let data = line.split('#').next().unwrap().trim();
        if let Some(base) = data.split_whitespace().next() {
            expected.insert(hex(base));
        }
    }
    assert!(expected.contains(&0x23)); // '#', as in the keycap sequence
    assert!(expected.contains(&0x2764)); // heavy black heart
    for cp in 0..=0x10_FFFF {
        if let Some(c) = char::from_u32(cp) {
            assert_eq!(is_variation_base(c), expected.contains(&cp), "U+{cp:04X}");
        }
    }
}

/// Our width against the `unicode-width` crate's, as merged ranges.
fn unicode_width_disagreements() -> String {
    let mut out = String::new();
    let mut run: Option<(u32, u32, u8, u8)> = None;
    let flush = |run: &mut Option<(u32, u32, u8, u8)>, out: &mut String| {
        if let Some((start, end, ours, theirs)) = run.take() {
            if start == end {
                writeln!(out, "{start:04X}        ours={ours} theirs={theirs}").unwrap();
            } else {
                writeln!(out, "{start:04X}..{end:04X}  ours={ours} theirs={theirs}").unwrap();
            }
        }
    };
    for cp in 0..=0x10_FFFF {
        let Some(c) = char::from_u32(cp) else {
            flush(&mut run, &mut out);
            continue;
        };
        let ours = char_width(c, false);
        // `unicode-width` reports controls as `None`; both sides call that 0.
        let theirs = u8::try_from(c.width().unwrap_or(0)).unwrap();
        if ours == theirs {
            flush(&mut run, &mut out);
            continue;
        }
        match &mut run {
            Some((_, end, o, t)) if *end + 1 == cp && *o == ours && *t == theirs => *end = cp,
            _ => {
                flush(&mut run, &mut out);
                run = Some((cp, cp, ours, theirs));
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

#[test]
fn disagreements_with_unicode_width_are_the_listed_ones() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/width-vs-unicode-width.txt");
    let actual = unicode_width_disagreements();
    if std::env::var_os("BUGTUSSLE_BLESS").is_some() {
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let listed = std::fs::read_to_string(&path).unwrap_or_default();
    // Compare line by line so a checkout with CRLF line endings still passes.
    let listed: Vec<&str> = listed.lines().collect();
    let actual: Vec<&str> = actual.lines().collect();
    assert!(
        listed == actual,
        "the disagreements with unicode-width changed ({} listed, {} now). \
         Review them, then run the test with BUGTUSSLE_BLESS=1 to update {}",
        listed.len(),
        actual.len(),
        path.display()
    );
}
