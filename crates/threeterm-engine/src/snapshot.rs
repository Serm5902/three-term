//! Translates the grid of `alacritty_terminal` into the types of `threeterm-core`.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::{Cell as AlacrittyCell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::{Term, TermMode, point_to_viewport};
use alacritty_terminal::vte::ansi::{
    Color as AlacrittyColor, CursorShape as AlacrittyCursorShape, NamedColor,
};
use threeterm_core::{Cell, CellStyle, Color, Cursor, CursorShape, Modes, Snapshot, Underline};

pub(crate) fn snapshot<T: EventListener>(term: &Term<T>) -> Snapshot {
    let content = term.renderable_content();

    let mut cells = Vec::with_capacity(term.columns() * term.screen_lines());
    cells.extend(content.display_iter.map(|indexed| {
        let is_selected = content
            .selection
            .is_some_and(|selection| selection.contains(indexed.point));
        cell(indexed.cell, content.colors, is_selected)
    }));

    let shape = cursor_shape(content.cursor.shape);
    let position = point_to_viewport(content.display_offset, content.cursor.point);
    let cursor = shape.zip(position).map(|(shape, position)| Cursor {
        line: position.line,
        column: position.column.0,
        shape,
    });

    Snapshot {
        columns: term.columns(),
        cells,
        cursor,
        modes: Modes {
            application_cursor: content.mode.contains(TermMode::APP_CURSOR),
            bracketed_paste: content.mode.contains(TermMode::BRACKETED_PASTE),
        },
    }
}

fn cell(cell: &AlacrittyCell, palette: &Colors, is_selected: bool) -> Cell {
    let flags = cell.flags;
    let mut foreground = color(cell.fg, palette);
    let mut background = color(cell.bg, palette);
    if flags.contains(Flags::INVERSE) {
        std::mem::swap(&mut foreground, &mut background);
    }
    if flags.contains(Flags::HIDDEN) {
        foreground = background;
    }

    let underline = if flags.contains(Flags::UNDERCURL) {
        Some(Underline::Curly)
    } else if flags.intersects(Flags::ALL_UNDERLINES) {
        Some(Underline::Straight)
    } else {
        None
    };

    Cell {
        // The grid stores tabs as they came, but they are drawn as blanks.
        character: if cell.c == '\t' { ' ' } else { cell.c },
        combining: cell.zerowidth().unwrap_or_default().to_vec(),
        foreground,
        background,
        style: CellStyle {
            bold: flags.contains(Flags::BOLD),
            dim: flags.contains(Flags::DIM),
            italic: flags.contains(Flags::ITALIC),
            strikethrough: flags.contains(Flags::STRIKEOUT),
            underline,
        },
        is_wide: flags.contains(Flags::WIDE_CHAR),
        is_selected,
    }
}

fn color(color: AlacrittyColor, palette: &Colors) -> Color {
    let (index, themed) = match color {
        AlacrittyColor::Spec(rgb) => return Color::Rgb(rgb.r, rgb.g, rgb.b),
        AlacrittyColor::Indexed(index) => (usize::from(index), Color::Indexed(index)),
        AlacrittyColor::Named(name) => {
            let index = name as usize;
            let themed = match (u8::try_from(index), name) {
                (Ok(index), _) => Color::Indexed(index),
                (Err(_), NamedColor::Background) => Color::Background,
                // The parser only gives cells the default colors and the 16 ANSI ones.
                (Err(_), _) => Color::Foreground,
            };
            (index, themed)
        }
    };
    // Programs can redefine any color (OSC 4, 10 and 11), and that wins over the theme.
    palette[index].map_or(themed, |rgb| Color::Rgb(rgb.r, rgb.g, rgb.b))
}

fn cursor_shape(shape: AlacrittyCursorShape) -> Option<CursorShape> {
    match shape {
        AlacrittyCursorShape::Block => Some(CursorShape::Block),
        AlacrittyCursorShape::HollowBlock => Some(CursorShape::HollowBlock),
        AlacrittyCursorShape::Underline => Some(CursorShape::Underline),
        AlacrittyCursorShape::Beam => Some(CursorShape::Beam),
        AlacrittyCursorShape::Hidden => None,
    }
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::term::test::TermSize;
    use alacritty_terminal::vte::ansi::Processor;

    use super::*;

    /// What a grid of 10 x 2 shows after receiving `bytes`.
    fn snapshot_of(bytes: &str) -> Snapshot {
        let mut term = Term::new(Config::default(), &TermSize::new(10, 2), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, bytes.as_bytes());
        snapshot(&term)
    }

    #[test]
    fn plain_text_uses_the_default_colors_and_moves_the_cursor() {
        let snapshot = snapshot_of("ab\r\nc");

        let lines: Vec<String> = snapshot
            .lines()
            .map(|line| line.iter().map(|cell| cell.character).collect())
            .collect();
        assert_eq!(lines, ["ab        ", "c         "]);
        assert_eq!(snapshot.cells[0].foreground, Color::Foreground);
        assert_eq!(snapshot.cells[0].background, Color::Background);
        assert_eq!(
            snapshot.cursor,
            Some(Cursor {
                line: 1,
                column: 1,
                shape: CursorShape::Block
            })
        );
    }

    #[test]
    fn keeps_16_256_and_24_bit_colors_apart() {
        let snapshot = snapshot_of("\x1b[31;44ma\x1b[38;5;200mb\x1b[38;2;1;2;3mc\x1b[93md");

        let colors: Vec<Color> = snapshot.cells[..4].iter().map(|c| c.foreground).collect();
        assert_eq!(
            colors,
            [
                Color::Indexed(1),
                Color::Indexed(200),
                Color::Rgb(1, 2, 3),
                Color::Indexed(11)
            ]
        );
        assert_eq!(snapshot.cells[0].background, Color::Indexed(4));
    }

    #[test]
    fn color_redefined_by_the_program_wins() {
        let snapshot = snapshot_of("\x1b]4;1;rgb:0a/0b/0c\x07\x1b[31ma");

        assert_eq!(snapshot.cells[0].foreground, Color::Rgb(10, 11, 12));
    }

    #[test]
    fn inverse_and_hidden_are_applied_to_the_colors() {
        let snapshot = snapshot_of("\x1b[31;7ma\x1b[0;8mb");

        assert_eq!(snapshot.cells[0].foreground, Color::Background);
        assert_eq!(snapshot.cells[0].background, Color::Indexed(1));
        assert_eq!(snapshot.cells[1].foreground, Color::Background);
    }

    #[test]
    fn reads_text_styles() {
        let snapshot = snapshot_of("\x1b[1;2;3;4;9ma\x1b[0;4:3mb\x1b[0mc");

        assert_eq!(
            snapshot.cells[0].style,
            CellStyle {
                bold: true,
                dim: true,
                italic: true,
                strikethrough: true,
                underline: Some(Underline::Straight),
            }
        );
        assert_eq!(snapshot.cells[1].style.underline, Some(Underline::Curly));
        assert_eq!(snapshot.cells[2].style, CellStyle::default());
    }

    #[test]
    fn wide_and_combining_characters_keep_the_columns_aligned() {
        let snapshot = snapshot_of("界e\u{301}x");

        assert!(snapshot.cells[0].is_wide);
        assert_eq!(snapshot.cells[1].character, ' ');
        assert_eq!(snapshot.cells[2].character, 'e');
        assert_eq!(snapshot.cells[2].combining, ['\u{301}']);
        assert_eq!(snapshot.cells[3].character, 'x');
    }

    #[test]
    fn reports_modes_and_hidden_cursor() {
        assert_eq!(snapshot_of("").modes, Modes::default());

        let snapshot = snapshot_of("\x1b[?1h\x1b[?2004h\x1b[?25l");
        assert!(snapshot.modes.application_cursor);
        assert!(snapshot.modes.bracketed_paste);
        assert_eq!(snapshot.cursor, None);
    }
}
