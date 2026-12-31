# SUTRA Roadmap

This roadmap tracks SUTRA's phased development from initial foundation to a full cross-platform developer environment. Future milestones are planned and not yet implemented.

---

## Milestone 1: Foundation (Completed)
- [x] Establish repository structure and project documentation (`ARCHITECTURE.md`, `ROADMAP.md`, `CHANGELOG.md`, `AGENTS.md`, `README.md`)
- [x] Configure Tauri 2 + Rust + React + TypeScript + Vite + npm
- [x] Establish reusable CSS design tokens and minimal responsive shell
- [x] Implement `get_app_info` Tauri command to verify Rust-to-React IPC
- [x] Display SUTRA branding and clean welcome screen with verified runtime info

## Milestone 2: Editor Engine (Completed)
- [x] Integrate modular CodeMirror 6 editing engine (`src/components/editor/`, `src/features/editor/`)
- [x] Multi-document tab model, dirty-state tracking, per-tab state preservation, and unsaved-change protection
- [x] Lazy-loaded language registry across 24+ prioritized languages and special filenames
- [x] Controlled Rust filesystem boundary (`open_file`, `read_file`, `save_file`, `save_file_as`) with native dialogs
- [x] SUTRA Light and SUTRA Dark themes, Lucide interface icons, and SUTRA file icon registry
- [x] Editor toolbar, live status bar, empty state, and cross-platform keyboard shortcuts

## Milestone 3: Workspace & Project Management (Completed)
- [x] Implement `src-tauri/src/workspace/`, `src-tauri/src/filesystem/` (`directory.rs`, `ops.rs`, `path_guard.rs`, `reveal.rs`), and `src-tauri/src/storage/` (SQLite persistence + versioned migrations)
- [x] Single-folder workspace opening/closing, recent workspaces, startup restoration, and graceful missing-workspace handling
- [x] Slim Activity Bar + collapsible, resizable Explorer sidebar with lazy-loaded directory tree, sorting, hidden-files toggle, and SUTRA file/folder icons
- [x] VS Code-style preview tabs integrated into `editorReducer`, contextual create/rename/Trash-delete/reveal/copy-path operations, and `notify`-backed filesystem watching with external modify/delete/rename reconciliation
- [x] Fast workspace file search and content search (`src-tauri/src/workspace/search.rs`, `WorkspaceSearchSidebar.tsx`, and Quick Palette `Ctrl+P` / `Ctrl+Shift+P` / `Ctrl+G`)

## Milestone 4: Integrated Terminal and Git Integration (Completed)
- [x] Cross-platform PTY management in `src-tauri/src/terminal/` (`portable-pty`), shell discovery (`shells.rs`), and SQLite terminal/panel persistence (schema v2)
- [x] Dockable panel infrastructure (`Terminal`, `Output`, `Problems`, `Debug Console`) with bottom/left/right docking, resizing, and xterm.js multi-tab terminals
- [x] Native Git integration in `src-tauri/src/git/` with Source Control sidebar, porcelain-v2 status, Inline/Side-by-Side Diff, hunk staging, commit composer, branch manager, visual merge conflict editor, paginated commit graph, and cancellable background remote operations

## Emergency Features A & B (Completed)
- [x] Explorer Pinned Folders (`MIGRATION_V3`) with ordered navigation tabs, per-view independent expansion & scroll persistence, context menus (`Pin Folder` / `Unpin Folder`), and external deletion/rename reconciliation
- [x] Lazy-loaded Native Jupyter Notebook Editor (`.ipynb`) preserving full `nbformat` metadata/outputs, Markdown & sanitized HTML/table/image rendering, and cross-platform Jupyter kernel discovery + `jupyter_client` ZMQ execution/interrupt/restart

## Milestone 5: Language Intelligence (LSP) (Completed)
- [x] Rust-managed LSP JSON-RPC client lifecycle, cross-platform discovery & executable validation for Python, JS/TS, HTML, CSS, JSON, Rust, C/C++, and Java in `src-tauri/src/language/`
- [x] Incremental document sync, diagnostics + `Problems` panel, completion, hover, semantic tokens, Go to Definition/References/Symbols, multi-file Rename (`WorkspaceEdit`), Code Actions, formatting, and Settings LSP configuration

## Remote Compute Integration — Kaggle & Remote Jupyter (Implemented)
- [x] Pluggable notebook `RuntimeProvider` registry (`local`, `kaggle`, `jupyter`) preserving local notebook workflows
- [x] Rust HTTPS/WSS Jupyter REST + WebSocket (`channels`) client in `src-tauri/src/notebook/remote/` with OS keyring credential storage and secret redaction
- [x] Kaggle VS Code-Compatible URL connection modal, live GPU/CUDA/RAM/Python inspection, and toolbar Runtime Pill
- [x] SHA-256 incremental local-to-remote sync (exclusions, sensitive-file confirmations, cancellation/retry) and streamed remote-to-local artifact retrieval (`outputs/`, SHA-256 verification, conflict policies)
- [x] SQLite v4/v5 persistence (`remote_compute_profiles`, `remote_sync_configs`, `remote_notebook_bindings`, `trusted_local_roots`, `remote_path_mappings`) and non-destructive disconnect/reconnect lifecycle
- [x] Transparent Local Path Access (`path_transform.rs`, `path_resolver.rs`): lexical Python path resolution & ephemeral remote rewriting preserving `.ipynb` source, trusted external folder approvals, SHA-256 incremental auto-sync, compact toolbar sync details, and post-execution artifact retrieval

## SUTRA AI Agent — Gemini 4 Neon (M1–M6) (Completed)
- [x] `AiModelProvider` boundary and Gemini Interactions API SSE client (`gemini-4-neon`, thinking levels `low`/`medium`/`high`/`xhigh`, `previous_interaction_id`, OS keyring credentials)
- [x] SQLite v6 schema (`ai_conversations`, `ai_messages`, `ai_tasks`, `ai_task_steps`, `ai_tool_calls`, `ai_approval_requests`, `ai_permission_rules`, `ai_workspace_roots`, `ai_change_journal`, `ai_usage_records`)
- [x] Budgeted workspace context retrieval, central typed Rust tool registry, Balanced Autonomy enforcement, and sensitive-file/path guards
- [x] Diff-based file edits with SHA-256 stale detection, OS Trash deletion, reversible Change Journal, and PTY command execution runner
- [x] Dockable & expanded 3-column SUTRA Agent Workspace UI (Conversation, Plan/Timeline/Terminal, Inline/Side-by-Side Diff Approvals, Journal Undo, and Settings)
- [x] Direct CodeMirror 6 Editor Interaction (`insert_at_cursor`, `replace_selection`, `edit_active_file`, `create_editor_content`) with live unsaved buffer telemetry, one-time explicit prompt scoping, Ctrl+Z undoable transactions, and strict active-workspace confinement with full workspace file/folder tools (`create_directory`, `append_file`, `delete_directory`, `inspect_workspace`, `inspect_directory_tree`, `inspect_file_metadata`, `find_empty_directories`, `find_duplicate_filenames`)

## Milestone 6: Debugging (DAP) (Completed)
- [x] Debug Adapter Protocol client in `src-tauri/src/debugging/` (`protocol.rs`, `registry.rs`, `client.rs`, `manager.rs`) and `src-tauri/src/commands/debugging.rs`
- [x] Breakpoints (interactive CodeMirror gutter + active paused line highlight), call stack, expandable variables, watch expressions, and interactive Debug Console REPL UI (`src/components/debugging/DebugSidebar.tsx`, `src/components/panels/DebugConsolePanel.tsx`, `src/features/debugging/`)

## Milestone 7: Extension Architecture (Completed)
- [x] Defined `packages/plugin-api` (`@sutra/plugin-api`) and `src-tauri/src/extensions/` (`manifest.rs`, `manager.rs`) + `src-tauri/src/commands/extensions.rs`
- [x] Manifest schema validation (`id`, semver, safe relative `main`, allowlisted capabilities), permission model, and lifecycle isolation (`ExtensionHost` disposable cleanup & error containment)
- [x] First-party reference extension (`extensions/sutra-workspace-stats/`) demonstrating controlled `@sutra/plugin-api` boundaries and zero core coupling

## Milestone 8: Advanced Workflows and Product Identity (Next)
- [ ] Custom developer workflows and command orchestration
- [ ] Theme customization, layout presets, and workspace profiles
- [ ] Cross-platform packaging, release automation, and polish across Windows, Linux, and macOS