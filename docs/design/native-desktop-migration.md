# 整体检查与 NanaUI 迁移

日期:2026-12-23。范围:LiliaGithub 全部前端、`src-tauri` 后端 crate,以及新的原生桌面端 `desktop/`。

## 结论

- 后端 Rust crate 质量好、测试充分(单元测试 300 多项),只有 IPC 层绑定 Tauri。它应当保留,界面直接调用它。
- 前端是主要负担:状态判断、恢复逻辑和一整套模拟数据写在 WebView 里,与后端重复。
- 原生端 `desktop/` 已经用 NanaUI 重写界面,除有意不迁移的仓库管理外,覆盖旧界面的全部功能(见下方对照表)。满足切换条件之前,旧应用保留可用。

## 架构

### 现状的问题

| 问题 | 位置 | 影响 |
| --- | --- | --- |
| 同一份契约写四遍 | Rust 契约、TypeScript 类型、约 8.8k 行的 `fallback` 模拟、生成的命令清单 | 每加一个命令改四处,模拟行为与真实行为会分叉 |
| 业务判断在前端 | 首页优先级、同步下一步、恢复指引 | 不能脱离界面测试 |
| 巨型文件 | `github.rs` 10.8k、`RepoProjectPanel.vue` 5.7k、`repos.rs` 5.6k、`settings.rs` 5.0k、`Home.vue` 4.4k | 改动冲突多,难以定位 |
| GitHub 地址写死 | `github.rs` 约 40 处 | 无法指向测试服务或 GitHub Enterprise,响应解析缺少验证 |
| 安装包进入 Git | `dist-install-packages/`(14 MB) | 仓库膨胀,产物与源码可能不一致 |

写死地址的后果已经出现:代码审查讨论的分页字段没有按 GitHub 的命名解析,只要 PR 有审查讨论,读取就会失败。本次已修复并补了测试。

### 新结构

```text
src-tauri/crates/lilia_github_contracts   契约(唯一一份)
src-tauri/crates/workspace                Git、GitHub、设置、运行、任务
    └─ feature tauri-commands             只有旧应用需要,原生端关闭
desktop/                                  NanaUI 原生端
    host.rs        设置文件、打开外部程序、事件
    state.rs       应用状态与后台任务
    inbox.rs       收件箱的界面状态;归类规则在 workspace crate
    sync.rs        同步按钮的下一步(纯函数)
    checkouts.rs   检出与合并 PR 的界面流程;目录与分支的处理在 workspace crate
    dependencies.rs  依赖更新的标题解析与批量合并
    handoff.rs     交给 LiliaCode 的任务内容(纯函数)与投递
    workflow_graph.rs  工作流的任务依赖(纯函数)
    workflow_inputs.rs  手动运行 workflow 的参数(纯函数)
    tray.rs        托盘菜单
    program.rs     窗口、快捷键、命令面板
    ui/            页面
```

原生端直接调用 Rust 函数并使用契约类型,没有 IPC、TypeScript 类型和模拟层。它读写与旧应用相同的数据目录和钥匙串,不需要重新登录。两个应用不要同时运行:设置文件没有跨进程协调,后写入的一方会覆盖另一方。

### 后续优化顺序

1. `github.rs` 按 issue、pull request、actions、release、repository、auth 拆成子模块,并把服务地址收拢成一处可注入的配置。
2. `repos.rs` 按状态读取、提交、分支、同步、冲突、储藏拆分。
3. 切换完成后删除 `src/`、IPC 层与命令清单,目录改为根级 `crates/` 与 `desktop/`。
4. 从 Git 移除安装包,只由 Release 流程产出。

`desktop/Cargo.lock` 必须提交,并跟随 NanaUI 仓库的锁文件更新:NanaUI 依赖 winit 预发布版本,自行解析会得到不兼容的组合。

## 产品

### 多余

| 内容 | 处理 |
| --- | --- |
| 首页的贡献热力图与语言占比 | 移除,不帮助决定下一步 |
| 规则集、分支保护、Actions 权限、组织概览 | 不迁移,低频且网页更合适 |
| 个人资料编辑、账号 README | 不迁移 |
| 只有图标的工具栏 | 改为带文字的主操作,次要操作进菜单 |

### 缺少

全局搜索与命令面板(Ctrl+K)、取消 Actions 运行和安装包已在原生端实现。其余缺口和优先级见[产品定位与路线图](../product.md)。

## 新的界面

- **标题栏**:工作区切换、搜索与命令、任务状态。
- **左侧导航**:收件箱、全部仓库、收藏、分组、最近仓库。设置与账号在底部。
- **收件箱**取代首页:左边是分组清单,每条写明原因;右边直接打开对应的 PR、Issue 或运行。规则见[产品定位](../product.md#收件箱规则)。
- **仓库页**:所有页面平铺成文字标签,不再有第二层导航。
- **一个同步按钮**:根据状态显示发布、拉取、合并远端、推送或检查更新。
- **左列表、右详情**:改动、历史、Issue、PR、Actions、Release 使用同一结构;提交框固定在改动列表底部。
- **先确认再丢失**:丢弃改动、删除分支、合并 PR、带着冲突标记完成处理,都会先说明后果。

快捷键:Ctrl+K 搜索,Ctrl+1 收件箱,Ctrl+2 全部仓库,Ctrl+, 设置,Ctrl+R 刷新,Ctrl+S 同步当前仓库,Ctrl+O 添加仓库,Ctrl+Enter 提交。

## 功能对照

| 能力 | 旧应用 | 原生端 |
| --- | --- | --- |
| 多工作区、多目录、扫描、收藏、隐藏 | ✓ | ✓ |
| 暂存、提交、丢弃、储藏、差异 | ✓ | ✓ |
| 历史、拣选、还原提交 | ✓ | ✓ |
| 分支新建、切换、合并、删除 | ✓ | ✓ |
| 分支重命名、变基、重置、改上游 | ✓ | ✓ |
| 冲突处理与继续 | ✓ | ✓ |
| 文件浏览 | ✓ | ✓ |
| 运行项目与输出 | ✓ | ✓ |
| 运行历史、托盘菜单 | ✓ | ✓ |
| 设备码登录 | ✓ | ✓ |
| 浏览与克隆 GitHub 仓库 | ✓ | ✓ |
| 新建 GitHub 仓库 | ✓ | ✓ |
| Issue、PR 的浏览、新建、回复、关闭 | ✓ | ✓ |
| PR 检查、差异、提交审查、合并 | ✓ | ✓ |
| 逐行评论、回复审查讨论、编辑评论 | ✓ | ✓ |
| 解决审查讨论、已看标记、检出 PR、合并后收尾 | — | ✓ |
| 依赖更新批量合并 | — | ✓ |
| 按段暂存、修改上次提交 | — | ✓ |
| 手动运行 workflow | — | ✓ |
| 跨仓库搜索代码、Issue 与 PR | — | ✓ |
| GitHub Discussions | ✓ | ✓ |
| Actions 日志、重跑、取消 | ✓ | ✓ |
| Actions 产物预览、流程图 | ✓ | ✓ |
| Release 浏览、新建、删除 | ✓ | ✓ |
| Release 编辑、附件上传 | ✓ | ✓ |
| 分组的新建与管理 | ✓ | ✓ |
| 关注仓库、LiliaCode 任务交接 | ✓ | ✓ |
| 仓库管理(设置、规则、权限) | ✓ | 不迁移 |

## 切换条件

功能对照已经补齐。删除旧界面之前还需要满足:

1. 在 Windows 真机上用真实 GitHub 账号走完登录、同步、合并,并确认托盘与安装包可用。
2. Release 流程实际产出过一次原生端安装包。
3. 原生端支持单实例。✓ 再次启动会把已在运行的窗口带回前面,包括藏在托盘里时;同一份数据目录只有一个进程读写。Wayland 不允许应用自行聚焦,窗口可能留在后面。

## 验证方式

```bash
cd desktop
cargo test                     # 真实 Git 仓库 + 无窗口界面
tests/github/run.sh            # 本地假 GitHub:登录、Issue、PR、Discussions、Actions、Release、新建仓库
```

打包:

```bash
cargo build --profile dist
nana-packager package --config nana-package.toml --exe target/dist/lilia-github --out target/package
```

`nana-packager` 来自 NanaUI 仓库,版本须与 `desktop/Cargo.toml` 的 rev 相同。升级应用版本时同时修改 `Cargo.toml` 与 `nana-package.toml`。

`tests/github/run.sh` 只在 Linux 上运行,凭据写入临时密钥环。
