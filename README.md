# DSH Clean Desktop Shell

DeepSeek Harness 的桌面辅助插件：DSH 页面留在浏览器中，插件提供系统托盘和任务悬浮球。

[English](README.en.md) · [发布版本](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases) · [问题反馈](https://github.com/lzd-loostone/dsh-clean-desktop-shell/issues)

## 功能

- **任务悬浮球**：查看会话状态，打开会话，处理支持的审批和提问。
- **系统托盘**：查看后端状态，启动、重启或停止后端，打开 DSH 网页。

悬浮球的页面操作需要浏览器中的 DSH 页面接收；页面未打开时会尝试打开浏览器。浏览器窗口不能保证被切到前台。

## 安装

### DSH 插件

```sh
dsh plugin --profile web add 'github:lzd-loostone/dsh-clean-desktop-shell'
```

重启 `dsh web` 后启动托盘和悬浮球。需要 DSH 0.4.0 及以上（本版本适配了 0.4 的关联服务键与事件选项）。首次运行需要准备 Electron 运行时；也可通过 `DSH_SHELL_ELECTRON_DIR` 指定本地运行时。

### 独立安装包

从 [Releases](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases) 下载 Windows 安装包或 macOS DMG。运行仍需要可访问的 DSH 后端。

Windows 和 macOS 安装包可能因未签名或未公证触发系统安全提示。请先核对下载来源并自行评估；macOS 的安装和运行尚需实机验证。

## 设置和限制

- 托盘菜单提供后端控制和悬浮球设置。停止后端可能关闭由其他方式启动的本地实例。
- 插件形态会启动本机 Electron 进程，首次使用可能下载运行时；检查更新会访问相应发布源。
- 宿主会将任务状态写入 DSH 目录下的本地状态文件，并通过本机 HTTP 路由向浏览器页面转发操作。

## 更新历史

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
npm install
npm run build
npm test
npm run check
```

`npm run dev` 启动 Electron 开发模式；`npm run pack` 和 `npm run pack:mac` 分别构建 Windows 与 macOS 安装包。

## 贡献与许可

欢迎提交问题和改进建议。贡献方式见 [CONTRIBUTING.md](CONTRIBUTING.md)，安全问题请参考 [SECURITY.md](SECURITY.md)。项目采用 [MIT License](LICENSE)。
