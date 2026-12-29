//! Draws a snapshot of the grid.

use gpui::{
    App, Bounds, Hsla, Pixels, Point, Rgba, ShapedLine, Size, StrikethroughStyle, TextAlign,
    TextRun, UnderlineStyle, Window, fill, outline, point, px, size,
};
use threeterm_core::{
    Cell, CellSide, CellStyle, Cursor, CursorShape, GridPosition, GridSize, Snapshot, Underline,
};

use crate::theme::{FONT_SIZE, Theme, terminal_font};

const LINE_THICKNESS: Pixels = px(1.);
const BEAM_WIDTH: Pixels = px(2.);
/// How much of its color dim text keeps.
const DIM_ALPHA: f32 = 0.6;

/// Size of a cell with the current font and display scale.
pub fn cell_size(window: &Window) -> Size<Pixels> {
    let text_system = window.text_system();
    let font = text_system.resolve_font(&terminal_font());
    let width = text_system
        .ch_advance(font, FONT_SIZE)
        // Only a font without the character `0` gets here.
        .unwrap_or(FONT_SIZE * 0.6);
    let height = text_system.ascent(font, FONT_SIZE) + text_system.descent(font, FONT_SIZE).abs();
    // Lines fall on whole pixels so they all look the same. The width stays exact because
    // GPUI places glyphs with the exact one.
    let scale = window.scale_factor();
    size(width, px((height.as_f32() * scale).ceil() / scale))
}

/// How many cells fit in `area`.
pub fn grid_size(area: Size<Pixels>, cell: Size<Pixels>) -> GridSize {
    // `as` turns negative numbers into zero, which the engine raises to its minimum.
    GridSize {
        columns: (area.width / cell.width) as u16,
        lines: (area.height / cell.height) as u16,
    }
}

/// The cell under a point measured from the corner of the grid, and which half of it.
///
/// Points out of the grid give the closest cell, so a selection can be dragged past the edges.
pub fn cell_at(
    point: Point<Pixels>,
    cell: Size<Pixels>,
    grid: GridSize,
) -> (GridPosition, CellSide) {
    let columns = (point.x / cell.width).clamp(0., f32::from(grid.columns));
    let last_column = usize::from(grid.columns.saturating_sub(1));
    let last_line = usize::from(grid.lines.saturating_sub(1));
    let position = GridPosition {
        // `as` rounds down, and turns negative numbers into zero.
        line: ((point.y / cell.height) as usize).min(last_line),
        column: (columns as usize).min(last_column),
    };
    let side = if columns - position.column as f32 >= 0.5 {
        CellSide::Right
    } else {
        CellSide::Left
    };
    (position, side)
}

/// A snapshot with its text already shaped, ready to paint.
pub struct GridFrame {
    snapshot: Snapshot,
    text: Vec<(Point<Pixels>, ShapedLine)>,
    cell: Size<Pixels>,
}

impl GridFrame {
    pub fn new(snapshot: Snapshot, cell: Size<Pixels>, theme: &Theme, window: &Window) -> Self {
        let mut text = Vec::new();
        for (index, line) in snapshot.lines().enumerate() {
            // The block cursor covers its cell, so the character changes color to be seen.
            let covered = snapshot
                .cursor
                .filter(|cursor| cursor.line == index && cursor.shape == CursorShape::Block)
                .map(|cursor| cursor.column);

            for segment in segments(line, covered, theme) {
                // GPUI remembers the lines it shaped in the previous frame, so the ones that
                // did not change are cheap.
                let shaped = window.text_system().shape_line(
                    segment.text.into(),
                    FONT_SIZE,
                    &segment.runs,
                    Some(cell.width),
                );
                text.push((cell_origin(index, segment.column, cell), shaped));
            }
        }
        Self {
            snapshot,
            text,
            cell,
        }
    }

    pub fn paint(&self, origin: Point<Pixels>, theme: &Theme, window: &mut Window, cx: &mut App) {
        for (index, line) in self.snapshot.lines().enumerate() {
            let mut column = 0;
            for cells in line.chunk_by(|a, b| background(a, theme) == background(b, theme)) {
                if let Some(color) = background(&cells[0], theme) {
                    let bounds = Bounds::new(
                        origin + cell_origin(index, column, self.cell),
                        size(self.cell.width * cells.len(), self.cell.height),
                    );
                    window.paint_quad(fill(bounds, color));
                }
                column += cells.len();
            }
        }

        if let Some(cursor) = self.snapshot.cursor {
            self.paint_cursor(cursor, origin, theme, window);
        }

        for (position, line) in &self.text {
            let result = line.paint(
                origin + *position,
                self.cell.height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
            if let Err(error) = result {
                tracing::warn!("could not paint a line: {error:#}");
            }
        }
    }

    fn paint_cursor(
        &self,
        cursor: Cursor,
        origin: Point<Pixels>,
        theme: &Theme,
        window: &mut Window,
    ) {
        let index = cursor.line * self.snapshot.columns + cursor.column;
        let is_wide = self.snapshot.cells.get(index).is_some_and(|c| c.is_wide);
        let mut bounds = Bounds::new(
            origin + cell_origin(cursor.line, cursor.column, self.cell),
            size(
                self.cell.width * if is_wide { 2. } else { 1. },
                self.cell.height,
            ),
        );
        let color = theme.cursor();
        match cursor.shape {
            CursorShape::Block => {}
            CursorShape::HollowBlock => {
                window.paint_quad(outline(bounds, color, Default::default()));
                return;
            }
            CursorShape::Beam => bounds.size.width = BEAM_WIDTH,
            CursorShape::Underline => {
                bounds.origin.y += bounds.size.height - BEAM_WIDTH;
                bounds.size.height = BEAM_WIDTH;
            }
        }
        window.paint_quad(fill(bounds, color));
    }
}

pub fn cell_origin(line: usize, column: usize, cell: Size<Pixels>) -> Point<Pixels> {
    point(cell.width * column, cell.height * line)
}

/// Color to paint behind a cell, or `None` if the background of the window is enough.
fn background(cell: &Cell, theme: &Theme) -> Option<Rgba> {
    if cell.is_selected {
        Some(theme.selection())
    } else {
        Some(theme.color(cell.background)).filter(|&color| color != theme.background())
    }
}

/// Part of a line that is shaped at once.
struct Segment {
    column: usize,
    text: String,
    runs: Vec<TextRun>,
}

/// Splits a line so that every character of a segment takes up one cell, or it has only one.
///
/// GPUI can force a width per character, but the same one for the whole segment.
fn segments(line: &[Cell], covered: Option<usize>, theme: &Theme) -> Vec<Segment> {
    let mut segments: Vec<Segment> = Vec::new();
    let mut previous: Option<(Hsla, CellStyle)> = None;
    let mut cells = line.iter().enumerate();

    while let Some((column, cell)) = cells.next() {
        let mut color = Hsla::from(if covered == Some(column) {
            theme.background()
        } else {
            theme.color(cell.foreground)
        });
        if cell.style.dim {
            color.a = DIM_ALPHA;
        }
        let look = (color, cell.style);

        if previous.is_none() || cell.is_wide {
            segments.push(Segment {
                column,
                text: String::new(),
                runs: Vec::new(),
            });
            previous = None;
        }
        let Some(segment) = segments.last_mut() else {
            continue; // Never happens: the first cell always adds one.
        };
        if previous != Some(look) {
            segment.runs.push(text_run(color, cell.style));
        }

        let start = segment.text.len();
        segment.text.push(cell.character);
        segment.text.extend(&cell.combining);
        if let Some(run) = segment.runs.last_mut() {
            run.len += segment.text.len() - start;
        }

        previous = Some(look);
        if cell.is_wide {
            // Skip the blank half, and start again after it.
            cells.next();
            previous = None;
        }
    }
    segments
}

/// An empty run with the look of a cell.
fn text_run(color: Hsla, style: CellStyle) -> TextRun {
    let mut font = terminal_font();
    if style.bold {
        font = font.bold();
    }
    if style.italic {
        font = font.italic();
    }
    TextRun {
        len: 0,
        font,
        color,
        background_color: None,
        underline: style.underline.map(|underline| UnderlineStyle {
            thickness: LINE_THICKNESS,
            color: None,
            wavy: underline == Underline::Curly,
        }),
        strikethrough: style.strikethrough.then_some(StrikethroughStyle {
            thickness: LINE_THICKNESS,
            color: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use threeterm_core::Color;

    use super::*;
    use crate::theme::TOKYO_NIGHT_STORM;

    fn cell(character: char) -> Cell {
        Cell {
            character,
            combining: Vec::new(),
            foreground: Color::Foreground,
            background: Color::Background,
            style: CellStyle::default(),
            is_wide: false,
            is_selected: false,
        }
    }

    /// Column, text and length of the runs of each segment.
    fn split(line: &[Cell], covered: Option<usize>) -> Vec<(usize, String, Vec<usize>)> {
        segments(line, covered, &TOKYO_NIGHT_STORM)
            .into_iter()
            .map(|segment| {
                let lengths = segment.runs.iter().map(|run| run.len).collect();
                (segment.column, segment.text, lengths)
            })
            .collect()
    }

    #[test]
    fn cells_that_look_the_same_share_a_run() {
        let mut line = ['a', 'b', 'ñ', 'd'].map(cell);
        line[2].style.bold = true;

        assert_eq!(split(&line, None), [(0, "abñd".to_owned(), vec![2, 2, 1])]);
    }

    #[test]
    fn wide_characters_go_alone_and_keep_the_column_of_the_rest() {
        let mut line = ['a', '界', ' ', '界', ' ', 'b'].map(cell);
        line[1].is_wide = true;
        line[3].is_wide = true;

        assert_eq!(
            split(&line, None),
            [
                (0, "a".to_owned(), vec![1]),
                (1, "界".to_owned(), vec![3]),
                (3, "界".to_owned(), vec![3]),
                (5, "b".to_owned(), vec![1]),
            ]
        );
    }

    #[test]
    fn combining_marks_stay_with_their_character() {
        let mut line = ['e', 'x'].map(cell);
        line[0].combining.push('\u{301}');

        assert_eq!(split(&line, None), [(0, "e\u{301}x".to_owned(), vec![4])]);
    }

    #[test]
    fn character_under_the_block_cursor_has_its_own_run() {
        let line = ['a', 'b', 'c'].map(cell);

        assert_eq!(
            split(&line, Some(1)),
            [(0, "abc".to_owned(), vec![1, 1, 1])]
        );
    }

    #[test]
    fn cell_at_stays_inside_the_grid() {
        let grid = GridSize {
            columns: 10,
            lines: 4,
        };
        let at = |x: f32, y: f32| {
            let (position, side) = cell_at(point(px(x), px(y)), size(px(8.), px(16.)), grid);
            (position.line, position.column, side)
        };

        assert_eq!(at(17., 20.), (1, 2, CellSide::Left));
        assert_eq!(at(21., 20.), (1, 2, CellSide::Right));
        assert_eq!(at(-50., -50.), (0, 0, CellSide::Left));
        assert_eq!(at(500., 500.), (3, 9, CellSide::Right));
    }

    #[test]
    fn grid_size_only_counts_whole_cells() {
        let cell = size(px(8.), px(16.));

        let fits = grid_size(size(px(87.), px(47.)), cell);
        assert_eq!((fits.columns, fits.lines), (10, 2));
        let negative = grid_size(size(px(-5.), px(0.)), cell);
        assert_eq!((negative.columns, negative.lines), (0, 0));
    }
}
