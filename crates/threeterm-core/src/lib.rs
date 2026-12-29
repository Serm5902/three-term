//! ThreeTerm's own types and traits. It knows nothing about windows, shells or VT libraries.

mod engine;
mod snapshot;

pub use engine::{CellSide, EngineEvent, GridPosition, GridSize, TerminalEngine};
pub use snapshot::{Cell, CellStyle, Color, Cursor, CursorShape, Modes, Snapshot, Underline};
