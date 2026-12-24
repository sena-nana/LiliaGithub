//! 应用状态与对后端的全部调用。
//!
//! [`App`] 是一组信号句柄,可以随意复制进任何事件处理。后端运行在 tokio 上,
//! 结果回到界面线程后才写信号;切换仓库后到达的旧结果会被丢弃。

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use lilia_github_contracts::commits::RepoLastCommit;
use lilia_github_contracts::error::AppError;
use lilia_github_contracts::inbox::{
    InboxItem, InboxNotifications, InboxPullRequest, InboxRemote, InboxState,
};
use lilia_github_contracts::search::IssueSearchHit;
use lilia_github_contracts::workspace::*;
use lilia_github_workspace::runtime::WorkspaceContext;
use lilia_github_workspace::workspace as backend;
use nana_ui::core::{FileDialogKind, FileDialogRequest, FileDialogResult};
use nana_ui::runtime::view::{AnyView, IntoView, Signal, signal, spawn_local};
use nana_ui::theme::ThemeAppearance;
use nana_ui::{NotificationHost, WindowHandle, runtime::StatusTone};
use serde_json::json;
use tokio::sync::{mpsc, oneshot};

use crate::dependencies::Batch;
use crate::host::{DesktopHost, HostEvent};
use crate::inbox::{Entry, Handled};

const PREFERENCES: &str = "lilia-github-desktop.json";

/// 界面当前所在的位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Inbox,
    Repositories,
    Search,
    Repo(RepoKey),
    Settings,
}

/// 本地仓库按工作区内的编号识别;只存在于 GitHub 的仓库按全名识别。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RepoKey {
    Local(String),
    Remote(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Changes,
    History,
    Branches,
    Files,
    Issues,
    PullRequests,
    Discussions,
    Actions,
    Releases,
    Run,
}

impl Tab {
    pub const LOCAL: [Tab; 5] = [
        Tab::Changes,
        Tab::History,
        Tab::Branches,
        Tab::Files,
        Tab::Run,
    ];
    pub const GITHUB: [Tab; 5] = [
        Tab::Issues,
        Tab::PullRequests,
        Tab::Discussions,
        Tab::Actions,
        Tab::Releases,
    ];

    /// 没有克隆到本地的仓库也能浏览文件。
    pub fn of(key: &RepoKey) -> Vec<Self> {
        match key {
            RepoKey::Local(_) => Self::LOCAL.into_iter().chain(Self::GITHUB).collect(),
            RepoKey::Remote(_) => [Self::Files].into_iter().chain(Self::GITHUB).collect(),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Tab::Changes => "改动",
            Tab::History => "历史",
            Tab::Branches => "分支",
            Tab::Files => "文件",
            Tab::Issues => "Issues",
            Tab::PullRequests => "Pull Requests",
            Tab::Discussions => "Discussions",
            Tab::Actions => "Actions",
            Tab::Releases => "Releases",
            Tab::Run => "运行",
        }
    }
}

#[derive(Clone, PartialEq)]
pub enum Overlay {
    NewWorkspace,
    AddRepository,
    NewIssue,
    NewPullRequest,
    NewRelease,
    NewBranch,
    SignIn,
    Sheet(Sheet),
}

/// 由页面自己提供内容的表单,例如重命名某个分支。
#[derive(Clone)]
pub struct Sheet {
    id: u64,
    pub view: Arc<dyn Fn(App) -> AnyView + Send + Sync>,
}

impl PartialEq for Sheet {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub id: u64,
    pub tone: StatusTone,
    pub title: String,
    pub detail: String,
}

/// 勾选「修改上次提交」后要改写的提交,以及原先写了一半的说明。
#[derive(Clone, Debug, PartialEq)]
pub struct Amending {
    pub commit: RepoLastCommit,
    pub draft: String,
}

/// 等待确认的操作。确认后才执行 `action`。
#[derive(Clone)]
pub struct Confirmation {
    pub id: u64,
    pub title: String,
    pub message: String,
    pub confirm: String,
    pub danger: bool,
    pub action: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Clone, Copy)]
pub struct App {
    context: Signal<WorkspaceContext>,
    window: Signal<Option<WindowHandle>>,
    dialogs: Signal<HashMap<u64, oneshot::Sender<FileDialogResult>>>,
    sequence: Signal<u64>,

    pub route: Signal<Route>,
    pub tab: Signal<Tab>,
    /// 从收件箱或命令面板跳转时要直接打开的 Issue、PR 或运行编号。
    pub focus_number: Signal<Option<u64>>,
    /// 启动时读取设置是否完成。
    pub ready: Signal<bool>,
    pub startup_error: Signal<Option<String>>,
    pub settings: Signal<WorkspaceSettings>,
    pub repos: Signal<Vec<RepoSummary>>,
    pub scanning: Signal<bool>,
    pub signed_in: Signal<bool>,

    pub inbox_remote: Signal<Option<InboxRemote>>,
    pub inbox_state: Signal<InboxState>,
    /// 正在进行或刚结束的批量合并。
    pub batch: Signal<Option<Batch>>,
    /// 右侧正在看的条目。
    pub inbox_shown: Signal<Option<Entry>>,
    /// 每分钟加一,到时间的稍后提醒据此出现。
    pub inbox_clock: Signal<u64>,
    pub inbox_loading: Signal<bool>,
    pub inbox_error: Signal<Option<String>>,

    pub detail: Signal<Option<RepoDetail>>,
    pub detail_error: Signal<Option<String>>,
    /// 当前仓库上正在执行的操作名称;同一仓库同时只允许一个写操作。
    pub busy: Signal<Option<String>>,
    pub commit_message: Signal<String>,
    /// 正在修改上次提交。
    pub amending: Signal<Option<Amending>>,

    pub tasks: Signal<Vec<WorkspaceTask>>,
    pub launch_status: Signal<HashMap<String, ProjectLaunchStatus>>,
    pub notices: Signal<Vec<Notice>>,
    pub confirmation: Signal<Option<Confirmation>>,
    pub confirming: Signal<bool>,
    pub overlay: Signal<Option<Overlay>>,
    /// 快捷键请求打开命令面板。
    pub palette_requested: Signal<bool>,
    pub palette_query: Signal<String>,
    /// 命令面板里找到的 Issue 与 PR。
    pub palette_hits: Signal<Vec<IssueSearchHit>>,
    /// 搜索页的内容。离开后再回来仍在。
    pub search_text: Signal<String>,
    pub appearance: Signal<ThemeAppearance>,
    /// 每次加一,GitHub 列表据此重新读取。
    pub refresh_tick: Signal<u64>,

    pub in_tray: Signal<bool>,
    /// 窗口在前台。此时不弹系统通知。
    pub focused: Signal<bool>,
    /// 系统通知服务;不可用时为空。
    pub notifier: Signal<Option<NotificationHost>>,
    pub notifications: Signal<InboxNotifications>,
    /// 弹过通知的事项,按编号。
    pub announced: Signal<HashMap<String, InboxItem>>,
    pub quitting: Signal<bool>,
    /// 托盘菜单里各项目条目对应的后端操作。
    pub tray_projects: Signal<Vec<String>>,
}

fn executor() -> &'static tokio::runtime::Runtime {
    static EXECUTOR: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    EXECUTOR.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("lilia-backend")
            .build()
            .expect("无法创建后台线程")
    })
}

/// 去掉错误码前缀,只留下用户能处理的说明。
pub fn error_text(raw: String) -> String {
    let error = AppError::from_legacy(raw);
    match error.code.as_str() {
        "github_network_error" => "无法连接 GitHub,请检查网络后重试".to_owned(),
        "github_authentication_required" => "GitHub 登录已失效,请重新登录".to_owned(),
        "github_rate_limited" => "GitHub 请求过于频繁,请稍后重试".to_owned(),
        "github_org_sso_required" => "组织要求 SSO 授权,请先在 GitHub 完成授权".to_owned(),
        "unknown" => error.message,
        code => error
            .message
            .strip_prefix(code)
            .map(|rest| rest.trim_start_matches([':', '：', ' ']).to_owned())
            .filter(|rest| !rest.is_empty())
            .unwrap_or(error.message),
    }
}

impl App {
    /// 创建应用状态并开始接收后端事件。必须在界面线程调用。
    pub fn new(directory: PathBuf) -> Self {
        let (events, receiver) = mpsc::unbounded_channel();
        let context = WorkspaceContext::new(Arc::new(DesktopHost::new(directory, events)));
        let app = Self {
            context: signal(context),
            window: signal(None),
            dialogs: signal(HashMap::new()),
            sequence: signal(0),
            route: signal(Route::Inbox),
            tab: signal(Tab::Changes),
            focus_number: signal(None),
            ready: signal(false),
            startup_error: signal(None),
            settings: signal(WorkspaceSettings::default()),
            repos: signal(Vec::new()),
            scanning: signal(false),
            signed_in: signal(false),
            inbox_remote: signal(None),
            inbox_state: signal(InboxState::default()),
            batch: signal(None),
            inbox_shown: signal(None),
            inbox_clock: signal(0),
            inbox_loading: signal(false),
            inbox_error: signal(None),
            detail: signal(None),
            detail_error: signal(None),
            busy: signal(None),
            commit_message: signal(String::new()),
            amending: signal(None),
            tasks: signal(Vec::new()),
            launch_status: signal(HashMap::new()),
            in_tray: signal(false),
            focused: signal(false),
            notifier: signal(None),
            notifications: signal(InboxNotifications::default()),
            announced: signal(HashMap::new()),
            quitting: signal(false),
            tray_projects: signal(Vec::new()),
            notices: signal(Vec::new()),
            confirmation: signal(None),
            confirming: signal(false),
            overlay: signal(None),
            palette_requested: signal(false),
            palette_query: signal(String::new()),
            palette_hits: signal(Vec::new()),
            search_text: signal(String::new()),
            appearance: signal(ThemeAppearance::Dark),
            refresh_tick: signal(0),
        };
        app.appearance.set(app.stored_appearance());
        spawn_local(app.receive(receiver));
        executor().spawn(backend::inbox::inbox_watch(app.context.get_untracked()));
        spawn_local(async move {
            loop {
                app.sleep(std::time::Duration::from_secs(60)).await;
                app.inbox_clock.update(|clock| *clock += 1);
            }
        });
        app
    }

    pub fn window(self) -> Option<WindowHandle> {
        self.window.get_untracked()
    }

    pub fn attach_window(self, window: WindowHandle) {
        self.window.set(Some(window));
    }

    pub fn shutdown(self) {
        self.context.with_untracked(WorkspaceContext::shutdown);
    }

    fn next_id(self) -> u64 {
        self.sequence.update(|value| *value += 1);
        self.sequence.get_untracked()
    }

    // ---- 后端调用 ----

    /// 在后台执行一次后端调用,在界面线程上等结果。
    pub fn call<T, F>(
        self,
        operation: impl FnOnce(WorkspaceContext) -> F,
    ) -> impl Future<Output = Result<T, String>> + 'static
    where
        T: Send + 'static,
        F: Future<Output = Result<T, String>> + Send + 'static,
    {
        let task = executor().spawn(operation(self.context.get_untracked()));
        async move {
            task.await
                .unwrap_or_else(|_| Err("操作意外中断,请重试".to_owned()))
                .map_err(error_text)
        }
    }

    /// 同 [`Self::call`],用于会读写磁盘或凭据的同步接口。
    pub fn call_sync<T: Send + 'static>(
        self,
        operation: impl FnOnce(WorkspaceContext) -> Result<T, String> + Send + 'static,
    ) -> impl Future<Output = Result<T, String>> + 'static {
        self.call(move |context| async move {
            tokio::task::spawn_blocking(move || operation(context))
                .await
                .unwrap_or_else(|_| Err("操作意外中断,请重试".to_owned()))
        })
    }

    async fn receive(self, mut events: mpsc::UnboundedReceiver<HostEvent>) {
        while let Some(event) = events.recv().await {
            match event.name.as_str() {
                "workspace://repo-refreshed" => {
                    if let Ok(event) = serde_json::from_value::<RepoRefreshedEvent>(event.payload) {
                        self.apply_summary(event.summary);
                        if let Some(patch) = event.detail_patch {
                            self.apply_patch(&event.repo_id, patch);
                        }
                    }
                }
                backend::inbox::INBOX_REFRESHED_EVENT => {
                    if let Ok(remote) = serde_json::from_value::<InboxRemote>(event.payload) {
                        self.inbox_error.set(None);
                        self.inbox_remote.set(Some(remote));
                    }
                }
                backend::inbox::INBOX_NEWS_EVENT => {
                    if let Ok(items) = serde_json::from_value(event.payload) {
                        self.announce(items);
                    }
                }
                "workspace://task-changed" => {
                    if let Ok(task) = serde_json::from_value::<WorkspaceTask>(event.payload) {
                        self.apply_task(task);
                    }
                }
                "repo-launch-status" => {
                    if let Ok(status) = serde_json::from_value::<ProjectLaunchStatus>(event.payload)
                    {
                        self.launch_status.update(|all| {
                            all.insert(status.repo_id.clone(), status);
                        });
                    }
                }
                _ => {}
            }
        }
    }

    fn apply_task(self, task: WorkspaceTask) {
        self.tasks.update(|tasks| {
            tasks.retain(|known| known.id != task.id);
            if matches!(task.status.as_str(), "pending" | "running") {
                tasks.push(task);
            }
        });
    }

    // ---- 通知与确认 ----

    pub fn notify(self, tone: StatusTone, title: impl Into<String>, detail: impl Into<String>) {
        let notice = Notice {
            id: self.next_id(),
            tone,
            title: title.into(),
            detail: detail.into(),
        };
        self.notices.update(|notices| {
            notices.push(notice);
            let overflow = notices.len().saturating_sub(4);
            notices.drain(..overflow);
        });
    }

    pub fn dismiss_notice(self, id: u64) {
        self.notices
            .update(|notices| notices.retain(|notice| notice.id != id));
    }

    pub fn confirm(
        self,
        title: impl Into<String>,
        message: impl Into<String>,
        confirm: impl Into<String>,
        danger: bool,
        action: impl Fn() + Send + Sync + 'static,
    ) {
        self.confirmation.set(Some(Confirmation {
            id: self.next_id(),
            title: title.into(),
            message: message.into(),
            confirm: confirm.into(),
            danger,
            action: Arc::new(action),
        }));
        self.confirming.set(true);
    }

    pub fn present<V: IntoView>(self, view: impl Fn(App) -> V + Send + Sync + 'static) {
        self.overlay.set(Some(Overlay::Sheet(Sheet {
            id: self.next_id(),
            view: Arc::new(move |app| view(app).into_any()),
        })));
    }

    /// 正在显示的表单。等待结束后用它判断用户是不是已经离开。
    pub fn sheet(self) -> Option<u64> {
        self.overlay.with_untracked(|overlay| match overlay {
            Some(Overlay::Sheet(sheet)) => Some(sheet.id),
            _ => None,
        })
    }

    // ---- 文件对话框 ----

    /// 打开系统对话框;取消时返回 `None`。
    pub async fn pick(self, kind: FileDialogKind, title: &str) -> Vec<PathBuf> {
        let Some(window) = self.window.get_untracked() else {
            return Vec::new();
        };
        let id = self.next_id();
        let (sender, receiver) = oneshot::channel();
        self.dialogs.update(|dialogs| {
            dialogs.insert(id, sender);
        });
        if window
            .open_file_dialog(FileDialogRequest::new(id, kind).title(title))
            .await
            .is_err()
        {
            self.dialogs.update(|dialogs| {
                dialogs.remove(&id);
            });
        }
        match receiver.await {
            Ok(result) => {
                if let Some(error) = &result.error {
                    self.notify(StatusTone::Danger, "无法打开文件选择", format!("{error:?}"));
                }
                result.paths
            }
            Err(_) => Vec::new(),
        }
    }

    pub async fn pick_folder(self, title: &str) -> Option<String> {
        let paths = self.pick(FileDialogKind::PickFolder, title).await;
        paths
            .first()
            .map(|path| path.to_string_lossy().into_owned())
    }

    pub fn finish_dialog(self, result: FileDialogResult) {
        let mut sender = None;
        self.dialogs
            .update(|dialogs| sender = dialogs.remove(&result.id));
        if let Some(sender) = sender {
            let _ = sender.send(result);
        }
    }

    pub fn reject_dialog(self, id: u64) {
        self.dialogs.update(|dialogs| {
            dialogs.remove(&id);
        });
    }

    // ---- 启动与工作区 ----

    pub fn start(self) {
        spawn_local(async move {
            match self
                .call_sync(backend::settings::workspace_get_bootstrap)
                .await
            {
                Ok(bootstrap) => {
                    self.apply_bootstrap(bootstrap);
                    self.restore_inbox();
                }
                Err(message) => self.startup_error.set(Some(message)),
            }
            self.ready.set(true);
            let status = self
                .call_sync(backend::github::github_get_binding_status)
                .await;
            self.signed_in
                .set(status.is_ok_and(|status| status.state == GitHubBindingState::Bound));
            self.load_repos();
        });
    }

    fn apply_bootstrap(self, bootstrap: WorkspaceBootstrap) {
        let mut repos: Vec<_> = bootstrap
            .startup_cache
            .map(|cache| {
                cache
                    .repos_by_id
                    .into_values()
                    .map(|cached| cached.summary)
                    .collect()
            })
            .unwrap_or_default();
        sort_repos(&mut repos);
        self.repos.set(repos);
        self.settings.set(bootstrap.settings);
        self.startup_error.set(None);
    }

    pub fn has_workspace(self) -> bool {
        self.settings
            .with(|settings| settings.workspace_root.is_some())
    }

    /// 切换、新建、删除工作区与增删目录共用:换上返回的设置并重新读取仓库。
    pub fn change_workspace(
        self,
        change: impl FnOnce(WorkspaceContext) -> Result<WorkspaceBootstrap, String> + Send + 'static,
    ) {
        spawn_local(async move {
            match self.call_sync(change).await {
                Ok(bootstrap) => {
                    self.inbox_remote.set(None);
                    self.inbox_state.set(InboxState::default());
                    self.apply_bootstrap(bootstrap);
                    self.inbox_shown.set(None);
                    self.detail.set(None);
                    self.restore_inbox();
                    if matches!(self.route.get_untracked(), Route::Repo(_)) {
                        self.route.set(Route::Inbox);
                    }
                    self.discover_repos();
                }
                Err(message) => self.notify(StatusTone::Danger, "工作区未更改", message),
            }
        });
    }

    pub fn change_settings(
        self,
        failure: &'static str,
        change: impl FnOnce(WorkspaceContext) -> Result<WorkspaceSettings, String> + Send + 'static,
    ) {
        spawn_local(async move {
            match self.call_sync(change).await {
                Ok(settings) => self.settings.set(settings),
                Err(message) => self.notify(StatusTone::Danger, failure, message),
            }
        });
    }

    pub fn load_repos(self) {
        self.scan(backend::repos::workspace_refresh_repos, None);
    }

    /// 重新扫描工作区目录,把新出现的仓库纳入管理。
    pub fn discover_repos(self) {
        self.scan(backend::repos::workspace_discover_repos, None);
    }

    fn scan<F>(
        self,
        operation: impl FnOnce(WorkspaceContext) -> F + 'static,
        handled: Option<Handled>,
    ) where
        F: Future<Output = Result<Vec<RepoSummary>, String>> + Send + 'static,
    {
        if !self.has_workspace_now() {
            self.repos.set(Vec::new());
            return;
        }
        self.scanning.set(true);
        spawn_local(async move {
            match self.call(operation).await {
                Ok(mut repos) => {
                    sort_repos(&mut repos);
                    self.repos.set(repos);
                }
                Err(message) => self.notify(StatusTone::Danger, "仓库读取失败", message),
            }
            self.scanning.set(false);
            self.load_inbox(handled);
        });
    }

    /// 当前登录的 GitHub 账号名。
    pub fn login(self) -> Option<String> {
        self.settings.with_untracked(|settings| {
            settings
                .github_binding
                .as_ref()
                .map(|binding| binding.login.clone())
        })
    }

    /// 已经克隆的仓库打开本地那份,否则打开 GitHub 上的。
    pub fn key_for(self, full_name: &str) -> RepoKey {
        self.repos.with_untracked(|repos| {
            repos
                .iter()
                .find(|repo| {
                    repo.github_full_name
                        .as_deref()
                        .is_some_and(|name| name.eq_ignore_ascii_case(full_name))
                })
                .map_or_else(
                    || RepoKey::Remote(full_name.to_owned()),
                    |repo| RepoKey::Local(repo.id.clone()),
                )
        })
    }

    /// 收件箱读到的 PR 状态。仓库不在工作区里时没有。
    pub fn known_pull(self, full_name: &str, number: u64) -> Option<InboxPullRequest> {
        self.inbox_remote.with(|remote| {
            let remote = remote.as_ref()?;
            let own = remote
                .repositories
                .iter()
                .filter(|repo| repo.full_name.eq_ignore_ascii_case(full_name))
                .flat_map(|repo| &repo.pull_requests);
            let elsewhere = remote
                .review_requests
                .iter()
                .filter(|found| found.repo_full_name.eq_ignore_ascii_case(full_name))
                .map(|found| &found.entry);
            own.chain(elsewhere)
                .find(|pull| pull.number == number)
                .cloned()
        })
    }

    /// 合并后可以放心删除的分支:确定不是默认分支,也没有别的 PR 以它为目标。
    pub fn is_disposable_branch(self, full_name: &str, branch: &str) -> bool {
        self.inbox_remote.with_untracked(|remote| {
            remote.as_ref().is_some_and(|remote| {
                remote.repositories.iter().any(|repo| {
                    repo.full_name.eq_ignore_ascii_case(full_name)
                        && repo.default_branch != branch
                        && !repo
                            .pull_requests
                            .iter()
                            .any(|pull| pull.base_branch == branch)
                })
            })
        })
    }

    // ---- 当前仓库 ----

    pub fn open_repo(self, key: RepoKey, tab: Tab) {
        self.focus_number.set(None);
        self.tab.set(tab);
        let route = Route::Repo(key.clone());
        if self.route.get_untracked() == route {
            return;
        }
        self.detail.set(None);
        self.detail_error.set(None);
        self.commit_message.set(String::new());
        self.amending.set(None);
        self.route.set(route);
        if let RepoKey::Local(id) = key {
            self.reload_detail();
            // 打开仓库时在后台核对一次远端;失败不打断本地工作。
            let visit = self.call_sync(move |context| {
                backend::refresh::workspace_set_active_repo(context.clone(), Some(id.clone()))?;
                backend::refresh::workspace_enqueue_repo_refresh(
                    context.clone(),
                    RepoRefreshRequest {
                        repo_id: id.clone(),
                        mode: RepoRefreshMode::Remote,
                        priority: RepoRefreshPriority::Normal,
                        force: false,
                        detail_scope: RepoRefreshDetailScope::Auto,
                        include_commits: true,
                        include_branches: true,
                        trigger: RepoRefreshTrigger::ActiveRepo,
                    },
                )?;
                backend::settings::workspace_record_recent_local_repo(context, id)
            });
            spawn_local(async move {
                if let Ok(settings) = visit.await {
                    self.settings.set(settings);
                }
            });
        }
    }

    pub fn repo_key(self) -> Option<RepoKey> {
        self.route.with(|route| match route {
            Route::Repo(key) => Some(key.clone()),
            _ => None,
        })
    }

    pub fn repo_key_untracked(self) -> Option<RepoKey> {
        self.route.with_untracked(|route| match route {
            Route::Repo(key) => Some(key.clone()),
            _ => None,
        })
    }

    pub fn local_id(self) -> Option<String> {
        self.route.with_untracked(|route| match route {
            Route::Repo(RepoKey::Local(id)) => Some(id.clone()),
            _ => None,
        })
    }

    /// 当前本地仓库的摘要。
    pub fn summary(self) -> Option<RepoSummary> {
        let RepoKey::Local(id) = self.repo_key()? else {
            return None;
        };
        self.repos
            .with(|repos| repos.iter().find(|repo| repo.id == id).cloned())
    }

    pub fn summary_untracked(self) -> Option<RepoSummary> {
        let id = self.local_id()?;
        self.repos
            .with_untracked(|repos| repos.iter().find(|repo| repo.id == id).cloned())
    }

    pub fn full_name_untracked(self) -> Option<String> {
        self.route.with_untracked(|route| match route {
            Route::Repo(RepoKey::Remote(name)) => Some(name.clone()),
            Route::Repo(RepoKey::Local(_)) => self.summary_untracked()?.github_full_name,
            _ => None,
        })
    }

    /// 在界面线程上等待一段时间。
    pub fn sleep(self, duration: std::time::Duration) -> impl Future<Output = ()> + 'static {
        let task = executor().spawn(async move { tokio::time::sleep(duration).await });
        async move {
            let _ = task.await;
        }
    }

    pub fn full_name(self) -> Option<String> {
        match self.repo_key()? {
            RepoKey::Remote(name) => Some(name),
            RepoKey::Local(_) => self.summary()?.github_full_name,
        }
    }

    pub fn reload_detail(self) {
        let Some(id) = self.local_id() else { return };
        spawn_local(async move {
            let request = id.clone();
            let result = self
                .call(move |context| backend::repos::repo_get_detail(context, request))
                .await;
            if self.local_id().as_ref() != Some(&id) {
                return;
            }
            match result {
                Ok(detail) => {
                    self.detail_error.set(None);
                    self.apply_summary(detail.summary.clone());
                    self.detail.set(Some(detail));
                    self.check_amending();
                }
                Err(message) => self.detail_error.set(Some(message)),
            }
        });
    }

    /// 重新读取眼前这一页依赖的数据。
    pub fn refresh(self) {
        match self.route.get_untracked() {
            Route::Inbox | Route::Repositories => {
                let handled = self.handling();
                self.scan(backend::repos::workspace_refresh_repos, handled);
            }
            Route::Repo(_) => self.reload_detail(),
            // 搜索页跟着下面的计数重新读取。
            Route::Settings | Route::Search => {}
        }
        self.refresh_tick.update(|tick| *tick += 1);
    }

    pub fn has_workspace_now(self) -> bool {
        self.settings
            .with_untracked(|settings| settings.workspace_root.is_some())
    }

    pub fn add_summary(self, summary: RepoSummary) {
        self.apply_summary(summary);
    }

    fn apply_summary(self, summary: RepoSummary) {
        self.repos.update(
            |repos| match repos.iter_mut().find(|repo| repo.id == summary.id) {
                Some(repo) => *repo = summary,
                None => {
                    repos.push(summary);
                    sort_repos(repos);
                }
            },
        );
    }

    fn apply_patch(self, repo_id: &str, patch: RepoDetailPatch) {
        if self.local_id().as_deref() != Some(repo_id) {
            return;
        }
        self.detail.update(|detail| {
            let Some(detail) = detail else { return };
            detail.summary = patch.summary;
            detail.changes = patch.changes;
            detail.conflicts = patch.conflicts;
            if let Some(commits) = patch.commits {
                detail.commits = commits;
            }
            if let Some(branches) = patch.branches {
                detail.branches = branches;
            }
        });
    }

    /// 对当前仓库执行一个写操作,结束后重新读取仓库。
    ///
    /// `done` 决定成功后的提示;返回 `None` 表示结果在界面上已经看得到,不再提示。
    pub fn operate<T, F>(
        self,
        name: &'static str,
        operation: impl FnOnce(WorkspaceContext, String) -> F + 'static,
        done: impl FnOnce(&T) -> Option<Outcome> + 'static,
    ) where
        T: Send + 'static,
        F: Future<Output = Result<T, String>> + Send + 'static,
    {
        if let Some(id) = self.local_id() {
            self.operate_on(id, name, operation, done);
        }
    }

    /// 同 [`Self::operate`],用于不在仓库页时对指定仓库的操作。
    pub fn operate_on<T, F>(
        self,
        id: String,
        name: &'static str,
        operation: impl FnOnce(WorkspaceContext, String) -> F + 'static,
        done: impl FnOnce(&T) -> Option<Outcome> + 'static,
    ) where
        T: Send + 'static,
        F: Future<Output = Result<T, String>> + Send + 'static,
    {
        if self.busy.get_untracked().is_some() {
            return;
        }
        self.busy.set(Some(name.to_owned()));
        spawn_local(async move {
            let target = id.clone();
            let result = self.call(move |context| operation(context, target)).await;
            self.busy.set(None);
            match result {
                Ok(value) => {
                    if let Some(outcome) = done(&value) {
                        self.notify(outcome.tone, outcome.title, outcome.detail);
                    }
                }
                Err(message) => self.notify(StatusTone::Danger, format!("{name}失败"), message),
            }
            self.reload_repo(id);
        });
    }

    /// 重新读取一个本地仓库的状态。
    pub fn reload_repo(self, id: String) {
        if self.local_id().as_ref() == Some(&id) {
            self.reload_detail();
            return;
        }
        spawn_local(async move {
            if let Ok(detail) = self
                .call(move |context| backend::repos::repo_get_detail(context, id))
                .await
            {
                self.apply_summary(detail.summary);
            }
        });
    }

    /// 对 GitHub 执行一个写操作,成功后重新读取列表;结果在列表里看得到,只有失败才提示。
    pub fn operate_github<T, F>(
        self,
        name: &'static str,
        operation: impl FnOnce(WorkspaceContext) -> F + 'static,
        done: impl FnOnce(T) + 'static,
    ) where
        T: Send + 'static,
        F: Future<Output = Result<T, String>> + Send + 'static,
    {
        if self.busy.get_untracked().is_some() {
            return;
        }
        self.busy.set(Some(name.to_owned()));
        let handled = self.handling();
        spawn_local(async move {
            let result = self.call(operation).await;
            self.busy.set(None);
            match result {
                Ok(value) => {
                    self.refresh_tick.update(|tick| *tick += 1);
                    self.load_inbox(handled);
                    done(value);
                }
                Err(message) => self.notify(StatusTone::Danger, format!("{name}失败"), message),
            }
        });
    }

    pub fn open_url(self, url: String) {
        let task = self.call_sync(move |context| backend::system::system_open_url(context, url));
        spawn_local(async move {
            if let Err(message) = task.await {
                self.notify(StatusTone::Danger, "无法打开链接", message);
            }
        });
    }

    pub fn copy(self, text: &str, done: &str) {
        let clipboard = nana_ui::platform::default_shared_clipboard();
        match nana_ui::platform::write_shared_clipboard(&clipboard, text) {
            Ok(()) => self.notify(StatusTone::Success, done, ""),
            Err(_) => self.notify(StatusTone::Danger, "无法写入剪贴板", "请重试"),
        }
    }

    pub fn open_directory(self, target: &'static str) {
        if let Some(summary) = self.summary_untracked() {
            self.open_path(summary.path, target);
        }
    }

    pub fn open_path(self, path: String, target: &'static str) {
        let task = self.call_sync(move |context| {
            backend::system::system_open_path_target(context, path, target.to_owned())
        });
        spawn_local(async move {
            if let Err(message) = task.await {
                self.notify(StatusTone::Danger, "无法打开目录", message);
            }
        });
    }

    // ---- 外观 ----

    fn stored_appearance(self) -> ThemeAppearance {
        let stored = self.context.with_untracked(|context| {
            context
                .store(PREFERENCES)?
                .get("appearance")
                .map_err(String::from)
        });
        match stored {
            Ok(Some(value)) if value == "light" => ThemeAppearance::Light,
            _ => ThemeAppearance::Dark,
        }
    }

    pub fn set_appearance(self, appearance: ThemeAppearance) {
        self.appearance.set(appearance);
        let name = if appearance == ThemeAppearance::Light {
            "light"
        } else {
            "dark"
        };
        let task = self.call_sync(move |context| {
            let store = context.store(PREFERENCES)?;
            store.set("appearance", json!(name))?;
            store.save()?;
            Ok(())
        });
        spawn_local(async move {
            if let Err(message) = task.await {
                self.notify(StatusTone::Danger, "外观设置未保存", message);
            }
        });
    }
}

/// 操作结束后要告诉用户的结果。
pub struct Outcome {
    pub tone: StatusTone,
    pub title: String,
    pub detail: String,
}

impl Outcome {
    pub fn success(title: impl Into<String>) -> Self {
        Self {
            tone: StatusTone::Success,
            title: title.into(),
            detail: String::new(),
        }
    }

    /// 多步同步操作:后端已经执行,但可能只完成了一部分。
    pub fn sync(name: &str, status: &str, message: &str) -> Self {
        let (tone, title) = match status {
            "success" => (StatusTone::Success, format!("{name}完成")),
            "conflicts" => (StatusTone::Warning, format!("{name}产生冲突")),
            _ => (StatusTone::Danger, format!("{name}未完成")),
        };
        let detail = if tone == StatusTone::Success {
            ""
        } else {
            message
        };
        Self {
            tone,
            title,
            detail: detail.to_owned(),
        }
    }
}

fn sort_repos(repos: &mut [RepoSummary]) {
    repos.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
}
