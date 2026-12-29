# ThreeTerm (3Term): a personal terminal in Rust

A minimalist, fast and lightweight terminal for personal use. Windows first; macOS and Linux later.
It has two goals: **use it daily** instead of Warp, and **learn Rust** by building it.

**Current phase: 2** (0 of 4 tasks done; next: `config.toml`). Phase 1 was approved on 2026-12-28; its release, `0.1.0`, is
still to be published by the user. Update the progress after each task, and the phase number only after user approves the phase.

## Naming

| Where                                                             | Name              |
| ----------------------------------------------------------------- | ----------------- |
| Product name, window title, `TERM_PROGRAM`, Windows config folder | `ThreeTerm`       |
| Short name in tight spaces and the command to launch it           | `3Term` / `3term` |
| Crates, Rust identifiers, macOS and Linux config folder           | `threeterm`       |

Cargo rejects package names that start with a digit, so `3term` is only the name of the binary.

## Mandatory rules

1. **Never commit without approval.** Do not run `git add`, `commit`, `push`, `merge`, `rebase`, `reset`, `tag` or `stash` until user has reviewed the code and explicitly tells you to commit. "Looks good" or "continue" is not that approval. Each approval covers a single commit.
2. **Never include `Co-Authored-By`**: lines or any mention of Claude, Anthropic, or AI in commits or PRs.
3. **One phase at a time.** Within it, one task at a time. Do not start work from future phases.
4. **Plan before code.** When starting a task, say which files you will touch and why. Wait for approval if it changes the architecture.
5. **Ask before adding dependencies.** State what it is for, what the alternative is and how much it weighs.
6. **Do not invent APIs.** GPUI changes often. When in doubt, read the source in `~/.cargo/registry/src/` or on docs.rs, for the pinned version.
7. **Do not claim something was tested if you did not run it.** User verifies anything visual: give him the exact steps.
8. **Talk to User in Spanish.** Code, comments, documentation and commit messages are in English.

### When you finish each task

Stop and report using /ponytail, in a few lines:

- Files changed and what each change does.
- Results of `fmt`, `clippy` and `test`.
- Steps to try it by hand.
- **Rust in this task:** one or two concepts used, pointing to where they appear in the code.
- A proposed commit message, without running it.

## Stack

| Piece                   | Choice                                                                                                                       |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Rust                    | stable **1.100 or later** (`gpui` 0.3.0 does not compile on earlier versions), 2024 edition, pinned in `rust-toolchain.toml` |
| Window, UI and GPU      | `gpui` 0.3.0 + `gpui_platform` 0.3.0                                                                                         |
| VT parser, grid and PTY | `alacritty_terminal` 0.26.0                                                                                                  |
| Configuration           | `toml` + `serde`, reloaded with `notify`                                                                                     |
| Errors and logging      | `thiserror` in libraries, `anyhow` in the app, `tracing`                                                                     |

Pin `gpui`, `gpui_platform` and `alacritty_terminal` to exact versions (`=0.3.0`). Upgrading them is a task of its own.
Do not use `gpui-component`, Electron, webviews or an additional async runtime: GPUI already ships executors.

## Architecture

```text
shell (pwsh / zsh / bash)
   ↕ bytes
PTY (ConPTY on Windows, Unix PTY on macOS and Linux)
   ↕ bytes
reader thread ── OSC scanner ──→ events: directory, commands, notifications, agent status
   ↓ bytes
engine (TerminalEngine trait) → grid + scrollback
   ↓ snapshot
GPUI app: tabs → panes → element that draws the grid
```

```text
crates/
  threeterm-core/     own types, traits, pane tree, OSC scanner. No GPUI, no alacritty
  threeterm-engine/   implements TerminalEngine with alacritty_terminal; opens the PTY
  threeterm-config/   config.toml, themes, key bindings
  threeterm-shell/    shell integration, history, suggestions (created in phase 7)
  threeterm/          the app, `3term` binary: GPUI, window, input, rendering
assets/               bundled themes and shell integration scripts
docs/                 decisions and findings (docs/conpty.md, docs/performance.md)
```

Create each crate when it is needed, not before.

### Boundaries that must not be broken

- `alacritty_terminal` is imported only in `threeterm-engine`. None of its types leave that crate, so it can be replaced by our own engine in phase 10.
- `gpui` is imported only in `threeterm`.
- `threeterm-core` compiles and is tested without a window, a GPU or a shell.
- Platform-specific code lives in `windows.rs`, `macos.rs` and `linux.rs` modules, not in scattered `cfg` attributes.

### Technical decisions

- **Our own OSC scanner.** `alacritty_terminal` discards OSC 7, 9, 133, 777 and 7501. The scanner reads the bytes before the engine does and must tolerate sequences split across two reads. To locate a mark, feed the engine up to that byte and then read the cursor.
- **ConPTY.** Ship Windows Terminal's `conpty.dll` and `OpenConsole.exe` next to the binary: the ConPTY built into Windows delivers OSC sequences out of order with the text. `alacritty_terminal` falls back to it silently if the files are missing. See `docs/conpty.md`.
- **Reader loop.** Phase 1 uses the `EventLoop` of `alacritty_terminal`, hidden in `threeterm-engine`. It cannot stop at a
  given byte, so the OSC scanner (phases 6 and 7) needs our own loop.
- **Threads.** One reader thread per pane. The UI thread never reads from the PTY or waits for the shell. The grid lock is held only while copying the snapshot.
- **Rendering.** Coalesce output and draw at most once per frame. Reuse unchanged lines. Draw nothing when idle; cursor blinking is off by default.
- **Panes.** A binary tree: each node is a pane or a split with a direction and a ratio. It is pure logic in `threeterm-core`, with tests.
- **Shell environment.** `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=ThreeTerm`.

## Interface

Minimalist: content comes first. No sidebar, login, telemetry, built-in AI or welcome screen.

- **Tabs:** a single thin row integrated into the title bar. Hidden when there is only one tab, but there is always room to drag the window and reach its buttons.
- **Panes:** 1 px separator. The active pane has a subtle accent and the others are slightly dimmed.
- **Agent status:** a dot on the tab (working, waiting for you, done). Color must not be the only signal.
- **Animations:** none that delay input.

### Default key bindings (all configurable)

| Action                   | Windows and Linux               |
| ------------------------ | ------------------------------- |
| New tab / close pane     | `Ctrl+Shift+T` / `Ctrl+Shift+W` |
| Next / previous tab      | `Ctrl+Tab` / `Ctrl+Shift+Tab`   |
| Split right / down       | `Alt+Shift+L` / `Alt+Shift+J`   |
| Move focus between panes | `Alt+h/j/k/l`                   |
| Maximize or restore pane | `Alt+z`                         |
| Enter normal mode (vim)  | `Ctrl+Shift+Space`              |
| Search                   | `Ctrl+Shift+F`                  |
| Copy / paste             | `Ctrl+Shift+C` / `Ctrl+Shift+V` |

- **Do not use `Ctrl+h/j/k/l` or `Esc` as global shortcuts.** The shell, vim and Claude Code need them (`Ctrl+J` inserts a newline in Claude Code).
- `Ctrl+C` copies if there is a selection; otherwise it sends the interrupt.
- **Spanish keyboard:** `AltGr` arrives as `Ctrl+Alt` on Windows. `@ \ { } [ ] ~` and dead-key accents must be typed correctly and never trigger a shortcut.

### Normal mode (vim)

Moves through the scrollback without sending anything to the shell: `h j k l`, `w b e`, `0 ^ $`, `gg G`, `Ctrl+u/d`, `/ ? n N`, `v V Ctrl+v`, `y`, and `i` or `Esc` to leave. `[[` and `]]` jump between commands from phase 7 on. A discreet indicator shows the mode.
Build on the vi mode and search that `alacritty_terminal` already provides, exposed through the trait.

### Mouse

- Drag to select, double click for a word, triple click for a line and `Alt` for a block.
- Wheel for scrollback, click to focus a pane, drag the separator, middle click to close a tab.
- `Ctrl+click` opens links. Only `http`, `https` and `file`.
- If the program requests the mouse (vim, OpenCode), it receives the events. `Shift` forces the terminal's own selection.

## Configuration and themes

- Windows: `%APPDATA%\ThreeTerm\config.toml`. macOS and Linux: `~/.config/threeterm/config.toml`. User themes go in `themes/`, next to it.
- Changes apply on save, without restarting. An error keeps the last valid configuration and shows the line and cause.
- A theme defines: background, text, cursor, selection, accent, border, tabs and the 16 ANSI colors. No color is hardcoded in the app.
- Bundled themes: Tokyo Night Storm (default), Catppuccin Mocha and a light one.

```toml
theme = "tokyo-night-storm"

[font]
family = "Hack Nerd Font"
fallback = ["CaskaydiaCove Nerd Font", "Cascadia Mono"]
size = 13.0
ligatures = false

[shell]
windows = "pwsh"
macos = "zsh"
linux = "bash"

[window]
padding = 8
hide_single_tab = true

[keys]
"alt-h" = "focus_left"
```

## Performance targets

Measure them in `--release` and record them in `docs/performance.md`. These are initial targets, adjustable with real data.

- Window visible in under 200 ms, without waiting for the shell.
- No frames drawn when idle.
- Huge output does not freeze the UI: `Ctrl+C` and tab switching keep responding.
- Scrollback limited by configuration (10,000 lines by default).
- Compare against Alacritty and Warp on the same machine.
- First data (2026-12-28, `--release`): the window takes 440 to 490 ms, about 300 of them GPUI starting the GPU. To be
  handled in phase 8.

## Security

Program output is untrusted: running `cat` on a file can emit malicious sequences.

- OSC 52: allow writing to the clipboard, never reading it.
- Paste: use bracketed paste, strip the sequences that would close it from the text, and warn when there are several lines and the program does not support it.
- Limit the size of titles, notifications and OSC sequences, and strip their control characters.
- Suggestion history stays local. Do not store commands that start with a space.

## Code

- Identifiers, comments and documentation in English. Comment the why, not the what.
- No `unwrap()` or `expect()` outside tests, except for invariants explained in a comment.
- `unsafe` only in platform code, with a `// SAFETY:` comment.
- Prefer clear code over clever code: User is learning Rust and comes from TypeScript.
- Every bug fix in `threeterm-core`, `threeterm-engine` or `threeterm-config` includes a test that failed before it.

```sh
./scripts/fetch-conpty.ps1   # once per clone, on Windows: see docs/conpty.md
cargo run -p threeterm
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Versioning and releases

ThreeTerm follows SemVer. The version changes only when publishing a release, not on every commit.

| Change                                             | Bump                                | Example       |
| -------------------------------------------------- | ----------------------------------- | ------------- |
| Bug fixes only                                     | `patch`                             | 0.4.0 → 0.4.1 |
| New features                                       | `minor`                             | 0.4.1 → 0.5.0 |
| Breaking changes to config, themes or key bindings | `minor` before 1.0.0, `major` after | 1.2.0 → 2.0.0 |

Completing phase N (1 to 7) publishes `0.N.0`. Completing phase 8 publishes `1.0.0`.

### Rules

- The version lives only in `[workspace.package]` in the root `Cargo.toml`. Every crate uses `version.workspace = true`.
- The app reads it with `env!("CARGO_PKG_VERSION")` and prints it with `3term --version`. Never hardcode it.
- **Agents never publish.** Do not change the version, create tags or run `cargo release --execute`. User does it.
- When a phase is approved, propose the bump and explain why.
- **Remind User about releases.** When a phase is approved, or afeter a commit that leaves a `feat` or an important `fix` unreleased since the last tag, tell him in one or two lines: the suggested bump, why, and the exact commands to run. Do not repeat the reminder if he decides to wait.
- Phase 0 has no release. The first one is `0.1.0`, at the end of phase 1, published with `cargo release --workspace --execute` (no bump level).

### Commit messages

Use Conventional Commits, in English: `type(scope): description`.

- Types: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`.
- Scopes: `core`, `engine`, `config`, `shell`, `app`.
- Mark breaking changes with `!`: `feat(config)!: rename theme keys`.
- Never add a `Co-Authored-By` line.

### Release step (User only)

Tools: `cargo-release`, `git-cliff` and `dist`. Set up `dist` at the end of phase 4, with `.msi` and `.zip` for Windows.

1. `fmt`, `clippy` and `test` pass, and the working tree is clean.
2. Generate the changelog, review it and commit it: `git cliff --tag vX.Y.Z -o CHANGELOG.md`
3. Dry run: `cargo release <patch|minor|major> --workspace`
4. Publish: `cargo release <patch|minor|major> --workspace --execute`
5. GitHub Actions builds the installers from the `vX.Y.Z` tag.
6. Install the `.msi` over the previous version and check `3term --version`.

## Phases

A phase ends when its criteria are met **and User approves it**.

### Phase 0: Foundation and ConPTY test

- [x] Workspace, pinned versions, lints, `.gitignore` and `tracing`.
- [x] Empty GPUI window that logs its startup time.
- [x] Windowless test: open `pwsh`, send a command and save the bytes received.
- [x] `docs/conpty.md`: which sequences get through the system ConPTY and which through Windows Terminal's `conpty.dll` (OSC 7, 133 and 7501, Kitty keyboard, synchronized output).
- [x] Shared workspace version, `[workspace.metadata.release]` in `Cargo.toml` and `3term --version`.

**Done when:** the window opens and the ConPTY to use has been decided.
**Rust:** modules, crates, `Result`, processes and threads.

### Phase 1: Usable terminal (approved)

- [x] `TerminalEngine` in `threeterm-core` and its implementation in `threeterm-engine`.
- [x] Grid rendering: 16, 256 and 24-bit color, bold, italic, underline, cursor and double-width characters.
- [x] Full keyboard, including Spanish. Copy and paste. Resizing.
- [x] Clean shutdown: no orphan processes left behind.

**Done when:** `git log`, `nvim` and `cargo build` work well, and `ñ á @ { } \` can be typed.
**Rust:** ownership, traits, enums, `match`, channels and `Mutex`.

### Phase 2: Configuration, fonts and themes

Starting point, left by phase 1 (`grep -rn "shortcut:" crates scripts` lists every known limit):

- Fixed values to move to the configuration: theme and font in `crates/threeterm/src/theme.rs`; shell, padding and key
  bindings in `crates/threeterm/src/terminal_view.rs`. The scrollback size is still the default of `alacritty_terminal`.
- The engine does not answer programs that ask for the theme colors (OSC 10 and 11): it needs the theme first.
- Lines made of box-drawing characters show small gaps between cells.

- [ ] `config.toml` with defaults, validation and hot reload.
- [ ] Nerd Fonts, fallback fonts, emoji and font size changes.
- [ ] Box-drawing and block characters drawn without gaps between cells.
- [ ] Bundled themes and user themes.

**Done when:** oh-my-posh and Terminal-Icons look right, and changing the theme shows on save.
**Rust:** `serde`, `Option`, `Default` and errors with `thiserror`.

### Phase 3: Mouse and scrollback

- [ ] Selection, wheel, links and a discreet scrollbar.
- [ ] Mouse forwarded to programs that request it, and `Shift` to force selection.

**Done when:** text can be selected and copied from the scrollback, and the mouse works inside OpenCode.
**Rust:** iterators, ranges and state machines.

### Phase 4: Tabs and panes

- [ ] Pane tree in `threeterm-core`, with tests.
- [ ] Split, focus, resize, maximize and close, with keyboard and mouse.
- [ ] Tabs: create, close, reorder and rename. New panes open in the same directory when it is known.
- [ ] Confirm before closing a pane with an active process.

**Done when:** a full day of work is possible without opening Warp.
**Rust:** `Box`, recursive types and mutable borrows.

### Phase 5: Vim mode and search

- [ ] Motions, visual selection and copy.
- [ ] Search with highlighting in the scrollback.

**Done when:** an error can be copied from the scrollback without touching the mouse.
**Rust:** advanced patterns and `newtype`.

### Phase 6: Claude Code and OpenCode

- [ ] Kitty keyboard enabled (`kitty_keyboard` is off by default in `alacritty_terminal`): `Shift+Enter` inserts a newline.
- [ ] Flicker-free synchronized output and OSC 52 writes.
- [ ] Per-session status with OSC 7501. Read the current specification before implementing it.
- [ ] System notification on bell, OSC 9 and OSC 777, only if the pane is not visible.
- [ ] Open Claude Code or OpenCode in a side pane with a shortcut.

**Done when:** two agents run in parallel and it is clear which one is waiting for an answer without opening each one.
**Rust:** parsers, `&[u8]` and lifetimes.

### Phase 7: Shell integration and suggestions

- [ ] Scripts for PowerShell 7, zsh and bash that emit OSC 7 and OSC 133, without breaking oh-my-posh.
- [ ] Lightweight blocks: jump between commands, copy output, see exit code and duration.
- [ ] Suggestions by history, directory and frequency; then `git`, `npm` and `cargo`.
- [ ] Avoid duplicate ghost text: PSReadLine already suggests inline, so only one of them can be active.

**Done when:** suggestions appear without delaying typing, and never inside vim or an agent.
**Rust:** `HashMap`, sorting, closures and background tasks.

### Phase 8: Polish and Windows release

- [ ] Measure against the targets and fix using profiler data.
- [ ] Restore tabs, panes and directories on launch.
- [ ] Command palette, icon and an installer or `.zip`.

**Done when:** the targets are met and it has been the main terminal for two weeks.
**Rust:** profiling, allocations and `release` profiles.

### Phase 9: macOS and Linux

- [ ] CI that builds and tests on all three systems. Worth enabling earlier if the repository is on GitHub.
- [ ] macOS: `zsh`, `Cmd` shortcuts, `Option` as `Alt` and the native title bar.
- [ ] Linux: `bash` and `zsh`, Wayland and X11.

**Done when:** phases 1 to 7 work on all three systems.
**Rust:** conditional compilation.

### Phase 10: Our own engine

- [ ] VT parser, grid, scrollback and line reflow, behind the same `TerminalEngine`.
- [ ] Differential tests: the same bytes in both engines must produce the same grid.
- [ ] Parser fuzzing.

**Done when:** our engine replaces the other one with no changes in `threeterm`.
