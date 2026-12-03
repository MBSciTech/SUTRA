# SUTRA Roadmap

This roadmap tracks SUTRA's phased development from initial foundation to a full cross-platform developer environment. Future milestones are planned and not yet implemented.

---

## Milestone 1: Foundation (Current)
- [x] Establish repository structure and project documentation (`ARCHITECTURE.md`, `ROADMAP.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`)
- [x] Configure Tauri 2 + Rust + React + TypeScript + Vite + npm
- [x] Establish reusable CSS design tokens and minimal responsive shell
- [x] Implement `get_app_info` Tauri command to verify Rust-to-React IPC
- [x] Display SUTRA branding and clean welcome screen with verified runtime info

## Milestone 2: Editor Engine
- [ ] Introduce `packages/editor-core` with CodeMirror 6
- [ ] Multi-buffer tab model, dirty state tracking, and basic text editing commands
- [ ] Syntax highlighting, line numbers, selection/cursor telemetry, and keyboard shortcuts
- [ ] Local persistence foundation (evaluate and integrate SQLite schema for app state)

## Milestone 3: Workspace and File Explorer
- [ ] Implement `src-tauri/src/filesystem/` and `src-tauri/src/workspace/`
- [ ] Open folder/workspace dialogs with cross-platform path handling
- [ ] Virtualized file tree explorer and file watching
- [ ] Fast workspace file search and content search

## Milestone 4: Terminal and Git Integration
- [ ] Cross-platform PTY management in `src-tauri/src/terminal/`
- [ ] Integrated terminal panel with multiple sessions
- [ ] Core Git status, diff inspection, staging, and commit workflows

## Milestone 5: Language Intelligence (LSP)
- [ ] Language server lifecycle management in `src-tauri/src/language/`
- [ ] Diagnostics, hover, go-to-definition, and completions wired into the editor

## Milestone 6: Debugging (DAP)
- [ ] Debug Adapter Protocol client in `src-tauri/src/debugging/`
- [ ] Breakpoints, call stack, variables, and debug console UI

## Milestone 7: Extension Architecture
- [ ] Define `packages/plugin-api` and `src-tauri/src/extensions/`
- [ ] Manifest validation, permission model, and extension lifecycle isolation
- [ ] First-party reference extension demonstrating controlled API boundaries

## Milestone 8: Advanced Workflows and Product Identity
- [ ] Custom developer workflows and command orchestration
- [ ] Theme customization, layout presets, and workspace profiles
- [ ] Cross-platform packaging, release automation, and polish across Windows, Linux, and macOS
