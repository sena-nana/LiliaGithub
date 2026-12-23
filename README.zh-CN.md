<!-- 若要更换 README 截图，使用 VITE_README_SHOWCASE=1 启动前端，并刷新 .github/assets/home-overview.png 与 .github/assets/repo-detail.png。repo-detail 资产应覆盖 Issues、Pull Requests 和 Actions。 -->

> [English](README.md) | 简体中文 | [网页版文档](https://sena-nana.github.io/LiliaGithub/)

> **开发状态声明**
>
> LiliaGithub 处于 1.0 beta。核心仓库工作流和 GitHub 协作已经可用，界面正在从 Tauri 迁移到原生桌面端。当前重点是让收件箱可信、并能当场处理完。重要仓库工作应保存在 Git 和 GitHub 中，不要只依赖应用本地状态。

<p align="center">
  <img src="./src-tauri/icons/icon.png" width="128" alt="LiliaGithub logo" />
</p>

<h1 align="center">LiliaGithub</h1>

<p align="center">
  <a href="https://github.com/sena-nana/LiliaGithub/releases">
    <img alt="LiliaGithub release" src="https://img.shields.io/github/v/release/sena-nana/LiliaGithub?include_prereleases">
  </a>
</p>

<p align="center"><strong>独立维护者的收件箱与处理台：打开就知道哪个仓库需要你，并且当场处理完。</strong></p>

<p align="center">LiliaGithub 将本地多仓库状态、单仓库操作、GitHub 项目查看、个人工作区管理和推送活动跟踪整合进一个紧凑的桌面应用。</p>

<p align="center">
  <img src="./.github/assets/home-overview.png" alt="LiliaGithub 工作区总览" />
</p>

<p align="center"><strong>工作区总览</strong></p>

<p align="center">
  <img src="./.github/assets/repo-detail.png" alt="LiliaGithub 仓库详情" />
</p>

<p align="center"><strong>仓库详情：Issues、Pull Requests 和 Actions</strong></p>

---

## 产品定位

LiliaGithub 面向一个人维护很多仓库的开发者，其中相当一部分改动由 Agent 和 Dependabot 提交。它回答三个问题：哪里需要处理、能不能合并、仓库是不是最新，并让你在应用里直接处理完。

它不追求与 GitHub 网页端对齐。Git 和 GitHub 始终是业务真值，仓库规则、权限和组织管理等低频操作继续在网页端完成。改代码的工作交给 LiliaCode。

用户故事、收件箱规则、界面方向和不做的内容见[产品定位与路线图](docs/product.md)。

## 阶段目标

- `M1 可信的收件箱`：去除噪音，定时刷新，可以忽略和稍后处理，新事项有系统通知。
- `M2 当场处理`：在收件箱内审查、合并和处理失败，批量合并依赖更新，收回 LiliaCode 的结果。
- `M3 切换`：原生端取代 Tauri 界面，签名安装包和自动更新可用。
- `M4 补全`：按段暂存、修改上次提交、手动触发 workflow、跨仓库搜索。

## Lilia 系列

Lilia 是面向高协同工程工作流的工具链应用系列。系列应用共享可观察的本地状态、紧凑桌面壳、可恢复工作流，以及由人清晰控制自动化边界的设计取向。

LiliaGithub 聚焦 GitHub 工作区周边的仓库操作。它通过 LiliaUI 使用桌面壳基础、主题系统、右键菜单模型、共享组件和工程工具交互语言，但不包含 LiliaCode 的 Agent 运行时、聊天时间线、provider 配置或任务编排功能。

## 核心差异

- 工作区优先的仓库视图：扫描本地工作区，将仓库状态、分支、变更、历史和同步状态放在同一套界面里。
- 聚焦单仓库操作：在单仓库界面完成暂存、提交、pull、push、checkout、必要时打开远端页面和打开本地文件夹。
- GitHub 项目查看：把仓库、issue、pull request、review、release 和 discussion 信息带入桌面端，减少频繁切换浏览器。
- 项目总览与个人控制：在项目总览查看仓库状态和待处理 Attention，并通过各自页面管理账号仓库、关注仓库和个人偏好。
- 推送活动回顾：在管理仓库的同一界面查看最近推送、待推送变更、CI / release 结果和同步问题。
- 快速启动命令：保存仓库启动目标，轮询运行状态，并查看最近输出日志，而不是把主工作区改造成纯终端界面。
- 队列化同步工作流：对 pull / push 做预检，并按受控队列执行。
- 紧凑桌面工作台：保持安静、高密度、可扫描的界面，让仓库内容始终是主角。

## 功能状态

<!-- 由 docs/feature-status.json 通过 scripts/sync-feature-status.mjs 生成。请修改数据源后运行 yarn feature-status:generate。 -->

以下内容由项目的 Feature Status 单一真值生成。只有当前 main 分支上可用的用户功能才会标记为完成。最近核对时间：2026-12-23。

### 本地 Git 和仓库管理

- [x] 工作区选择和本地 Git 仓库扫描。
- [x] 仓库状态、分支、变更、历史和仓库详情视图。
- [x] 暂存、提交、pull、push、checkout、打开远端页面和打开文件夹。
- [x] pull / push 批量预检和队列执行。
- [x] GitHub 设备码授权和系统钥匙串凭证复用。
- [x] 应用内冲突、同步失败和多步骤恢复指引。
- [ ] 后台检查所有仓库的远端更新。 `M1`
- [ ] 按段暂存和修改上次提交。 `M4`

### GitHub 项目和协作视图

- [x] GitHub 仓库元信息、star、fork、topic、release、默认分支状态和仓库设置。
- [x] Issue 浏览、筛选、详情时间线、模板辅助创建和路由持久化筛选状态。
- [x] Pull Request 浏览、筛选、详情时间线、checks、创建、合并和路由持久化筛选状态。
- [x] Issue 和 Pull Request 详情中的 Discussion Markdown 时间线。
- [x] 基于关联 Issue 和 Pull Request 分组的仓库 Milestones。
- [x] Issue 和 Pull Request 详情中的已关联 project 字段元数据。
- [x] Actions run 详情、job 与 workflow 图、日志、artifact 预览、失败诊断和重跑。
- [x] 当前工作区最近 Issue、Pull Request、workflow run、push 和同步事件的项目总览时间线。
- [x] Release 列表和状态管理。
- [x] GitHub Discussions 浏览、详情查看和主题创建。
- [x] 包含 Changed Files、thread、回复和 review 提交的完整 Pull Request Code Review。
- [x] 具备可恢复写入的 Issue、Pull Request 和 Discussion 评论往返。
- [x] 取消 Actions 运行(原生端)。
- [ ] PR 检出到本地、解决审查讨论，以及结合检查结果的合并。 `M2`
- [ ] 跨仓库批量合并依赖更新 PR。 `M2`
- [ ] 手动触发 Actions workflow。 `M4`
- [ ] 跨仓库搜索 Issue 和 Pull Request。 `M4`

### 个人工作区

- [x] GitHub 账号连接和个人资料管理。
- [x] 账号仓库范围、列表偏好、本地工作区偏好和主题持久化。
- [x] 个人与组织仓库浏览、仓库创建和克隆到工作区流程。
- [x] 关注仓库和仓库通知偏好。
- [x] 本地仓库收藏和仓库分组。
- [x] 首页 Attention / Today / Continue 决策视图，提供原因、下一步、Review 请求、已分配 Pull Request、失败 Workflow、本地阻塞和可恢复工作区上下文。
- [x] 从完整 Pull Request Review 和失败 Workflow 发起结构化 LiliaCode 修复任务交接，包含来源上下文、验收条件和结果返回路径。
- [x] 支持多个根目录和工作区独立偏好的多个命名工作区。
- [ ] 定时刷新、只保留当前有效事项、可忽略和稍后处理的收件箱。 `M1`
- [ ] 在收件箱内直接审查、合并和处理失败。 `M2`
- [ ] LiliaCode 任务的进展和结果回到收件箱。 `M2`

### 快速启动

- [x] 仓库启动候选发现和选择。
- [x] 按仓库保存快速启动配置。
- [x] 启动运行状态轮询和最近输出日志。
- [x] 启动历史和失败诊断。
- [x] 托盘菜单显示正在运行和最近启动的项目脚本，可快速停止或再次运行。

### 桌面体验

- [x] 支持工作区、仓库、个人资料和设置导航的紧凑桌面壳。
- [x] 窗口位置、尺寸和最大化状态恢复。
- [x] 浅色和深色主题。
- [x] 仓库操作的右键菜单和确认弹层。
- [x] 面向重复 GitHub 操作的键盘导航。
- [ ] 新事项的系统通知。 `M1`

### 构建和发布

- [x] Windows 桌面应用打包。
- [x] 覆盖测试、构建、Rust 检查和 Feature Status 生成一致性的贡献者验证命令。
- [x] GitHub Actions CI、文档构建和 release 打包工作流。
- [ ] 签名安装包集成。 `M3`
- [ ] 原生端取代 Tauri 界面。 `M3`
- [ ] 应用自动更新。 `M3`

## 项目结构

```text
LiliaGithub/
├── docs/                       # VitePress 文档
├── scripts/                    # 贡献者命令和 Tauri 辅助脚本
├── src/                        # Vue 3 前端
│   ├── components/             # GitHub 业务组件;共享 UI 来自 LiliaUI
│   ├── pages/                  # 工作区、仓库和设置页面
│   ├── services/               # 前端服务和状态辅助逻辑
│   ├── styles/                 # GitHub 专属样式补充;共享样式来自 LiliaUI
│   ├── router.ts
│   └── main.ts
├── src-tauri/                  # Tauri 2 Rust 端
│   ├── icons/
│   ├── src/                    # IPC 命令和桌面集成
│   └── tauri.conf.json
├── desktop/                    # NanaUI 原生桌面端(独立 workspace 与工具链)
├── tests/                      # Vitest 测试
├── package.json
└── yarn.lock
```

## 早期开发

LiliaGithub 固定使用 Node.js 26.5.0、Corepack 0.35.0 和 Yarn 4.17.1。Node.js 26 不再内置 Corepack，因此首次使用时需显式安装，再从仓库根目录运行贡献命令。

```bash
# 1) 安装 Corepack 并启用仓库要求的 Yarn shim
npm install --global corepack@0.35.0
corepack enable yarn

# 2) 安装依赖
yarn install

# 3) 仅启动 Vite 前端
yarn dev

# 4) 启动 Tauri 桌面端
yarn tauri:dev

# 5) 运行测试、前端构建和 Tauri Rust 编译检查
yarn verify

# 6) 启动、构建或预览文档站
yarn docs:dev
yarn docs:build
yarn docs:preview
```

如果 `yarn --version` 不是 `4.17.1`，请显式通过 Corepack 运行命令，例如 `corepack yarn install` 和 `corepack yarn dev`。

### 原生桌面端(预览)

`desktop/` 是用 NanaUI 重写的原生界面,与 Tauri 应用共用后端 crate、设置和已保存的凭据,请不要同时运行两者。Release 流程会把它的安装包加入同一份草稿 Release;功能对照与切换条件见[迁移说明](docs/design/native-desktop-migration.md)。

```bash
cd desktop
cargo run
cargo test
```

## 首发发布打包

发布打包由 GitHub Actions release workflow 驱动。当前版本同步在 `package.json`、`src-tauri/Cargo.toml` 与 `src-tauri/tauri.conf.json`，本次发布版本为 `1.0.0-beta.1`。

### `v1.0.0-beta.1` 发布说明

本次发布记录版本对齐为 `v1.0.0-beta.1`，并同步 Tauri 与 Rust 打包版本号。

- Issues 和 PR 已接入更紧凑的筛选列表、路由持久化筛选状态、模板创建入口和详情侧栏。
- Actions 已接入应用内运行详情、job 日志、更收敛的运行列表和 workflow 节点图。
- issue 和 pull request 详情可以渲染 discussion Markdown 时间线。
- GitHub Projects 元数据在缺少 `read:project` 权限时会降级处理，不再阻断仓库协作视图。
- 侧边栏新增创建仓库入口，创建表单从设置页拆出复用。

推送 `v*` tag 后，workflow 会运行验证并为 draft release 构建 Windows Tauri 安装包。正式发布前应下载产物，并手动验证安装、启动、基础窗口行为、仓库扫描和卸载流程。当前发布产物以 Windows 为主。

发布仓库需要配置以下 GitHub Actions secrets：

- `WINDOWS_CERTIFICATE`：Base64 编码的 Windows 代码签名 PFX。
- `WINDOWS_CERTIFICATE_PASSWORD`：PFX 导入密码。
- `WINDOWS_CERTIFICATE_THUMBPRINT`：PFX 导入后的 SHA-1 证书指纹。

未配置 Windows 证书时，workflow 仍会生成未签名安装包。

Tauri 图标源文件是 [src-tauri/icons/icon.png](src-tauri/icons/icon.png)。

## 感谢

- LiliaUI 提供 LiliaGithub 使用的共享桌面壳基础、通用组件、主题令牌、右键菜单和 page/shell 样式。
