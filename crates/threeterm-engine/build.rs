//! Copies Windows Terminal's ConPTY next to the binaries, where Windows looks for it first.
//!
//! The files come from `scripts/fetch-conpty.ps1`. Without them the build still works, and the
//! ConPTY built into Windows is used instead. See `docs/conpty.md`.

use std::error::Error;
use std::path::PathBuf;
use std::{env, fs};

const FILES: [&str; 2] = ["conpty.dll", "OpenConsole.exe"];

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");

    // shortcut: x64 only, extend it when `fetch-conpty.ps1` downloads the arm64 files.
    if env::var("CARGO_CFG_TARGET_OS")? != "windows"
        || env::var("CARGO_CFG_TARGET_ARCH")? != "x86_64"
    {
        return Ok(());
    }

    let source = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("../../vendor/conpty");
    // Cargo does not expose the folder of the final binary: it is the parent of `build`, which
    // contains `OUT_DIR`.
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);
    let destination = out_dir
        .ancestors()
        .find(|path| path.ends_with("build"))
        .and_then(|build| build.parent())
        .ok_or("OUT_DIR is not inside a `build` folder")?;

    for file in FILES {
        let from = source.join(file);
        let to = destination.join(file);
        // Watching the copy too restores it if someone deletes it.
        println!("cargo::rerun-if-changed={}", from.display());
        println!("cargo::rerun-if-changed={}", to.display());

        if !from.exists() {
            println!("cargo::warning={file} is missing: run scripts/fetch-conpty.ps1");
        } else if let Err(error) = fs::copy(&from, &to) {
            // Most likely a running ThreeTerm has it open: not a reason to stop the build.
            println!("cargo::warning=could not copy {file}: {error}");
        }
    }
    Ok(())
}
