//! Runs a command in `pwsh` through ConPTY, without a window, and saves the raw bytes received.
//!
//! ```sh
//! cargo run -p threeterm-engine --example conpty_probe -- <output-file> [command]
//! ```
//!
//! The log says which ConPTY was used: `conpty.dll` if it is in `PATH`, otherwise the Windows one.

use std::error::Error;
use std::io::{Read, Write};
use std::thread;
use std::time::{Duration, Instant};

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::tty::{self, ChildEvent, EventedPty, EventedReadWrite, Options, Shell};

const DEFAULT_COMMAND: &str = "Write-Output 'threeterm-probe'";
/// PSReadLine works without a profile too: keep the user's history out of the capture, and the
/// probe's commands out of the history.
const SETUP: &str = "Set-PSReadLineOption -HistorySaveStyle SaveNothing -PredictionSource None";
const TIMEOUT: Duration = Duration::from_secs(20);
/// How long the output must stay silent after the shell exits to consider it complete.
const QUIET: Duration = Duration::from_millis(500);
const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Questions a terminal must answer, or the other side may wait for them, and our replies.
const QUERIES: [(&[u8], &[u8]); 5] = [
    // Cursor position: always the top left corner, since there is no grid here.
    (b"\x1b[6n", b"\x1b[1;1R"),
    // Device attributes: a VT220 with color.
    (b"\x1b[c", b"\x1b[?62;22c"),
    // Kitty keyboard flags: only "disambiguate escape codes" is on.
    (b"\x1b[?u", b"\x1b[?1u"),
    // Synchronized output: supported, currently off.
    (b"\x1b[?2026$p", b"\x1b[?2026;2$y"),
    // Not a real query: `conpty_sequences.ps1` prints it to receive Shift+Enter as Kitty sends it.
    (b"[send shift+enter]", b"\x1b[13;2u"),
];

fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();

    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or("usage: conpty_probe <output-file> [command]")?;
    let command = args.next().unwrap_or_else(|| DEFAULT_COMMAND.to_owned());

    let (output, exited) = run(&command)?;
    // Save before reporting a timeout: the partial output is what explains it.
    std::fs::write(&path, &output)?;
    println!("{} bytes saved to {path}", output.len());

    if !exited {
        return Err("the shell did not exit in time".into());
    }
    Ok(())
}

/// Returns the bytes received and whether the shell exited before the timeout.
fn run(command: &str) -> std::io::Result<(Vec<u8>, bool)> {
    let options = Options {
        // No profile, so the output does not depend on the user's prompt.
        shell: Some(Shell::new(
            "pwsh".to_owned(),
            ["-NoLogo", "-NoProfile", "-NoExit", "-Command", SETUP]
                .map(str::to_owned)
                .to_vec(),
        )),
        ..Options::default()
    };
    let size = WindowSize {
        num_lines: 30,
        num_cols: 120,
        cell_width: 8,
        cell_height: 16,
    };
    let mut pty = tty::new(&options, size, 0)?;
    // A single line, so no pending `exit` reaches a command that reads the keyboard.
    pty.writer()
        .write_all(format!("{command}; exit\r").as_bytes())?;

    let started = Instant::now();
    let mut last_read = started;
    let mut exited = false;
    let mut output = Vec::new();
    let mut answered = [0; QUERIES.len()];
    let mut buffer = [0; 4096];

    while started.elapsed() < TIMEOUT {
        // This reader never blocks: zero means "nothing yet", not end of file.
        let count = pty.reader().read(&mut buffer)?;
        if count > 0 {
            output.extend_from_slice(&buffer[..count]);
            last_read = Instant::now();
            let replies = pending_replies(&output, &mut answered);
            pty.writer().write_all(&replies)?;
            continue;
        }

        // Once the shell is gone this reports the exit on every call, so only the first one counts.
        if !exited && let Some(ChildEvent::Exited(_)) = pty.next_child_event() {
            exited = true;
            last_read = Instant::now();
        }
        if exited && last_read.elapsed() >= QUIET {
            break;
        }
        thread::sleep(POLL_INTERVAL);
    }

    Ok((output, exited))
}

/// Replies to the queries in `output` that `answered` does not count yet.
// shortcut: rescans the whole output so split queries are found, fine for a short probe only.
fn pending_replies(output: &[u8], answered: &mut [usize; QUERIES.len()]) -> Vec<u8> {
    let mut replies = Vec::new();
    for ((query, reply), answered) in QUERIES.iter().zip(answered) {
        let seen = output
            .windows(query.len())
            .filter(|window| window == query)
            .count();
        replies.extend(reply.repeat(seen - *answered));
        *answered = seen;
    }
    replies
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_split_across_reads_is_answered_once() {
        let mut answered = [0; QUERIES.len()];

        assert!(pending_replies(b"text\x1b[6", &mut answered).is_empty());
        assert_eq!(pending_replies(b"text\x1b[6n", &mut answered), b"\x1b[1;1R");
        assert!(pending_replies(b"text\x1b[6n more", &mut answered).is_empty());
    }
}
