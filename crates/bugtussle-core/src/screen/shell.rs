//! What the shell tells the terminal about itself: where it is, and where
//! its prompts, commands and output begin.
//!
//! None of this is drawn. It is what lets the application open a new tab in
//! the same directory, jump from prompt to prompt, select one command's
//! output, or show which commands failed.

use super::Screen;

/// The longest working-directory report kept, in bytes. This is the longest
/// path Linux allows; a longer report is ignored.
pub const MAX_WORKING_DIRECTORY_BYTES: usize = 4096;

/// Where the shell says it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkingDirectory {
    host: String,
    path: String,
}

impl WorkingDirectory {
    /// The machine the shell is running on, as it named itself; empty when
    /// the report gave no name. The shell may be on the far side of an SSH
    /// session, so the application compares this with the local machine's
    /// name before treating the path as a local one.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The directory. From OSC 7 this is the path part of a `file:` address
    /// with its percent-escapes decoded, so a Windows shell's reads
    /// `/C:/Users/me`. From OSC 9;9 it is the path exactly as the shell
    /// wrote it, such as `C:\Users\me`.
    pub fn path(&self) -> &str {
        &self.path
    }
}

/// Text that is safe to keep as a host name or a path: valid UTF-8 with no
/// control characters.
fn clean(bytes: Vec<u8>) -> Option<String> {
    let text = String::from_utf8(bytes).ok()?;
    (!text.chars().any(char::is_control)).then_some(text)
}

/// Replace each `%XX` with the byte it stands for. A `%` that is not
/// followed by two hex digits makes the text invalid.
fn percent_decode(text: &[u8]) -> Option<Vec<u8>> {
    let hex = |byte: u8| char::from(byte).to_digit(16);
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.iter().copied();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let (high, low) = (hex(bytes.next()?)?, hex(bytes.next()?)?);
            out.push((high * 16 + low) as u8);
        } else {
            out.push(byte);
        }
    }
    Some(out)
}

/// OSC 7: `file://host/path`. There is no specification; this is the form
/// macOS Terminal introduced and VTE, iTerm2 and the shells' own
/// integration scripts all use.
fn from_file_uri(uri: &[u8]) -> Option<WorkingDirectory> {
    let rest = uri.strip_prefix(b"file://")?;
    let slash = rest.iter().position(|&byte| byte == b'/')?;
    let (host, path) = rest.split_at(slash);
    Some(WorkingDirectory {
        host: clean(host.to_vec())?,
        path: clean(percent_decode(path)?)?,
    })
}

/// OSC 9;9: the path as text, with or without double quotes around it. This
/// is ConEmu's sequence, and the one Windows Terminal's shell-integration
/// guide has PowerShell and `cmd` send.
fn from_plain_path(path: &[u8]) -> Option<WorkingDirectory> {
    let path = match path {
        [b'"', inner @ .., b'"'] => inner,
        _ => path,
    };
    if path.is_empty() {
        return None;
    }
    Some(WorkingDirectory {
        host: String::new(),
        path: clean(path.to_vec())?,
    })
}

/// Marks the shell put on a row with OSC 133 (the FinalTerm marks, used by
/// every shell's integration script).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Marks {
    /// `A`: a prompt starts on this row.
    pub prompt: bool,
    /// `B`: the prompt ended on this row; what the user types starts here.
    pub input: bool,
    /// `C`: a command's output starts on this row.
    pub output: bool,
    /// `D`: a command finished, and the cursor was on this row when the
    /// shell said so. That is usually the row of the next prompt.
    pub finished: bool,
    /// The exit status given with `D`, if any. Statuses above `i32::MAX`,
    /// which Windows has, wrap to the negative number with the same 32
    /// bits, as PowerShell shows them.
    pub exit_status: Option<i32>,
}

impl Marks {
    /// Whether the row has no marks.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Add the marks of `other`, which comes later in the same line. Used
    /// when rows are joined by reflow.
    pub(crate) fn merge(&mut self, other: Self) {
        self.prompt |= other.prompt;
        self.input |= other.input;
        self.output |= other.output;
        if other.finished {
            self.finished = true;
            self.exit_status = other.exit_status;
        }
    }
}

/// An exit status as OSC 133;D carries it: a decimal number, possibly
/// negative. Anything else is no status.
fn exit_status(text: &[u8]) -> Option<i32> {
    let text = std::str::from_utf8(text).ok()?;
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || digits.len() > 10 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: i64 = text.parse().ok()?;
    if let Ok(status) = i32::try_from(value) {
        Some(status)
    } else {
        // 2^31 to 2^32 - 1: an unsigned 32-bit status.
        u32::try_from(value).ok().map(|status| status as i32)
    }
}

impl Screen {
    /// Where the shell last said it is, if it has said.
    pub fn working_directory(&self) -> Option<&WorkingDirectory> {
        self.working_directory.as_ref()
    }

    /// OSC 7. An empty report forgets the directory; one that cannot be
    /// understood changes nothing.
    pub(super) fn osc_working_directory(&mut self, uri: &[u8]) {
        if uri.is_empty() {
            self.working_directory = None;
        } else if uri.len() <= MAX_WORKING_DIRECTORY_BYTES
            && let Some(directory) = from_file_uri(uri)
        {
            self.working_directory = Some(directory);
        }
    }

    /// OSC 9. Only `9 ; 9 ; path` is handled; the other uses of OSC 9
    /// (notifications, progress) are for later.
    pub(super) fn osc_conemu(&mut self, text: &[u8]) {
        let Some(path) = text.strip_prefix(b"9;") else {
            return;
        };
        if path.len() <= MAX_WORKING_DIRECTORY_BYTES
            && let Some(directory) = from_plain_path(path)
        {
            self.working_directory = Some(directory);
        }
    }

    /// OSC 133: a letter, then options this terminal does not use. The mark
    /// goes on the row the cursor is on.
    pub(super) fn osc_shell_mark(&mut self, text: &[u8]) {
        let mut parts = text.split(|&byte| byte == b';');
        let (Some(letter), argument) = (parts.next(), parts.next()) else {
            return;
        };
        let marks = &mut self.grid[self.cursor.row].marks;
        match letter {
            b"A" => marks.prompt = true,
            b"B" => marks.input = true,
            b"C" => marks.output = true,
            b"D" => {
                marks.finished = true;
                marks.exit_status = argument.and_then(exit_status);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri(text: &str) -> Option<(String, String)> {
        from_file_uri(text.as_bytes()).map(|d| (d.host, d.path))
    }

    #[test]
    fn a_file_address_splits_into_host_and_path() {
        assert_eq!(
            uri("file://box/home/me"),
            Some(("box".into(), "/home/me".into()))
        );
        assert_eq!(
            uri("file:///home/me"),
            Some((String::new(), "/home/me".into()))
        );
        assert_eq!(
            uri("file://localhost/"),
            Some(("localhost".into(), "/".into()))
        );
        assert_eq!(
            uri("file://box/C:/Users/me"),
            Some(("box".into(), "/C:/Users/me".into()))
        );
    }

    #[test]
    fn percent_escapes_in_the_path_are_decoded() {
        assert_eq!(
            uri("file://box/home/me/my%20files/caf%C3%A9"),
            Some(("box".into(), "/home/me/my files/caf\u{e9}".into()))
        );
        assert_eq!(
            uri("file://box/100%25"),
            Some(("box".into(), "/100%".into()))
        );
        assert_eq!(
            uri("file://box/a%2Fb%2fc"),
            Some(("box".into(), "/a/b/c".into()))
        );
    }

    #[test]
    fn what_is_not_a_usable_file_address_is_refused() {
        for bad in [
            "",
            "/home/me",
            "http://box/home/me",
            "file:/home/me",
            "file://box",
            "FILE://box/home",
            "file://box/bad%",
            "file://box/bad%2",
            "file://box/bad%zz",
            "file://box/nul%00",
            "file://box/line%0Abreak",
            "file://box/escape%1B",
            "file://box/not-utf8-%FF",
            "file://bo\u{7f}x/home",
        ] {
            assert_eq!(uri(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn exit_statuses_are_decimal_and_fit_32_bits() {
        assert_eq!(exit_status(b"0"), Some(0));
        assert_eq!(exit_status(b"130"), Some(130));
        assert_eq!(exit_status(b"-1"), Some(-1));
        assert_eq!(exit_status(b"2147483647"), Some(i32::MAX));
        assert_eq!(exit_status(b"-2147483648"), Some(i32::MIN));
        // Windows: 0xC000013A, a program ended by Ctrl+C.
        assert_eq!(exit_status(b"3221225786"), Some(-1_073_741_510));
        assert_eq!(exit_status(b"4294967295"), Some(-1));
        for bad in [
            "",
            "-",
            "+1",
            "1.0",
            "0x10",
            "4294967296",
            "-2147483649",
            "99999999999",
            "1 ",
            "err=1",
        ] {
            assert_eq!(exit_status(bad.as_bytes()), None, "{bad:?}");
        }
    }
}
