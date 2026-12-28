# Desktop Shortcut Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Double-click DeepSeek Harness to start or foreground DSH.

**Architecture:** The host stages a stable launcher plus an atomic version manifest. The native shell owns shortcut management, startup and window reuse.

**Tech Stack:** Rust, Win32 Shell Link, Node.js.

**Spec:** [Desktop shortcut](../specs/2026-12-28-desktop-shortcut-design.md)

## Global Constraints

Windows x64; no automatic installation, real desktop changes during tests, commits or publishing.

## Review Focus

- A user-owned or corrupt link survives creation and removal attempts.
- Declining the prompt survives a restart.
- A new version replaces the selected runtime while the old process is still alive.
- Concurrent clicks do not create duplicate windows.
- An unknown local listener is not opened or stopped.

### Task 1: Staging and shell links

- [x] Add tests in `src/host/launch.test.js` and `native/src/shortcut.rs` for concurrent staging, upgrade and link ownership.
- [x] Implement `current.json` selection in `src/host/launch.js` and create/remove owned links through COM.
- [x] Verify with `node --test src/host/launch.test.js` and `cargo test --release --manifest-path native/Cargo.toml shortcut`.

### Task 2: Open and manage

- [x] Test `LaunchGate`, invalid manifest paths, saved prompt state, tray IDs and listener verification.
- [x] Wire `native/src/launcher.rs`, `main.rs`, `ui.rs`, `overlay.rs`, `tray.rs`, `config.rs` and `backend.rs` to dispatch `--launch`, manage the shortcut and reuse a verified service.
- [x] Verify all native tests, including a cold launch fixture.

### Task 3: Package

- [x] Update versions and bilingual README, run `npm run build`, `npm run check`, `npm test` and `npm pack`.
- [x] Verify the extracted native entry and packaged host in isolation.
