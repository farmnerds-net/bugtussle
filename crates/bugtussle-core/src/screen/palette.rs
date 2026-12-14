//! The colour palette: what the 256 indexed colours and the default
//! foreground, background and cursor colours currently are.
//!
//! Cells store colours as the program gave them (default, an index, or
//! 24-bit). The palette turns the first two into something to draw, so a
//! program that changes a palette entry changes every cell that uses it, as
//! in xterm.
//!
//! The palette has two layers. The theme is what the user configured. On top
//! of it sit the changes programs made with OSC 4 and OSC 10 to 12, which
//! OSC 104 and OSC 110 to 112 remove again.

use std::fmt::Write as _;

/// A 24-bit colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Rgb {
    /// A colour from its three channels.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Parse a colour as a program writes it in OSC 4 and OSC 10 to 12.
    ///
    /// Two of the forms X11's `XParseColor` accepts are supported, the two
    /// programs use in practice:
    ///
    /// - `rgb:R/G/B`, each channel one to four hex digits. A shorter value
    ///   is scaled, so `f` is full intensity, the same as `ff` and `ffff`.
    /// - `#RGB`, `#RRGGBB`, `#RRRGGGBBB` and `#RRRRGGGGBBBB`. Here a shorter
    ///   value is padded with zeros, so `#fff` is `f0f0f0`, not white. That
    ///   is the documented X11 behaviour, and esctest2's `ChangeColor_Hash3`
    ///   expects it.
    ///
    /// Colour names (`red`), `rgbi:` and the CIE forms are not supported;
    /// they return `None`.
    pub fn parse(spec: &[u8]) -> Option<Self> {
        if let Some(rest) = spec.strip_prefix(b"rgb:") {
            let mut channels = rest.split(|&byte| byte == b'/');
            let r = scaled_channel(channels.next()?)?;
            let g = scaled_channel(channels.next()?)?;
            let b = scaled_channel(channels.next()?)?;
            if channels.next().is_some() {
                return None;
            }
            Some(Self { r, g, b })
        } else if let Some(rest) = spec.strip_prefix(b"#") {
            if !matches!(rest.len(), 3 | 6 | 9 | 12) {
                return None;
            }
            let digits = rest.len() / 3;
            Some(Self {
                r: padded_channel(&rest[..digits])?,
                g: padded_channel(&rest[digits..digits * 2])?,
                b: padded_channel(&rest[digits * 2..])?,
            })
        } else {
            None
        }
    }

    /// Append the colour in the form xterm reports it:
    /// `rgb:rrrr/gggg/bbbb`, each channel widened to 16 bits by repeating
    /// it.
    pub(crate) fn push_spec(self, out: &mut String) {
        let Self { r, g, b } = self;
        let _ = write!(out, "rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}");
    }
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// A channel of an `rgb:` colour: one to four hex digits, scaled to 8 bits.
/// Scaling to 16 bits repeats the digits (`f` becomes `ffff`, `ab` becomes
/// `abab`), and the top 8 bits of that are the first two digits of the
/// repetition.
fn scaled_channel(digits: &[u8]) -> Option<u8> {
    match *digits {
        [a] => {
            let a = hex_digit(a)?;
            Some(a << 4 | a)
        }
        [a, b] => Some(hex_digit(a)? << 4 | hex_digit(b)?),
        [a, b, c] => {
            hex_digit(c)?;
            Some(hex_digit(a)? << 4 | hex_digit(b)?)
        }
        [a, b, c, d] => {
            hex_digit(c)?;
            hex_digit(d)?;
            Some(hex_digit(a)? << 4 | hex_digit(b)?)
        }
        _ => None,
    }
}

/// A channel of a `#` colour: one to four hex digits, the most significant
/// first, padded on the right with zeros.
fn padded_channel(digits: &[u8]) -> Option<u8> {
    let mut all = digits.iter().map(|&byte| hex_digit(byte));
    let high = all.next()??;
    let low = match all.next() {
        Some(digit) => digit?,
        None => 0,
    };
    for digit in all {
        digit?;
    }
    Some(high << 4 | low)
}

/// The colours the user configured: the sixteen named colours and the three
/// defaults. Everything else in the palette follows from a fixed formula.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Colours 0 to 15: black, red, green, yellow, blue, magenta, cyan and
    /// white, then their bright versions.
    pub ansi: [Rgb; 16],
    /// Text with no colour set.
    pub foreground: Rgb,
    /// Background with no colour set.
    pub background: Rgb,
    /// The cursor.
    pub cursor: Rgb,
}

impl Theme {
    /// Gruvbox Dark, by Pavel Pertsev (MIT licensed): the default theme, with
    /// the exact colours the build spec lists.
    pub const GRUVBOX_DARK: Self = Self {
        ansi: [
            Rgb::new(0x28, 0x28, 0x28),
            Rgb::new(0xcc, 0x24, 0x1d),
            Rgb::new(0x98, 0x97, 0x1a),
            Rgb::new(0xd7, 0x99, 0x21),
            Rgb::new(0x45, 0x85, 0x88),
            Rgb::new(0xb1, 0x62, 0x86),
            Rgb::new(0x68, 0x9d, 0x6a),
            Rgb::new(0xa8, 0x99, 0x84),
            Rgb::new(0x92, 0x83, 0x74),
            Rgb::new(0xfb, 0x49, 0x34),
            Rgb::new(0xb8, 0xbb, 0x26),
            Rgb::new(0xfa, 0xbd, 0x2f),
            Rgb::new(0x83, 0xa5, 0x98),
            Rgb::new(0xd3, 0x86, 0x9b),
            Rgb::new(0x8e, 0xc0, 0x7c),
            Rgb::new(0xeb, 0xdb, 0xb2),
        ],
        foreground: Rgb::new(0xeb, 0xdb, 0xb2),
        background: Rgb::new(0x28, 0x28, 0x28),
        cursor: Rgb::new(0xfe, 0x80, 0x19),
    };

    /// The colour at `index` when no program has changed it: the theme's own
    /// for 0 to 15, xterm's 6 by 6 by 6 colour cube for 16 to 231, and
    /// xterm's 24 greys for 232 to 255.
    pub fn indexed(&self, index: u8) -> Rgb {
        match index {
            0..=15 => self.ansi[usize::from(index)],
            16..=231 => {
                const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
                let n = usize::from(index - 16);
                Rgb::new(LEVELS[n / 36], LEVELS[n / 6 % 6], LEVELS[n % 6])
            }
            232..=255 => {
                let level = 8 + 10 * (index - 232);
                Rgb::new(level, level, level)
            }
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::GRUVBOX_DARK
    }
}

/// One of the colours that are not in the indexed palette. xterm calls these
/// the dynamic colours; they are numbered 10 to 19 in OSC, and BugTussle has
/// the first three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dynamic {
    /// Text with no colour set: OSC 10.
    Foreground,
    /// Background with no colour set: OSC 11.
    Background,
    /// The cursor: OSC 12.
    Cursor,
}

impl Dynamic {
    /// The dynamic colour that OSC `code` sets, or that OSC `code + 100`
    /// resets.
    pub(crate) fn from_code(code: u32) -> Option<Self> {
        match code {
            10 => Some(Self::Foreground),
            11 => Some(Self::Background),
            12 => Some(Self::Cursor),
            _ => None,
        }
    }
}

/// One of xterm's five "special" colours: a colour to draw text with an
/// attribute in, in place of the attribute. xterm uses one only when the
/// matching resource says so, which none does by default; BugTussle keeps
/// and reports them and does not draw with them. In OSC 5 they are numbered
/// 0 to 4, and in OSC 4 they follow the 256 colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Special {
    /// For bold text: 0.
    Bold,
    /// For underlined text: 1.
    Underline,
    /// For blinking text: 2.
    Blink,
    /// For reversed text: 3.
    Reverse,
    /// For italic text: 4.
    Italic,
}

impl Special {
    /// The special colour with this number in OSC 5.
    pub(crate) fn from_number(number: u32) -> Option<Self> {
        match number {
            0 => Some(Self::Bold),
            1 => Some(Self::Underline),
            2 => Some(Self::Blink),
            3 => Some(Self::Reverse),
            4 => Some(Self::Italic),
            _ => None,
        }
    }
}

/// The colours in effect: the theme, with any changes programs have made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    theme: Theme,
    indexed: Box<[Option<Rgb>; 256]>,
    dynamic: [Option<Rgb>; 3],
    special: [Option<Rgb>; 5],
}

impl Default for Palette {
    fn default() -> Self {
        Self::new(Theme::default())
    }
}

impl Palette {
    /// A palette showing `theme`, with no changes from programs.
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            indexed: Box::new([None; 256]),
            dynamic: [None; 3],
            special: [None; 5],
        }
    }

    /// The configured theme, under any changes programs have made.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Replace the configured theme. Colours a program has changed stay
    /// changed until the program resets them.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// The colour currently at `index`.
    pub fn color(&self, index: u8) -> Rgb {
        self.indexed[usize::from(index)].unwrap_or_else(|| self.theme.indexed(index))
    }

    /// One of the dynamic colours as it currently is.
    pub fn dynamic(&self, which: Dynamic) -> Rgb {
        self.dynamic[which as usize].unwrap_or(match which {
            Dynamic::Foreground => self.theme.foreground,
            Dynamic::Background => self.theme.background,
            Dynamic::Cursor => self.theme.cursor,
        })
    }

    /// One of the special colours as it currently is. Until a program
    /// sets one it is the text colour, as xterm's resources have it.
    pub fn special(&self, which: Special) -> Rgb {
        self.special[which as usize].unwrap_or_else(|| self.foreground())
    }

    /// The colour of text with no colour set.
    pub fn foreground(&self) -> Rgb {
        self.dynamic(Dynamic::Foreground)
    }

    /// The colour of background with no colour set.
    pub fn background(&self) -> Rgb {
        self.dynamic(Dynamic::Background)
    }

    /// The colour of the cursor.
    pub fn cursor(&self) -> Rgb {
        self.dynamic(Dynamic::Cursor)
    }

    /// Whether a program has changed any colour from the theme's.
    pub fn is_changed(&self) -> bool {
        self.dynamic.iter().any(Option::is_some)
            || self.special.iter().any(Option::is_some)
            || self.indexed.iter().any(Option::is_some)
    }

    /// Change the colour at `index`, or with `None` go back to the theme's.
    pub(crate) fn set_color(&mut self, index: u8, color: Option<Rgb>) {
        self.indexed[usize::from(index)] = color;
    }

    /// Go back to the theme's colour at every index, and forget the
    /// special colours: xterm resets them with the numbered colours.
    pub(crate) fn reset_colors(&mut self) {
        self.indexed.fill(None);
        self.reset_special();
    }

    /// Change a special colour, or with `None` forget the change.
    pub(crate) fn set_special(&mut self, which: Special, color: Option<Rgb>) {
        self.special[which as usize] = color;
    }

    /// Forget every change to the special colours.
    pub(crate) fn reset_special(&mut self) {
        self.special = [None; 5];
    }

    /// Change a dynamic colour, or with `None` go back to the theme's.
    pub(crate) fn set_dynamic(&mut self, which: Dynamic, color: Option<Rgb>) {
        self.dynamic[which as usize] = color;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(spec: &str) -> Option<(u8, u8, u8)> {
        Rgb::parse(spec.as_bytes()).map(|c| (c.r, c.g, c.b))
    }

    #[test]
    fn rgb_form_scales_short_values() {
        assert_eq!(parse("rgb:f/0/8"), Some((0xff, 0x00, 0x88)));
        assert_eq!(parse("rgb:ab/cd/ef"), Some((0xab, 0xcd, 0xef)));
        assert_eq!(parse("rgb:abc/000/fff"), Some((0xab, 0x00, 0xff)));
        assert_eq!(parse("rgb:f0f0/8080/0000"), Some((0xf0, 0x80, 0x00)));
        assert_eq!(parse("rgb:FFFF/AbCd/1/"), None);
        assert_eq!(parse("rgb:FFFF/AbCd/1"), Some((0xff, 0xab, 0x11)));
    }

    #[test]
    fn rgb_form_allows_a_different_width_per_channel() {
        assert_eq!(parse("rgb:1/22/3333"), Some((0x11, 0x22, 0x33)));
    }

    #[test]
    fn hash_form_pads_short_values_with_zeros() {
        // esctest2 ChangeColor_Hash3, Hash6, Hash9 and Hash12.
        assert_eq!(parse("#fff"), Some((0xf0, 0xf0, 0xf0)));
        assert_eq!(parse("#888"), Some((0x80, 0x80, 0x80)));
        assert_eq!(parse("#f0f0f0"), Some((0xf0, 0xf0, 0xf0)));
        assert_eq!(parse("#f00f00f00"), Some((0xf0, 0xf0, 0xf0)));
        assert_eq!(parse("#800080008000"), Some((0x80, 0x80, 0x80)));
        assert_eq!(parse("#aaaabbbbcccc"), Some((0xaa, 0xbb, 0xcc)));
        assert_eq!(parse("#12AbeF"), Some((0x12, 0xab, 0xef)));
    }

    #[test]
    fn malformed_colours_are_rejected() {
        for spec in [
            "",
            "#",
            "#ff",
            "#ffff",
            "#fffff",
            "#fffffff",
            "#ggg",
            "#fffffg",
            "#fffffffffffff",
            "rgb:",
            "rgb:f/f",
            "rgb:f/f/f/f",
            "rgb://",
            "rgb:f//f",
            "rgb:fffff/f/f",
            "rgb:g/0/0",
            "rgb:0/0/0g",
            "rgb:0x/00/00",
            "rgb:+f/f/f",
            "rgb: f/f/f",
            "RGB:f/f/f",
            "red",
            "rgbi:1/1/1",
            "CIEXYZ:1/1/1",
            "?",
        ] {
            assert_eq!(parse(spec), None, "{spec:?} should not parse");
        }
    }

    #[test]
    fn a_colour_is_reported_with_each_channel_repeated() {
        let mut out = String::new();
        Rgb::new(0xf0, 0x08, 0xab).push_spec(&mut out);
        assert_eq!(out, "rgb:f0f0/0808/abab");
    }

    #[test]
    fn every_reported_colour_parses_back_to_itself() {
        for value in 0..=255u8 {
            let colour = Rgb::new(value, value.wrapping_mul(7), 255 - value);
            let mut spec = String::new();
            colour.push_spec(&mut spec);
            assert_eq!(Rgb::parse(spec.as_bytes()), Some(colour));
        }
    }

    #[test]
    fn default_palette_is_gruvbox_then_the_xterm_cube_and_greys() {
        let palette = Palette::default();
        assert_eq!(palette.color(0), Rgb::new(0x28, 0x28, 0x28));
        assert_eq!(palette.color(1), Rgb::new(0xcc, 0x24, 0x1d));
        assert_eq!(palette.color(15), Rgb::new(0xeb, 0xdb, 0xb2));
        assert_eq!(palette.color(16), Rgb::new(0, 0, 0));
        assert_eq!(palette.color(17), Rgb::new(0, 0, 95));
        assert_eq!(palette.color(21), Rgb::new(0, 0, 255));
        assert_eq!(palette.color(22), Rgb::new(0, 95, 0));
        assert_eq!(palette.color(52), Rgb::new(95, 0, 0));
        assert_eq!(palette.color(196), Rgb::new(255, 0, 0));
        assert_eq!(palette.color(208), Rgb::new(255, 135, 0));
        assert_eq!(palette.color(231), Rgb::new(255, 255, 255));
        assert_eq!(palette.color(232), Rgb::new(8, 8, 8));
        assert_eq!(palette.color(244), Rgb::new(128, 128, 128));
        assert_eq!(palette.color(255), Rgb::new(238, 238, 238));
        assert_eq!(palette.foreground(), Rgb::new(0xeb, 0xdb, 0xb2));
        assert_eq!(palette.background(), Rgb::new(0x28, 0x28, 0x28));
        assert_eq!(palette.cursor(), Rgb::new(0xfe, 0x80, 0x19));
        assert!(!palette.is_changed());
    }

    #[test]
    fn a_program_change_sits_on_top_of_the_theme_and_can_be_removed() {
        let mut palette = Palette::default();
        let pink = Rgb::new(255, 0, 255);
        palette.set_color(1, Some(pink));
        palette.set_dynamic(Dynamic::Background, Some(pink));
        assert!(palette.is_changed());
        assert_eq!(palette.color(1), pink);
        assert_eq!(palette.background(), pink);

        // A new theme shows through everywhere the program has not painted.
        let mut theme = Theme::GRUVBOX_DARK;
        theme.ansi[1] = Rgb::new(1, 1, 1);
        theme.ansi[2] = Rgb::new(2, 2, 2);
        theme.background = Rgb::new(3, 3, 3);
        palette.set_theme(theme);
        assert_eq!(palette.color(1), pink);
        assert_eq!(palette.color(2), Rgb::new(2, 2, 2));
        assert_eq!(palette.background(), pink);

        palette.set_color(1, None);
        palette.set_dynamic(Dynamic::Background, None);
        assert_eq!(palette.color(1), Rgb::new(1, 1, 1));
        assert_eq!(palette.background(), Rgb::new(3, 3, 3));
        assert!(!palette.is_changed());
    }
}
