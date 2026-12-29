//! Terminal engine built on `alacritty_terminal`, the only crate allowed to import it.

mod snapshot;

use std::borrow::Cow;
use std::collections::HashMap;
use std::io;
use std::sync::{Arc, OnceLock};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, MIN_COLUMNS, MIN_SCREEN_LINES, Term, viewport_to_point};
use alacritty_terminal::tty::{self, Options, Shell};
use threeterm_core::{CellSide, EngineEvent, GridPosition, GridSize, Snapshot, TerminalEngine};

/// A shell running in a PTY, with its grid kept by `alacritty_terminal`.
///
/// A thread of its own reads the output of the shell. Dropping the engine closes the PTY.
pub struct AlacrittyEngine {
    term: Arc<FairMutex<Term<Listener>>>,
    pty: EventLoopSender,
}

impl AlacrittyEngine {
    /// Runs `program` in a new PTY.
    ///
    /// `on_event` is called from the reader thread, sometimes with the grid locked: it must only
    /// pass the event on, without calling the engine.
    ///
    /// # Errors
    ///
    /// Fails if the PTY cannot be opened or `program` cannot be started.
    pub fn spawn(
        program: &str,
        args: &[&str],
        size: GridSize,
        on_event: impl Fn(EngineEvent) + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let size = EngineSize::from(size);
        let options = Options {
            shell: Some(Shell::new(
                program.to_owned(),
                args.iter().map(|&arg| arg.to_owned()).collect(),
            )),
            // Otherwise the last lines printed before exiting could be lost.
            drain_on_exit: true,
            env: HashMap::from(
                [
                    ("TERM", "xterm-256color"),
                    ("COLORTERM", "truecolor"),
                    ("TERM_PROGRAM", "ThreeTerm"),
                ]
                .map(|(name, value)| (name.to_owned(), value.to_owned())),
            ),
            ..Options::default()
        };
        let pty = tty::new(&options, size.into(), 0)?;

        let listener = Listener {
            on_event: Arc::new(on_event),
            pty: Arc::default(),
        };
        let term = Term::new(Config::default(), &size, listener.clone());
        let term = Arc::new(FairMutex::new(term));
        let event_loop = EventLoop::new(
            Arc::clone(&term),
            listener.clone(),
            pty,
            options.drain_on_exit,
            false,
        )?;

        let pty = event_loop.channel();
        // The cell was created empty a few lines above, so this cannot fail.
        let _ = listener.pty.set(pty.clone());
        event_loop.spawn();

        Ok(Self { term, pty })
    }
}

impl TerminalEngine for AlacrittyEngine {
    fn write(&self, bytes: &[u8]) {
        send_input(&self.pty, bytes.to_vec());
    }

    fn resize(&self, size: GridSize) {
        let size = EngineSize::from(size);
        self.term.lock().resize(size);
        send(&self.pty, Msg::Resize(size.into()));
    }

    fn snapshot(&self) -> Snapshot {
        snapshot::snapshot(&self.term.lock())
    }

    fn start_selection(&self, position: GridPosition, side: CellSide) {
        let mut term = self.term.lock();
        let point = grid_point(&term, position);
        term.selection = Some(Selection::new(
            SelectionType::Simple,
            point,
            grid_side(side),
        ));
    }

    fn extend_selection(&self, position: GridPosition, side: CellSide) {
        let mut term = self.term.lock();
        let point = grid_point(&term, position);
        if let Some(selection) = &mut term.selection {
            selection.update(point, grid_side(side));
        }
    }

    fn clear_selection(&self) {
        self.term.lock().selection = None;
    }

    fn selected_text(&self) -> Option<String> {
        self.term.lock().selection_to_string()
    }
}

impl Drop for AlacrittyEngine {
    fn drop(&mut self) {
        // The reader thread owns the PTY and closes it when it ends, so this does not block.
        send(&self.pty, Msg::Shutdown);
    }
}

/// Receives the events of `alacritty_terminal`, on the reader thread.
#[derive(Clone)]
struct Listener {
    on_event: Arc<dyn Fn(EngineEvent) + Send + Sync>,
    /// Filled in right after creating the event loop, which needs the listener first.
    pty: Arc<OnceLock<EventLoopSender>>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => (self.on_event)(EngineEvent::Updated),
            Event::Exit => (self.on_event)(EngineEvent::Exited),
            // Replies to what programs ask the terminal, such as the cursor position.
            Event::PtyWrite(reply) => {
                if let Some(pty) = self.pty.get() {
                    send_input(pty, reply.into_bytes());
                }
            }
            // Titles, clipboard, bell and color queries belong to later phases.
            _ => {}
        }
    }
}

fn send_input(pty: &EventLoopSender, bytes: Vec<u8>) {
    // The event loop stops writing if it receives an empty message.
    if !bytes.is_empty() {
        send(pty, Msg::Input(Cow::Owned(bytes)));
    }
}

fn send(pty: &EventLoopSender, message: Msg) {
    // It only fails once the shell has ended, which `EngineEvent::Exited` already reports.
    let _ = pty.send(message);
}

/// Converts a position on screen, moving it inside the grid if it is out of it.
fn grid_point(term: &Term<Listener>, position: GridPosition) -> Point {
    let line = position.line.min(term.screen_lines() - 1);
    let column = Column(position.column).min(term.last_column());
    viewport_to_point(term.grid().display_offset(), Point::new(line, column))
}

fn grid_side(side: CellSide) -> Side {
    match side {
        CellSide::Left => Side::Left,
        CellSide::Right => Side::Right,
    }
}

/// A size that `alacritty_terminal` and ConPTY accept: they panic if it is too small.
#[derive(Clone, Copy)]
struct EngineSize {
    columns: u16,
    lines: u16,
}

impl From<GridSize> for EngineSize {
    fn from(size: GridSize) -> Self {
        // ConPTY stores sizes in an `i16`.
        const MAX: u16 = i16::MAX as u16;
        Self {
            columns: size.columns.clamp(MIN_COLUMNS as u16, MAX),
            lines: size.lines.clamp(MIN_SCREEN_LINES as u16, MAX),
        }
    }
}

impl From<EngineSize> for WindowSize {
    fn from(size: EngineSize) -> Self {
        Self {
            num_lines: size.lines,
            num_cols: size.columns,
            // Only used to answer size queries in pixels, which are not supported yet.
            cell_width: 0,
            cell_height: 0,
        }
    }
}

impl Dimensions for EngineSize {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.lines)
    }

    fn columns(&self) -> usize {
        usize::from(self.columns)
    }
}
