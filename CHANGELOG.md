# Changelog

All notable changes to SUTRA will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- **Milestone 2 — The Editor Engine:**
  - Integrated modular CodeMirror 6 editing engine (`src/components/editor/Editor.tsx`, `src/features/editor/extensions/createBaseExtensions.ts`) supporting syntax highlighting, line numbers, active line/gutter highlight, code folding, bracket matching & auto-closing, multi-cursor selection, search & replace, undo/redo, read-only mode, configurable tab size/spaces, and word wrapping.
  - Added lazy-loaded modular language registry (`src/features/editor/languages/languageRegistry.ts`) covering JavaScript, TypeScript, JSX/TSX, Python, Java, HTML, CSS, SCSS, JSON, JSONC, Markdown, Rust, C, C++, C#, Go, PHP, SQL, XML, YAML, TOML, Shell, PowerShell, and Dockerfile, plus extensible registration via `registerLanguage`.
  - Implemented multi-document state and tab management (`src/features/editor/state/editorReducer.ts`, `src/features/editor/hooks/useEditorWorkspace.ts`) with per-tab CodeMirror `EditorState` & scroll preservation, dirty-state tracking, duplicate-filename parent disambiguation, context menu (`Close`, `Close Others`, `Close Saved`, `Close All`), and unsaved-changes confirmation dialog (`UnsavedChangesDialog.tsx`).
  - Implemented controlled Rust filesystem I/O and native file dialogs (`src-tauri/src/filesystem/file_io.rs`, `src-tauri/src/commands/files.rs`, `tauri-plugin-dialog`) exposing `open_file`, `read_file`, `save_file`, and `save_file_as` with binary/UTF-8 validation, `LF`/`CRLF` preservation, and safe writes.
  - Added **SUTRA Light** (`src/themes/light.css`) and **SUTRA Dark** (`src/themes/dark.css`) themes wired through CSS design tokens and `createSutraEditorTheme` with `localStorage` persistence (`src/services/settings/themeService.ts`).
  - Integrated `lucide-react` interface icons and a SUTRA-owned Lucide file/folder icon registry (`src/features/editor/icons/fileIconRegistry.tsx`).
  - Added minimal editor toolbar, status bar, empty state, and application keyboard shortcuts (`Ctrl/Cmd+N`, `O`, `S`, `Shift+S`, `W`, `F`, `H`, `Tab`, `Shift+P` reservation).
  - Added frontend Vitest + Testing Library unit/component test suites and Rust `file_io` unit tests.
- **Milestone 1 — Project Foundation:**
  - Initial SUTRA (सूत्र) desktop application foundation with Tauri 2, Rust, React, TypeScript, and Vite.
  - `get_app_info` Tauri command (`src-tauri/src/commands/app.rs`) and project documentation (`ARCHITECTURE.md`, `ROADMAP.md`, `AGENTS.md`, `README.md`, `docs/architecture/hybrid-core-and-extensions.md`).
