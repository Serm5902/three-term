//! A terminal: a shell and the view that shows its grid.

use gpui::{Bounds, Context, Pixels, Size, Window, canvas, div, point, prelude::*, px};
use threeterm_core::{EngineEvent, GridSize, TerminalEngine};
use threeterm_engine::AlacrittyEngine;

use crate::grid::{GridFrame, cell_size, grid_size};
use crate::theme::{TOKYO_NIGHT_STORM, terminal_font};

// shortcut: fixed shell and padding, read them from `config.toml` in phase 2.
const SHELL: &str = "pwsh";
const PADDING: Pixels = px(8.);

pub struct TerminalView {
    /// The error is shown in place of the grid.
    engine: Result<Box<dyn TerminalEngine>, String>,
    size: GridSize,
}

impl TerminalView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Starting with the right size avoids redrawing the prompt right away.
        let size = visible_grid(window.viewport_size(), window);
        let (sender, events) = async_channel::unbounded();
        let engine = AlacrittyEngine::spawn(SHELL, &["-NoLogo"], size, move |event| {
            // It only fails if the view is gone, and then nobody needs the event.
            let _ = sender.try_send(event);
        });

        cx.spawn_in(window, async move |view, cx| {
            while let Ok(first) = events.recv().await {
                // A lot of output sends many events: handle all the pending ones as one.
                let mut has_exited = first == EngineEvent::Exited;
                while let Ok(event) = events.try_recv() {
                    has_exited |= event == EngineEvent::Exited;
                }
                let result = view.update_in(cx, |_, window, cx| {
                    if has_exited {
                        window.remove_window();
                    } else {
                        cx.notify();
                    }
                });
                if result.is_err() || has_exited {
                    break;
                }
            }
        })
        .detach();

        Self {
            engine: match engine {
                Ok(engine) => Ok(Box::new(engine)),
                Err(error) => {
                    tracing::error!("could not start {SHELL}: {error}");
                    Err(format!("Could not start {SHELL}: {error}"))
                }
            },
            size,
        }
    }

    /// Fits the grid to the space it has and prepares what it shows.
    fn prepare_frame(&mut self, area: Size<Pixels>, window: &Window) -> Option<GridFrame> {
        let engine = self.engine.as_ref().ok()?;
        let size = visible_grid(area, window);
        if size != self.size {
            self.size = size;
            engine.resize(size);
        }
        let snapshot = engine.snapshot();
        Some(GridFrame::new(
            snapshot,
            cell_size(window),
            &TOKYO_NIGHT_STORM,
            window,
        ))
    }
}

/// How many cells fit in an area, leaving the padding out.
fn visible_grid(area: Size<Pixels>, window: &Window) -> GridSize {
    grid_size(area.map(|side| side - PADDING * 2.), cell_size(window))
}

impl Render for TerminalView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &TOKYO_NIGHT_STORM;
        let root = div().size_full().bg(theme.background());

        if let Err(message) = &self.engine {
            return root
                .p(PADDING)
                .font(terminal_font())
                .text_color(theme.color(threeterm_core::Color::Foreground))
                .child(message.clone());
        }

        let view = cx.entity();
        root.child(
            canvas(
                move |bounds: Bounds<Pixels>, window, cx| {
                    view.update(cx, |view, _| view.prepare_frame(bounds.size, window))
                },
                |bounds, frame, window, cx| {
                    if let Some(frame) = frame {
                        let origin = bounds.origin + point(PADDING, PADDING);
                        frame.paint(origin, &TOKYO_NIGHT_STORM, window, cx);
                    }
                },
            )
            .size_full(),
        )
    }
}
