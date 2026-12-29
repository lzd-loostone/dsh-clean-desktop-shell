# DSH Clean Desktop Shell

DeepSeek Harness 的桌面辅助插件：DSH 页面留在浏览器中，插件提供系统托盘和任务悬浮球。

[English](README.en.md) · [发布版本](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases) · [问题反馈](https://github.com/lzd-loostone/dsh-clean-desktop-shell/issues)

## 功能

- **悬停查看任务**：区分处理中、需要审批、需要回答和已完成的会话，查看子 Agent 运行状态。点击会话跳转到 DSH，也可以在气泡中处理支持的审批和提问。
- **打开 DSH**：右键悬浮球 →「悬浮窗设置」→「启动浏览器」，选择跟随系统或指定浏览器。
- **调整悬浮球**：拖动改变位置。右键打开设置，可切换深浅主题，调整大小、透明度、字号、自动贴边和气泡收起时间。
- **管理后端**：从系统托盘查看状态，启动、重启或关闭本地后端。关闭前请确认没有正在执行的任务。
- **从桌面启动**：首次启动时可选择创建「DeepSeek Harness」快捷方式。双击后，桌面壳按需启动本地 DSH 并使用所选浏览器。

## 安装与升级

**Windows x64 · DSH 0.4.0 及以上**。桌面壳使用 Rust、Win32 和 GDI+，无需安装 Rust、Electron 或 WebView2。

1. 从[发布页](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases)下载对应版本的 `.tgz`，或使用提供的测试包，保存到“下载”文件夹，无需解压。GitHub 自动生成的源码压缩包和 Git 标签不含原生程序。
2. 等待任务结束，从托盘退出旧版桌面壳，再停止 `dsh web`，避免 Windows 锁定插件文件。
3. 在 PowerShell 中执行以下命令。若下载位置不同，请修改第一行。

```powershell
$pkg = (Resolve-Path "$HOME\Downloads\dsh-clean-desktop-shell-0.6.3.tgz").Path
# 仅升级已有安装时，先执行下一行：
# dsh plugin --profile web remove dsh-clean-desktop-shell
dsh plugin --profile web add "$pkg"
dsh web
```

启动后，系统托盘应显示 DSH 图标。若只看到托盘图标，右键选择「任务悬浮窗」→「显示悬浮窗」或「重置位置」。

## 桌面快捷方式

首次运行 `dsh web` 时，选择「是」即可在桌面创建 **DeepSeek Harness**。切换启动浏览器后，双击原快捷方式即可，无需重建。

选择「否」后不会再次询问。右键托盘图标可随时创建、修复或删除快捷方式。插件不会覆盖其他同名文件。若提示找不到后端，请在托盘中选择「设置后端安装文件夹…」，指定 `dsh.cmd` 所在目录。

## 启动浏览器

默认跟随系统。设置仅列出检测到的 ego lite、Google Chrome、Microsoft Edge、Brave 和 Vivaldi。选择 ego lite 后，快捷方式、悬浮球和会话跳转均使用 ego，不修改系统默认浏览器。如果卸载了已选浏览器，请重新选择。

「优先使用独立窗口」默认开启。使用 ego lite 时，请先在 ego 打开 `http://127.0.0.1:3080/`，安装 DeepSeek Harness 应用并保留开始菜单快捷方式。插件按应用标识复用窗口，或指定 DSH 网址启动原生 PWA。未找到注册信息时提示安装，不会改开普通窗口。其他支持的浏览器优先使用 PWA，没有可用的 PWA 时用 `--app` 打开。需要普通标签页或使用 ego 打开自定义地址时，请关闭此开关。

升级后请刷新旧页面。点击任务时，保持目标 DSH 页面在前台，以便它接收会话跳转。Windows 可能限制窗口切到前台。

## 使用说明

- 会话跳转、审批和回答由浏览器中的 DSH 页面接收。操作无响应时，先确认同一后端的 DSH 页面已打开。
- 宿主将任务状态写入 DSH 主目录下的 `desktop-shell-state.json`，通过本机 HTTP 将操作转发到页面。桌面壳启动失败时，查看同目录的 `desktop-shell-launch.log`。主目录默认为 `%USERPROFILE%\.dsh`，可由 `DSH_HOME` 指定。
- 插件模式下，托盘「检查更新」查询 npm，不代表 GitHub 上的最新版本。使用本页的发布包时，请按上述升级步骤更新。

## 更新历史

### 0.6.3

- 修复 ego lite 启动 DSH 时误认 Chrome 图标的问题，并为原生 PWA 显式指定目标网址，避免打开空白窗口。

### 0.6.2

- 新增启动浏览器和独立窗口设置；按浏览器进程匹配窗口，避免点击任务时其他浏览器的页面一起切换会话。

### 0.6.1

- 新增桌面快捷方式，支持后台启动本地 DSH、唤醒已有窗口和合并连续双击请求。
- 新增固定启动入口，升级插件后手动运行一次 `dsh web` 即可切换到新版本，无需重建快捷方式。

### 0.6.0

- **仅支持 Windows x64**。托盘、悬浮球、任务列表、审批与提问、设置和进度提示改为 Rust 原生界面。桌面壳使用单个进程，不再下载或启动 Electron。
- 使用 Windows 原生 API 查找并唤起 PWA 窗口，不再依赖 Koffi。保留 Cordis 状态采集和浏览器桥接。
- 移除任务气泡顶部的彩色长条，保留圆角和状态标记。

### 0.5.6

- 适配 DSH 0.4：事件监听改用 `{ prepend: true }` 选项（0.4 起第三参数不再接受布尔值）；客户端注入改用关联服务键 `uiSession:sessionStatus`。需要 DSH 0.4.0 及以上。

### 0.5.5

- 修复 DSH 0.3.0 下悬浮球操作不生效（点会话不跳转、审批和回答点了没反应）：本机 HTTP 桥接的两条路由显式声明 `auth: 'anonymous'`。0.3 的 WebServer 默认要求已认证 Peer，而桌面壳是独立进程、页面事件流也只带自家 Cookie，于是这些请求被 401 拦在插件之前。路由仍受 dsh 的回环 Host/Origin 栅栏保护，投递帧继续由握手 token 把关。

### 0.5.4

- 移除「PTC + 主脑分工」功能：预设发布器、delegation gate 与端口行、插件设置页的「子代理分工路由」卡片、会话头部的运行中子 Agent 胶囊，以及随插件分发的 PTC 预设资源一并删除。插件回到纯桌面壳：托盘、任务悬浮球、后端控制与更新检查。
- 适配 DSH 0.3.0：不再依赖 `@deepseek-ai/dsh-session` 已不存在的 `foldRequestHeader` 导出，插件行不再加载失败。

更早版本见 [Releases](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases)。

## 开发

```sh
npm ci
npm run build
npm run test:native
npm run build:native
npm test
npm run check
npm pack
```

在 Windows x64 上安装稳定版 Rust、MSVC C++ 构建工具和 Windows SDK。`npm run build` 只构建 JavaScript；`npm run build:native` 编译原生壳，`npm pack` 生成插件包。若原生壳无法启动，请检查是否安装了包含原生程序的发布包，或从源码执行上述构建步骤。

## 贡献与许可

欢迎提交问题和改进建议。贡献方式见 [CONTRIBUTING.md](CONTRIBUTING.md)，安全问题请参考 [SECURITY.md](SECURITY.md)。项目采用 [MIT License](LICENSE)。
