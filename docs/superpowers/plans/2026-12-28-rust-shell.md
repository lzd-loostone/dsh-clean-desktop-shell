# Rust desktop shell 0.6.0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task.

**Goal:** Preserve the desktop companion as a Rust-only Windows x64 plugin.

**Architecture:** Keep the Cordis collector and browser bridge. Package a versioned native executable with the plugin. Draw the six windows using Win32 layered windows, GDI+ and a native edit control. Ship only the Rust executable and JS bridge. No runtime downloader or fallback engine.

**Tech Stack:** Rust, Win32, GDI+, windows-rs, Node test runner.

- [x] Freeze existing behavior with `npm test` and test window matching, ready-line detection, notification transitions and upgrade selection before porting them into native/src.
- [x] Test bounds, config validation, the local-only decision bridge and native question input. Implement the native controller and tray, then run `cargo test --manifest-path native/Cargo.toml`.
- [x] Test native readiness, startup failure and reuse before wiring host launch.
- [x] Measure private bytes and total working set of the shell process tree with isolated session data.
- [ ] Verify focus, mixed DPI, approvals, backend restart and rollback before promoting a build.
