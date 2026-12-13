//! A `Perform` implementation that records every event, for tests.

use bugtussle_core::parser::{Params, Parser, Perform};

/// One parser event, in an owned form that can be compared and printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Print(char),
    Execute(u8),
    Esc {
        intermediates: Vec<u8>,
        ignore: bool,
        byte: u8,
    },
    Csi {
        params: Vec<Vec<u16>>,
        intermediates: Vec<u8>,
        ignore: bool,
        action: u8,
    },
    Osc {
        data: Vec<u8>,
        bell_terminated: bool,
    },
    Hook {
        params: Vec<Vec<u16>>,
        intermediates: Vec<u8>,
        ignore: bool,
        action: u8,
    },
    Put(u8),
    Unhook,
}

#[derive(Debug, Default)]
pub struct Recorder {
    pub events: Vec<Event>,
}

fn groups(params: &Params) -> Vec<Vec<u16>> {
    params.iter().map(<[u16]>::to_vec).collect()
}

impl Perform for Recorder {
    fn print(&mut self, c: char) {
        self.events.push(Event::Print(c));
    }

    fn execute(&mut self, byte: u8) {
        self.events.push(Event::Execute(byte));
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
        self.events.push(Event::Esc {
            intermediates: intermediates.to_vec(),
            ignore,
            byte,
        });
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        self.events.push(Event::Csi {
            params: groups(params),
            intermediates: intermediates.to_vec(),
            ignore,
            action,
        });
    }

    fn osc_dispatch(&mut self, data: &[u8], bell_terminated: bool) {
        self.events.push(Event::Osc {
            data: data.to_vec(),
            bell_terminated,
        });
    }

    fn hook(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        self.events.push(Event::Hook {
            params: groups(params),
            intermediates: intermediates.to_vec(),
            ignore,
            action,
        });
    }

    fn put(&mut self, byte: u8) {
        self.events.push(Event::Put(byte));
    }

    fn unhook(&mut self) {
        self.events.push(Event::Unhook);
    }
}

/// Parse `bytes` in one call and return the events.
#[allow(dead_code)]
pub fn parse(bytes: &[u8]) -> Vec<Event> {
    let mut parser = Parser::new();
    let mut recorder = Recorder::default();
    parser.advance(&mut recorder, bytes);
    recorder.events
}

/// The printed characters among `events`, as a string.
#[allow(dead_code)]
pub fn printed(events: &[Event]) -> String {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Print(c) => Some(*c),
            _ => None,
        })
        .collect()
}
