# ConPTY: Windows' own or Windows Terminal's

On Windows, every byte between the shell and ThreeTerm goes through ConPTY. There are two versions to
choose from, and they do not treat the sequences ThreeTerm depends on in the same way.

**Decision (2026-12-28): ship Windows Terminal's `conpty.dll`.** The system version is only the fallback.

## What was tested

Measured on 2026-12-28, on Windows build 10.0.26300, with PowerShell 7.6.11 and `alacritty_terminal` 0.26.0.

| Name here | What it is                                                                                    |
| --------- | --------------------------------------------------------------------------------------------- |
| System    | The ConPTY built into Windows, used when no `conpty.dll` is found                             |
| DLL       | `conpty.dll` and `OpenConsole.exe` from `Microsoft.Windows.Console.ConPTY` 1.25.261218001 (MIT) |

## Results

"In place" means the sequence arrives between the same characters the program wrote around it.

| Sequence                                   | System                                       | DLL      |
| ------------------------------------------ | -------------------------------------------- | -------- |
| OSC 7 (directory)                          | Arrives, before its text                     | In place |
| OSC 133 (commands)                         | In place in this test, but see below         | In place |
| OSC 7501 (agent status)                    | Arrives, out of place                        | In place |
| OSC 9, 777 (notifications), 52 (clipboard) | Arrive, out of place                         | In place |
| Kitty keyboard: enable, disable            | Arrive, out of place                         | In place |
| Kitty keyboard: query                      | Arrives out of place; our reply gets back    | In place; our reply gets back |
| `Shift+Enter` as `ESC[13;2u`               | Reaches the program                          | Reaches the program |
| Synchronized output (`?2026h` … `?2026l`)  | Both marks arrive together, without the frame | In place, around the frame |
| Synchronized output: query                 | Never arrives: ConPTY answers "not recognized" | Arrives; our reply gets back |

Nothing is lost except the last query. The problem with the system version is the **order**: it forwards
these sequences at once and draws the text later. The program wrote one sequence per line, and this
arrived (shortened):

```text
System  <osc133>ESC]133;A  ESC]7501;probe  ESC]9;probe  …  ESC[?2026h ESC[?2026l  ESC[?u</osc133>
        <osc7501></osc7501>
        <sync>frame</sync>

DLL     <osc133>ESC]133;A</osc133>
        <osc7501>ESC]7501;probe</osc7501>
        <sync>ESC[?2026hframeESC[?2026l</sync>
```

OSC 133 only looks right on the system version because that is where the text happened to be up to when
the batch arrived.

## What it means for ThreeTerm

- **Commands (phase 7).** We locate an OSC 133 mark by feeding the engine up to that byte and reading the
  cursor. That needs the order to be right, so it is unreliable with the system version.
- **Synchronized output (phase 6).** With the system version, programs are told it is not supported, and
  the marks do not wrap the frame anyway.
- **Kitty keyboard, agent status and notifications (phase 6).** They do not depend on the position, so
  either version works.

## Costs of the DLL

- Two more files, 1.2 MB in total for x64, next to `3term.exe` and in the installer. Updating them is on us.
- They are not in Git: `scripts/fetch-conpty.ps1` downloads them once per clone, and the build copies them
  next to the binary (see below).
- `alacritty_terminal` loads `conpty.dll` by name, from any folder Windows searches, and falls back to the
  system version without failing. The log says which one is in use. Shipping it next to the binary, which
  is searched first, avoids loading someone else's copy.
- At startup it asks `ESC[c` (device attributes). Leaving it unanswered caused no noticeable delay here, but
  the engine should answer anyway.

## Getting the DLL

```powershell
./scripts/fetch-conpty.ps1
```

It downloads the pinned version from NuGet, checks its SHA-256 and leaves both files in `vendor/conpty`, which
Git ignores. `crates/threeterm-engine/build.rs` copies them to `target/debug` or `target/release` on every
build that needs it. If they are missing, the build warns and ThreeTerm uses the system version.

Only x64 is covered. The installer will have to include both files and their MIT license.

## Not tested

Resizing, large outputs, performance, other Windows versions, and real programs such as `nvim`, Claude Code
or OpenCode. OSC 7501 was sent with a made-up payload: only whether it gets through was checked.

## How to repeat it

Get the DLL as explained above. Then, from the root of the repository:

```powershell
$script = Resolve-Path crates/threeterm-engine/examples/conpty_sequences.ps1

# DLL: `cargo run` adds target\debug, where the DLL is, to the search path
cargo run -p threeterm-engine --example conpty_probe -- "$env:TEMP\dll.bin" "& '$script'"

# System: without Cargo, the example does not find the DLL
target\debug\examples\conpty_probe.exe "$env:TEMP\system.bin" "& '$script'"

# Show the escape characters
(Get-Content -Raw "$env:TEMP\dll.bin").Replace("`e", 'ESC')
```

Check the log of each run: it must say `Using conpty.dll for pseudoconsole` for the DLL and
`Using Windows API for pseudoconsole` for the system version. If the DLL is not found, the system one is used
without any error.
