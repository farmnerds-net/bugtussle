//! Fuzz the escape-sequence parser.
//!
//! Any byte string must parse without panicking or hanging, every event must
//! respect the documented limits, and splitting the input in two must not
//! change the events.

#![no_main]

use bugtussle_core::parser::{MAX_INTERMEDIATES, MAX_OSC_LEN, MAX_PARAMS, Params, Parser, Perform};
use libfuzzer_sys::fuzz_target;

/// Checks each event against the parser's limits and folds the stream of
/// events into a hash, so two runs can be compared cheaply.
#[derive(Default)]
struct Checker {
    hash: u64,
    in_string: bool,
}

impl Checker {
    fn mix(&mut self, value: u64) {
        // FNV-1a over the bytes of each value.
        for byte in value.to_le_bytes() {
            self.hash ^= u64::from(byte);
            self.hash = self.hash.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }

    fn mix_bytes(&mut self, tag: u8, bytes: &[u8]) {
        self.mix(u64::from(tag));
        self.mix(bytes.len() as u64);
        for &byte in bytes {
            self.mix(u64::from(byte));
        }
    }

    fn mix_params(&mut self, params: &Params) {
        assert!(params.flat().len() <= MAX_PARAMS);
        for group in params {
            assert!(!group.is_empty());
            self.mix(group.len() as u64);
            for &value in group {
                self.mix(u64::from(value));
            }
        }
    }
}

impl Perform for Checker {
    fn print(&mut self, c: char) {
        assert!(!c.is_control(), "printed a control character: {c:?}");
        self.mix(u64::from(u32::from(c)) << 8 | 1);
    }

    fn execute(&mut self, byte: u8) {
        assert!(byte < 0x20, "executed a non-control byte: {byte:#04x}");
        self.mix(u64::from(byte) << 8 | 2);
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
        assert!(intermediates.len() <= MAX_INTERMEDIATES);
        assert!((0x30..=0x7E).contains(&byte));
        self.mix_bytes(3, intermediates);
        self.mix(u64::from(ignore) << 8 | u64::from(byte));
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        assert!(intermediates.len() <= MAX_INTERMEDIATES);
        assert!((0x40..=0x7E).contains(&action));
        self.mix_params(params);
        self.mix_bytes(4, intermediates);
        self.mix(u64::from(ignore) << 8 | u64::from(action));
    }

    fn osc_dispatch(&mut self, data: &[u8], bell_terminated: bool) {
        assert!(data.len() <= MAX_OSC_LEN);
        self.mix_bytes(5, data);
        self.mix(u64::from(bell_terminated));
    }

    fn hook(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        assert!(!self.in_string, "a device control string inside another");
        assert!(intermediates.len() <= MAX_INTERMEDIATES);
        self.in_string = true;
        self.mix_params(params);
        self.mix_bytes(6, intermediates);
        self.mix(u64::from(ignore) << 8 | u64::from(action));
    }

    fn put(&mut self, byte: u8) {
        assert!(
            self.in_string,
            "string data outside a device control string"
        );
        self.mix(u64::from(byte) << 8 | 7);
    }

    fn unhook(&mut self) {
        assert!(self.in_string, "a device control string ended twice");
        self.in_string = false;
        self.mix(8);
    }
}

fuzz_target!(|data: &[u8]| {
    let mut whole = Checker::default();
    Parser::new().advance(&mut whole, data);

    // The first byte picks where to split the same input in two.
    let Some((&first, _)) = data.split_first() else {
        return;
    };
    let split = usize::from(first) % (data.len() + 1);
    let mut pieces = Checker::default();
    let mut parser = Parser::new();
    parser.advance(&mut pieces, &data[..split]);
    parser.advance(&mut pieces, &data[split..]);
    assert_eq!(
        whole.hash, pieces.hash,
        "splitting the input at {split} changed the events"
    );

    // CAN always brings the parser back to where plain text prints.
    parser.advance(&mut pieces, b"a\x18");
    assert!(parser.is_ground());
});
