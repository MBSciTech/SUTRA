# SUTRA Architecture

**SUTRA (सूत्र)** — *The Developer Environment* — is a cross-platform desktop developer environment built on Tauri 2, Rust, React, TypeScript, and Vite.

This document describes SUTRA's system architecture across the completed foundational layer (Milestone 1), CodeMirror 6 editing engine (Milestone 2), workspace/project management layer (Milestone 3), and integrated terminal & native Git subsystems (Milestone 4), along with planned subsystem boundaries for upcoming milestones.

---

## 1. System Architecture Overview

SUTRA separates **native operating-system capabilities** from **UI presentation and editing interaction**:

```text
+-------------------------------------------------------------------+
|                         Frontend (WebView)                        |
|  React + TypeScript + Vite + CodeMirror 6 + xterm.js + CSS Tokens |
|  - Workbench shell, Activity Bar, Dockable Panels & Sidebar       |
|    (src/layouts/, src/components/layout/, src/components/panels/) |
|  - Editor engine, Diff & Merge panes (src/features/editor/)       |
|  - Workspace, Terminal & Git state hooks (src/features/*)         |
|  - Typed IPC & settings services (src/services/)                  |
+---------------------------------+---------------------------------+
                                  |
                      Tauri 2 IPC (Commands / Events)
                      Scoped by src-tauri/capabilities/
                                  |
+---------------------------------v---------------------------------+
|                        Core Native Backend                        |
|  Rust + Tauri 2 (src-tauri/src/)                                  |
|  - Command handlers (commands/app.rs, files.rs, workspace.rs,     |
|    terminal.rs, git.rs)                                           |
|  - Filesystem boundary (filesystem/*)                             |
|  - Workspace state & watcher (workspace/*)                        |
|  - Native PTY & shell discovery (terminal/pty.rs, shells.rs)      |
|  - Native Git CLI engine & coordinator (git/*)                    |
|  - Local SQLite persistence v2 (storage/db.rs, migrations.rs)     |
|  - Planned subsystems: language/, debugging/, extensions/         |
+---------------------------------+---------------------------------+
                                  |
             Controlled Extension API (Planned: Milestone 7)
                                  |
+---------------------------------v---------------------------------+
|                      Optional Extensions (extensions/)            |
|  - Isolated optional tools and workflows                          |
|  - Core has zero dependency on optional extensions                |
+-------------------------------------------------------------------+
```

---

## 2. Technology Stack

| Layer | Technology | Status in Milestone 4 |
| --- | --- | --- |
| Desktop Runtime | Tauri 2 (`tauri-plugin-dialog`) | Implemented |
| Native Backend | Rust (`notify` v9.0, `trash` v5.4, `portable-pty` v0.9) | Implemented |
| Frontend UI | React + TypeScript | Implemented |
| Editor Engine | CodeMirror 6 (`@codemirror/*`) | Implemented |
| Terminal Emulator | xterm.js (`@xterm/xterm`, `@xterm/addon-fit`, `@xterm/addon-web-links`) | Implemented |
| Source Control | Native Git CLI via Rust argument-array runner | Implemented |
| Iconography | Lucide (`lucide-react`) + SUTRA File Icon Registry | Implemented |
| Build & Dev Tooling | Vite + npm + Vitest | Implemented |
| Local Persistence | SQLite (`rusqlite` v0.43, bundled, schema v6) | Implemented |
| Notebook Runtime | Dedicated lazy-loaded Notebook UI + `jupyter_client` ZMQ bridge | Implemented |
| Language Intelligence | Rust-managed JSON-RPC LSP client + CodeMirror LSP Compartment | Implemented |
| Debugging (DAP) | Rust-managed DAP client + Breakpoint Gutter + Call Stack/Variables/REPL | Implemented |
| Extension Architecture | `@sutra/plugin-api` + Rust manifest/permission sandbox + Reference Extension | Implemented |
| AI Coding Agent | Gemini 4 Neon Interactions API + Balanced Autonomy + PTY + Change Journal | Implemented |

---

## 3. CodeMirror 6 Integration & Editor Architecture

### Component & Lifecycle Architecture
- **`src/components/editor/Editor.tsx`** mounts a **single** CodeMirror 6 `EditorView` instance while at least one document is open and destroys it only when all tabs are closed.
- Dynamic configuration (`theme`, `language`, `readOnly`, `tabSize`, `indentUnit`, `wordWrap`) is applied through CodeMirror `Compartment` instances rather than recreating `EditorView`.
- Per-document `EditorState` and scroll offsets are cached in memory by `document.id` so switching tabs preserves cursor positions, multi-cursor selections, folded ranges, scroll positions, and independent undo/redo history. Closed tabs are purged immediately from the cache.
- **`src/features/editor/extensions/createBaseExtensions.ts`** configures core editing extensions: line numbers, active line/gutter highlighting, fold gutter, bracket matching, auto-closing brackets, indentation on input, Tab/Shift+Tab indentation, history (undo/redo), multi-cursor/rectangular selection, selection match highlighting, and the built-in Search & Replace panel.

### UI Components (`src/components/editor/`)
- `Editor.tsx` — CodeMirror 6 host and imperative action bridge (`openFind`, `openReplace`, `undo`, `redo`, `toggleComment`).
- `EditorTabs.tsx` & `EditorContextMenu.tsx` — Scrollable tab bar with file icons, non-color active indicator, unsaved-change indicator, duplicate-filename parent directory disambiguation, middle-click close, and context actions (`Close`, `Close Others`, `Close Saved`, `Close All`).
- `EditorToolbar.tsx` — Minimal action bar (`New`, `Open`, `Save`, `Save As`, `Undo`, `Redo`, `Find`, `Replace`, `Word Wrap`, `Read-Only`, `Theme`).
- `EditorStatusBar.tsx` — Live cursor telemetry (`Ln`, `Col`, multi-cursor count), dirty/saved/read-only state, clickable indentation preset toggle, encoding (`UTF-8`), line ending toggle (`LF` / `CRLF`), language selector, and Milestone 1 backend runtime verification pill.
- `EditorEmptyState.tsx` — Restrained empty-state surface with `New File`, `Open File`, shortcut hints, and verified backend runtime metadata.
- `UnsavedChangesDialog.tsx` — Accessible confirmation modal preventing accidental loss of dirty buffers on close.

---

## 4. Document Lifecycle & State Management

Document state is managed in **`src/features/editor/state/editorReducer.ts`** and coordinated with async file operations in **`src/features/editor/hooks/useEditorWorkspace.ts`**:

- **Single Source of Truth:** `EditorState.documents` stores canonical document metadata (`id`, `name`, `path`, `language`, `content`, `savedContent`, `isDirty`, `isUntitled`, `isPreview`, `isReadOnly`, `encoding`, `lineEnding`, `cursorPosition`, `selectionCount`, `scrollTop`, `scrollLeft`, `externalStatus`, `externalRevision`).
- **Path Deduplication & Preview Tabs:** Opening a file path normalizes slashes and casing (`normalizePathKey`) so already-open files activate their existing tab instead of opening duplicates. Single-clicking a file in Explorer opens or replaces the single clean preview tab (`isPreview`); double-clicking, opening via dialog, or modifying buffer content promotes the tab to permanent.
- **Dirty Tracking:** `isDirty` is derived from `content !== savedContent`, clearing automatically if edits are undone back to `savedContent` or upon successful save.
- **External Change Reconciliation:** Workspace filesystem events (`workspace://fs-changed`) update `externalStatus` (`"ok" | "modified" | "deleted"`) and reconcile open file paths (including files under renamed parent folders). `ExternalChangeBanner.tsx` provides reload, dismiss, and side-by-side Compare Changes controls without overwriting unsaved edits.

---

## 5. Language Registry

**`src/features/editor/languages/languageRegistry.ts`** decouples language support from `Editor.tsx`:

- **Lazy Loading:** Language extensions (`@codemirror/lang-*` and `@codemirror/legacy-modes`) are dynamically imported on demand and cached per language ID so unused grammars stay out of the initial JavaScript bundle.
- **Detection Order:** Special filenames (`Dockerfile`, `Cargo.toml`, `tsconfig.json`, `.bashrc`, etc.) -> lowercase file extension -> `plaintext` fallback.
- **Extensibility:** `registerLanguage()` allows future modules or Milestone 7 extensions to register grammars without touching the core editor component.
- **Scope Note:** Syntax highlighting and basic comment/indentation rules do not imply LSP intelligence; diagnostics, semantic completions, and go-to-definition belong to Milestone 5.

---

## 6. Theme & Icon Architecture

### Two Complete Themes (`src/themes/`)
- **`tokens.css`** defines shared typography (`JetBrains Mono`, `IBM Plex Mono`, `Cascadia Code`, system monospace fallback), spacing, radii, and layout metrics.
- **`light.css` (`[data-theme="light"]`)** and **`dark.css` (`[data-theme="dark"]`)** define deliberate color palettes for both UI chrome and syntax tokens (not naive inversions).
- **`src/features/editor/themes/codemirrorTheme.ts`** binds CodeMirror's theme and `HighlightStyle` directly to CSS custom properties so toggling themes in **`src/services/settings/themeService.ts`** (persisted in `localStorage`) updates React and CodeMirror simultaneously without recreating `EditorView` or losing document state.

### Three-Layer Iconography
1. **Interface Icons:** `lucide-react` (ISC License) with uniform `1.75` stroke weight across toolbar, status bar, and dialogs.
2. **File & Folder Icons:** Inspected *Unfancy File Icons* (VS Code extension combining Lucide, Octicons, and Codicons); rather than coupling to a VS Code extension or mixing icon families, SUTRA owns a dedicated Lucide-based registry in **`src/features/editor/icons/fileIconRegistry.tsx`** supporting extensions, special filenames, language IDs, folder types, and fallbacks.
3. **Brand Identity:** Preserves the Milestone 1 SUTRA thread mark (`SutraThreadMark`).

---

## 7. Workspace, Filesystem Operations & Security Boundary

- **Frontend Services:**
  - `src/services/files/fileService.ts` — Typed IPC wrappers (`openFileDialog`, `readFileFromPath`, `saveFileToPath`, `saveFileAsDialog`). Browser filesystem APIs are never used.
  - `src/services/workspace/workspaceService.ts` & `workspaceTypes.ts` — Typed wrappers for workspace commands and `workspace://fs-changed` / `workspace://watcher-error` listeners.
- **Workbench & Explorer UI (`src/layouts/ShellLayout.tsx`, `src/components/layout/ActivityBar.tsx`, `src/components/workspace/`):**
  - Slim left Activity Bar (`Explorer`, `Settings`, and planned placeholders for `Workspace Search`, `Source Control`, and `Extensions`) paired with a resizable, collapsible Explorer sidebar (`sidebarWidth`, `sidebarVisible`, `Ctrl/Cmd+B`).
  - Lazy-loaded immediate-child directory tree (`ExplorerSidebar.tsx`, `ExplorerTreeNode.tsx`) using `resolveFolderIcon`/`resolveFileIcon`, inline creation/rename rows, keyboard navigation, OS Trash confirmation (`DeleteConfirmDialog.tsx`), and context menu (`ExplorerContextMenu.tsx`).
- **Rust File & Workspace Boundary (`src-tauri/src/commands/files.rs`, `src-tauri/src/commands/workspace.rs`, `src-tauri/src/filesystem/`):**
  - `file_io.rs`: Validates non-empty paths, rejects missing/directory/binary/non-UTF-8 files cleanly, preserves `LF`/`CRLF` line endings, records internal writes with `WorkspaceWatcherState` to suppress self-write watcher noise, and writes safely via sibling temp-file write + rename.
  - `path_guard.rs`, `directory.rs`, `ops.rs`, `reveal.rs`: Validates entry names, enforces workspace root containment and symlink-escape protection, lists immediate children (`list_directory`), creates/renames entries, deletes entries strictly through the OS Trash (`trash::delete`) without silent permanent fallback, and reveals items in Explorer/Finder/Linux file managers.
- **Native Filesystem Watcher (`src-tauri/src/workspace/watcher.rs`):** Runs `notify` v9.0 (`RecommendedWatcher`) on a background thread with 180ms event batching/debouncing, `.sutra-tmp-*` temp-file filtering, internal-write suppression, and rename correlation (`From`/`To`/`Both`).
- **Local SQLite Persistence (`src-tauri/src/storage/db.rs`, `src-tauri/src/storage/migrations.rs`):** Uses `rusqlite` v0.43 WAL mode, parameterized queries, transactional versioned migrations (`schema_migrations`, v1 + incremental v2), and corrupt-database backup/recovery (`PRAGMA quick_check(1)`). Stores workspace history, sessions (`workspace_sessions`, `open_documents`, `expanded_folders`), `app_preferences`, dockable `panel_layouts`, and terminal session metadata (`terminal_workspace_state`, `terminal_sessions`). Neither source file contents, live process handles, Git credentials, nor terminal output streams are stored in SQLite.
- **Capabilities (`src-tauri/capabilities/default.json`):** Grants `core:default`, `core:window:allow-destroy`, and `dialog:default`—avoiding unrestricted frontend `fs` plugin permissions.

---

## 8. Integrated Terminal & Unified Dockable Panel Architecture

- **Dockable Panel Infrastructure (`src/components/panels/DockPanel.tsx`, `src/features/panels/usePanelState.ts`):** Supports bottom, left, and right docking around the editor stage in `ShellLayout.tsx` (preserving live xterm.js viewports across dock changes), drag resizing, collapse/reopen (`Ctrl+\``), and SQLite persistence across four panel tabs: `Terminal`, `Output` (SUTRA/Git/Terminal structured logs), `Problems` (Milestone 5 placeholder), and `Debug Console` (Milestone 6 placeholder).
- **PTY & Shell Lifecycle (`src-tauri/src/terminal/pty.rs`, `src-tauri/src/terminal/shells.rs`, `src-tauri/src/commands/terminal.rs`):**
  - Cross-platform shell discovery probes installed executables with bounded timeouts (`CREATE_NO_WINDOW` on Windows) across PowerShell 7 (`pwsh`), Windows PowerShell, CMD, Git Bash, and WSL on Windows, and Zsh, Bash, Fish on Linux/macOS, assigning a platform default while handling missing executables safely.
  - Real PTY sessions powered by `portable-pty` (`ConPTY` on Windows, native `openpty` on Unix) emit streaming UTF-8 output (`terminal://data`) and exit status (`terminal://exit`), validate working directories (falling back to workspace root with user notice), enforce explicit executable/arg invocation, avoid logging input keystrokes, and call `shutdown_all()` on `RunEvent::Exit` to prevent orphaned shells.
- **Frontend Terminal (`src/components/terminal/TerminalViewport.tsx`, `TerminalPanel.tsx`, `src/features/terminal/useTerminalSessions.ts`):** Wraps xterm.js with `FitAddon` + safe `http:`/`https:` `WebLinksAddon`, theme synchronization with `SutraTheme`, multi-tab creation/rename/restart/clear/close, shell profile selection, and SQLite session restoration spawning fresh processes on startup.

---

## 9. Native Git Integration, Diff & Visual Merge Architecture

- **Controlled Git Runner & Safety (`src-tauri/src/git/runner.rs`, `coordinator.rs`):** Discovers native `git`, executes commands strictly via argument arrays with `-c core.quotePath=false` (never shell concatenation), respects native Git hooks, SSH config, and Git Credential Manager, sanitizes embedded URL userinfo credentials (`redact_secrets`), prevents path traversal, and uses `GitCoordinatorState` to serialize concurrent remote operations per repository with safe process cancellation (`git://operation`, `git://output`).
- **Status, Diff, Hunk Staging, Commits & Branches (`src-tauri/src/git/status.rs`, `diff.rs`, `staging.rs`, `commit.rs`, `branch.rs`):**
  - Hybrid status refresh combines debounced `workspace://fs-changed` events (ignoring `index.lock` noise), immediate refreshes after Git commands, and background reconciliation parsing `git status --porcelain=v2 -z --branch`.
  - `CodeMirrorPane.tsx` (`src/components/editor/CodeMirrorPane.tsx`) keeps CodeMirror 6 encapsulated with `Compartment` updates for **Side-by-Side** (synchronized scroll) and **Inline** diff modes (`git_diff_mode` persisted in `app_preferences`), untracked previews, and single-hunk `git apply --cached` staging/unstaging without rewriting working files.
  - Branch management protects dirty working trees before switching/merging and blocks deleting the checked-out branch; `git_discard_file` moves untracked files safely to OS Trash.
- **Visual Merge Conflict Editor & History Graph (`src-tauri/src/git/merge.rs`, `history.rs`, `src/components/git/GitMergeView.tsx`, `GitHistoryView.tsx`):** Parses conflict regions cleanly (`Current`, `Incoming`, editable CodeMirror `Result`), enforces zero remaining conflict markers before `git add`, falls back gracefully on complex conflicts, and loads paginated commit history with deterministic SVG branch/merge lane graphs.

---

## 10. Hybrid Core, Planned Subsystems & Cross-Platform Status

- **Hybrid Core Rule:** Core editor, workspace, terminal, Git, LSP, and DAP subsystems remain independent of optional extensions (see [hybrid-core-and-extensions.md](docs/architecture/hybrid-core-and-extensions.md)).
- **Implemented Core Subsystems:** `ai/`, `commands/`, `debugging/`, `extensions/`, `filesystem/`, `git/`, `language/`, `notebook/`, `storage/`, `terminal/`, `workspace/`.
- **Planned Core Capabilities:** Workspace-wide file/text search and Milestone 8 packaging/workflows.
- **Cross-Platform Verification:** Built and verified natively on **Windows (`x86_64-pc-windows-msvc`)** across Milestones 1–7 (plus Emergency Features A & B, Remote Compute, and AI Agent). Linux and macOS targets are implemented with portable Rust/Tauri/CodeMirror/xterm/Jupyter/LSP/DAP/extension abstractions and remain to be verified natively on those platforms.

---

## 11. Pinned Folders, Native Jupyter Notebook & LSP (Milestone 5)

### Pinned Folders in Explorer
- **SQLite Migration v3 (`src-tauri/src/storage/migrations.rs`, `db.rs`):** Adds `active_explorer_view` to `workspace_sessions` plus `pinned_folders` (ordered by `pin_order`) and `pinned_expanded_folders` keyed by `(workspace_id, view_key, folder_path)`.
- **Navigation & Validation (`src/features/workspace/hooks/useWorkspace.ts`, `ExplorerSidebar.tsx`, `commands/workspace.rs`):** Supports `Workspace Root` plus ordered pinned-folder tabs with independent expansion states and scroll restoration. Restored pins are canonicalized and validated against workspace containment on startup (`resolve_within_workspace`), and live `workspace://fs-changed` events reconcile renames and external deletions automatically.

### Native Jupyter Notebook Editor (`.ipynb`)
- **Lazy Separation (`src/features/notebook/`, `src/components/notebook/`):** `EditorDocument.documentKind === "notebook"` routes `.ipynb` files to a code-split `React.lazy(() => import("@/components/notebook/NotebookEditor"))` surface without bloating initial startup or altering plain-text `Editor.tsx`.
- **nbformat Preservation & Safe Rendering (`notebookFormat.ts`, `markdownRenderer.ts`):** Preserves unknown top-level and cell-level fields, `id`, metadata, attachments, execution counts, and outputs on save. Sanitizes HTML/DataFrame outputs and Markdown links against active script/XSS payloads.
- **Jupyter Kernel Discovery & ZMQ Execution (`src-tauri/src/notebook/discovery.rs`, `manager.rs`, `kernel_bridge.py`):** Scans cross-platform Jupyter kernelspecs and Python environments (`ipykernel` / `jupyter_client`) cleanly without auto-executing on file open, and manages stateful kernel sessions over the Jupyter Wire Protocol (`jupyter_client.KernelManager`) with interrupt, restart, serialized cell ordering, and clean shutdown on exit.

### Language Intelligence (LSP — Milestone 5)
- **Rust-Managed LSP Transport (`src-tauri/src/language/protocol.rs`, `registry.rs`, `client.rs`, `manager.rs`):** Implements UTF-8 `Content-Length` JSON-RPC framing, per-workspace language server lifecycles with lazy startup, request timeouts, `$/cancelRequest`, crash reporting, and `url`-backed `file://` URI mapping.
- **Language Registry & Configuration:** Covers Python (`pyright-langserver`/`pylsp`), JavaScript/TypeScript/JSX/TSX (`typescript-language-server`), HTML (`vscode-html-language-server`), CSS/SCSS (`vscode-css-language-server`), JSON (`vscode-json-language-server`), Rust (`rust-analyzer`, validating against empty `rustup` proxy shims), C/C++ (`clangd`), and Java (`jdtls`). Machine-local overrides persist in SQLite `app_preferences` (`lsp_server_overrides`).
- **Frontend Capabilities (`src/features/language/codemirrorLspExtension.ts`, `useLspWorkspace.ts`, `ProblemsPanel.tsx`, `LspPickerModal.tsx`):** Wires `didOpen`/`didChange`/`didSave`/`didClose`, diagnostics (wavy underlines, gutter markers, `Problems` panel with severity/search filtering & click-to-jump), completion, hover tooltips, semantic token decorations, Go to Definition/Declaration/Type Definition/Implementation, Find References, Document & Workspace Symbols, Rename (`WorkspaceEdit` across open dirty-aware and unopened workspace files), Code Actions, and Formatting cleanly inside `Editor.tsx` via a dedicated CodeMirror `Compartment`.

---

## 12. Remote Compute Integration (Kaggle & Remote Jupyter)

SUTRA extends its native `.ipynb` notebook subsystem with a runtime-provider abstraction supporting both local ZMQ kernels and remote HTTPS/WSS Jupyter servers, with **Kaggle** as the first remote compute provider.

### 12.1 Runtime Provider Architecture (`src/features/notebook/runtime/`)
- **`RuntimeProvider` Registry (`runtimeRegistry.ts`, `runtimeTypes.ts`):** Unified interface implemented by `localRuntimeProvider.ts` (delegating to local `notebookService.ts`) and `remoteRuntimeProvider.ts` / `kaggleRuntimeProvider.ts` (delegating to `runtimeService.ts` and Rust `remote_*` commands). Notebook editing, `nbformat` fidelity, and CodeMirror cell behavior remain untouched.
- **Notebook Toolbar & Modals (`NotebookEditor.tsx`, `RemoteConnectionDialog.tsx`, `RuntimeInfoPanel.tsx`, `RemoteSyncPanel.tsx`):** Displays a compact **Runtime Pill** (`Local · Python ...` or `Kaggle · Tesla T4` / `Kaggle · CPU` / state indicator), runtime mode switcher, GPU/hardware telemetry drawer, connection setup instructions, and file sync/artifact retrieval workflows.
- **Output Safety (`markdownRenderer.ts`, `NotebookOutputRenderer.tsx`):** Sanitizes both `text/html` and `image/svg+xml` outputs against active script/event-handler payloads in addition to existing `image/png` and `image/jpeg` outputs.

### 12.2 Kaggle Connection Protocol & Security Boundaries (`src-tauri/src/notebook/remote/`, `commands/remote_compute.rs`)
- **VS Code-Compatible URL Protocol (`protocol.rs`, `client.rs`):** Connects using the user-supplied **Kaggle Jupyter Server → Manually Connect → VS Code Compatible URL** (`https://kkb-production.jupyter-proxy.kaggle.net/k/<id>/<token>/proxy` or compatible HTTPS Jupyter server URLs + optional token/header). Converts `https://` cleanly to `wss://` for Jupyter Messaging v5.3 kernel channels (`/api/kernels/<id>/channels`) and REST endpoints (`/api`, `/api/kernelspecs`, `/api/kernels`, `/api/contents`, `/files/`).
- **Transport & Credential Safety (`credentials.rs`):** Enforces TLS HTTPS/WSS (blocking non-loopback `http://`, embedded URL userinfo, and invalid schemes), persists secrets only in the OS Credential Store (`keyring` crate under service `dev.sutra.remote-compute`, with non-persistent in-memory fallback), never writes secrets to SQLite or frontend `localStorage`, and applies `redact_url_secrets` / `redact_text_secrets` to logs, error messages, and UI state.
- **Unified Kernel Events:** Remote kernel execution and status transitions emit the existing `notebook://execution-event` and `notebook://kernel-status` events alongside `notebook://remote-status`, `notebook://remote-runtime`, and `notebook://remote-transfer`.

### 12.3 GPU & Runtime Telemetry (`protocol.rs`, `manager.rs`)
- **Direct Runtime Inspection:** Runs an internal Python probe via the active remote kernel (without inserting or mutating user notebook cells) collecting Python version, platform/architecture, CPU cores, system RAM (`/proc/meminfo`), NVIDIA/PyTorch CUDA device availability, GPU name/count/VRAM/CUDA driver version, working directory, and read-only `/kaggle/input` mount presence.

### 12.4 File Synchronization & Artifact Retrieval (`sync.rs`, `artifacts.rs`)
- **Local-to-Remote Sync:** Supports explicit file/folder/dataset selection plus automatic `.ipynb` upload before remote execution. Uses SHA-256 manifest diffing to skip unchanged files, excludes heavy/sensitive defaults (`.git`, `.venv`, `venv`, `node_modules`, `__pycache__`, `.DS_Store`, `target`, `dist`, `build`, `*.pyc`, `.ipynb_checkpoints`), enforces workspace containment + symlink checks, requires explicit confirmation before uploading sensitive files (`.env`, `*.pem`, `*.key`, `kaggle.json`, `*secret*`), supports cancellation/retry, and respects read-only `/kaggle/input` mounts.
- **Remote-to-Local Artifacts:** Browses remote `/kaggle/working` and `/kaggle/input`, downloads selected files/directories directly to disk via streamed HTTP requests (defaulting to `<workspace>/outputs` without loading large weights into React RAM), verifies byte count + SHA-256 when available, and supports `keep-both`, `replace`, and `skip` conflict policies.

### 12.5 Persistence & Session Lifecycle (`src-tauri/src/storage/migrations.rs`, `db.rs`)
- **SQLite Schema v4 & v5 (`MIGRATION_V4`, `MIGRATION_V5`):** Adds `remote_compute_profiles`, `remote_sync_configs`, `remote_notebook_bindings`, `trusted_local_roots`, and `remote_path_mappings` storing non-secret endpoint hints, runtime mode, sync configuration, trusted local directory approvals, deterministic local-to-remote path SHA-256 mappings, and last attached remote kernel ID.
- **Session Semantics & Kaggle Limitations:** Closing a notebook tab or disconnecting cleans up SUTRA's WebSocket client without automatically killing the remote Kaggle session (avoiding accidental destruction of long GPU runs); terminating the remote kernel requires explicit **Shutdown Kernel**. Because Kaggle Jupyter proxy URLs contain short-lived session JWTs, expired tokens or recycled Kaggle VMs prompt for a fresh URL or kernel restart cleanly. Live Kaggle execution depends on a user-supplied Kaggle session URL and Kaggle's active session quota/timeout policies.

### 12.6 Transparent Local Path Access (`path_transform.rs`, `path_resolver.rs`, `RemoteApprovalDialog.tsx`, `AutoSyncStatusPill.tsx`)
- **Lexical Python Path Scanning & Temporary Execution Copy:** `scan_python_path_candidates` lexically tokenizes Python comments, single/double/triple quotes, raw/escaped/f-string/byte literals, and magics without regex-mangling comments, URLs, MIME strings, or regex patterns. Recognized static paths are translated only in the ephemeral execution copy submitted to Kaggle; the user's saved `.ipynb` source and line numbers remain unchanged.
- **Resolution, Trust & Incremental On-Demand Sync:** `plan_transparent_cell_execution` resolves paths deterministically (`notebook_dir` -> `workspace_root` -> canonicalized containment checks with symlink escape rejection), prompts explicit approval via `RemoteApprovalDialog.tsx` for paths outside workspace/trusted roots, sensitive files, or large transfers exceeding threshold, uploads only new/modified files via SHA-256 checksum comparison (`remote_path_mappings`), and verifies remote existence before cell execution.
- **Execution-Boundary Artifact Retrieval:** `snapshot_remote_directories` and `detect_changed_artifacts` capture pre/post-execution remote file changes (excluding `/kaggle/input` and temporary/cache folders) and stream newly generated outputs to `<workspace>/outputs/` (or configured destination) honoring `keep-both`, `replace`, or `skip`. Settings in `RemoteSyncSettingsSection.tsx` allow reviewing/revoking trusted roots and tuning auto-sync rules.

---

## 13. SUTRA AI Agent & Gemini 4 Neon Architecture (M1–M6)

SUTRA embeds an integrated, multi-step AI coding agent inside its native Rust backend and Workbench UI without delegating secrets or OS side effects to React.

### 13.1 Model Provider Abstraction & Gemini 4 Neon (`src-tauri/src/ai/provider.rs`, `ai/gemini/`)
- **`AiModelProvider` Trait (`provider.rs`):** Defines a provider-agnostic boundary (`execute_turn_streaming`, `test_connection`) decoupled from permissions, tool execution, diff previews, PTY execution, and UI components. New LLM providers can implement `AiModelProvider` without altering orchestration or React UI.
- **Gemini Interactions Client (`ai/gemini/{types,errors,stream,client}.rs`):** Targets Google's Gemini Interactions API (`POST https://generativelanguage.googleapis.com/v1beta/interactions`) with `x-goog-api-key` authentication, model `gemini-4-neon`, configurable reasoning depth (`thinking_level`: `low`, `medium`, `high`, `xhigh`; `thinking_summaries: "auto"`), `previous_interaction_id` state chaining, `stream: true` SSE event parsing (`interaction.start`, `content.delta`, `interaction.complete`), typed `function_call` / `function_result` roundtrips, usage token telemetry, and bounded backoff retries on HTTP `429`/5xx/network faults.
- **Credential Security (`ai/credentials.rs`):** Stores the API key solely in the OS keyring (`keyring` crate under service `dev.sutra.ai-agent`, account `gemini-api-key`), never in SQLite, `localStorage`, URLs, or plaintext logs, applying `redact_sensitive_text` across diagnostics and streamed output.

### 13.2 Balanced Autonomy, Tool Registry & Guardrails (`ai/permissions/`, `ai/tools/`)
- **Mandatory Balanced Autonomy:** Read/search/inspect tools (`list_files`, `list_directory`, `search_files`, `search_code`, `read_file`, `read_file_range`, `inspect_file_metadata`, `inspect_directory_tree`, `inspect_workspace`, `find_empty_directories`, `find_duplicate_filenames`, `get_diagnostics`, `get_document_symbols`, `find_references`, `inspect_git_*`, `inspect_notebook`, `read_notebook_cells`, `get_notebook_kernel_state`, `update_task_plan`) execute automatically within the active workspace.
- **Strict Active Workspace Boundary (`ai/permissions/mod.rs`):** Every file, directory, inspection, search, creation, rename, move, or delete operation is strictly confined in Rust to the active workspace root. External folders, Explorer pinned folders, `..` traversals, Windows UNC/device paths, symlinks, and NTFS junctions/reparse points escaping the active workspace root are rejected before execution and re-validated prior to disk mutation (TOCTOU guard in `ai/patches/mod.rs`). Workspace switches or closes (`ai_set_active_workspace`) cancel stale in-flight tasks and reject operations bound to prior workspaces.
- **Direct CodeMirror 6 Editor Interaction (`ai/tools/editor_tools.rs`, `Editor.tsx`):** The frontend attaches live active buffer snapshots (`documentId`, `version`, `isDirty`, `cursorLine`/`cursorColumn`, selection offsets/text) on prompt submission. `insert_at_cursor`, `replace_selection`, and `edit_active_file` dispatch `agent://editor-op-request` -> `Editor.tsx` (`applyAgentEditorOp` using single Ctrl+Z-undoable CodeMirror 6 transactions without auto-saving) -> `ai_resolve_editor_op`, while `create_editor_content` writes a new workspace file (never overwriting existing files) and opens it in an editor tab. Explicit user requests in the active prompt grant a scoped one-time direct authorization (1 task, 1 document, 1 operation); general code requests always pause for Balanced Autonomy approval (`can_remember: false`).
- **Approval Gating:** File and folder mutations (`create_file`, `create_directory`, `edit_file`, `append_file`, `apply_patch`, `rename_file`, `move_file`, `delete_file`, `delete_directory`, `create_editor_content`), un-authorized editor modifications, PTY terminal execution (`run_command`, `run_tests`, `run_build`, `run_lint`, `run_typecheck`, `terminate_process`), Git writes (`stage_changes`, `unstage_changes`, `commit_changes`, etc.), and notebook execution (`execute_notebook_cell`) pause execution (`awaiting_approval`) until explicitly decided by the user via `ai_resolve_approval`. Silent file overwrites are prohibited on create/rename/move, and folder/file deletions move targets safely to OS Trash/Recycle Bin.
- **Non-Remembered Commands & Sensitive Blocks:** Terminal commands never create remembered approval rules (`can_remember: false`). Explorer pinned folders never grant automatic agent access outside the workspace (`ai_workspace_roots` tracks agent-specific root authorizations). Sensitive patterns (`.env`, `*.pem`, `*.key`, `.ssh/`, `kaggle.json`, credentials, secrets) and path traversal/symlink escapes are blocked cleanly.

### 13.3 Workspace Context, Diff Journal & PTY Runner (`ai/context/`, `ai/patches/`, `ai/terminal/`)
- **Budgeted Context (`ai/context/mod.rs`):** Collects active workspace summary, open file/diagnostics context, user attachments, and root constraints within `context_budget_chars`, excluding sensitive files automatically and powering the frontend Context Drawer & `ai_preview_context` meter.
- **Diff-Based Editing & Change Journal (`ai/patches/mod.rs`):** Computes unified diff previews and before/after SHA-256 hashes before applying workspace mutations, aborts on stale-file disk drift, suppresses self-write watcher noise (`WorkspaceWatcherState::record_internal_write`), moves deleted files cleanly to OS Trash (`delete_workspace_entry_to_trash`), and records reversible snapshots in `ai_change_journal` (`revert_journal_entry`).
- **PTY Execution Engine (`ai/terminal/mod.rs`):** Reuses `portable-pty`, `terminal::shells::discover_shells`, and `terminal::pty::drain_utf8_streaming` for cross-platform interactive command execution with environment secret scrubbing (`OPENAI_API_KEY`, `GEMINI_API_KEY`, `GITHUB_TOKEN`, etc.), output truncation caps, timeouts, and process cancellation.

### 13.4 Orchestration, Persistence (SQLite v6) & Workbench UI
- **SQLite Schema v6 (`MIGRATION_V6` in `storage/migrations.rs`, `storage/ai_db.rs`):** Persists `ai_conversations`, `ai_messages`, `ai_tasks`, `ai_task_steps`, `ai_tool_calls`, `ai_approval_requests`, `ai_permission_rules`, `ai_workspace_roots`, `ai_change_journal`, and `ai_usage_records`. Interrupted non-terminal tasks from prior runs reconcile cleanly to `failed` on load (`reconcile_interrupted_tasks`).
- **Workbench UI (`src/components/agent/`, `src/features/agent/useAgentWorkspace.ts`, `src/services/agent/`):** Accessible from the Activity Bar (`Bot` icon), `Ctrl/Cmd+Shift+A`, and Settings (`Open Agent`). Supports docked side-by-side layout alongside Editor tabs and expanded 3-column mode (`Conversation | Plan, Timeline & Terminal | Approvals, Diffs & Change Journal`), streaming Markdown/thinking display, inline & side-by-side CodeMirror diff previews, and Settings management.
- **Known Limitations & Troubleshooting:** Live Gemini 4 Neon API execution requires a user-supplied `x-goog-api-key` and internet access to `generativelanguage.googleapis.com`; if the OS keyring daemon is locked/unavailable on headless Linux environments, keys fall back to non-persistent process memory for the current session only.
