@AGENTS.md

# Claude Code only

The rules, architecture and phases are in `AGENTS.md`, which OpenCode reads too. Edit that file, not this one.

- Start each phase in plan mode and wait for approval before editing.
- Use the `rust-skills` skill when writing or reviewing Rust, and `gpui-kit` for GPUI mechanics. That skill imports from `gpui_kit::*`; this project uses `gpui::*` directly, without its components.
- If a skill contradicts `AGENTS.md`, `AGENTS.md` wins.
