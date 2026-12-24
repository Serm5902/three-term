//! ThreeTerm: a personal terminal.

use std::time::Instant;

use gpui::{App, Context, TitlebarOptions, Window, WindowOptions, div, prelude::*};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Root view of the window. Empty until the terminal grid exists.
struct RootView;

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

fn main() {
    let started = Instant::now();

    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version")
    {
        println!("3term {VERSION}");
        return;
    }

    // Logs go to stderr so stdout only carries what the user asked for.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();

    tracing::info!(version = VERSION, "starting ThreeTerm");

    gpui_platform::application().run(move |cx| open_main_window(started, cx));
}

fn open_main_window(started: Instant, cx: &mut App) {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("ThreeTerm".into()),
            ..Default::default()
        }),
        ..Default::default()
    };

    let window = cx.open_window(options, move |window, cx| {
        log_startup_time(started, window);
        cx.new(|_| RootView)
    });

    cx.spawn(async move |cx| {
        if let Err(error) = window.await {
            // Without a window nothing would ever end the process.
            tracing::error!("could not open the window: {error:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

fn log_startup_time(started: Instant, window: &Window) {
    // GPUI runs these callbacks just before presenting a frame, so the first
    // frame is only on screen by the time the second callback runs.
    window.on_next_frame(move |window, _| {
        window.on_next_frame(move |_, _| {
            tracing::info!(elapsed = ?started.elapsed(), "first frame on screen");
        });
    });
}
