# DSH Clean Desktop Shell

A desktop companion for DeepSeek Harness (DSH): the DSH page stays in your browser, while the plugin provides a system tray and a task bubble.

[中文](README.md) · [Releases](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases) · [Issues](https://github.com/lzd-loostone/dsh-clean-desktop-shell/issues)

## Features

- **Task bubble**: see session state, open sessions, and settle supported approvals and questions.
- **System tray**: check backend status, start, restart or stop the backend, and open the DSH page.

Actions taken from the bubble need an open DSH page in a browser; when no page is open the plugin tries to open one. A browser window cannot be guaranteed to come to the foreground.

## Install

### DSH plugin

```sh
dsh plugin --profile web add 'github:lzd-loostone/dsh-clean-desktop-shell'
```

Restart `dsh web` to start the tray and the bubble. Requires DSH 0.4.0 or newer (this release adapts to 0.4's associated-service keys and event options). The first run needs an Electron runtime; `DSH_SHELL_ELECTRON_DIR` can point at a local one.

### Standalone installer

Download the Windows installer or the macOS DMG from [Releases](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases). A reachable DSH backend is still required.

The installers may trigger OS security prompts because they are unsigned and not notarized. Check the download source and judge for yourself; macOS install and runtime still need on-device verification.

## Settings and limits

- The tray menu controls the backend and the bubble. Stopping the backend may close a local instance started another way.
- The plugin form starts a local Electron process; the first run may download the runtime, and the update check contacts the release source.
- The host writes task state to a local file under the DSH directory and forwards actions to the browser page over a loopback HTTP route.

## Changelog

### 0.5.6

- DSH 0.4 compatibility: event listeners use the `{ prepend: true }` option (0.4 no longer accepts a boolean third argument), and the client injects the associated service key `uiSession:sessionStatus`. Requires DSH 0.4.0 or newer.

### 0.5.5

- Fixed bubble actions on DSH 0.3.0 (opening a session did nothing; approvals and answers were ignored): the two loopback HTTP bridge routes now declare `auth: 'anonymous'`. DSH 0.3's WebServer defaults every named route to a live authenticated Peer, which neither the separate Electron process nor the page's cookie-only event stream has, so those requests were answered 401 before reaching the plugin. The routes still sit behind DSH's loopback Host/Origin fence, and delivery frames stay gated by the handshake token.

### 0.5.4

- Removed the "PTC + brain delegation" feature: the preset publisher, the delegation gate and ports rows, the subagent worker-route settings card, the running-subagent capsule in the session header, and the bundled PTC preset assets. The plugin is a plain desktop shell again: tray, task bubble, backend control and update checks.
- DSH 0.3.0 compatibility: no longer imports the `foldRequestHeader` export that `@deepseek-ai/dsh-session` no longer provides, so the plugin row loads.

Older versions are in [Releases](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases).

## Development

```sh
npm install
npm run build
npm test
npm run check
```

`npm run dev` starts Electron in development mode; `npm run pack` and `npm run pack:mac` build the Windows and macOS installers.

## Contributing and license

Issues and improvements are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidelines and [SECURITY.md](SECURITY.md) for security reports. Licensed under the [MIT License](LICENSE).
