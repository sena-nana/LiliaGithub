//! 浮层:确认、登录与各种新建表单。同一时间只开一个。

use std::sync::Arc;
use std::time::{Duration, Instant};

use lilia_github_contracts::workspace::{
    GitHubBindingState, GitHubCreateIssueRequest, GitHubCreatePullRequestRequest,
    GitHubCreateReleaseRequest, GitHubCreateRepoRequest, GitHubDeviceFlowPollStatus,
    GitHubDeviceFlowStart, GitHubOwnerKind, GitHubRepoOwner, WorkspaceCloneRepoRequest,
    WorkspaceCloneTarget, WorkspaceCreateLocalRepoRequest, WorkspaceRepoPlacement,
};
use lilia_github_workspace::workspace as backend;
use nana_ui::core::TypeRole;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    AnyView, IntoProp, IntoView, Signal, checkbox, column, computed, dynamic, resource, row,
    segmented, segmented_option, select, signal, spawn_local, spinner, text_area, text_input,
    watch_effect, when, widget,
};
use nana_ui::runtime::{
    ConfirmDialog, ConfirmIntent, Dialog, FormField, SelectOption, StatusTone, Text,
};

use super::kit::{self, Loaded, loaded};
use super::repo::conversation::{Names, names, names_field};
use crate::state::{App, Confirmation, Overlay, Tab};

pub fn view(app: App) -> impl IntoView {
    // 关闭后留在树里放完退场,下一次打开时才换成新的一份。
    let shown = signal((0_u64, None::<Overlay>));
    watch_effect(move || {
        if let Some(overlay) = app.overlay.get() {
            shown.update(|shown| *shown = (shown.0 + 1, Some(overlay)));
        }
    });
    (
        dynamic(
            shown,
            move |(_, overlay): &(u64, Option<Overlay>)| match overlay {
                None => ().into_any(),
                Some(Overlay::SignIn) => sign_in(app).into_any(),
                Some(Overlay::NewWorkspace) => new_workspace(app).into_any(),
                Some(Overlay::AddRepository) => add_repository(app).into_any(),
                Some(Overlay::NewIssue) => new_issue(app).into_any(),
                Some(Overlay::NewPullRequest) => new_pull_request(app).into_any(),
                Some(Overlay::NewRelease) => new_release(app).into_any(),
                Some(Overlay::NewBranch) => new_branch(app).into_any(),
                Some(Overlay::Sheet(sheet)) => (sheet.view)(app),
            },
        ),
        dynamic(
            move || {
                app.confirmation
                    .with(|confirmation| confirmation.as_ref().map(|it| it.id))
            },
            move |_: &Option<u64>| match app.confirmation.get_untracked() {
                Some(confirmation) => confirm(app, confirmation).into_any(),
                None => ().into_any(),
            },
        ),
    )
}

/// 一个浮层实例自己的开合状态。`wanted` 变为假时关上它;用户关上它时调用 `close`。
///
/// 每个实例只开一次:已经关上的旧实例不会因为同类浮层再次打开而动作。
fn opened(
    wanted: impl Fn() -> bool + Send + 'static,
    close: impl Fn() + Send + 'static,
) -> Signal<bool> {
    let open = signal(true);
    watch_effect(move || {
        if !wanted() {
            open.set(false);
        }
    });
    watch_effect(move || {
        if !open.get() {
            close();
        }
    });
    open
}

fn overlay_opened(app: App) -> Signal<bool> {
    opened(
        move || app.overlay.with(Option::is_some),
        move || app.overlay.set(None),
    )
}

fn confirm(app: App, confirmation: Confirmation) -> impl IntoView {
    let open = opened(
        move || app.confirming.get(),
        move || app.confirming.set(false),
    );
    let action = Arc::clone(&confirmation.action);
    widget(
        ConfirmDialog::new(confirmation.title, confirmation.message)
            .confirm_label(confirmation.confirm)
            .cancel_label("取消")
            .danger(confirmation.danger),
    )
    .model(open)
    .on(move |intent: &ConfirmIntent| {
        app.confirming.set(false);
        if matches!(intent, ConfirmIntent::Confirm { .. }) {
            action();
        }
    })
}

/// 标题、正文、取消与一个主按钮。
pub fn form(
    app: App,
    title: impl Into<Arc<str>>,
    body: impl IntoView,
    submit: impl IntoProp<String>,
    ready: impl Fn() -> bool + Send + 'static,
    action: impl Fn() + Send + 'static,
) -> impl IntoView {
    widget(Dialog::new(title))
        .model(overlay_opened(app))
        .body(column().gap(12).children(body))
        .footer(
            kit::line().children((
                kit::spacer(),
                kit::action("取消", icons::X).on_activate(move || app.overlay.set(None)),
                kit::primary(submit, icons::CHECK)
                    .disabled(move || !ready() || app.busy.with(Option::is_some))
                    .on_activate(action),
            )),
        )
}

/// 只用来查看的浮层,底部放可选的操作。
pub fn panel(
    app: App,
    title: impl Into<Arc<str>>,
    body: impl IntoView,
    actions: impl IntoView,
) -> impl IntoView {
    widget(Dialog::new(title))
        .model(overlay_opened(app))
        .body(column().gap(12).children(body))
        .footer(kit::line().children((
            kit::spacer(),
            actions,
            kit::action("关闭", icons::X).on_activate(move || app.overlay.set(None)),
        )))
}

/// 并排的两个字段,各占一半宽度。
pub fn pair(first: impl IntoView, second: impl IntoView) -> impl IntoView {
    let half = |view: AnyView| {
        column()
            .width(kit::px(0.0))
            .flex_grow(Some(1.0))
            .children(view)
    };
    kit::line()
        .gap(12)
        .children((half(first.into_any()), half(second.into_any())))
}

pub fn field(label: impl Into<Arc<str>>, control: impl IntoView) -> impl IntoView {
    widget(FormField::new(label)).control(control)
}

pub fn line(
    label: &'static str,
    value: Signal<String>,
    placeholder: &'static str,
) -> impl IntoView {
    field(
        label,
        text_input()
            .label(Some(Arc::from(label)))
            .placeholder(placeholder)
            .model(value),
    )
}

pub fn paragraphs(label: &'static str, value: Signal<String>) -> impl IntoView {
    field(
        label,
        text_area()
            .label(Some(Arc::from(label)))
            .height(kit::px(140.0))
            .model(value),
    )
}

pub fn filled(value: Signal<String>) -> bool {
    value.with(|value| !value.trim().is_empty())
}

pub fn taken(value: Signal<String>) -> String {
    value.with_untracked(|value| value.trim().to_owned())
}

pub fn optional(value: Signal<String>) -> Option<String> {
    Some(taken(value)).filter(|value| !value.is_empty())
}

/// 从固定选项里选一个。选项是「值、显示文字」。
pub fn choice(
    label: impl Into<Arc<str>>,
    options: Vec<(String, String)>,
    value: Signal<Option<Arc<str>>>,
) -> impl IntoView {
    let label = label.into();
    let options: Vec<_> = options
        .into_iter()
        .map(|(value, label)| SelectOption::new(value, label))
        .collect();
    field(
        Arc::clone(&label),
        select().label(Some(label)).options(options).model(value),
    )
}

pub fn chosen(value: Signal<Option<Arc<str>>>) -> Option<String> {
    value
        .get_untracked()
        .map(|value| value.to_string())
        .filter(|value| !value.is_empty())
}

/// 只有一个输入框的表单,确认后关闭并执行。
pub fn prompt(
    app: App,
    title: &'static str,
    label: &'static str,
    initial: String,
    submit: &'static str,
    action: impl Fn(String) + Send + 'static,
) -> impl IntoView {
    let value = signal(initial.clone());
    form(
        app,
        title,
        line(label, value, ""),
        submit,
        move || filled(value) && value.with(|value| value.trim() != initial),
        move || {
            app.overlay.set(None);
            action(taken(value));
        },
    )
}

/// 编辑一段 Markdown。提交成功后由 `action` 关闭,失败时内容保留。
pub fn editor(
    app: App,
    title: &'static str,
    initial: String,
    submit: &'static str,
    action: impl Fn(String) + Send + 'static,
) -> impl IntoView {
    let value = signal(initial);
    form(
        app,
        title,
        paragraphs("内容", value),
        submit,
        move || filled(value),
        move || action(taken(value)),
    )
}

// ---- 工作区与仓库 ----

fn folder_field(app: App, label: &'static str, path: Signal<String>) -> impl IntoView {
    field(
        label,
        row().gap(8).children((
            text_input()
                .label(Some(Arc::from(label)))
                .flex_grow(Some(1.0))
                .model(path),
            kit::action("浏览", icons::FOLDER_OPEN).on_activate(move || {
                spawn_local(async move {
                    if let Some(folder) = app.pick_folder(label).await {
                        path.set(folder);
                    }
                });
            }),
        )),
    )
}

fn new_workspace(app: App) -> impl IntoView {
    let name = signal(String::new());
    let path = signal(String::new());
    form(
        app,
        "新建工作区",
        (line("名称", name, ""), folder_field(app, "目录", path)),
        "创建",
        move || filled(name) && filled(path),
        move || app.create_workspace(taken(name), taken(path)),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Clone,
    Existing,
    Empty,
    GitHub,
}

/// 只有新建到 GitHub 时才需要的选项。
#[derive(Clone, Copy)]
struct RemoteDraft {
    owners: Signal<Vec<GitHubRepoOwner>>,
    owner: Signal<Option<Arc<str>>>,
    description: Signal<String>,
    private: Signal<bool>,
    ignore: Signal<String>,
    license: Signal<Option<Arc<str>>>,
    template: Signal<Option<Arc<str>>>,
}

impl RemoteDraft {
    fn new() -> Self {
        Self {
            owners: signal(Vec::new()),
            owner: signal(None),
            description: signal(String::new()),
            private: signal(true),
            ignore: signal(String::new()),
            license: signal(Some(Arc::from(""))),
            template: signal(Some(Arc::from(""))),
        }
    }

    fn request(self, name: String, readme: bool) -> Option<GitHubCreateRepoRequest> {
        let login = chosen(self.owner)?;
        let owner = self
            .owners
            .get_untracked()
            .into_iter()
            .find(|owner| owner.login == login)?;
        let template = chosen(self.template);
        let blank = template.is_none();
        Some(GitHubCreateRepoRequest {
            owner: owner.login,
            owner_kind: match owner.kind {
                GitHubOwnerKind::Organization => "organization",
                GitHubOwnerKind::User => "user",
            }
            .to_owned(),
            name,
            description: optional(self.description),
            private: self.private.get_untracked(),
            // 从模板创建时,文件由模板提供。
            auto_init: blank && readme,
            gitignore_template: optional(self.ignore).filter(|_| blank),
            license_template: chosen(self.license).filter(|_| blank),
            has_issues: true,
            has_wiki: false,
            template_full_name: template,
            include_all_branches: false,
        })
    }
}

struct RemoteOptions {
    licenses: Vec<(String, String)>,
    templates: Vec<(String, String)>,
}

fn remote_repository(
    app: App,
    name: Signal<String>,
    readme: Signal<bool>,
    draft: RemoteDraft,
) -> impl IntoView {
    if !app.signed_in.get_untracked() {
        return kit::line()
            .children((
                kit::paragraph("登录后才能在 GitHub 新建仓库"),
                kit::spacer(),
                kit::action("登录 GitHub", icons::LOGIN)
                    .on_activate(move || app.overlay.set(Some(Overlay::SignIn))),
            ))
            .into_any();
    }
    let data = resource(
        || (),
        move |()| {
            let request = app.call(|context| async move {
                let owners = backend::github::github_list_repo_owners(context.clone()).await?;
                let licenses = backend::github::github_list_repo_licenses(context.clone()).await?;
                let templates = backend::github::github_list_repo_templates(context).await?;
                Ok((owners, licenses, templates))
            });
            async move {
                Loaded::new(request.await.map(|(owners, licenses, templates)| {
                    if draft.owner.with_untracked(Option::is_none) {
                        draft
                            .owner
                            .set(owners.first().map(|owner| Arc::from(owner.login.as_str())));
                    }
                    draft.owners.set(owners);
                    RemoteOptions {
                        licenses: std::iter::once((String::new(), "不添加".to_owned()))
                            .chain(
                                licenses
                                    .into_iter()
                                    .map(|license| (license.key, license.name)),
                            )
                            .collect(),
                        templates: templates
                            .into_iter()
                            .map(|template| (template.full_name.clone(), template.full_name))
                            .collect(),
                    }
                }))
            }
        },
    );
    loaded(data, move |options: &RemoteOptions| {
        let owners = draft.owners.with_untracked(|owners| {
            owners
                .iter()
                .map(|owner| (owner.login.clone(), owner.login.clone()))
                .collect()
        });
        let templates = (!options.templates.is_empty()).then(|| {
            let options = std::iter::once((String::new(), "空白仓库".to_owned()))
                .chain(options.templates.iter().cloned())
                .collect();
            choice("模板", options, draft.template)
        });
        let licenses = options.licenses.clone();
        column().gap(12).children((
            pair(
                choice("所有者", owners, draft.owner),
                line("仓库名称", name, ""),
            ),
            line("说明", draft.description, ""),
            templates,
            checkbox("私有").model(draft.private),
            when(
                move || {
                    draft
                        .template
                        .with(|template| template.as_deref() == Some(""))
                },
                move || {
                    column().gap(12).children((
                        checkbox("添加 README").model(readme),
                        pair(
                            choice("许可证", licenses.clone(), draft.license),
                            line(".gitignore 模板", draft.ignore, "例如 Rust、Node"),
                        ),
                    ))
                },
            ),
        ))
    })
    .into_any()
}

fn add_repository(app: App) -> impl IntoView {
    let source = signal(Source::Clone);
    let url = signal(String::new());
    let path = signal(String::new());
    let name = signal(String::new());
    let readme = signal(true);
    let remote = RemoteDraft::new();
    let choice = move |value: Source, label: &'static str| {
        segmented_option(label)
            .selected(move || source.get() == value)
            .on_select(move || source.set(value))
    };
    form(
        app,
        "添加仓库",
        (
            segmented().children((
                choice(Source::Clone, "克隆"),
                choice(Source::Existing, "已有目录"),
                choice(Source::Empty, "新建"),
                choice(Source::GitHub, "新建到 GitHub"),
            )),
            dynamic(source, move |source: &Source| -> AnyView {
                match source {
                    Source::Clone => {
                        line("仓库地址", url, "https://github.com/owner/name.git").into_any()
                    }
                    Source::Existing => folder_field(app, "仓库目录", path).into_any(),
                    Source::Empty => column()
                        .gap(12)
                        .children((
                            line("仓库名称", name, ""),
                            checkbox("添加 README").model(readme),
                        ))
                        .into_any(),
                    Source::GitHub => remote_repository(app, name, readme, remote).into_any(),
                }
            }),
        ),
        "添加",
        move || match source.get() {
            Source::Clone => filled(url),
            Source::Existing => filled(path),
            Source::Empty => filled(name),
            Source::GitHub => {
                app.signed_in.get() && filled(name) && remote.owner.with(Option::is_some)
            }
        },
        move || match source.get_untracked() {
            Source::Clone => app.clone_from(WorkspaceCloneRepoRequest {
                remote_url: taken(url),
                repository: None,
                target: WorkspaceCloneTarget::Default,
                placement: WorkspaceRepoPlacement::Automatic,
            }),
            Source::Existing => {
                let path = taken(path);
                app.add_repo(move |context| backend::repos::workspace_add_repo(context, path));
            }
            Source::Empty => {
                let request = WorkspaceCreateLocalRepoRequest {
                    name: taken(name),
                    root_id: None,
                    description: None,
                    add_readme: readme.get_untracked(),
                    gitignore_template: None,
                    license_template: None,
                };
                app.add_repo(move |context| {
                    backend::repos::workspace_create_local_repo(context, request)
                });
            }
            Source::GitHub => {
                if let Some(request) = remote.request(taken(name), readme.get_untracked()) {
                    app.create_remote_repo(request);
                }
            }
        },
    )
}

// ---- 仓库内的新建 ----

fn new_branch(app: App) -> impl IntoView {
    let name = signal(String::new());
    let base = signal(
        app.summary_untracked()
            .and_then(|summary| summary.current_branch)
            .unwrap_or_else(|| "HEAD".to_owned()),
    );
    form(
        app,
        "新建分支",
        (
            line("名称", name, ""),
            line("起点", base, "分支、标签或提交"),
        ),
        "创建并切换",
        move || filled(name) && filled(base),
        move || {
            let (name, base) = (taken(name), taken(base));
            app.overlay.set(None);
            app.operate(
                "新建分支",
                move |context, id| {
                    backend::repos::repo_create_branch(context, id, name, base, true)
                },
                |_| None,
            );
        },
    )
}

fn new_issue(app: App) -> impl IntoView {
    let title = signal(String::new());
    let body = signal(String::new());
    let labels = signal(String::new());
    let assignees = signal(String::new());
    let full_name = app.full_name_untracked().unwrap_or_default();
    form(
        app,
        "新建 Issue",
        (
            line("标题", title, ""),
            paragraphs("说明", body),
            names_field(app, full_name.clone(), Names::Labels, labels),
            names_field(app, full_name, Names::Assignees, assignees),
        ),
        "创建",
        move || filled(title),
        move || {
            let Some(full_name) = app.full_name_untracked() else {
                return;
            };
            let request = GitHubCreateIssueRequest {
                title: taken(title),
                body: optional(body),
                labels: labels.with_untracked(|labels| names(labels)),
                assignees: assignees.with_untracked(|assignees| names(assignees)),
            };
            app.operate_github(
                "创建 Issue",
                move |context| backend::github::github_create_issue(context, full_name, request),
                move |issue| {
                    app.overlay.set(None);
                    app.focus_number.set(Some(issue.number));
                },
            );
        },
    )
}

fn new_pull_request(app: App) -> impl IntoView {
    let summary = app.summary_untracked();
    let title = signal(
        summary
            .as_ref()
            .and_then(|summary| summary.last_commit_message.clone())
            .unwrap_or_default(),
    );
    let head = signal(
        summary
            .and_then(|summary| summary.current_branch)
            .unwrap_or_default(),
    );
    let base = signal(app.default_branch());
    let body = signal(String::new());
    let draft = signal(false);
    form(
        app,
        "新建 Pull Request",
        (
            line("标题", title, ""),
            pair(line("来源分支", head, ""), line("目标分支", base, "")),
            paragraphs("说明", body),
            checkbox("草稿").model(draft),
        ),
        "创建",
        move || filled(title) && filled(head) && filled(base) && taken_differs(head, base),
        move || {
            let Some(full_name) = app.full_name_untracked() else {
                return;
            };
            let request = GitHubCreatePullRequestRequest {
                title: taken(title),
                body: optional(body),
                head: taken(head),
                base: taken(base),
                draft: draft.get_untracked(),
            };
            app.operate_github(
                "创建 Pull Request",
                move |context| {
                    backend::github::github_create_pull_request(context, full_name, request)
                },
                move |pull| {
                    app.overlay.set(None);
                    app.tab.set(Tab::PullRequests);
                    app.focus_number.set(Some(pull.number));
                },
            );
        },
    )
}

fn taken_differs(left: Signal<String>, right: Signal<String>) -> bool {
    left.with(|left| right.with(|right| left.trim() != right.trim()))
}

fn new_release(app: App) -> impl IntoView {
    let tag = signal(String::new());
    let target = signal(app.default_branch());
    let name = signal(String::new());
    let body = signal(String::new());
    let generate = signal(true);
    let prerelease = signal(false);
    let draft = signal(false);
    form(
        app,
        "新建 Release",
        (
            pair(line("标签", tag, "v1.0.0"), line("目标", target, "")),
            line("标题", name, "默认使用标签名"),
            paragraphs("说明", body),
            row().gap(16).children((
                checkbox("生成更新说明").model(generate),
                checkbox("预发布").model(prerelease),
                checkbox("草稿").model(draft),
            )),
        ),
        "创建",
        move || filled(tag) && filled(target),
        move || {
            let Some(full_name) = app.full_name_untracked() else {
                return;
            };
            let request = GitHubCreateReleaseRequest {
                tag_name: taken(tag),
                target_commitish: optional(target),
                name: optional(name),
                body: optional(body),
                draft: Some(draft.get_untracked()),
                prerelease: Some(prerelease.get_untracked()),
                generate_release_notes: Some(generate.get_untracked()),
                make_latest: None,
            };
            app.operate_github(
                "创建 Release",
                move |context| backend::github::github_create_release(context, full_name, request),
                move |_| app.overlay.set(None),
            );
        },
    )
}

// ---- 登录 ----

fn sign_in(app: App) -> impl IntoView {
    let flow = signal(None::<GitHubDeviceFlowStart>);
    let failure = signal(None::<String>);
    let attempt = signal(0_u32);
    nana_ui::runtime::view::watch_effect(move || {
        attempt.get();
        flow.set(None);
        failure.set(None);
        spawn_local(async move {
            match app.call(backend::github::github_start_device_flow).await {
                Ok(start) => {
                    flow.set(Some(start.clone()));
                    app.wait_for_authorization(start, failure).await;
                }
                Err(message) => failure.set(Some(message)),
            }
        });
    });
    let code = computed(move || flow.with(|flow| flow.as_ref().map(|flow| flow.user_code.clone())));
    widget(Dialog::new("登录 GitHub"))
        .model(overlay_opened(app))
        .body(dynamic(
            move || (code.get(), failure.get()),
            move |(code, failure): &(Option<String>, Option<String>)| -> AnyView {
                if let Some(message) = failure {
                    return kit::paragraph(message.clone()).into_any();
                }
                let Some(code) = code.clone() else {
                    return row()
                        .gap(8)
                        .children((
                            spinner().label("获取登录码"),
                            kit::paragraph("正在获取登录码"),
                        ))
                        .into_any();
                };
                column()
                    .gap(12)
                    .children((
                        kit::paragraph("在 GitHub 页面输入下面的登录码,授权后会自动完成。"),
                        widget(Text::new(code).role(TypeRole::Display)),
                    ))
                    .into_any()
            },
        ))
        .footer(kit::line().children((
            kit::spacer(),
            when(
                move || failure.with(Option::is_some),
                move || {
                    kit::action("重试", icons::REFRESH)
                        .on_activate(move || attempt.update(|attempt| *attempt += 1))
                },
            ),
            when(
                move || code.with(Option::is_some),
                move || {
                    row().gap(8).children((
                        kit::action("复制登录码", icons::COPY).on_activate(move || {
                            if let Some(code) = code.get() {
                                app.copy(&code, "已复制登录码");
                            }
                        }),
                        kit::primary("打开 GitHub", icons::EXTERNAL_LINK).on_activate(move || {
                            if let Some(url) = flow.with_untracked(|flow| {
                                flow.as_ref().map(|flow| flow.verification_uri.clone())
                            }) {
                                app.open_url(url);
                            }
                        }),
                    ))
                },
            ),
        )))
}

impl App {
    /// 建好之后立即克隆,可以直接开始工作。
    fn create_remote_repo(self, request: GitHubCreateRepoRequest) {
        self.operate_github(
            "新建 GitHub 仓库",
            move |context| backend::github::github_create_repo(context, request),
            move |repo| {
                self.overlay.set(None);
                self.clone_repo(repo);
            },
        );
    }

    async fn wait_for_authorization(
        self,
        start: GitHubDeviceFlowStart,
        failure: Signal<Option<String>>,
    ) {
        let mut interval = start.interval_seconds.max(1);
        let deadline = Instant::now() + Duration::from_secs(900);
        while self.overlay.get_untracked() == Some(Overlay::SignIn) && Instant::now() < deadline {
            self.sleep(Duration::from_secs(interval.unsigned_abs()))
                .await;
            let code = start.device_code.clone();
            let result = self
                .call(move |context| {
                    backend::github::github_poll_device_flow(context, code, Some(interval))
                })
                .await;
            match result {
                Ok(result) => match result.status {
                    GitHubDeviceFlowPollStatus::Pending => {
                        interval = result.interval_seconds.max(1)
                    }
                    GitHubDeviceFlowPollStatus::Expired => {
                        failure.set(Some("登录码已过期,请重试".to_owned()));
                        return;
                    }
                    GitHubDeviceFlowPollStatus::Authorized => {
                        self.finish_sign_in(
                            result
                                .binding_status
                                .is_some_and(|status| status.state == GitHubBindingState::Bound),
                        );
                        return;
                    }
                },
                Err(message) => {
                    failure.set(Some(message));
                    return;
                }
            }
        }
    }

    fn finish_sign_in(self, bound: bool) {
        self.signed_in.set(bound);
        self.overlay.set(None);
        if bound {
            self.notify(StatusTone::Success, "已登录 GitHub", "");
        }
        // 工作区按账号保存。第一次登录的账号还没有工作区时,沿用登录前的那一个。
        let previous = self
            .settings
            .with_untracked(|settings| settings.active_workspace.clone());
        self.change_workspace(move |context| {
            let mut bootstrap = backend::settings::workspace_get_bootstrap(context.clone())?;
            let Some(previous) =
                previous.filter(|_| bootstrap.settings.workspace_catalog.is_empty())
            else {
                return Ok(bootstrap);
            };
            let mut roots = previous.roots;
            roots.sort_by_key(|root| Some(&root.id) != previous.primary_root_id.as_ref());
            let mut paths = roots.into_iter().map(|root| root.path);
            let Some(primary) = paths.next() else {
                return Ok(bootstrap);
            };
            bootstrap =
                backend::settings::workspace_create(context.clone(), previous.name, primary)?;
            if let Some(id) = bootstrap.settings.active_workspace_id.clone() {
                for path in paths {
                    bootstrap =
                        backend::settings::workspace_add_root(context.clone(), id.clone(), path)?;
                }
            }
            Ok(bootstrap)
        });
    }

    pub fn sign_out(self) {
        self.confirm(
            "退出 GitHub 登录",
            "本地仓库不受影响,再次使用 GitHub 功能时需要重新登录。",
            "退出登录",
            true,
            move || {
                spawn_local(async move {
                    match self.call_sync(backend::github::github_unbind).await {
                        Ok(()) => {
                            self.signed_in.set(false);
                            self.change_workspace(backend::settings::workspace_get_bootstrap);
                        }
                        Err(message) => {
                            self.notify(StatusTone::Danger, "未能退出登录", message);
                        }
                    }
                });
            },
        );
    }

    pub fn create_workspace(self, name: String, path: String) {
        self.overlay.set(None);
        self.change_workspace(move |context| {
            backend::settings::workspace_create(context, name, path)
        });
    }

    pub fn create_workspace_from_folder(self) {
        spawn_local(async move {
            if let Some(path) = self.pick_folder("选择工作区目录").await {
                let name = std::path::Path::new(&path).file_name().map_or_else(
                    || "工作区".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                );
                self.create_workspace(name, path);
            }
        });
    }

    fn add_repo<F>(
        self,
        operation: impl FnOnce(lilia_github_workspace::runtime::WorkspaceContext) -> F + 'static,
    ) where
        F: Future<Output = Result<lilia_github_contracts::workspace::RepoSummary, String>>
            + Send
            + 'static,
    {
        self.busy.set(Some("添加仓库".to_owned()));
        spawn_local(async move {
            let result = self.call(operation).await;
            self.busy.set(None);
            match result {
                Ok(repo) => self.open_new_repo(repo),
                Err(message) => self.notify(StatusTone::Danger, "仓库未添加", message),
            }
        });
    }

    pub fn default_branch(self) -> String {
        self.detail
            .with_untracked(|detail| {
                let detail = detail.as_ref()?;
                ["main", "master"].into_iter().find(|name| {
                    detail.branches.iter().any(|branch| {
                        branch.name == *name
                            || (branch.remote && branch.name.ends_with(&format!("/{name}")))
                    })
                })
            })
            .unwrap_or("main")
            .to_owned()
    }
}
