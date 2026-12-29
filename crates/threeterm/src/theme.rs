//! Colors and font of the terminal: the only place in the app with fixed ones.
// shortcut: a single built-in theme and font, replace it with `config.toml` in phase 2.

use gpui::{Font, FontFallbacks, FontFeatures, Pixels, Rgba, font, px, rgb};
use threeterm_core::Color;

pub const FONT_SIZE: Pixels = px(13.);

pub fn terminal_font() -> Font {
    Font {
        features: FontFeatures::disable_ligatures(),
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            "CaskaydiaCove Nerd Font".to_owned(),
            "Cascadia Mono".to_owned(),
        ])),
        ..font("Hack Nerd Font")
    }
}

/// Colors as `0xRRGGBB`.
pub struct Theme {
    foreground: u32,
    background: u32,
    cursor: u32,
    selection: u32,
    ansi: [u32; 16],
}

pub const TOKYO_NIGHT_STORM: Theme = Theme {
    foreground: 0xc0caf5,
    background: 0x24283b,
    cursor: 0xc0caf5,
    selection: 0x2e3c64,
    ansi: [
        0x1d202f, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6, //
        0x414868, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
    ],
};

impl Theme {
    pub fn background(&self) -> Rgba {
        rgb(self.background)
    }

    pub fn cursor(&self) -> Rgba {
        rgb(self.cursor)
    }

    pub fn selection(&self) -> Rgba {
        rgb(self.selection)
    }

    pub fn color(&self, color: Color) -> Rgba {
        rgb(match color {
            Color::Foreground => self.foreground,
            Color::Background => self.background,
            Color::Indexed(index) => match self.ansi.get(usize::from(index)) {
                Some(&color) => color,
                None => fixed_palette(index),
            },
            Color::Rgb(red, green, blue) => u32::from_be_bytes([0, red, green, blue]),
        })
    }
}

/// Colors 16 to 255, which are the same in every terminal: a 6 x 6 x 6 cube and 24 grays.
fn fixed_palette(index: u8) -> u32 {
    let [red, green, blue] = match index {
        232.. => [8 + 10 * (index - 232); 3],
        _ => {
            let index = index.saturating_sub(16);
            [index / 36, index / 6 % 6, index % 6].map(|level| match level {
                0 => 0,
                _ => 55 + 40 * level,
            })
        }
    };
    u32::from_be_bytes([0, red, green, blue])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_palette_matches_xterm() {
        let expected = [
            (16, 0x000000),
            (21, 0x0000ff),
            (110, 0x87afd7),
            (231, 0xffffff),
            (232, 0x080808),
            (255, 0xeeeeee),
        ];
        for (index, color) in expected {
            assert_eq!(fixed_palette(index), color, "color {index}");
        }
    }
}
