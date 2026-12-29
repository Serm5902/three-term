//! Runs a real `pwsh` through the engine.
#![cfg(windows)]

use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use threeterm_core::{CellSide, EngineEvent, GridPosition, GridSize, TerminalEngine};
use threeterm_engine::AlacrittyEngine;

const TIMEOUT: Duration = Duration::from_secs(30);
const SIZE: GridSize = GridSize {
    columns: 80,
    lines: 24,
};
/// Keeps the commands of the tests out of the user's history.
const SETUP: &str = "Set-PSReadLineOption -HistorySaveStyle SaveNothing -PredictionSource None";

fn open_shell() -> (AlacrittyEngine, Receiver<EngineEvent>) {
    // Shows which ConPTY is in use when running with `--nocapture`.
    let _ = tracing_subscriber::fmt().with_test_writer().try_init();

    let (sender, events) = mpsc::channel();
    let args = ["-NoLogo", "-NoProfile", "-NoExit", "-Command", SETUP];
    let engine = AlacrittyEngine::spawn("pwsh", &args, SIZE, move |event| {
        let _ = sender.send(event);
    })
    .unwrap_or_else(|error| panic!("could not run pwsh: {error}"));
    (engine, events)
}

fn screen(engine: &AlacrittyEngine) -> Vec<String> {
    let line_text = |line: &[threeterm_core::Cell]| {
        let text: String = line.iter().map(|cell| cell.character).collect();
        text.trim_end().to_owned()
    };
    engine.snapshot().lines().map(line_text).collect()
}

/// Waits until a line is exactly `expected` and returns its position.
fn wait_for_line(
    engine: &AlacrittyEngine,
    events: &Receiver<EngineEvent>,
    expected: &str,
) -> usize {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let screen = screen(engine);
        if let Some(position) = screen.iter().position(|line| line == expected) {
            return position;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if events.recv_timeout(left).is_err() {
            panic!("`{expected}` did not appear in:\n{}", screen.join("\n"));
        }
    }
}

#[test]
fn shell_runs_commands_with_our_environment_and_reports_its_exit() {
    let (engine, events) = open_shell();

    engine.write(b"\"$env:TERM|$env:COLORTERM|$env:TERM_PROGRAM\"\r");
    let line = wait_for_line(&engine, &events, "xterm-256color|truecolor|ThreeTerm");

    let start = GridPosition { line, column: 0 };
    engine.start_selection(start, CellSide::Left);
    assert_eq!(engine.selected_text(), None);
    engine.extend_selection(GridPosition { line, column: 13 }, CellSide::Right);
    assert_eq!(engine.selected_text().as_deref(), Some("xterm-256color"));
    engine.clear_selection();
    assert_eq!(engine.selected_text(), None);

    engine.write(b"exit\r");
    let deadline = Instant::now() + TIMEOUT;
    while events
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .expect("the shell did not report its exit")
        != EngineEvent::Exited
    {}
}

#[test]
fn resizing_reaches_the_shell_and_tolerates_a_size_of_zero() {
    let (engine, events) = open_shell();
    engine.write(b"'ready' + '!'\r");
    wait_for_line(&engine, &events, "ready!");

    engine.resize(GridSize {
        columns: 0,
        lines: 0,
    });
    engine.resize(GridSize {
        columns: 60,
        lines: 20,
    });

    engine.write(b"\"$([Console]::WindowWidth)x$([Console]::WindowHeight)\"\r");
    wait_for_line(&engine, &events, "60x20");
    assert_eq!(engine.snapshot().columns, 60);
}

#[test]
fn missing_program_is_an_error() {
    assert!(AlacrittyEngine::spawn("threeterm-no-such-shell", &[], SIZE, |_| {}).is_err());
}

#[test]
fn dropping_the_engine_ends_the_shell_and_its_children() {
    let (engine, events) = open_shell();
    engine.write(
        b"$c = Start-Process cmd '/c ping -t 127.0.0.1 >nul' -NoNewWindow -PassThru; \
          \"pids $PID $($c.Id)\"\r",
    );
    let pids = wait_for_pids(&engine, &events);
    assert!(pids.iter().all(|&pid| is_running(pid)));

    drop(engine);

    let deadline = Instant::now() + TIMEOUT;
    while pids.iter().any(|&pid| is_running(pid)) {
        assert!(Instant::now() < deadline, "still running: {pids:?}");
        thread::sleep(Duration::from_millis(50));
    }
}

/// Waits for a line with `pids` and two numbers.
fn wait_for_pids(engine: &AlacrittyEngine, events: &Receiver<EngineEvent>) -> [u32; 2] {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let screen = screen(engine);
        let pids = screen.iter().find_map(|line| {
            let (shell, child) = line.strip_prefix("pids ")?.split_once(' ')?;
            Some([shell.parse().ok()?, child.parse().ok()?])
        });
        if let Some(pids) = pids {
            return pids;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if events.recv_timeout(left).is_err() {
            panic!("no process ids in:\n{}", screen.join("\n"));
        }
    }
}

fn is_running(pid: u32) -> bool {
    let output = Command::new("tasklist")
        .args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")])
        .output()
        .unwrap_or_else(|error| panic!("could not run tasklist: {error}"));
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
}
