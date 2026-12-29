/// A copy of the visible grid, ready to draw without holding any lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// Cells per line. Never zero.
    pub columns: usize,
    /// All the lines, one after the other.
    pub cells: Vec<Cell>,
    /// `None` when the program hides it.
    pub cursor: Option<Cursor>,
    pub modes: Modes,
}

impl Snapshot {
    /// The visible lines, from top to bottom.
    pub fn lines(&self) -> impl Iterator<Item = &[Cell]> {
        self.cells.chunks(self.columns)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub character: char,
    /// Marks drawn over `character`, such as accents. Almost always empty.
    pub combining: Vec<char>,
    /// Inverse and hidden text are already applied to both colors.
    pub foreground: Color,
    pub background: Color,
    pub style: CellStyle,
    /// The character also takes up the next cell, which is blank.
    pub is_wide: bool,
    pub is_selected: bool,
}

/// A color as the program asked for it. The theme decides how the first three look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Foreground,
    Background,
    /// 0 to 15 are the ANSI colors; the rest are the fixed 256-color palette.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CellStyle {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub underline: Option<Underline>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Underline {
    Straight,
    Curly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub line: usize,
    pub column: usize,
    pub shape: CursorShape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    HollowBlock,
    Underline,
    Beam,
}

/// Modes set by the program that change what the keyboard and the clipboard send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modes {
    /// Arrows are sent as `ESC O A` instead of `ESC [ A`.
    pub application_cursor: bool,
    /// Pasted text must be wrapped in marks that tell it apart from typed text.
    pub bracketed_paste: bool,
}
