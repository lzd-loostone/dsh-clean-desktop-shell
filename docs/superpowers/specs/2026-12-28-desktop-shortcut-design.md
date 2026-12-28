# Desktop shortcut · 0.6.1

A Windows x64 user can double-click DeepSeek Harness to start DSH without a console or focus its existing PWA. Ask once on the first normal plugin launch. The tray can create, repair or remove the plugin’s own shortcut, but must never replace an unrelated file. Declining or removing it must not trigger another prompt.

## Approaches

A direct CLI link opens a console and bypasses instance detection. A versioned executable link becomes stale after an update. Use a fixed launcher in the DSH runtime directory instead: it reads the current version at click time, forwards `--launch`, and exits. Reuse the shell’s single-instance channel, progress feedback, and PWA detection. Do not add a resident launcher, modify system settings or enable autostart.
