# AGENTS.md — Guidelines for AI Coding Agents

This file defines mandatory engineering rules for AI coding agents working in the SUTRA repository.

## 1. Respect Existing Architecture
- Read `ARCHITECTURE.md` and `ROADMAP.md` before proposing or implementing changes.
- Preserve the strict separation between the React frontend (`src/`) and the Rust native backend (`src-tauri/src/`).
- Never place OS, filesystem, or process-spawning logic directly in React components or hooks; route all native operations through Tauri commands and typed service modules in `src/services/`.
- Keep CodeMirror 6 implementation details encapsulated inside `src/features/editor/` and `src/components/editor/Editor.tsx`; use CodeMirror `Compartment`s instead of recreating `EditorView` on state or theme updates.
- Keep language definitions (`src/features/editor/languages/`), theme tokens (`src/themes/`), and file icons (`src/features/editor/icons/`) decoupled from core UI components.
- Respect the hybrid core/extension boundary: core modules must never depend on optional extensions.

## 2. Inspect Before Modifying
- Always inspect existing files, directory structure, and `git status` before editing.
- Do not overwrite existing configuration, documentation, or source files without understanding their purpose.
- Keep refactors focused and avoid creating empty placeholder files or premature abstractions.

## 3. Code Quality and Typing
- **TypeScript:** Use explicit interfaces and strict types; avoid `any` unless strictly unavoidable and justified.
- **Rust:** Keep `src-tauri/src/` modular by domain (`commands/`, `filesystem/`, `workspace/`, `storage/`, `terminal/`, `git/`, `notebook/`, `notebook/remote/`, `language/`, etc.). Keep command handlers thin and delegate domain logic cleanly.
- **Remote Compute Security:** Never persist remote tokens/passwords/API keys in SQLite or `localStorage` (use `credentials.rs` OS keyring store), never weaken HTTPS/WSS or sensitive-file confirmation guards, and always preserve local vs remote provider separation (`src/features/notebook/runtime/`).
- **AI Agent Security & Architecture:** Keep all Gemini Interactions API networking, keyring storage (`src-tauri/src/ai/credentials.rs`), permissions, file patching, and PTY command execution strictly inside `src-tauri/src/ai/`. Never persist `GEMINI_API_KEY` in SQLite or frontend state, never weaken Balanced Autonomy, strict active-workspace confinement (no external root bypass, symlink/junction escapes, or silent overwrites), or sensitive-file exclusions (`.env`, keys, credentials), never allow terminal commands or general code-gen prompts to bypass approval rules, keep CodeMirror editor mutations encapsulated as undoable transactions via `EditorHandle`, never auto-trust Explorer pinned folders for agent access, and preserve the `AiModelProvider` boundary (`src-tauri/src/ai/provider.rs`).
- Avoid giant components, monolithic Rust modules, circular dependencies, and duplicated logic.
- Preserve existing comments and docstrings unrelated to your changes.

## 4. Dependencies and Scope
- Do not introduce new npm packages or Rust crates without clear technical justification aligned with `ARCHITECTURE.md` and `ROADMAP.md`.
- Keep CodeMirror language packages lazy-loaded so startup bundle size remains controlled.
- Do not modify unrelated files when completing a focused task.
- Maintain cross-platform compatibility (Windows, Linux, macOS); avoid hardcoded Windows-only paths or shell assumptions.

## 5. Verification and Honesty
- Run relevant checks after changes (`npm run typecheck`, `npm test`, `npm run build`, `cargo check`, `cargo test`, `cargo clippy -- -D warnings`) and fix any issues introduced.
- Update `ARCHITECTURE.md`, `ROADMAP.md`, `CHANGELOG.md`, or `README.md` whenever architectural decisions, commands, or milestones change.
- **Never claim a feature is implemented or a platform build is verified unless you ran the build/checks and observed them succeed.**
