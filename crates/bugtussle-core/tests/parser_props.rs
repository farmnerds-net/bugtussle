//! Property tests for the parser: statements that must hold for every input,
//! checked against thousands of generated ones.

mod common;

use bugtussle_core::parser::{MAX_INTERMEDIATES, MAX_OSC_LEN, MAX_PARAMS, Parser};
use common::{Event, Recorder, parse, printed};
use proptest::prelude::*;

/// Bytes biased toward the ones that drive the state machine, so that random
/// input reaches deep states far more often than uniform bytes would.
fn terminal_bytes() -> impl Strategy<Value = Vec<u8>> {
    let byte = prop_oneof![
        4 => any::<u8>(),
        3 => prop::sample::select(b"\x1B\x1B\x1B[]P\\X^_\x07\x18\x1A".to_vec()),
        3 => prop::sample::select(b"0123456789;:?<=> !$#".to_vec()),
        2 => prop::sample::select(b"mHhlqpcABCDJKr@".to_vec()),
        1 => 0xC0u8..=0xFF,
        1 => 0x80u8..=0xBF,
    ];
    prop::collection::vec(byte, 0..512)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// No input panics, and every event respects the documented limits.
    #[test]
    fn any_input_is_safe_and_bounded(bytes in terminal_bytes()) {
        for event in parse(&bytes) {
            match event {
                Event::Csi { params, intermediates, .. }
                | Event::Hook { params, intermediates, .. } => {
                    prop_assert!(params.iter().map(Vec::len).sum::<usize>() <= MAX_PARAMS);
                    prop_assert!(params.iter().all(|group| !group.is_empty()));
                    prop_assert!(intermediates.len() <= MAX_INTERMEDIATES);
                }
                Event::Esc { intermediates, byte, .. } => {
                    prop_assert!(intermediates.len() <= MAX_INTERMEDIATES);
                    prop_assert!((0x30..=0x7E).contains(&byte));
                }
                Event::Osc { data, .. } => prop_assert!(data.len() <= MAX_OSC_LEN),
                Event::Execute(byte) => prop_assert!(byte < 0x20),
                Event::Print(c) => {
                    prop_assert!(!c.is_control(), "printed control {c:?}");
                }
                Event::Put(_) | Event::Unhook => {}
            }
        }
    }

    /// Feeding the same bytes in different-sized pieces gives the same events.
    #[test]
    fn chunking_never_changes_the_result(
        bytes in terminal_bytes(),
        cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..8),
    ) {
        let whole = parse(&bytes);

        let mut points: Vec<usize> = cuts.iter().map(|cut| cut.index(bytes.len() + 1)).collect();
        points.sort_unstable();
        let mut parser = Parser::new();
        let mut recorder = Recorder::default();
        let mut start = 0;
        for point in points {
            parser.advance(&mut recorder, &bytes[start..point]);
            start = point;
        }
        parser.advance(&mut recorder, &bytes[start..]);

        prop_assert_eq!(recorder.events, whole);
    }

    /// With no control bytes in the input, the parser is exactly a lossy
    /// UTF-8 decoder, minus C1 code points.
    #[test]
    fn plain_text_matches_lossy_utf8_decoding(
        mut bytes in prop::collection::vec(
            prop_oneof![0x20u8..=0x7E, 0x80u8..=0xFF, 0xC2u8..=0xF4, 0x80u8..=0xBF],
            0..256,
        ),
    ) {
        bytes.push(b'.'); // flush a trailing partial character
        let expected: String = String::from_utf8_lossy(&bytes)
            .chars()
            .filter(|c| !('\u{80}'..='\u{9F}').contains(c))
            .collect();
        let events = parse(&bytes);
        prop_assert!(events.iter().all(|event| matches!(event, Event::Print(_))));
        prop_assert_eq!(printed(&events), expected);
    }

    /// Whatever came before, CAN returns the parser to a state where plain
    /// text prints. A hostile prefix cannot swallow what follows it forever.
    #[test]
    fn cancel_always_recovers(prefix in terminal_bytes()) {
        let mut parser = Parser::new();
        let mut recorder = Recorder::default();
        parser.advance(&mut recorder, &prefix);
        // An ASCII byte first completes or breaks any partial UTF-8 character.
        parser.advance(&mut recorder, b"a\x18");
        prop_assert!(parser.is_ground());
        recorder.events.clear();
        parser.advance(&mut recorder, b"ok");
        prop_assert_eq!(recorder.events, vec![Event::Print('o'), Event::Print('k')]);
    }

    /// Hooks and unhooks pair up: no data outside a hook, no nested hooks.
    #[test]
    fn dcs_events_are_well_nested(bytes in terminal_bytes()) {
        let mut hooked = false;
        for event in parse(&bytes) {
            match event {
                Event::Hook { .. } => {
                    prop_assert!(!hooked, "hook inside a hook");
                    hooked = true;
                }
                Event::Put(_) => prop_assert!(hooked, "put outside a hook"),
                Event::Unhook => {
                    prop_assert!(hooked, "unhook without a hook");
                    hooked = false;
                }
                _ => {}
            }
        }
    }
}
