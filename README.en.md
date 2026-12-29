# DSH Clean Desktop Shell

A desktop companion for DeepSeek Harness (DSH): the DSH page stays in your browser, while the plugin provides a system tray and a task bubble.

[中文](README.md) · [Releases](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases) · [Issues](https://github.com/lzd-loostone/dsh-clean-desktop-shell/issues)

## Features

- **Hover to see tasks.** Check running sessions, pending approvals and questions, completed tasks, and subagent activity. Click a session to open it in DSH or handle supported approvals and questions in the bubble.
- **Open DSH.** Right-click the bubble and choose 悬浮窗设置 → 启动浏览器 to follow the system default or select a browser.
- **Customize the bubble.** Drag to move it. Right-click to change the theme, size, opacity, font size, edge snapping, or auto-hide delay.
- **Manage the backend.** Use the tray to check, start, restart, or stop the local backend. Finish running tasks before stopping it.
- **Launch from the desktop.** Accept the first-run prompt to create a DeepSeek Harness shortcut. Double-click it to start local DSH if needed and use your selected browser.

## Install or upgrade

**Windows x64 · DSH 0.4.0 or later**. The native shell uses Rust, Win32, and GDI+. You do not need to install Rust, Electron, or WebView2.

1. Download the `.tgz` from [Releases](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases) or use a supplied test package. Save it to Downloads without extracting it. Git tags and source archives do not include the native executable.
2. Finish running tasks, exit the old shell from the tray, then stop `dsh web` to release Windows file locks.
3. Run these commands in PowerShell. Adjust the first line if you saved the archive elsewhere.

```powershell
$pkg = (Resolve-Path "$HOME\Downloads\dsh-clean-desktop-shell-0.6.3.tgz").Path
# Upgrades only: uncomment the next line to remove the installed version.
# dsh plugin --profile web remove dsh-clean-desktop-shell
dsh plugin --profile web add "$pkg"
dsh web
```

Look for the DSH tray icon. If the bubble is missing, right-click the icon and use 任务悬浮窗 → 显示悬浮窗 (show) or 重置位置 (reset position).

## Desktop shortcut

On the first run of `dsh web` after installation, choose **Yes** to create **DeepSeek Harness** on your desktop. The existing shortcut picks up browser changes without needing to be recreated.

Choosing **No** dismisses the prompt permanently. Use the tray to create, repair, or remove the shortcut later. The plugin leaves unrelated files with the same name untouched. If it cannot find DSH, choose 设置后端安装文件夹… in the tray and select the folder containing `dsh.cmd`.

## Launch browser

The shell follows the system default unless you select an installed browser: ego lite, Google Chrome, Microsoft Edge, Brave, or Vivaldi. Selecting ego lite routes the shortcut, bubble, and session links to ego without changing the Windows default. If you uninstall the selected browser, choose another one.

优先使用独立窗口 (prefer a standalone window) is on by default. For ego lite, first install DeepSeek Harness from `http://127.0.0.1:3080/` in ego and keep its Start menu shortcut. The shell checks the registered application identity, focuses its window or launches the PWA with the DSH URL. A missing registration prompts you to install the app instead of opening a regular window. Other supported browsers prefer an installed PWA and fall back to `--app`. Turn the option off for regular tabs or custom ego URLs.

Refresh existing pages after upgrading. Keep the target DSH page in the foreground when selecting a session. Windows may prevent the shell from bringing a window to the front.

## Usage notes

- Session navigation, approvals, and answers require the DSH page. If an action has no effect, open the page connected to the same backend.
- The host writes task state to `desktop-shell-state.json` in the DSH home directory and relays actions over loopback HTTP. Check `desktop-shell-launch.log` there for startup errors. The directory defaults to `%USERPROFILE%\.dsh` unless `DSH_HOME` is set.
- In plugin mode the tray checks npm, which may differ from GitHub Releases. For GitHub archives, follow the upgrade steps above.

## Changelog

### 0.6.3

- Launch the registered ego lite PWA with an explicit destination URL to avoid a blank window. Imported Chrome icons are not treated as proof of installation.

### 0.6.2

- Choose a browser and standalone window mode. The shell matches browser processes and targets the focused page for session navigation.

### 0.6.1

- Added a desktop shortcut that starts local DSH in the background, focuses an existing window, and combines repeated launch requests.
- A stable launcher selects the new version after you run `dsh web` once following an upgrade. You do not need to recreate the shortcut.

### 0.6.0

- **Windows x64 only.** The tray, bubble, task list, approval and question forms, settings, and progress dialogs now run in a single native Rust process. The shell no longer downloads or launches Electron.
- The shell uses Windows APIs instead of Koffi to find and focus PWA windows. The Cordis collector and browser bridge remain in place.
- Removed the color strip at the top of the task list, keeping the rounded corners and status indicators.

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
npm ci
npm run build
npm run test:native
npm run build:native
npm test
npm run check
npm pack
```

Install stable Rust, MSVC C++ build tools, and the Windows SDK on Windows x64. `npm run build` builds JavaScript only; `npm run build:native` compiles the native shell, and `npm pack` creates the plugin archive. If the shell fails to start, check that the installed release archive contains the native binary, or build from source using the steps above.

## Contributing and license

Issues and improvements are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidelines and [SECURITY.md](SECURITY.md) for security reports. Licensed under the [MIT License](LICENSE).
