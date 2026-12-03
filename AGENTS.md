# AGENTS.md — Guidelines for AI Coding Agents

This file defines mandatory engineering rules for AI coding agents working in the SUTRA repository.

## 1. Respect Existing Architecture
- Read `ARCHITECTURE.md` and `ROADMAP.md` before proposing or implementing changes.
- Preserve the strict separation between the React frontend (`src/`) and the Rust native backend (`src-tauri/src/`).
- Never place OS, filesystem, or process-spawning logic directly in React components or hooks; route all native operations through Tauri commands and typed service modules in `src/services/`.
- Respect the hybrid core/extension boundary: core modules must never depend on optional extensions.

## 2. Inspect Before Modifying
- Always inspect existing files, directory structure, and `git status` before editing.
- Do not overwrite existing configuration, documentation, or source files without understanding their purpose.
- Keep refactors focused and avoid creating empty placeholder files or premature abstractions.

## 3. Code Quality and Typing
- **TypeScript:** Use explicit interfaces and strict types; avoid `any` unless strictly unavoidable and justified.
- **Rust:** Keep `src-tauri/src/` modular by domain (`commands/`, `filesystem/`, `workspace/`, etc.). Keep command handlers thin and delegate domain logic cleanly.
- Avoid giant components, monolithic Rust modules, circular dependencies, and duplicated logic.
- Preserve existing comments and docstrings unrelated to your changes.

## 4. Dependencies and Scope
- Do not introduce new npm packages or Rust crates without clear technical justification aligned with `ARCHITECTURE.md` and `ROADMAP.md`.
- Do not modify unrelated files when completing a focused task.
- Maintain cross-platform compatibility (Windows, Linux, macOS); avoid hardcoded Windows-only paths or shell assumptions.

## 5. Verification and Honesty
- Run relevant checks after changes (e.g., `npm run typecheck`, `npm run build`, `cargo check`, `cargo test` when present) and fix any issues introduced.
- Update `ARCHITECTURE.md`, `ROADMAP.md`, `CHANGELOG.md`, or `README.md` whenever architectural decisions, commands, or milestones change.
- **Never claim a feature is implemented or a platform build is verified unless you ran the build/checks and observed them succeed.**
