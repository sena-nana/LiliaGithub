//! 用真实的 Git 仓库和本地远端跑完整的界面流程。
//!
//! 设置 `LILIA_SHOTS=<目录>` 时,每个关键画面另存一张 PNG。没有可用的图形设备时跳过。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lilia_github_desktop::program::Desktop;
use lilia_github_desktop::state::{App, RepoKey, Route, Tab};
use nana_ui::{InputModifiers, KeyState, RuntimeApplication, WindowDescriptor};
use nana_ui_devtools::agent::{AccessibilityDumpNode, Target};
use nana_ui_devtools::headless::{
    HeadlessFileDialog, HeadlessHost, HeadlessOptions, headless_geometry,
};
use nana_ui_devtools::offscreen;
use nana_ui_platform::WindowId;

const WINDOW: WindowId = WindowId::PRIMARY;

/// 数据目录由环境变量指定,同一进程内的用例不能并行。
static SERIAL: Mutex<()> = Mutex::new(());

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("lilia-desktop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("code")).unwrap();
        Self { root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// 一个有远端、有一次提交的仓库。
    fn repository(&self, name: &str) -> PathBuf {
        let remote = self.path(&format!("{name}.git"));
        git(
            &self.root,
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                &remote.to_string_lossy(),
            ],
        );
        let seed = self.path(&format!("seed-{name}"));
        git(
            &self.root,
            &[
                "clone",
                "-q",
                &remote.to_string_lossy(),
                &seed.to_string_lossy(),
            ],
        );
        identify(&seed);
        std::fs::create_dir_all(seed.join("src")).unwrap();
        std::fs::write(
            seed.join("README.md"),
            format!("# {name}\n\n示例仓库。\n\n- 第一项\n- 第二项\n"),
        )
        .unwrap();
        std::fs::write(
            seed.join("src/main.rs"),
            "fn main() {\n    println!(\"你好\");\n}\n",
        )
        .unwrap();
        git(&seed, &["add", "-A"]);
        git(&seed, &["commit", "-q", "-m", "初始提交"]);
        git(&seed, &["push", "-q", "-u", "origin", "HEAD:main"]);
        let work = self.path("code").join(name);
        git(
            &self.root,
            &[
                "clone",
                "-q",
                &remote.to_string_lossy(),
                &work.to_string_lossy(),
            ],
        );
        identify(&work);
        work
    }

    /// 别人在远端推了一次提交。
    fn push_from_elsewhere(&self, name: &str, file: &str, content: &str, message: &str) {
        let seed = self.path(&format!("seed-{name}"));
        std::fs::write(seed.join(file), content).unwrap();
        git(&seed, &["add", "-A"]);
        git(&seed, &["commit", "-q", "-m", message]);
        git(&seed, &["push", "-q", "origin", "HEAD:main"]);
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn git(directory: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(directory)
        .args(arguments)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn identify(directory: &Path) {
    git(directory, &["config", "user.name", "Lilia"]);
    git(
        directory,
        &["config", "user.email", "lilia@example.invalid"],
    );
    git(directory, &["config", "commit.gpgsign", "false"]);
}

/// 桌面通知服务,记下收到的通知。
#[derive(Clone, Default)]
struct NotificationServer {
    received: Arc<Mutex<Vec<(String, String)>>>,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl NotificationServer {
    fn get_capabilities(&self) -> Vec<String> {
        vec!["actions".into(), "body".into()]
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        _app: String,
        _replaces: u32,
        _icon: String,
        title: String,
        body: String,
        _actions: Vec<String>,
        _hints: HashMap<String, zbus::zvariant::OwnedValue>,
        _timeout: i32,
    ) -> u32 {
        let mut received = self.received.lock().unwrap();
        received.push((title, body));
        received.len() as u32
    }

    fn close_notification(&self, _id: u32) {}

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        id: u32,
        action: &str,
    ) -> zbus::Result<()>;
}

struct NotificationBus {
    server: NotificationServer,
    connection: zbus::blocking::Connection,
}

impl NotificationBus {
    const PATH: &str = "/org/freedesktop/Notifications";

    fn start() -> Self {
        let server = NotificationServer::default();
        let connection = zbus::blocking::connection::Builder::session()
            .and_then(|bus| bus.name("org.freedesktop.Notifications"))
            .and_then(|bus| bus.serve_at(Self::PATH, server.clone()))
            .and_then(|bus| bus.build())
            .unwrap();
        lilia_github_desktop::notifications::enable();
        Self { server, connection }
    }

    fn received(&self) -> Vec<(String, String)> {
        self.server.received.lock().unwrap().clone()
    }

    fn click(&self, id: u32) {
        self.connection
            .emit_signal(
                None::<&str>,
                Self::PATH,
                "org.freedesktop.Notifications",
                "ActionInvoked",
                &(id, "default"),
            )
            .unwrap();
    }
}

struct Screen {
    host: HeadlessHost<RuntimeApplication<Desktop>>,
}

impl Screen {
    /// 打开应用,并通过界面选择工作区目录。没有图形设备时返回 `None`。
    fn open(sandbox: &Sandbox) -> Option<Self> {
        // SAFETY: 用例由 SERIAL 串行,此时没有其他线程读取环境变量。
        unsafe { std::env::set_var("LILIA_GITHUB_DATA_DIR", sandbox.path("data")) };
        let gpu = offscreen::optional()?.gpu;
        let host = HeadlessHost::new(
            gpu,
            WindowDescriptor::new("Lilia GitHub"),
            headless_geometry((1240.0, 820.0), 2.0),
            HeadlessOptions::default(),
        )
        .unwrap();
        let mut screen = Self { host };
        screen.wait("首次启动", |app| app.ready.get_untracked());
        screen.shot("00-welcome");
        screen
            .host
            .set_file_dialog(HeadlessFileDialog::Select(vec![sandbox.path("code")]));
        screen.press("选择目录");
        screen.wait("仓库扫描", |app| {
            !app.repos.with_untracked(Vec::is_empty) && !app.scanning.get_untracked()
        });
        Some(screen)
    }

    fn app(&self) -> App {
        self.host.program().state.app().unwrap()
    }

    fn settle(&mut self) {
        for _ in 0..12 {
            self.host.turn();
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    fn wait(&mut self, what: &str, done: impl Fn(App) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done(self.app()) {
            assert!(
                Instant::now() < deadline,
                "等不到:{what}\n提示:{:?}\n界面:{:#?}",
                self.app().notices.get_untracked(),
                self.texts()
            );
            self.host.turn();
            std::thread::sleep(Duration::from_millis(10));
        }
        self.settle();
    }

    fn nodes(&self) -> Vec<AccessibilityDumpNode> {
        self.host.accessibility(WINDOW)
    }

    fn texts(&self) -> Vec<String> {
        self.nodes()
            .into_iter()
            .filter_map(|node| {
                let text = node.label.or(node.value)?;
                Some(format!(
                    "{}: {text} {}",
                    node.role,
                    node.description.unwrap_or_default()
                ))
            })
            .collect()
    }

    fn sees(&self, text: &str) -> bool {
        self.nodes().iter().any(|node| {
            [&node.label, &node.value]
                .into_iter()
                .flatten()
                .any(|value| value.contains(text))
        })
    }

    /// 按名字找到可用的控件并点它的中心,与鼠标点击走同一条路。
    fn press(&mut self, label: &str) {
        self.press_nth(label, 0);
    }

    fn press_nth(&mut self, label: &str, index: usize) {
        self.settle();
        let node = self
            .nodes()
            .into_iter()
            .filter(|node| node.label.as_deref() == Some(label) && !node.disabled)
            .filter(|node| !matches!(node.role.as_str(), "text" | "generic"))
            .filter(|node| node.bounds.width > 0.0 && node.bounds.height > 0.0)
            .nth(index)
            .unwrap_or_else(|| panic!("找不到可用的「{label}」:{:#?}", self.texts()));
        let point = (
            node.bounds.x + node.bounds.width / 2.0,
            node.bounds.y + node.bounds.height / 2.0,
        );
        self.host.click(WINDOW, point).unwrap();
        self.settle();
    }

    fn see(&mut self, text: &str) {
        let deadline = Instant::now() + Duration::from_secs(8);
        while !self.sees(text) {
            assert!(
                Instant::now() < deadline,
                "看不到「{text}」\n{}\n{:#?}",
                notices(self.app()),
                self.texts()
            );
            self.settle();
        }
        self.settle();
    }

    fn gone(&mut self, text: &str) {
        let deadline = Instant::now() + Duration::from_secs(8);
        while self.sees(text) {
            assert!(
                Instant::now() < deadline,
                "「{text}」仍在:{:#?}",
                self.texts()
            );
            self.settle();
        }
    }

    fn fill(&mut self, label: &str, value: &str) {
        self.settle();
        let node = self
            .nodes()
            .into_iter()
            .find(|node| {
                node.label.as_deref() == Some(label) && node.role.to_lowercase().contains("input")
            })
            .unwrap_or_else(|| panic!("找不到输入框「{label}」:{:#?}", self.texts()));
        let target = Target {
            node: Some(node.id),
            ..Target::default()
        };
        self.host
            .set_value(WINDOW, &target, value)
            .unwrap_or_else(|error| panic!("无法填写「{label}」:{error}\n{:#?}", self.texts()));
        self.settle();
    }

    fn key_with(&mut self, key: &str, modifiers: InputModifiers) {
        for state in [KeyState::Pressed, KeyState::Released] {
            self.host
                .key(WINDOW, (key, key), state, false, modifiers, None)
                .unwrap();
        }
        self.settle();
    }

    fn key(&mut self, key: &str) {
        self.key_with(key, InputModifiers::default());
    }

    fn shortcut(&mut self, key: &str) {
        self.key_with(
            key,
            InputModifiers {
                control: true,
                ..InputModifiers::default()
            },
        );
    }

    fn open_repo(&mut self, name: &str, tab: Tab) {
        let app = self.app();
        let id = app
            .repos
            .with_untracked(|repos| {
                repos
                    .iter()
                    .find(|repo| repo.name == name)
                    .map(|repo| repo.id.clone())
            })
            .unwrap_or_else(|| panic!("没有仓库 {name}"));
        app.open_repo(RepoKey::Local(id), tab);
        self.wait("仓库详情", |app| {
            app.detail.with_untracked(Option::is_some)
        });
    }

    /// 等当前操作完成并重新读取仓库。
    fn finish(&mut self, what: &str, done: impl Fn(App) -> bool) {
        self.wait(what, |app| app.busy.get_untracked().is_none() && done(app));
    }

    fn shot(&mut self, name: &str) {
        let Some(directory) = std::env::var_os("LILIA_SHOTS") else {
            return;
        };
        std::fs::create_dir_all(&directory).unwrap();
        self.settle();
        self.host.present(WINDOW);
        self.host
            .screenshot_png(
                WINDOW,
                [0.0, 0.0, 0.0, 1.0],
                Path::new(&directory).join(format!("{name}.png")),
            )
            .unwrap();
    }
}

fn notices(app: App) -> String {
    app.notices.with_untracked(|notices| {
        notices
            .iter()
            .map(|notice| format!("{} {}", notice.title, notice.detail))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

#[test]
fn staging_committing_and_syncing_reach_the_real_repository() {
    let _guard = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let sandbox = Sandbox::new("sync");
    let work = sandbox.repository("aurora");
    sandbox.repository("borealis");
    std::fs::write(
        work.join("src/main.rs"),
        "fn main() {\n    println!(\"你好,世界\");\n}\n",
    )
    .unwrap();
    std::fs::write(work.join("notes.txt"), "笔记\n").unwrap();
    let Some(mut screen) = Screen::open(&sandbox) else {
        return;
    };
    // 没有登录也能处理本地事项。
    screen.see("2 个文件未提交");
    screen.shot("01-inbox");
    screen.press("全部仓库");
    screen.shot("02-repositories");

    screen.open_repo("aurora", Tab::Changes);
    screen.shot("03-changes");
    // 只暂存一个文件,提交里也只能有这一个。
    screen.app().detail.with_untracked(|detail| {
        assert_eq!(detail.as_ref().unwrap().changes.len(), 2);
    });
    screen.press("全部暂存");
    screen.finish("暂存", |app| {
        app.detail.with_untracked(|detail| {
            detail
                .as_ref()
                .unwrap()
                .changes
                .iter()
                .all(|change| change.staged)
        })
    });
    assert_eq!(
        git(&work, &["diff", "--cached", "--name-only"]),
        "notes.txt\nsrc/main.rs"
    );
    screen.fill("提交说明", "补充问候与笔记");
    screen.shot("04-staged");
    screen.press("提交 2 个文件");
    screen.finish("提交", |app| {
        app.detail
            .with_untracked(|detail| detail.as_ref().unwrap().changes.is_empty())
    });
    assert_eq!(git(&work, &["log", "-1", "--format=%s"]), "补充问候与笔记");
    screen.shot("05-committed");

    // 主操作随后变为推送。
    screen.press("推送 1");
    let remote = sandbox.path("aurora.git");
    screen.finish("推送", |app| app.summary_untracked().unwrap().ahead == 0);
    assert_eq!(
        git(&remote, &["log", "-1", "--format=%s", "main"]),
        "补充问候与笔记"
    );

    // 远端有新提交时变为拉取。
    git(&sandbox.path("seed-aurora"), &["pull", "-q"]);
    sandbox.push_from_elsewhere("aurora", "CHANGELOG.md", "## 1.0\n", "新增更新日志");
    screen.press("检查更新");
    screen.finish("检查更新", |app| {
        app.summary_untracked().unwrap().behind == 1
    });
    screen.shot("06-behind");
    screen.press("拉取 1");
    screen.finish("拉取", |app| app.summary_untracked().unwrap().behind == 0);
    assert!(
        work.join("CHANGELOG.md").exists(),
        "{}",
        notices(screen.app())
    );

    screen.press("历史");
    screen.shot("07-history");
    assert!(screen.sees("新增更新日志"));
    screen.press("文件");
    screen.shot("08-files");
    screen.press("运行");
    screen.shot("09-run");
    screen.press("Issues");
    screen.shot("10-issues-signed-out");
}

#[test]
fn a_conflicting_merge_is_resolved_and_continued_in_the_window() {
    let _guard = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let sandbox = Sandbox::new("conflict");
    let work = sandbox.repository("aurora");
    git(&work, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(work.join("README.md"), "# feature\n").unwrap();
    git(&work, &["commit", "-qam", "功能分支改写说明"]);
    git(&work, &["checkout", "-q", "main"]);
    std::fs::write(work.join("README.md"), "# main\n").unwrap();
    git(&work, &["commit", "-qam", "主分支改写说明"]);

    let Some(mut screen) = Screen::open(&sandbox) else {
        return;
    };
    screen.open_repo("aurora", Tab::Branches);
    screen.shot("20-branches");
    let app = screen.app();
    app.operate(
        "合并",
        |context, id| {
            lilia_github_workspace::workspace::repos::repo_merge_branch(
                context,
                id,
                "feature".to_owned(),
            )
        },
        |_| None,
    );
    screen.finish("合并冲突", |app| {
        app.summary_untracked().unwrap().conflict_count == 1
    });
    screen.press("改动 1");
    screen.shot("21-conflict");
    screen.press("采用传入的内容");
    screen.finish("解决冲突", |app| {
        app.summary_untracked().unwrap().conflict_count == 0
    });
    assert_eq!(
        std::fs::read_to_string(work.join("README.md")).unwrap(),
        "# feature\n"
    );
    screen.shot("22-resolved");
    screen.press("继续");
    screen.finish("继续合并", |app| {
        app.detail
            .with_untracked(|detail| detail.as_ref().unwrap().changes.is_empty())
    });
    assert_eq!(
        git(&work, &["log", "-1", "--format=%P"]).split(' ').count(),
        2
    );
}

#[test]
fn branches_and_discards_ask_before_losing_work() {
    let _guard = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let sandbox = Sandbox::new("branch");
    let work = sandbox.repository("aurora");
    std::fs::write(work.join("README.md"), "被改掉的内容\n").unwrap();
    let Some(mut screen) = Screen::open(&sandbox) else {
        return;
    };
    screen.open_repo("aurora", Tab::Changes);
    screen.press("丢弃改动");
    screen.shot("30-confirm");
    screen.press("取消");
    assert_eq!(
        std::fs::read_to_string(work.join("README.md")).unwrap(),
        "被改掉的内容\n"
    );
    screen.press("丢弃改动");
    screen.press("丢弃");
    screen.finish("丢弃", |app| {
        app.detail
            .with_untracked(|detail| detail.as_ref().unwrap().changes.is_empty())
    });
    assert!(
        std::fs::read_to_string(work.join("README.md"))
            .unwrap()
            .starts_with("# aurora")
    );

    screen.press("分支");
    screen.press("新建分支");
    screen.fill("名称", "topic");
    screen.shot("31-new-branch");
    screen.press("创建并切换");
    screen.finish("新建分支", |app| {
        app.summary_untracked().unwrap().current_branch.as_deref() == Some("topic")
    });
    assert_eq!(git(&work, &["branch", "--show-current"]), "topic");

    screen.press("设置");
    assert_eq!(screen.app().route.get_untracked(), Route::Settings);
    screen.shot("32-settings");
    screen.press("浅色");
    screen.shot("33-light");
}

#[test]
fn the_palette_a_project_run_and_a_stash_work_from_the_window() {
    let _guard = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let sandbox = Sandbox::new("palette");
    let work = sandbox.repository("aurora");
    sandbox.repository("borealis");
    std::fs::write(work.join("README.md"), "先放一放\n").unwrap();
    let Some(mut screen) = Screen::open(&sandbox) else {
        return;
    };

    screen.shortcut("k");
    screen.host.type_text(WINDOW, "auro").unwrap();
    screen.settle();
    screen.shot("40-palette");
    assert!(!screen.sees("borealis  "), "{:#?}", screen.texts());
    screen.key("Enter");
    screen.wait("从面板打开仓库", |app| {
        app.detail.with_untracked(Option::is_some)
    });
    assert_eq!(screen.app().summary_untracked().unwrap().name, "aurora");

    let app = screen.app();
    app.operate(
        "储藏",
        |context, id| lilia_github_workspace::workspace::repos::repo_stash_save(context, id, None),
        |_| None,
    );
    screen.finish("储藏", |app| {
        app.detail
            .with_untracked(|detail| detail.as_ref().unwrap().changes.is_empty())
    });
    assert!(
        std::fs::read_to_string(work.join("README.md"))
            .unwrap()
            .starts_with("# aurora")
    );
    screen.shot("41-stash");
    screen.press("On main: 保存工作区：main");
    screen.shot("42-stash-detail");
    screen.press("恢复");
    screen.finish("恢复储藏", |app| {
        app.detail
            .with_untracked(|detail| detail.as_ref().unwrap().changes.len() == 1)
    });
    assert_eq!(
        std::fs::read_to_string(work.join("README.md")).unwrap(),
        "先放一放\n"
    );

    screen.press("运行");
    screen.fill("启动命令", "echo 端口$((8000+80)) && sleep 30");
    screen.press("启动");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !screen.sees("端口8080") || !screen.sees("停止") {
        assert!(
            Instant::now() < deadline,
            "没有输出:{:#?}\n{}",
            screen.texts(),
            notices(screen.app())
        );
        screen.settle();
    }
    screen.shot("43-running");
    screen.press("停止");
    screen.wait("停止", |app| {
        app.launch_status.with_untracked(|all| {
            all.values().all(|status| {
                status.state != lilia_github_contracts::workspace::ProjectLaunchState::Running
            })
        })
    });

    screen.press("文件");
    screen.press("README.md");
    screen.shot("44-file");
}

#[test]
fn branches_history_files_and_groups_are_managed_from_their_menus() {
    let _guard = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let sandbox = Sandbox::new("manage");
    let work = sandbox.repository("aurora");
    git(&work, &["checkout", "-q", "-b", "topic"]);
    std::fs::write(work.join("topic.txt"), "专题\n").unwrap();
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-qm", "专题改动"]);
    git(&work, &["checkout", "-q", "main"]);
    std::fs::write(work.join("main.txt"), "主线\n").unwrap();
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-qm", "主线改动"]);
    git(&work, &["checkout", "-q", "topic"]);
    std::fs::write(work.join("cache.log"), "临时\n").unwrap();
    let Some(mut screen) = Screen::open(&sandbox) else {
        return;
    };
    let idle = |app: App| app.overlay.with_untracked(Option::is_none);

    // 当前分支排在最前;第一个「更多操作」是仓库自己的。
    screen.open_repo("aurora", Tab::Branches);
    screen.press_nth("更多操作", 1);
    screen.press("重命名…");
    screen.fill("名称", "feature");
    screen.press("重命名");
    screen.finish("重命名分支", idle);
    assert_eq!(git(&work, &["branch", "--show-current"]), "feature");
    screen.press_nth("更多操作", 1);
    screen.press("设置上游…");
    screen.shot("30-upstream");
    screen.press("远端分支");
    // 第一个是对话框后面的分支列表。
    screen.press_nth("origin/main", 1);
    screen.press("保存");
    screen.finish("设置上游", idle);
    assert_eq!(
        git(&work, &["rev-parse", "--abbrev-ref", "feature@{upstream}"]),
        "origin/main"
    );

    // 有未提交的改动时先说明,再暂存、变基、恢复。
    screen.press_nth("更多操作", 2);
    screen.shot("31-branch-menu");
    screen.press("把当前分支变基到这里");
    screen.press("暂存并变基");
    screen.finish("变基", |_| true);
    assert_eq!(
        git(&work, &["log", "-3", "--format=%s"]),
        "专题改动\n主线改动\n初始提交"
    );
    assert!(work.join("cache.log").exists());

    screen.press("改动 1");
    screen.press("加入 .gitignore");
    screen.finish("忽略", |_| true);
    assert_eq!(
        git(&work, &["status", "--porcelain", "-uall"]),
        "?? .gitignore"
    );

    screen.press("历史");
    screen.press("主线改动");
    screen.press_nth("更多操作", 1);
    screen.press("重置到这里,保留改动");
    screen.press("重置");
    screen.finish("重置", |_| true);
    assert_eq!(git(&work, &["log", "-1", "--format=%s"]), "主线改动");
    assert!(work.join("topic.txt").exists());

    screen.press("文件");
    screen.press("topic.txt");
    screen.press_nth("更多操作", 1);
    screen.press("删除文件");
    screen.press("删除");
    screen.finish("删除文件", |_| true);
    assert!(!work.join("topic.txt").exists());

    screen.press("运行");
    screen.fill("启动命令", "echo 完成");
    screen.press("启动");
    screen.see("已结束");
    screen.fill("启动命令", "");
    screen.press("运行历史");
    screen.shot("32-launch-history");
    screen.press("echo 完成");
    screen.see("echo 完成");

    screen.press("全部仓库");
    screen.app().choose_group(
        screen
            .app()
            .repos
            .with_untracked(|repos| repos[0].id.clone()),
    );
    screen.fill("新建分组", "服务");
    screen.shot("33-group");
    screen.press("移动");
    screen.finish("移到分组", idle);
    screen.shot("34-grouped");
    assert_eq!(
        screen.app().settings.with_untracked(|settings| {
            settings
                .repo_groups
                .iter()
                .map(|group| (group.name.clone(), group.repo_ids.len()))
                .collect::<Vec<_>>()
        }),
        [("服务".to_owned(), 1)]
    );
    screen.see("服务");
}

/// 由 `tests/github/run.sh` 在本地假 GitHub 和临时密钥环上运行。
#[test]
#[ignore = "用 tests/github/run.sh 运行"]
fn signing_in_opens_the_github_pages_and_their_actions_take_effect() {
    let _guard = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let sandbox = Sandbox::new("github");
    let work = sandbox.repository("aurora");
    git(
        &work,
        &[
            "remote",
            "add",
            "github",
            "https://github.com/acme/aurora.git",
        ],
    );
    git(
        &work,
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/acme/aurora.git",
        ],
    );
    // 新建到 GitHub 的仓库从本地目录克隆。
    sandbox.repository("nova");
    std::fs::remove_dir_all(sandbox.path("code").join("nova")).unwrap();
    let redirect = sandbox.path("gitconfig");
    std::fs::write(
        &redirect,
        format!(
            "[url \"{}\"]\n\tinsteadOf = https://github.com/lilia/nova.git\n",
            sandbox.path("nova.git").display()
        ),
    )
    .unwrap();
    // SAFETY: 用例由 SERIAL 串行,此时没有其他线程读取环境变量。
    unsafe { std::env::set_var("GIT_CONFIG_GLOBAL", &redirect) };
    let bus = NotificationBus::start();
    let Some(mut screen) = Screen::open(&sandbox) else {
        return;
    };

    screen.press("登录 GitHub");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !screen.sees("WDJB-MJHT") {
        assert!(Instant::now() < deadline, "{:#?}", screen.texts());
        screen.settle();
    }
    screen.shot("50-sign-in");
    screen.wait("登录完成", |app| app.signed_in.get_untracked());
    screen.wait("收件箱读取", |app| {
        app.inbox_remote.with_untracked(Option::is_some) && !app.inbox_loading.get_untracked()
    });
    // 最先看到的是失败的运行,日志就在右边。
    screen.see("main 的 CI 失败");
    screen.see("test sync::remote_changed");
    screen.shot("51-inbox");
    screen.press("忽略");
    screen.gone("main 的 CI 失败");
    // 处理完一条自动换到下一条:请求我审查的 PR。
    screen.see("remote_changed()");
    screen.see("与 main 没有冲突");
    screen.shot("70-inbox-pull");
    screen.press("已忽略与稍后 1");
    screen.see("main 的 CI 失败");
    screen.press("main 的 CI 失败");
    screen.press("移回收件箱");
    screen.gone("移回收件箱");
    screen.press("深色主题下分隔线过淡");
    screen.see("mika 等你回复");
    screen.fill("回复", "下个版本会调亮");
    // 后台刷新不会清掉写了一半的回复。
    screen.app().load_inbox(None);
    screen.wait("后台刷新", |app| !app.inbox_loading.get_untracked());
    screen.press("发送");
    screen.finish("在收件箱里回复", |_| true);
    screen.see("下个版本会调亮");
    screen.gone("mika 等你回复");
    screen.shot("71-inbox-replied");
    // 登录时已有的事项不通知;访客提问后通知一次,点击就打开那个 Issue。
    assert_eq!(bus.received(), []);
    let fake = PathBuf::from(std::env::var_os("LILIA_FAKE_DIR").unwrap());
    let ask = |screen: &mut Screen, number: &str| {
        std::fs::write(fake.join("ask"), number).unwrap();
        screen.app().load_inbox(None);
        screen.wait("后台刷新", |app| !app.inbox_loading.get_untracked());
    };
    ask(&mut screen, "4");
    screen.app().load_inbox(None);
    screen.wait("通知弹出", |_| !bus.received().is_empty());
    screen.wait("后台刷新", |app| !app.inbox_loading.get_untracked());
    assert_eq!(
        bus.received(),
        [(
            "访客的问题 4".to_owned(),
            "acme/aurora #4 · mika 等你回复".to_owned()
        )]
    );
    screen.press("设置");
    screen.see("有新事项需要处理时通知我");
    screen.shot("72-notifications");
    bus.click(1);
    screen.wait("打开通知的事项", |app| {
        app.route.get_untracked() == Route::Inbox
            && app
                .inbox_shown
                .with_untracked(|shown| shown.as_ref().unwrap().items()[0].title == "访客的问题 4")
    });
    screen.see("mika 等你回复");
    // 单独关闭这个仓库的通知。
    screen.fill("回复", "下个版本");
    screen.press("发送");
    screen.finish("回复访客", |_| true);
    screen.gone("mika 等你回复");
    screen.open_repo("aurora", Tab::Changes);
    screen.press("更多操作");
    screen.press("通知设置…");
    screen.see("GitHub 动态");
    screen.shot("73-repository-notifications");
    screen.press("有新事项需要处理时通知我");
    screen.press("保存");
    screen.gone("GitHub 动态");
    ask(&mut screen, "2");
    screen.press("设置");
    screen.see("不通知的仓库");
    screen.shot("74-muted");
    assert_eq!(bus.received().len(), 1);
    screen.press("恢复通知");
    screen.gone("不通知的仓库");
    screen.press("全部仓库");
    screen.press("GitHub");
    screen.see("cirrus");
    screen.shot("52-remote-repositories");

    screen.open_repo("aurora", Tab::Issues);
    screen.see("首次同步明显偏慢");
    screen.see("我这边也能复现");
    screen.shot("53-issue");
    screen.fill("回复", "下个版本处理");
    screen.press("发送");
    screen.finish("回复", |_| true);
    screen.see("下个版本处理");
    // 第一个是仓库自己的菜单。
    screen.press_nth("更多操作", 1);
    screen.press("编辑…");
    screen.fill("内容", "下个版本修复");
    screen.press("保存");
    screen.finish("编辑评论", |app| {
        app.overlay.with_untracked(Option::is_none)
    });
    screen.see("下个版本修复");
    screen.press("编辑");
    screen.see("性能");
    screen.press("性能");
    screen.shot("59-edit-issue");
    screen.press("保存");
    screen.finish("编辑 Issue", |app| {
        app.overlay.with_untracked(Option::is_none)
    });
    screen.see("bug、性能");
    // 第一个「关闭」是窗口按钮。
    screen.press_nth("关闭", 1);
    screen.finish("关闭 Issue", |_| true);
    screen.gone("首次同步明显偏慢");

    // 自己的评论可以改,别人的不行。
    screen.press("Discussions");
    screen.see("可以配置系统代理。");
    screen.shot("60-discussion");
    screen.press("采纳为答案");
    screen.finish("采纳答案", |_| true);
    screen.see("取消采纳");
    screen.press("1 条回复");
    screen.see("试过了,可行。");
    screen.fill("回复这条评论", "写进文档");
    screen.press("发送");
    screen.finish("回复评论", |_| true);
    screen.see("写进文档");
    screen.press("发起讨论");
    screen.fill("标题", "发布节奏");
    screen.fill("内容", "多久发布一次?");
    screen.shot("61-new-discussion");
    screen.press("发布");
    screen.finish("发起讨论", |_| true);
    screen.see("多久发布一次?");
    screen.press_nth("关闭", 1);
    screen.finish("关闭讨论", |_| true);
    screen.see("重新打开");

    screen.press("Pull Requests");
    screen.see("减少不必要的拉取");
    screen.shot("54-pull");
    screen.press("检查");
    screen.see("构建 Windows");
    screen.shot("55-checks");
    screen.press_nth("文件", 1);
    screen.see("remote_changed()");
    screen.shot("56-pull-files");
    screen.press("回复");
    screen.fill("内容", "离线时直接返回");
    screen.press("发送");
    screen.finish("回复讨论", |app| {
        app.overlay.with_untracked(Option::is_none)
    });
    screen.see("离线时直接返回");
    screen.press_nth("评论", 1);
    screen.see("src/sync.rs:");
    screen.fill("内容", "这一行需要测试");
    screen.shot("62-line-comment");
    screen.press("发送");
    screen.finish("逐行评论", |app| {
        app.overlay.with_untracked(Option::is_none)
    });
    screen.see("这一行需要测试");
    screen.shot("63-threads");
    screen.press("压缩合并");
    screen.press("合并");
    screen.finish("合并", |_| true);
    screen.see("没有 Pull Request");

    screen.press("Actions");
    screen.press("新增更新日志");
    screen.see("test sync::remote_changed");
    screen.shot("57-actions");
    screen.press("流程图");
    screen.shot("64-graph");
    screen.press("产物");
    screen.press("report/summary.md");
    screen.see("12 项通过");
    screen.shot("65-artifact");
    screen.press("附加到草稿 Release…");
    screen.see("v1.1.0");
    screen.press("上传");
    screen.finish("附加产物", |app| {
        app.overlay.with_untracked(Option::is_none)
    });
    screen.press("任务");
    screen.press("重跑这个任务");
    screen.finish("重跑任务", |_| true);

    screen.press("Releases");
    screen.see("aurora-setup.exe");
    screen.press("1.1");
    screen.see("summary.md");
    screen.press("1.0");
    let notes = sandbox.path("校验和.txt");
    std::fs::write(&notes, "abc\n").unwrap();
    screen
        .host
        .set_file_dialog(HeadlessFileDialog::Select(vec![notes]));
    screen.press("上传附件");
    screen.finish("上传附件", |_| true);
    screen.see("校验和.txt");
    screen.press("编辑");
    screen.fill("标题", "1.0 正式版");
    screen.fill("说明", "");
    screen.press("保存");
    screen.finish("编辑 Release", |app| {
        app.overlay.with_untracked(Option::is_none)
    });
    screen.see("1.0 正式版");
    screen.gone("新的同步流程");
    screen.shot("58-release");

    screen.press("全部仓库");
    screen.press("关注");
    screen.see("acme/borealis");
    screen.press("acme/borealis");
    screen.press("文件");
    screen.press("README.md");
    screen.see("远端说明");
    screen.shot("66-remote-files");

    // 新建后立即克隆并打开。
    screen.press("全部仓库");
    screen.press("添加仓库");
    screen.press("新建到 GitHub");
    screen.see("许可证");
    screen.fill("仓库名称", "nova");
    screen.shot("67-create");
    screen.press("添加");
    screen.wait("新仓库", |app| {
        app.summary_untracked()
            .is_some_and(|summary| summary.name == "nova")
    });
}
