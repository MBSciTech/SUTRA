# Hybrid Core and Extension Architecture

This note defines the planned architectural boundary between SUTRA's core subsystems and future optional extensions.

## Design Principles

1. **Core Completeness**
   Essential developer workflows—editing, workspace exploration, terminal access, Git essentials, LSP, and DAP—reside in the core application. SUTRA remains fully functional with zero extensions installed.

2. **One-Way Dependency Direction**
   ```text
   Optional Extensions  --->  Controlled Plugin API  --->  SUTRA Core
   ```
   - Core modules never import, require, or assume the presence of any optional extension.
   - Extensions must not reach directly into internal React state or arbitrary Rust OS primitives.

3. **Controlled APIs & Capabilities**
   Future extensions will declare required capabilities (e.g., workspace read, command registration, panel contribution) in a manifest and communicate through `packages/plugin-api` and `src-tauri/src/extensions/`.

4. **Milestone Scope**
   The extension runtime is **not implemented** in Milestone 1. It is scheduled for Milestone 7 after core editor, workspace, terminal, LSP, and DAP foundations are stable.
