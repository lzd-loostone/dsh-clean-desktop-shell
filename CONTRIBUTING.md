# 参与贡献（Contributing）

感谢你对 `dsh-clean-desktop-shell` 感兴趣！这是一个小项目，但任何形式的贡献都受欢迎：修 bug、加功能、改进文档、提 issue 都行。

## 项目结构

```
desktop-shell/
├── native/              # Windows x64 Rust 原生桌面壳
├── src/                 # Cordis 插件及浏览器桥接
├── lib/                 # JavaScript 构建产物
├── scripts/             # 构建脚本
├── cordis.patch.yml     # DSH 插件注册（bundle patch）
└── package.json         # 插件元数据及脚本
```

## 环境准备

仅支持 Windows x64。安装 Node.js、稳定版 Rust、MSVC C++ 构建工具和 Windows SDK，然后运行：

```sh
npm install
npm run build
npm run test:native
npm run build:native
npm test
npm run check
npm pack
```

`npm run build` 只构建 JavaScript，`npm run build:native` 编译原生壳。安装插件时使用生成的压缩包绝对路径。

## 开发约定

- **代码注释用英文**；面向用户的文案（弹窗、菜单）用中文。
- 模块用 ESM（项目 `"type": "module"`）。
- **不要硬编码**：路径、端口、URL 等尽可能走配置/常量。
- 保持 Cordis 状态采集和浏览器桥接与原生壳的协议一致。

## 提交规范

- **原子化提交**：一个 commit 只做一件事（一个 fix / 一个 feature），便于回滚和 review。
- 提交信息风格（参考 [Conventional Commits](https://www.conventionalcommits.org/)）：

```
type: 一句话摘要

- 具体说明（可选，bullet 列表）
```

  `type` 用 `fix` / `feat` / `docs` / `chore` / `build` / `ci` 等。摘要用英文（项目历史惯例），说明可以中英混合。

- 提交前运行与改动相关的测试和 `npm run check`。

## 提 PR 流程

1. Fork 本仓库，`git checkout -b fix/xxx` 开分支。
2. 提交改动（遵守上面的提交规范）。
3. 推送分支，发起 PR。PR 描述参考 `.github/PULL_REQUEST_TEMPLATE.md`。
4. 描述里尽量说明：改了什么、为什么、怎么测试。

## 报告问题（Issue）

- Bug 请用 `.github/ISSUE_TEMPLATE/bug_report.yml` 模板，尽量附上复现步骤和截图/日志。
- 功能建议用 `feature_request.yml`。
- 安全漏洞请走 [SECURITY.md](SECURITY.md) 的私密披露流程，不要公开贴。

## 行为准则

参与本项目即表示同意遵守 [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)。
