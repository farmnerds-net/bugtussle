//! Clipboard access for programs: OSC 52.
//!
//! The core has no clipboard. A program's request to write one is kept here
//! until the application takes it, and a request to read one is passed to
//! the application, which answers with the text. Reading is off unless the
//! application turns it on: a program that can read the clipboard can read
//! a password the user copied a moment ago.
//!
//! The sequence is xterm's "Manipulate Selection Data":
//! `OSC 52 ; Pc ; Pd ST`. `Pc` names clipboards with letters, and `Pd` is
//! base64 text to store, or `?` to ask what is there.

use super::Screen;
use super::base64;

/// One of the system's clipboards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Selection {
    /// The clipboard: what copy and paste use.
    Clipboard,
    /// The primary selection: on X11 and Wayland, the text last selected
    /// with the mouse. Systems without one decide in the application what
    /// to do with it.
    Primary,
}

/// Data a program asked to put on a clipboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardWrite {
    /// Which clipboard.
    pub selection: Selection,
    /// The data, as the program sent it once decoded. Usually UTF-8 text,
    /// but nothing guarantees it.
    pub data: Vec<u8>,
}

/// A program's request to be told what is on a clipboard. Only produced
/// when the application has allowed reading. Answer it with
/// [`Screen::answer_clipboard_request`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardRequest {
    selection: Selection,
    /// The `Pc` of the request, to repeat in the answer.
    targets: String,
    bell_terminated: bool,
}

impl ClipboardRequest {
    /// The clipboard the program asked about.
    pub fn selection(&self) -> Selection {
        self.selection
    }
}

/// Pending clipboard work for the application, and what it has allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Clipboards {
    pub(super) read_allowed: bool,
    pub(super) write_allowed: bool,
    /// The latest write for each selection that has not been taken yet. A
    /// newer write replaces an older one, so a flood of writes cannot pile
    /// up.
    writes: [Option<Vec<u8>>; 2],
    /// At most one unanswered request for each selection.
    requests: Vec<ClipboardRequest>,
}

impl Default for Clipboards {
    fn default() -> Self {
        Self {
            read_allowed: false,
            write_allowed: true,
            writes: [None, None],
            requests: Vec::new(),
        }
    }
}

/// The selections `Pc` names, in the order given, each once.
///
/// xterm's letters are `c` for the clipboard, `p` for the primary selection,
/// `s` for "select" (whichever of those two the user configured), `q` for
/// the secondary selection and `0` to `7` for cut buffers. An empty `Pc`
/// means `s0`. Here "select" is the clipboard, as with xterm's
/// `selectToClipboard` on, so that the plain form programs send reaches the
/// clipboard the user pastes from. The secondary selection and cut buffers
/// do not exist and are skipped. A letter outside the set makes the whole
/// sequence invalid.
fn selections(targets: &[u8]) -> Option<Vec<Selection>> {
    let targets = if targets.is_empty() { b"s0" } else { targets };
    let mut found = Vec::new();
    for &target in targets {
        let selection = match target {
            b'c' | b's' => Selection::Clipboard,
            b'p' => Selection::Primary,
            b'q' | b'0'..=b'7' => continue,
            _ => return None,
        };
        if !found.contains(&selection) {
            found.push(selection);
        }
    }
    Some(found)
}

/// The longest `Pc` accepted. Every letter of the set, twice over.
const MAX_TARGETS: usize = 24;

impl Screen {
    /// Let programs read the clipboard with OSC 52. Off by default.
    pub fn set_clipboard_read(&mut self, allowed: bool) {
        self.clipboards.read_allowed = allowed;
        if !allowed {
            self.clipboards.requests.clear();
        }
    }

    /// Let programs write the clipboard with OSC 52. On by default.
    pub fn set_clipboard_write(&mut self, allowed: bool) {
        self.clipboards.write_allowed = allowed;
        if !allowed {
            self.clipboards.writes = [None, None];
        }
    }

    /// The clipboard writes waiting to be taken, without taking them.
    pub fn pending_clipboard_writes(&self) -> impl Iterator<Item = (Selection, &[u8])> {
        [Selection::Clipboard, Selection::Primary]
            .into_iter()
            .zip(&self.clipboards.writes)
            .filter_map(|(selection, data)| Some((selection, data.as_deref()?)))
    }

    /// Take the clipboard writes programs have asked for since the last
    /// call: at most one for each selection, the latest.
    pub fn take_clipboard_writes(&mut self) -> Vec<ClipboardWrite> {
        let mut taken = Vec::new();
        for (index, selection) in [Selection::Clipboard, Selection::Primary]
            .into_iter()
            .enumerate()
        {
            if let Some(data) = self.clipboards.writes[index].take() {
                taken.push(ClipboardWrite { selection, data });
            }
        }
        taken
    }

    /// Take the clipboard reads programs have asked for since the last
    /// call. Always empty unless reading has been allowed.
    pub fn take_clipboard_requests(&mut self) -> Vec<ClipboardRequest> {
        std::mem::take(&mut self.clipboards.requests)
    }

    /// Tell the program what is on the clipboard it asked about. The answer
    /// goes out with the other replies. An answer too large for the reply
    /// buffer is not sent at all, rather than cut short.
    pub fn answer_clipboard_request(&mut self, request: &ClipboardRequest, data: &[u8]) {
        if !self.clipboards.read_allowed {
            return;
        }
        let mut reply = format!("\x1b]52;{};", request.targets);
        base64::encode(data, &mut reply);
        reply.push_str(if request.bell_terminated {
            "\x07"
        } else {
            "\x1b\\"
        });
        self.reply(&reply);
    }

    /// OSC 52: `Pc ; Pd`.
    pub(super) fn osc_clipboard(&mut self, text: &[u8], bell_terminated: bool) {
        let Some(split) = text.iter().position(|&byte| byte == b';') else {
            return;
        };
        let (targets, data) = (&text[..split], &text[split + 1..]);
        if targets.len() > MAX_TARGETS {
            return;
        }
        let Some(selections) = selections(targets) else {
            return;
        };
        if data == b"?" {
            // xterm answers for the first selection named that it has.
            let Some(&selection) = selections.first() else {
                return;
            };
            if !self.clipboards.read_allowed {
                return;
            }
            let targets = if targets.is_empty() {
                "s0"
            } else {
                &String::from_utf8_lossy(targets)
            };
            self.clipboards
                .requests
                .retain(|request| request.selection != selection);
            self.clipboards.requests.push(ClipboardRequest {
                selection,
                targets: targets.to_owned(),
                bell_terminated,
            });
            return;
        }
        if !self.clipboards.write_allowed {
            return;
        }
        // xterm decodes whatever base64 characters the data holds and
        // skips the rest. One case is kept apart: data with no base64
        // character in it at all would decode to nothing and empty the
        // user's clipboard, and that takes an empty `Pd`, not garbage.
        if !data.is_empty() && !base64::has_digits(data) {
            return;
        }
        let data = base64::decode(data);
        for selection in selections {
            self.clipboards.writes[selection as usize] = Some(data.clone());
        }
    }
}
