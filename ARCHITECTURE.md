# SUTRA Architecture

**SUTRA (सूत्र)** — *The Developer Environment* — is a cross-platform desktop developer environment built on Tauri 2, Rust, React, TypeScript, and Vite.

This document describes the foundational system architecture established in Milestone 1 and the planned subsystem boundaries for upcoming milestones.

---

## 1. System Architecture Overview

SUTRA separates **native operating-system capabilities** from **UI presentation and interaction**:

```text
+-------------------------------------------------------------------+
|                         Frontend (WebView)                        |
|  React + TypeScript + Vite + CSS Design Tokens                    |
|  - Layouts, components, and feature views (src/features/*)        |
|  - Hooks & state coordination (src/hooks/*)                       |
|  - Typed IPC service boundary (src/services/*)                    |
+---------------------------------+---------------------------------+
                                  |
                      Tauri 2 IPC (Commands / Events)
                      Scoped by src-tauri/capabilities/
                                  |
+---------------------------------v---------------------------------+
|                        Core Native Backend                        |
|  Rust + Tauri 2 (src-tauri/src/)                                  |
|  - Command handlers (commands/)                                   |
|  - Planned core subsystems:                                       |
|    filesystem/, workspace/, terminal/, language/, debugging/,     |
|    extensions/                                                    |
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

| Layer | Technology | Status in Milestone 1 |
| --- | --- | --- |
| Desktop Runtime | Tauri 2 | Implemented |
| Native Backend | Rust | Implemented |
| Frontend UI | React + TypeScript | Implemented |
| Build & Dev Tooling | Vite + npm | Implemented |
| Editor Engine | CodeMirror 6 | Planned (Milestone 2; not installed) |
| Local Persistence | SQLite | Planned (future milestone; not installed) |

---

## 3. Frontend / Backend Separation

1. **React Frontend (`src/`)**
   - Owns rendering, layout composition, user interaction, and theme tokens (`src/themes/tokens.css`).
   - Must **never** perform direct filesystem, shell, or OS operations.
   - Communicates with Rust strictly through typed service modules in `src/services/` wrapping `@tauri-apps/api/core`.

2. **Rust Backend (`src-tauri/src/`)**
   - Owns native capabilities: filesystem I/O, process spawning, PTY management, language server processes, debug adapter sessions, and OS metadata.
   - Exposes narrow, explicitly typed Tauri commands in `src-tauri/src/commands/`.
   - Registered in `src-tauri/src/lib.rs` and governed by Tauri 2 capability files in `src-tauri/capabilities/`.

---

## 4. Planned Core Subsystems

As milestones progress, functionality will be organized into cohesive modules without circular dependencies:

- **Frontend (`src/`)**
  - `app/` — Root application shell and bootstrapping.
  - `layouts/` — Window-level layout regions.
  - `components/` — Reusable UI primitives.
  - `features/` — Domain slices (`editor`, `explorer`, `terminal`, `search`, `git`, `debugger`, `extensions`, `settings`) introduced as their milestones arrive.
  - `services/` — Typed Tauri IPC clients.
  - `hooks/` — React hooks connecting UI state to services.
  - `themes/` — CSS design tokens and theme stylesheets.
  - `types/` — Shared frontend TypeScript contracts.

- **Backend (`src-tauri/src/`)**
  - `commands/` — Thin Tauri command entrypoints delegating to domain modules (active in Milestone 1 with `get_app_info`).
  - `filesystem/` — Cross-platform file reading, writing, and watching (planned).
  - `workspace/` — Project roots, recent workspaces, and workspace configuration (planned).
  - `terminal/` — Cross-platform PTY sessions and process lifecycle (planned).
  - `language/` — LSP client lifecycle and JSON-RPC transport (planned).
  - `debugging/` — DAP client lifecycle and debug session coordination (planned).
  - `extensions/` — Extension host discovery, manifest validation, and permission gating (planned).

- **Workspace Packages (`packages/`, planned)**
  - `shared-types/` — Canonical IPC and domain schemas shared across frontend and extensions.
  - `editor-core/` — CodeMirror 6 integration wrapper (Milestone 2).
  - `plugin-api/` — Versioned extension SDK contract (Milestone 7).

---

## 5. Planned Communication Boundaries

1. **Request/Response IPC (`tauri::command`)**
   - Used for discrete actions (e.g., `get_app_info`, opening a file, querying workspace state).
   - Payloads use explicit Serde-serialized structs (`camelCase` on the wire) matched by TypeScript interfaces.

2. **Streaming Events (`tauri::Emitter` / `@tauri-apps/api/event`)**
   - Planned for continuous streams such as terminal PTY output, file-watcher deltas, LSP diagnostics, and DAP events.

3. **Capabilities & Least Privilege (`src-tauri/capabilities/`)**
   - Every window receives only the Tauri permissions it requires (`core:default` in Milestone 1).

---

## 6. Hybrid Core and Extension Approach

SUTRA follows a strict **hybrid core + extension** model:

- **Core responsibilities:** Text editing, workspace/file navigation, integrated terminal, Git essentials, LSP/DAP protocol plumbing, and settings belong in the core so SUTRA works cohesively out of the box.
- **Extension responsibilities:** Domain-specific workflows, custom tool panels, language packs, and external integrations live as optional extensions.
- **Dependency rule:** Core modules must never depend on optional extensions. Extensions interact exclusively through versioned APIs and capability permissions.

See [hybrid-core-and-extensions.md](docs/architecture/hybrid-core-and-extensions.md) for additional boundary details.

---

## 7. Cross-Platform Considerations

SUTRA targets **Windows**, **Linux**, and **macOS**:

- Use `std::path::PathBuf` / `Path` and platform-independent APIs in Rust rather than hardcoded path separators or OS-specific assumptions.
- Detect host OS and architecture via Rust standard library (`std::env::consts`) or `cfg!(target_os = ...)` abstractions.
- Isolate OS-specific shell/PTY defaults (PowerShell/cmd on Windows, `$SHELL` on POSIX) inside dedicated backend adapters when terminal support is implemented.
- **Current verification status:** Milestone 1 has been built and verified on Windows (`x86_64-pc-windows-msvc`). Linux and macOS builds are designed for in architecture and configuration, and remain to be verified natively on those platforms.
