# SUTRA Architecture

**SUTRA (सूत्र)** — *The Developer Environment* — is a cross-platform desktop developer environment built on Tauri 2, Rust, React, TypeScript, and Vite.

This document describes the foundational system architecture (Milestone 1) and the core editing engine architecture (Milestone 2), along with planned subsystem boundaries for upcoming milestones.

---

## 1. System Architecture Overview

SUTRA separates **native operating-system capabilities** from **UI presentation and editing interaction**:

```text
+-------------------------------------------------------------------+
|                         Frontend (WebView)                        |
|  React + TypeScript + Vite + CodeMirror 6 + CSS Design Tokens     |
|  - Workbench shell & UI chrome (src/layouts/, src/components/)    |
|  - Editor engine & registries (src/features/editor/)              |
|  - Typed IPC & settings services (src/services/)                  |
+---------------------------------+---------------------------------+
                                  |
                      Tauri 2 IPC (Commands / Events)
                      Scoped by src-tauri/capabilities/
                                  |
+---------------------------------v---------------------------------+
|                        Core Native Backend                        |
|  Rust + Tauri 2 (src-tauri/src/)                                  |
|  - Command handlers (commands/app.rs, commands/files.rs)          |
|  - Filesystem boundary (filesystem/file_io.rs)                    |
|  - Native dialogs via tauri-plugin-dialog                         |
|  - Planned subsystems: workspace/, terminal/, language/,          |
|    debugging/, extensions/                                        |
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

| Layer | Technology | Status in Milestone 2 |
| --- | --- | --- |
| Desktop Runtime | Tauri 2 (`tauri-plugin-dialog`) | Implemented |
| Native Backend | Rust | Implemented |
| Frontend UI | React + TypeScript | Implemented |
| Editor Engine | CodeMirror 6 (`@codemirror/*`) | Implemented |
| Iconography | Lucide (`lucide-react`) + SUTRA File Icon Registry | Implemented |
| Build & Dev Tooling | Vite + npm + Vitest | Implemented |
| Local Persistence | SQLite | Planned (future milestone; not installed) |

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

- **Single Source of Truth:** `EditorState.documents` stores canonical document metadata (`id`, `name`, `path`, `language`, `content`, `savedContent`, `isDirty`, `isUntitled`, `isReadOnly`, `encoding`, `lineEnding`, `cursorPosition`, `selectionCount`, `scrollTop`, `scrollLeft`).
- **Path Deduplication:** Opening a file path normalizes slashes and casing (`normalizePathKey`) so already-open files activate their existing tab instead of opening duplicates.
- **Dirty Tracking:** `isDirty` is derived from `content !== savedContent`, clearing automatically if edits are undone back to `savedContent` or upon successful save.
- **Milestone 3 Readiness:** `useEditorWorkspace` exposes `openDocument` and `openFromPath` so Milestone 3's file explorer can pass paths or file payloads directly into the editor without refactoring editor internals.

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

## 7. File Operations & Security Boundary

- **Frontend Service (`src/services/files/fileService.ts`):** Typed IPC wrappers (`openFileDialog`, `readFileFromPath`, `saveFileToPath`, `saveFileAsDialog`). Browser filesystem APIs are never used.
- **Rust Commands (`src-tauri/src/commands/files.rs`) & Domain Module (`src-tauri/src/filesystem/file_io.rs`):**
  - `open_file` / `save_file_as`: Invoke native OS dialogs via `tauri-plugin-dialog` inside Rust, then perform validated UTF-8 file I/O.
  - `read_file` / `save_file`: Validate non-empty paths, reject missing/directory/binary/non-UTF-8 files cleanly, preserve `LF`/`CRLF` line endings, and write safely via sibling temp-file write + rename.
- **Capabilities (`src-tauri/capabilities/default.json`):** Grants only `core:default` and `dialog:default`—avoiding unrestricted frontend `fs` plugin permissions.

---

## 8. Hybrid Core, Planned Subsystems & Cross-Platform Status

- **Hybrid Core Rule:** Core editor, workspace, terminal, LSP, and DAP subsystems remain independent of optional extensions (see [hybrid-core-and-extensions.md](docs/architecture/hybrid-core-and-extensions.md)).
- **Planned Core Subsystems:** `workspace/` (Milestone 3), `terminal/` (Milestone 4), `language/` (Milestone 5), `debugging/` (Milestone 6), `extensions/` (Milestone 7).
- **Cross-Platform Verification:** Built and verified natively on **Windows (`x86_64-pc-windows-msvc`)** in Milestones 1 and 2. Linux and macOS targets are supported in Rust/Tauri/CodeMirror architecture and remain to be verified natively on those platforms.
