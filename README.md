# SUTRA (सूत्र)

**The Developer Environment.**

SUTRA (Sanskrit: *सूत्र* — a connecting thread, principle, or framework) is a modular, cross-platform desktop developer environment built with Tauri 2, Rust, React, and TypeScript.

---

## Product Vision

SUTRA aims to unify core software engineering workflows in a cohesive, native-first desktop environment—without simply cloning the appearance or constraints of existing editors. Planned capabilities across upcoming milestones include:

- Source code editing (planned with CodeMirror 6)
- Project and workspace management
- Integrated cross-platform terminal
- Git integration
- Language intelligence (LSP)
- Debugging (DAP)
- Controlled extension architecture
- Custom developer workflows

See [ROADMAP.md](ROADMAP.md) for the milestone breakdown and [ARCHITECTURE.md](ARCHITECTURE.md) for the system design.

---

## Technology Stack

- **Desktop Runtime:** Tauri 2 (`tauri-plugin-dialog`)
- **Native Backend:** Rust (`notify`, `trash`, `portable-pty`, native Git CLI runner)
- **Frontend UI:** React + TypeScript
- **Editor Engine:** CodeMirror 6 (modular core + lazy-loaded language packs)
- **Integrated Terminal:** xterm.js (`@xterm/xterm`, `@xterm/addon-fit`, `@xterm/addon-web-links`)
- **Local Persistence:** SQLite (`rusqlite`, bundled)
- **Iconography:** Lucide (`lucide-react`) + SUTRA File Icon Registry
- **Build & Test Tooling:** Vite + npm + Vitest

---

## Prerequisites

Ensure the following tools are installed for your platform:

1. **Node.js** (v20+ recommended) and **npm**
2. **Rust** (`rustup`, `rustc`, `cargo`)
3. **Tauri 2 System Prerequisites:**
   - **Windows:** Microsoft C++ Build Tools (MSVC x64) and WebView2 Runtime (pre-installed on Windows 10/11)
   - **Linux:** `webkit2gtk`, `libssl-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, and build essentials (see [Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/))
   - **macOS:** Xcode Command Line Tools (`xcode-select --install`)

---

## Installation

```bash
npm install
```

---

## Development

Run the Tauri desktop application in development mode (starts Vite dev server and compiles the Rust backend):

```bash
npm run tauri dev
```

Run only the frontend Vite dev server (note: Tauri IPC calls require the desktop runtime):

```bash
npm run dev
```

Typecheck and test the TypeScript frontend:

```bash
npm run typecheck
npm test
```

---

## Build

Build the frontend production bundle:

```bash
npm run build
```

Build the full desktop application bundle:

```bash
npm run tauri build
```

Verify the Rust backend directly:

```bash
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings
```

---

## Supported Platforms

SUTRA is architected for:
- **Windows** (x64 MSVC) — verified in Milestones 1, 2, 3, and 4
- **Linux** — target platform (architecture-ready; not yet tested on Linux)
- **macOS** — target platform (architecture-ready; not yet tested on macOS)

---

## License

[MIT](LICENSE)
