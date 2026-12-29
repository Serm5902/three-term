use crate::Snapshot;

/// A shell and the grid its output is drawn on.
///
/// No method waits for the shell, so the UI thread can call all of them.
pub trait TerminalEngine {
    /// Sends bytes to the shell, as if they were typed.
    fn write(&self, bytes: &[u8]);

    /// Changes the size of the grid and tells the shell about it.
    fn resize(&self, size: GridSize);

    /// Copies what is visible now.
    fn snapshot(&self) -> Snapshot;

    /// Starts a selection, replacing the previous one. It is empty until it is extended.
    fn start_selection(&self, position: GridPosition, side: CellSide);

    /// Moves the end of the current selection, if there is one.
    fn extend_selection(&self, position: GridPosition, side: CellSide);

    fn clear_selection(&self);

    /// The selected text, or `None` if nothing is selected.
    fn selected_text(&self) -> Option<String>;
}

/// What an engine reports while the shell runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineEvent {
    /// The grid may have changed: a new snapshot is worth taking.
    Updated,
    /// The shell has ended and its last output is already in the grid.
    Exited,
}

/// Size of the visible grid, in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSize {
    pub columns: u16,
    pub lines: u16,
}

/// A cell of the visible grid, counting from the top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPosition {
    pub line: usize,
    pub column: usize,
}

/// Half of a cell. A selection includes a cell only if it covers its middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellSide {
    Left,
    Right,
}
