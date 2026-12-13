//! Base64, as OSC 52 carries clipboard data: the standard alphabet of
//! RFC 4648, with `=` padding.
//!
//! Written here rather than taken from a crate because the core's dependency
//! list is kept to the minimum (it is checked in CI), and this is forty
//! lines. The tests compare it with the `base64` crate.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn value(byte: u8) -> Option<u32> {
    match byte {
        b'A'..=b'Z' => Some(u32::from(byte - b'A')),
        b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decode `text` the way xterm does (`AppendToSelectionBuffer` in
/// `button.c`): every character of the alphabet counts, in order, and
/// every other character is skipped, padding and stray bytes alike. Bits
/// left over at the end that do not make a whole byte are dropped. So
/// padded, unpadded and line-wrapped base64 all decode, and so does base64
/// with junk around it, which some programs send.
pub(crate) fn decode(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    let mut bits = 0u32;
    let mut held = 0u32;
    for six in text.iter().copied().filter_map(value) {
        bits = bits << 6 | six;
        held += 6;
        if held >= 8 {
            held -= 8;
            // Only the low eight bits are kept, so the bits already
            // written out need no clearing.
            out.push((bits >> held) as u8);
        }
    }
    out
}

/// Whether `text` has anything in it to decode.
pub(crate) fn has_digits(text: &[u8]) -> bool {
    text.iter().copied().any(|byte| value(byte).is_some())
}

/// Append the padded base64 of `data` to `out`.
pub(crate) fn encode(data: &[u8], out: &mut String) {
    for group in data.chunks(3) {
        let mut bytes = [0u8; 4];
        bytes[1..=group.len()].copy_from_slice(group);
        let bits = u32::from_be_bytes(bytes);
        for index in 0..4 {
            if index <= group.len() {
                let six = bits >> (18 - 6 * index) & 0x3F;
                out.push(char::from(ALPHABET[six as usize]));
            } else {
                out.push('=');
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
    use proptest::prelude::*;

    fn encoded(data: &[u8]) -> String {
        let mut out = String::new();
        encode(data, &mut out);
        out
    }

    #[test]
    fn the_rfc_4648_test_vectors() {
        for (plain, coded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(encoded(plain.as_bytes()), coded);
            assert_eq!(decode(coded.as_bytes()), plain.as_bytes());
            let unpadded = coded.trim_end_matches('=');
            assert_eq!(decode(unpadded.as_bytes()), plain.as_bytes());
        }
    }

    #[test]
    fn every_byte_value_survives() {
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(decode(encoded(&all).as_bytes()), all);
        assert_eq!(decode(b"+/+/"), [0xFB, 0xFF, 0xBF]);
    }

    #[test]
    fn characters_outside_the_alphabet_are_skipped() {
        // As in xterm. The apostrophe is what esctest2 sends after its
        // data under Python 3; the line break is what `base64` prints.
        for (text, plain) in [
            ("Zm9v'", "foo"),
            ("Zm 9v", "foo"),
            ("Zm9v\n", "foo"),
            ("Zm9\r\nvYmFy", "foobar"),
            ("Zm9v\u{e9}", "foo"),
            ("Zm9v-_", "foo"),
            ("=Zg=", "f"),
            ("Z=g=", "f"),
            ("Zm9=v", "foo"),
            ("Zg===", "f"),
        ] {
            assert_eq!(decode(text.as_bytes()), plain.as_bytes(), "{text:?}");
        }
    }

    #[test]
    fn bits_that_do_not_make_a_byte_are_dropped() {
        // One character is six bits: no byte. Five characters are thirty:
        // three bytes and six bits over.
        assert_eq!(decode(b"Z"), []);
        assert_eq!(decode(b"Zm9vY"), b"foo");
        assert_eq!(decode(b"?"), []);
        assert_eq!(decode(b"===="), []);
        // Two encodings run together are one stream of bits, not two
        // strings: the padding between them is skipped like any other
        // stray character.
        assert_eq!(decode(b"Zg==Zg=="), [0x66, 0x06, 0x60]);
    }

    #[test]
    fn having_digits_means_having_a_character_of_the_alphabet() {
        for text in ["Z", "a", "0", "+", "/", "??a??", " Zg=="] {
            assert!(has_digits(text.as_bytes()), "{text:?}");
        }
        for text in ["", "?", "====", " \n", "-_", "\u{e9}"] {
            assert!(!has_digits(text.as_bytes()), "{text:?}");
        }
    }

    proptest! {
        /// Encoding agrees with the `base64` crate, and decoding gives the
        /// data back with or without padding.
        #[test]
        fn agrees_with_the_base64_crate(data in prop::collection::vec(any::<u8>(), 0..200)) {
            let padded = STANDARD.encode(&data);
            prop_assert_eq!(&encoded(&data), &padded);
            prop_assert_eq!(decode(padded.as_bytes()), data.clone());
            prop_assert_eq!(decode(STANDARD_NO_PAD.encode(&data).as_bytes()), data);
        }

        /// Whatever the text, decoding never panics, and it gives the whole
        /// bytes of the six-bit values of the alphabet's characters, in
        /// order: worked out here the slow way, as a string of bits.
        #[test]
        fn decodes_the_alphabets_characters_and_nothing_else(
            text in prop::collection::vec(prop::sample::select(b"AZaz09+/= -_\n'".to_vec()), 0..40),
        ) {
            let mut stream = String::new();
            for &byte in &text {
                if let Some(position) = ALPHABET.iter().position(|&letter| letter == byte) {
                    stream.push_str(&format!("{position:06b}"));
                }
            }
            let (whole, _) = stream.as_bytes().as_chunks::<8>();
            let expected: Vec<u8> = whole
                .iter()
                .map(|byte| {
                    let digits = std::str::from_utf8(byte).unwrap_or("0");
                    u8::from_str_radix(digits, 2).unwrap_or(0)
                })
                .collect();
            prop_assert_eq!(decode(&text), expected);
        }

        /// Stray characters between the real ones change nothing.
        #[test]
        fn junk_between_the_characters_changes_nothing(
            data in prop::collection::vec(any::<u8>(), 0..60),
            junk in prop::collection::vec((0usize..90, prop::sample::select(b"= '\n?-".to_vec())), 0..12),
        ) {
            let mut text = STANDARD.encode(&data).into_bytes();
            for (at, byte) in junk {
                let at = at.min(text.len());
                text.insert(at, byte);
            }
            prop_assert_eq!(decode(&text), data);
        }
    }
}
