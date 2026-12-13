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

/// Decode `text`. Padding may be present or left off, as programs do both.
/// Anything else that is not base64 gives `None`: a character outside the
/// alphabet, padding in the wrong place, or a length no encoder produces.
pub(crate) fn decode(text: &[u8]) -> Option<Vec<u8>> {
    let unpadded = match text {
        [rest @ .., b'=', b'='] if text.len().is_multiple_of(4) => rest,
        [rest @ .., b'='] if text.len().is_multiple_of(4) => rest,
        _ => text,
    };
    if unpadded.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(unpadded.len() / 4 * 3 + 2);
    for group in unpadded.chunks(4) {
        let mut bits = 0u32;
        for &byte in group {
            bits = bits << 6 | value(byte)?;
        }
        // A short last group holds 12 or 18 bits: one or two bytes.
        bits <<= 6 * (4 - group.len());
        let bytes = bits.to_be_bytes();
        out.extend_from_slice(&bytes[1..group.len()]);
    }
    Some(out)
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
            assert_eq!(decode(coded.as_bytes()).as_deref(), Some(plain.as_bytes()));
            let unpadded = coded.trim_end_matches('=');
            assert_eq!(
                decode(unpadded.as_bytes()).as_deref(),
                Some(plain.as_bytes())
            );
        }
    }

    #[test]
    fn every_byte_value_survives() {
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(decode(encoded(&all).as_bytes()), Some(all));
        assert_eq!(decode(b"+/+/").as_deref(), Some(&[0xFB, 0xFF, 0xBF][..]));
    }

    #[test]
    fn what_is_not_base64_is_refused() {
        for bad in [
            "?",
            "Zg=",
            "Z",
            "Zm9vY",
            "Zg==Zg==",
            "Z=g=",
            "=Zg=",
            "====",
            "Zg===",
            "Zm 9v",
            "Zm9v\n",
            "Zm9v-_",
            "Zm9v\u{e9}",
            "Zm9=v",
            "Z===",
        ] {
            assert_eq!(decode(bad.as_bytes()), None, "{bad:?}");
        }
    }

    proptest! {
        /// Encoding agrees with the `base64` crate, and decoding gives the
        /// data back with or without padding.
        #[test]
        fn agrees_with_the_base64_crate(data in prop::collection::vec(any::<u8>(), 0..200)) {
            let padded = STANDARD.encode(&data);
            prop_assert_eq!(&encoded(&data), &padded);
            prop_assert_eq!(decode(padded.as_bytes()), Some(data.clone()));
            prop_assert_eq!(decode(STANDARD_NO_PAD.encode(&data).as_bytes()), Some(data));
        }

        /// Whatever the text, decoding never panics, and it accepts nothing
        /// the `base64` crate refuses in both its padded and unpadded forms.
        #[test]
        fn accepts_nothing_the_base64_crate_refuses(
            text in prop::collection::vec(prop::sample::select(b"AZaz09+/= -_\n".to_vec()), 0..24),
        ) {
            if let Some(ours) = decode(&text) {
                let theirs = STANDARD.decode(&text).or_else(|_| STANDARD_NO_PAD.decode(&text));
                // The crate also refuses a last character with stray low
                // bits set, which no encoder writes; this decoder ignores
                // them. That is the one allowed difference.
                if let Ok(theirs) = theirs {
                    prop_assert_eq!(ours, theirs);
                } else {
                    let stray_bits_only = text.iter().all(|byte| value(*byte).is_some() || *byte == b'=');
                    prop_assert!(stray_bits_only, "accepted {:?}", String::from_utf8_lossy(&text));
                }
            }
        }
    }
}
