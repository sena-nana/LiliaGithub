# LiliaGithub

独立维护者的收件箱与处理台:打开就知道哪个仓库需要你,并且当场处理完。

LiliaGithub 面向一个人维护很多仓库的开发者,把本地仓库状态、Pull Request、Issue 和 Actions 结果放进同一个桌面应用。定位、用户故事和优先级见[产品定位与路线图](./product.md)。

框架核心能力使用 LiliaUI:共享组件、主题、右键菜单、桌面壳层基础和公共样式由 `@lilia/ui` 提供;本仓库保留 GitHub 工作区业务和应用专属 Tauri 边界。

## 当前能力

- 工作区扫描、本地仓库分组、仓库状态总览和 GitHub 时间线。
- 单仓库暂存、提交、pull、push、checkout、分支、历史、文件树和 README 视图。
- GitHub 仓库元信息、Issues、Pull Requests、Discussions、Actions 和 Releases。
- Issue / Pull Request 筛选、详情时间线、创建流程、checks 和合并操作。
- Actions run 详情、job 图、job 日志和 artifact 预览。
- 快速启动命令候选、按仓库保存配置、运行状态轮询和最近输出日志。
- pull / push 批量预检和队列执行。

## 当前阶段

1.0 beta,以 Windows 桌面应用为主。界面正在从 Tauri 迁移到原生桌面端,进度见[迁移说明](./design/native-desktop-migration.md);接下来的重点是可信的收件箱。应用不追求与 GitHub 网页端对齐。

## 开始使用

```bash
npm install --global corepack@0.35.0
corepack enable yarn
corepack yarn install
corepack yarn dev
```

更多本地开发命令见[开发启动](./guide/development.md)。
