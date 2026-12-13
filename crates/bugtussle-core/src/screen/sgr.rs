//! SGR (Select Graphic Rendition): `CSI ... m`.

use super::cell::{Color, Style, Underline};
use crate::parser::Params;

fn byte(value: u16) -> u8 {
    u8::try_from(value).unwrap_or(u8::MAX)
}

fn underline_style(value: u16) -> Underline {
    match value {
        0 => Underline::None,
        2 => Underline::Double,
        3 => Underline::Curly,
        4 => Underline::Dotted,
        5 => Underline::Dashed,
        _ => Underline::Single,
    }
}

fn set_color(style: &mut Style, target: u16, color: Color) {
    match target {
        38 => style.fg = color,
        48 => style.bg = color,
        _ => style.underline_color = color,
    }
}

/// SGR 0: everything SGR sets goes back. Protection is not SGR's and stays.
fn reset(style: &mut Style) {
    *style = Style {
        protected: style.protected,
        ..Style::default()
    };
}

/// Apply the parameters of an SGR sequence to `style`.
pub(crate) fn apply(style: &mut Style, params: &Params) {
    if params.is_empty() {
        reset(style);
        return;
    }

    let mut groups = params.iter();
    while let Some(group) = groups.next() {
        let code = group[0];

        // Colon form: the whole colour or underline spec is one parameter.
        if group.len() > 1 {
            match code {
                4 => style.underline = underline_style(group[1]),
                38 | 48 | 58 => match group[1] {
                    5 => {
                        if let Some(&index) = group.get(2) {
                            set_color(style, code, Color::Indexed(byte(index)));
                        }
                    }
                    2 => {
                        // `38:2:<colourspace>:r:g:b` is the standard form;
                        // `38:2:r:g:b`, without the colourspace slot, is
                        // common in the wild.
                        let rgb = match group.len() {
                            6.. => Some(&group[3..6]),
                            5 => Some(&group[2..5]),
                            _ => None,
                        };
                        if let Some(&[r, g, b]) = rgb {
                            set_color(style, code, Color::Rgb(byte(r), byte(g), byte(b)));
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
            continue;
        }

        match code {
            0 => reset(style),
            1 => style.bold = true,
            2 => style.dim = true,
            3 => style.italic = true,
            4 => style.underline = Underline::Single,
            5 | 6 => style.blink = true,
            7 => style.inverse = true,
            8 => style.hidden = true,
            9 => style.strikethrough = true,
            21 => style.underline = Underline::Double,
            22 => {
                style.bold = false;
                style.dim = false;
            }
            23 => style.italic = false,
            24 => style.underline = Underline::None,
            25 => style.blink = false,
            27 => style.inverse = false,
            28 => style.hidden = false,
            29 => style.strikethrough = false,
            30..=37 => style.fg = Color::Indexed(byte(code - 30)),
            39 => style.fg = Color::Default,
            40..=47 => style.bg = Color::Indexed(byte(code - 40)),
            49 => style.bg = Color::Default,
            53 => style.overline = true,
            55 => style.overline = false,
            59 => style.underline_color = Color::Default,
            90..=97 => style.fg = Color::Indexed(byte(code - 90 + 8)),
            100..=107 => style.bg = Color::Indexed(byte(code - 100 + 8)),
            // Semicolon form: the colour spec is spread over the following
            // parameters.
            38 | 48 | 58 => match groups.next().map(|group| group[0]) {
                Some(5) => {
                    if let Some(index) = groups.next() {
                        set_color(style, code, Color::Indexed(byte(index[0])));
                    }
                }
                Some(2) => {
                    let (r, g, b) = (groups.next(), groups.next(), groups.next());
                    if let (Some(r), Some(g), Some(b)) = (r, g, b) {
                        set_color(style, code, Color::Rgb(byte(r[0]), byte(g[0]), byte(b[0])));
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}
