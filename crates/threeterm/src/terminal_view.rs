//! A terminal: a shell and the view that shows its grid and sends it the keyboard.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, FocusHandle,
    KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, PromptLevel, Size, UTF16Selection, Window, canvas, div, point, prelude::*, px,
};
use threeterm_core::{CellSide, Color, EngineEvent, GridPosition, GridSize, Modes, TerminalEngine};
use threeterm_engine::AlacrittyEngine;

use crate::grid::{GridFrame, cell_at, cell_origin, cell_size, grid_size};
use crate::input::{clean_paste, encode_key, encode_paste};
use crate::theme::{TOKYO_NIGHT_STORM, terminal_font};

// shortcut: fixed shell and padding, read them from `config.toml` in phase 2.
const SHELL: &str = "pwsh";
const PADDING: Pixels = px(8.);

pub struct TerminalView {
    /// The error is shown in place of the grid.
    engine: Result<Box<dyn TerminalEngine>, String>,
    size: GridSize,
    focus: FocusHandle,
    /// Where the last frame drew the grid, in the window.
    grid_origin: Point<Pixels>,
    cell: Size<Pixels>,
    /// Corner of the cursor in the last frame.
    cursor_origin: Point<Pixels>,
    /// Modes of the program in the last frame.
    modes: Modes,
    /// The left button went down on the grid and is still pressed.
    is_selecting: bool,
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

        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let grid_origin = point(PADDING, PADDING);

        Self {
            engine: match engine {
                Ok(engine) => Ok(Box::new(engine)),
                Err(error) => {
                    tracing::error!("could not start {SHELL}: {error}");
                    Err(format!("Could not start {SHELL}: {error}"))
                }
            },
            size,
            focus,
            grid_origin,
            cell: cell_size(window),
            cursor_origin: grid_origin,
            modes: Modes::default(),
            is_selecting: false,
        }
    }

    /// Fits the grid to the space it has and prepares what it shows.
    fn prepare_frame(&mut self, bounds: Bounds<Pixels>, window: &Window) -> Option<GridFrame> {
        let engine = self.engine.as_ref().ok()?;
        let size = visible_grid(bounds.size, window);
        if size != self.size {
            self.size = size;
            engine.resize(size);
        }

        let snapshot = engine.snapshot();
        self.grid_origin = bounds.origin + point(PADDING, PADDING);
        self.cell = cell_size(window);
        self.modes = snapshot.modes;
        if let Some(cursor) = snapshot.cursor {
            self.cursor_origin =
                self.grid_origin + cell_origin(cursor.line, cursor.column, self.cell);
        }
        Some(GridFrame::new(
            snapshot,
            self.cell,
            &TOKYO_NIGHT_STORM,
            window,
        ))
    }

    /// Sends what the user typed or pasted.
    fn send(&self, bytes: &[u8], cx: &mut Context<Self>) {
        if let Ok(engine) = &self.engine {
            engine.clear_selection();
            engine.write(bytes);
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // `AltGr` and dead keys: Windows sends the resulting character after this event.
        if event.prefer_character_input {
            return;
        }
        let keystroke = &event.keystroke;
        // shortcut: fixed key bindings, read them from `config.toml` in phase 2.
        let handled = match (keystroke.modifiers, keystroke.key.as_str()) {
            (modifiers, "c") if modifiers == Modifiers::control_shift() => {
                self.copy(cx);
                true
            }
            (modifiers, "v") if modifiers == Modifiers::control_shift() => {
                self.paste_clipboard(window, cx);
                true
            }
            (modifiers, "c") if modifiers == Modifiers::control() && self.copy(cx) => {
                // So the next `Ctrl+C` interrupts.
                self.clear_selection(cx);
                true
            }
            _ => match encode_key(keystroke, self.modes) {
                Some(bytes) => {
                    self.send(&bytes, cx);
                    true
                }
                None => false,
            },
        };
        if handled {
            // Otherwise Windows would also send the character of the key.
            cx.stop_propagation();
        }
    }

    /// Copies the selection. Returns whether there was one.
    fn copy(&self, cx: &mut Context<Self>) -> bool {
        let text = self.engine.as_ref().ok().and_then(|e| e.selected_text());
        let has_text = text.is_some();
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        has_text
    }

    fn clear_selection(&self, cx: &mut Context<Self>) {
        if let Ok(engine) = &self.engine {
            engine.clear_selection();
            cx.notify();
        }
    }

    fn paste_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let text = clean_paste(&text);
        let lines = text.split('\r').count();
        // Programs with bracketed paste know it is pasted text. The rest run each line.
        if self.modes.bracketed_paste || lines == 1 {
            self.send(&encode_paste(&text, self.modes), cx);
            return;
        }

        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Paste {lines} lines?"),
            Some("The program may run each line as soon as it is pasted."),
            &["Paste", "Cancel"],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if answer.await == Ok(0) {
                // It only fails if the window was closed in the meantime.
                let _ = view.update(cx, |view, cx| {
                    view.send(&encode_paste(&text, view.modes), cx);
                });
            }
        })
        .detach();
    }

    fn cell_under(&self, position: Point<Pixels>) -> (GridPosition, CellSide) {
        cell_at(position - self.grid_origin, self.cell, self.size)
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (position, side) = self.cell_under(event.position);
        if let Ok(engine) = &self.engine {
            engine.start_selection(position, side);
            self.is_selecting = true;
            cx.notify();
        }
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        // The button can be released where the window does not find out.
        self.is_selecting &= event.pressed_button == Some(MouseButton::Left);
        if !self.is_selecting {
            return;
        }
        let (position, side) = self.cell_under(event.position);
        if let Ok(engine) = &self.engine {
            engine.extend_selection(position, side);
            cx.notify();
        }
    }
}

/// How many cells fit in an area, leaving the padding out.
fn visible_grid(area: Size<Pixels>, window: &Window) -> GridSize {
    grid_size(area.map(|side| side - PADDING * 2.), cell_size(window))
}

impl Render for TerminalView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &TOKYO_NIGHT_STORM;
        let root = div()
            .size_full()
            .bg(theme.background())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down));

        if let Err(message) = &self.engine {
            return root
                .p(PADDING)
                .font(terminal_font())
                .text_color(theme.color(Color::Foreground))
                .child(message.clone());
        }

        let view = cx.entity();
        let focus = self.focus.clone();
        root.child(
            canvas(
                {
                    let view = view.clone();
                    move |bounds, window, cx| {
                        view.update(cx, |view, _| view.prepare_frame(bounds, window))
                    }
                },
                move |bounds, frame, window, cx| {
                    if let Some(frame) = frame {
                        let origin = bounds.origin + point(PADDING, PADDING);
                        frame.paint(origin, &TOKYO_NIGHT_STORM, window, cx);
                    }
                    let input = ElementInputHandler::new(bounds, view.clone());
                    window.handle_input(&focus, input, cx);

                    // On the whole window, unlike the events of `div`: a selection goes on
                    // when the mouse leaves it.
                    window.on_mouse_event({
                        let view = view.clone();
                        move |event: &MouseMoveEvent, phase, _, cx| {
                            if phase.bubble() {
                                view.update(cx, |view, cx| view.on_mouse_move(event, cx));
                            }
                        }
                    });
                    window.on_mouse_event(move |event: &MouseUpEvent, _, _, cx| {
                        if event.button == MouseButton::Left {
                            view.update(cx, |view, _| view.is_selecting = false);
                        }
                    });
                },
            )
            .size_full(),
        )
    }
}

/// Receives text from the system: typed characters, accents, emoji and input methods.
///
/// GPUI expects a text editor here. A terminal only takes finished text, so there is no
/// document to query.
// shortcut: text being composed (Chinese, Japanese) is not shown until it is accepted. Draw it
// under the cursor if someone needs it.
impl EntityInputHandler for TerminalView {
    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Input methods send an empty text when they cancel.
        if !text.is_empty() {
            self.send(text.as_bytes(), cx);
        }
    }

    /// Where input methods and the emoji panel open.
    fn bounds_for_range(
        &mut self,
        _range: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(Bounds::new(self.cursor_origin, self.cell))
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn text_for_range(
        &mut self,
        _range: Range<usize>,
        _adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        _new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
