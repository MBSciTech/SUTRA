# Changelog

All notable changes to SUTRA will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Initial SUTRA (सूत्र) Milestone 1 desktop application foundation with Tauri 2, Rust, React, TypeScript, and Vite.
- Minimal responsive welcome shell with reusable CSS design tokens (`src/themes/tokens.css`).
- `get_app_info` Tauri command in `src-tauri/src/commands/app.rs` returning application name, version, and host platform to verify frontend-backend IPC.
- Project documentation: `ARCHITECTURE.md`, `ROADMAP.md`, `AGENTS.md`, `README.md`, and `docs/architecture/hybrid-core-and-extensions.md`.
