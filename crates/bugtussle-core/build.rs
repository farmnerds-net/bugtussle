//! Generates the character-width tables from the Unicode data files in
//! `unicode/`. The rules are documented in `src/width.rs`; `tests/width.rs`
//! re-derives every code point's class a second way and compares.

use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

// Class numbers shared with `src/width.rs`.
const ZERO: u8 = 0;
const NARROW: u8 = 1;
const WIDE: u8 = 2;
const AMBIGUOUS: u8 = 3;

const SCALARS: usize = 0x11_0000;

fn main() -> Result<()> {
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("unicode");
    let read = |name: &str| -> Result<String> {
        let path = dir.join(name);
        println!("cargo::rerun-if-changed={}", path.display());
        fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()).into())
    };
    println!("cargo::rerun-if-changed=build.rs");

    let east_asian = read("EastAsianWidth.txt")?;
    let unicode_data = read("UnicodeData.txt")?;
    let emoji_data = read("emoji-data.txt")?;
    let variation = read("emoji-variation-sequences.txt")?;
    let prop_list = read("PropList.txt")?;
    let hangul = read("HangulSyllableType.txt")?;

    let version = east_asian
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("# EastAsianWidth-"))
        .and_then(|rest| rest.strip_suffix(".txt"))
        .ok_or("EastAsianWidth.txt: no version in the first line")?
        .to_owned();

    let mut class = vec![NARROW; SCALARS];

    // East Asian Width: W and F are wide, A is ambiguous.
    for (start, end, value) in property_lines(&east_asian)? {
        let width = match value {
            "W" | "F" => WIDE,
            "A" => AMBIGUOUS,
            _ => continue,
        };
        class[start..=end].fill(width);
    }

    // Characters that default to emoji presentation are wide. Regional
    // indicators are left narrow: alone they are one cell, and the screen
    // model makes a pair of them (a flag) two cells.
    for (start, end, value) in property_lines(&emoji_data)? {
        if value == "Emoji_Presentation" {
            for (cp, slot) in class.iter_mut().enumerate().take(end + 1).skip(start) {
                if !(0x1F1E6..=0x1F1FF).contains(&cp) {
                    *slot = WIDE;
                }
            }
        }
    }

    // Prepended concatenation marks are format characters with a visible
    // glyph, so the zero-width rule for `Cf` below must skip them.
    let mut prepended = vec![false; SCALARS];
    for (start, end, value) in property_lines(&prop_list)? {
        if value == "Prepended_Concatenation_Mark" {
            prepended[start..=end].fill(true);
        }
    }

    // Zero-width classes win over everything above.
    for (start, end, category) in general_categories(&unicode_data)? {
        match category {
            "Mn" | "Me" | "Cc" => class[start..=end].fill(ZERO),
            "Cf" => {
                for (cp, slot) in class.iter_mut().enumerate().take(end + 1).skip(start) {
                    // The soft hyphen has always been drawn as a hyphen.
                    if cp != 0x00AD && !prepended[cp] {
                        *slot = ZERO;
                    }
                }
            }
            _ => {}
        }
    }
    // Hangul medial vowels (V) and final consonants (T) combine with the
    // leading consonant before them.
    for (start, end, value) in property_lines(&hangul)? {
        if value == "V" || value == "T" {
            class[start..=end].fill(ZERO);
        }
    }

    // Characters with a registered VS15/VS16 variation sequence.
    let mut variation_base = vec![false; SCALARS];
    for line in variation.lines() {
        let data = line.split('#').next().unwrap_or_default().trim();
        if data.is_empty() {
            continue;
        }
        let base = data
            .split_whitespace()
            .next()
            .ok_or("emoji-variation-sequences.txt: empty sequence")?;
        variation_base[parse_hex(base)?] = true;
    }

    let mut out = String::new();
    writeln!(
        out,
        "/// The Unicode version the tables were generated from."
    )?;
    writeln!(out, "pub const UNICODE_VERSION: &str = {version:?};")?;

    let ranges = runs(&class, NARROW);
    writeln!(
        out,
        "static WIDTH_RANGES: [(u32, u32, u8); {}] = [",
        ranges.len()
    )?;
    for (start, end, value) in ranges {
        writeln!(out, "    ({start:#07X}, {end:#07X}, {value}),")?;
    }
    writeln!(out, "];")?;

    let flags: Vec<u8> = variation_base.iter().map(|&set| u8::from(set)).collect();
    let ranges = runs(&flags, 0);
    writeln!(
        out,
        "static VARIATION_BASE_RANGES: [(u32, u32); {}] = [",
        ranges.len()
    )?;
    for (start, end, _) in ranges {
        writeln!(out, "    ({start:#07X}, {end:#07X}),")?;
    }
    writeln!(out, "];")?;

    let dest = Path::new(&env::var("OUT_DIR")?).join("width_tables.rs");
    fs::write(&dest, out).map_err(|err| format!("{}: {err}", dest.display()))?;
    Ok(())
}

/// Maximal runs of equal values, skipping runs equal to `skip`.
fn runs(values: &[u8], skip: u8) -> Vec<(usize, usize, u8)> {
    let mut out = Vec::new();
    let mut start = 0;
    while start < values.len() {
        let value = values[start];
        let mut end = start;
        while end + 1 < values.len() && values[end + 1] == value {
            end += 1;
        }
        if value != skip {
            out.push((start, end, value));
        }
        start = end + 1;
    }
    out
}

fn parse_hex(text: &str) -> Result<usize> {
    let value = usize::from_str_radix(text.trim(), 16)
        .map_err(|err| format!("bad code point {text:?}: {err}"))?;
    if value >= SCALARS {
        return Err(format!("code point {text:?} is out of range").into());
    }
    Ok(value)
}

fn parse_range(text: &str) -> Result<(usize, usize)> {
    match text.split_once("..") {
        Some((start, end)) => Ok((parse_hex(start)?, parse_hex(end)?)),
        None => {
            let value = parse_hex(text)?;
            Ok((value, value))
        }
    }
}

/// Lines of the form `XXXX..YYYY ; Value # comment`.
fn property_lines(text: &str) -> Result<Vec<(usize, usize, &str)>> {
    let mut out = Vec::new();
    for line in text.lines() {
        let data = line.split('#').next().unwrap_or_default().trim();
        if data.is_empty() {
            continue;
        }
        let (range, value) = data
            .split_once(';')
            .ok_or_else(|| format!("unexpected line: {line:?}"))?;
        let (start, end) = parse_range(range)?;
        out.push((start, end, value.trim()));
    }
    Ok(out)
}

/// `(first, last, general category)` for every entry of `UnicodeData.txt`,
/// with `<..., First>` / `<..., Last>` pairs joined into one range.
fn general_categories(text: &str) -> Result<Vec<(usize, usize, &str)>> {
    let mut out = Vec::new();
    let mut range_start = None;
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let mut fields = line.split(';');
        let (Some(code), Some(name), Some(category)) =
            (fields.next(), fields.next(), fields.next())
        else {
            return Err(format!("UnicodeData.txt: unexpected line {line:?}").into());
        };
        let code = parse_hex(code)?;
        if name.ends_with(", First>") {
            range_start = Some(code);
        } else if name.ends_with(", Last>") {
            let start = range_start
                .take()
                .ok_or_else(|| format!("UnicodeData.txt: Last without First at {code:X}"))?;
            out.push((start, code, category));
        } else {
            out.push((code, code, category));
        }
    }
    Ok(out)
}
