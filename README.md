# DSH Clean Desktop Shell

DeepSeek Harness 的桌面辅助插件：DSH 页面留在浏览器中，插件提供系统托盘、任务悬浮球和子代理分工设置。

[English](README.en.md) · [发布版本](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases) · [问题反馈](https://github.com/lzd-loostone/dsh-clean-desktop-shell/issues)

## 功能

- **任务悬浮球**：查看会话状态，打开会话，处理支持的审批和提问。
- **系统托盘**：查看后端状态，启动、重启或停止后端，打开 DSH 网页。
- **PTC + 主脑分工**：在插件设置中配置执行子代理的 provider、model 和可选思考档位；会话头部可显示运行中的子代理。

悬浮球的页面操作需要浏览器中的 DSH 页面接收；页面未打开时会尝试打开浏览器。浏览器窗口不能保证被切到前台。

## 安装

### DSH 插件

```sh
dsh plugin --profile web add 'github:lzd-loostone/dsh-clean-desktop-shell'
```

重启 `dsh web` 后启动托盘和悬浮球。首次运行需要准备 Electron 运行时；也可通过 `DSH_SHELL_ELECTRON_DIR` 指定本地运行时。

### 独立安装包

从 [Releases](https://github.com/lzd-loostone/dsh-clean-desktop-shell/releases) 下载 Windows 安装包或 macOS DMG。运行仍需要可访问的 DSH 后端。

Windows 和 macOS 安装包可能因未签名或未公证触发系统安全提示。请先核对下载来源并自行评估；macOS 的安装和运行尚需实机验证。

## 设置和限制

- 托盘菜单提供后端控制和悬浮球设置。停止后端可能关闭由其他方式启动的本地实例。
- 在 DSH 插件设置中选择子代理分工路由；未配置时，相关预设会拒绝派发执行代理。
- 插件形态会启动本机 Electron 进程，首次使用可能下载运行时；检查更新会访问相应发布源。
- 宿主会将任务状态写入 DSH 目录下的本地状态文件，并通过本机 HTTP 路由向浏览器页面转发操作。

## 开发

```sh
npm install
npm run build
npm test
npm run check
```

`npm run dev` 启动 Electron 开发模式；`npm run pack` 和 `npm run pack:mac` 分别构建 Windows 与 macOS 安装包。部分契约测试需要额外的 DSH 源码与运行环境，见项目测试脚本。

## 贡献与许可

欢迎提交问题和改进建议。贡献方式见 [CONTRIBUTING.md](CONTRIBUTING.md)，安全问题请参考 [SECURITY.md](SECURITY.md)。项目采用 [MIT License](LICENSE)。
