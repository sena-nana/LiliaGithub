//! 单个仓库:头部一个主操作,下面是带文字的页签。

pub mod actions;
mod branches;
mod changes;
pub mod conversation;
mod discussions;
mod files;
mod history;
pub mod issues;
pub mod pulls;
mod releases;
mod run;

use std::sync::Arc;

use lilia_github_contracts::inbox::InboxNotifications;
use lilia_github_contracts::workspace::GitHubRepositorySubscriptionMode;
use lilia_github_contracts::workspace::{CommitDiffHunk, CommitFileChange};
use lilia_github_workspace::workspace::github;
use lilia_github_workspace::workspace::inbox::dirty_count;
use nana_ui::core::ButtonKind;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    AnyView, IntoView, SettingsRowElExt, column, computed, dynamic, each, segmented,
    segmented_option, settings_row, signal, switch, when, widget,
};
use nana_ui::runtime::{
    DiffEvent, DiffHunk, DiffLine, DiffReviewActions, DiffView, SemanticColorRole, TabOption, Tabs,
    TabsEvent, Text,
};

use super::dialogs;
use super::kit;
use super::repositories::{menu_item, more_menu};
use crate::state::{App, Overlay, RepoKey, Tab};
use crate::sync::NextSync;

pub fn view(app: App, key: RepoKey) -> impl IntoView {
    let local = matches!(key, RepoKey::Local(_));
    let pages = Tab::of(&key);
    kit::fill().children((
        header(app, key),
        tabs(app, pages),
        dynamic(app.tab, move |tab: &Tab| match tab {
            Tab::Changes => changes::view(app).into_any(),
            Tab::History => history::view(app).into_any(),
            Tab::Branches => branches::view(app).into_any(),
            // 没有克隆的仓库从 GitHub 读文件,同样需要登录。
            Tab::Files if local => files::view(app).into_any(),
            Tab::Files => on_github(app, |app, _| files::view(app)),
            Tab::Run => run::view(app).into_any(),
            Tab::Issues => on_github(app, issues::view),
            Tab::PullRequests => on_github(app, pulls::view),
            Tab::Discussions => on_github(app, discussions::view),
            Tab::Actions => on_github(app, actions::view),
            Tab::Releases => on_github(app, releases::view),
        })
        .grow(),
    ))
}

/// GitHub 页签在没有关联仓库或没有登录时说明原因,并给出能走的下一步。
fn on_github<V: IntoView>(app: App, view: impl Fn(App, String) -> V + Send + 'static) -> AnyView {
    dynamic(
        move || (app.signed_in.get(), app.full_name()),
        move |(signed_in, full_name): &(bool, Option<String>)| match (signed_in, full_name) {
            (_, None) => kit::empty(
                icons::BRAND_GITHUB,
                "没有关联 GitHub 仓库",
                "远端不是 GitHub 地址",
            ),
            (false, Some(_)) => kit::centered(
                nana_ui::runtime::view::empty_state("需要登录 GitHub")
                    .icon(Some(icons::BRAND_GITHUB))
                    .action(
                        kit::primary("登录 GitHub", icons::LOGIN)
                            .on_activate(move || app.overlay.set(Some(Overlay::SignIn))),
                    ),
            )
            .into_any(),
            (true, Some(full_name)) => view(app, full_name.clone()).into_any(),
        },
    )
    .grow()
    .into_any()
}

fn header(app: App, key: RepoKey) -> impl IntoView {
    let title = computed(move || {
        app.summary().map_or_else(
            || app.full_name().unwrap_or_default(),
            |summary| summary.name,
        )
    });
    let facts = computed(move || {
        let Some(summary) = app.summary() else {
            return "仅在 GitHub 上".to_owned();
        };
        let mut facts = vec![
            summary
                .current_branch
                .clone()
                .unwrap_or_else(|| "游离 HEAD".to_owned()),
        ];
        if let Some(name) = &summary.github_full_name {
            facts.push(name.clone());
        }
        if summary.worktree.role == "linked" {
            facts.push("工作树".to_owned());
        }
        facts.join(" · ")
    });
    let actions = match key {
        RepoKey::Local(_) => local_actions(app).into_any(),
        RepoKey::Remote(full_name) => remote_actions(app, full_name).into_any(),
    };
    kit::bar().children((
        column()
            .gap(2)
            .min_width(kit::px(0.0))
            .flex_shrink(Some(1.0))
            .children((
                kit::title(move || title.get()),
                kit::meta(move || facts.get()),
            )),
        kit::spacer(),
        actions,
    ))
}

fn local_actions(app: App) -> impl IntoView {
    let next = computed(move || {
        app.next_sync()
            .map(|(step, summary)| (step, step.label(&summary)))
    });
    let step = move || next.with(|next| next.as_ref().map(|next| next.0));
    let sync = kit::action(
        move || next.get().map_or_else(String::new, |next| next.1),
        icons::REFRESH,
    )
    .bind(move |button| {
        let step = step();
        button.icon = Some(step.map_or(icons::REFRESH, NextSync::icon));
        button.kind = if step.is_some_and(NextSync::prominent) {
            ButtonKind::Primary
        } else {
            ButtonKind::Subtle
        };
    })
    .loading(move || app.busy.with(Option::is_some))
    .disabled(move || !step().is_some_and(NextSync::available))
    .on_activate(move || app.run_next_sync());

    let has_github = computed(move || app.full_name().is_some());
    let menu = more_menu().children((
        menu_item("检查更新", false, move || app.fetch()),
        menu_item("拉取", false, move || {
            if let Some(summary) = app.summary_untracked() {
                app.pull(false, &summary);
            }
        }),
        menu_item("推送", false, move || app.push()),
        menu_item("打开文件夹", false, move || {
            app.open_directory("folder")
        }),
        menu_item("打开终端", false, move || {
            app.open_directory("terminal")
        }),
        menu_item("用 VS Code 打开", false, move || {
            app.open_directory("vscode")
        }),
        when(
            move || has_github.get(),
            move || {
                (
                    menu_item("通知设置…", false, move || {
                        if let Some(name) = app.full_name_untracked() {
                            app.edit_subscription(name);
                        }
                    }),
                    menu_item("在 GitHub 查看", false, move || {
                        if let Some(name) = app.full_name_untracked() {
                            app.open_url(format!("https://github.com/{name}"));
                        }
                    }),
                )
            },
        ),
    ));
    nana_ui::runtime::view::row().gap(8).children((sync, menu))
}

fn remote_actions(app: App, full_name: String) -> impl IntoView {
    let url = format!("https://github.com/{full_name}");
    nana_ui::runtime::view::row().gap(8).children((
        kit::primary("克隆到本地", icons::DOWNLOAD)
            .disabled(move || app.busy.with(Option::is_some))
            .on_activate({
                let url = format!("{url}.git");
                move || {
                    app.clone_from(
                        lilia_github_contracts::workspace::WorkspaceCloneRepoRequest {
                            remote_url: url.clone(),
                            repository: None,
                            target: Default::default(),
                            placement: Default::default(),
                        },
                    );
                }
            }),
        more_menu().children((
            menu_item("通知设置…", false, move || {
                app.edit_subscription(full_name.clone())
            }),
            menu_item("在 GitHub 查看", false, move || {
                app.open_url(url.clone())
            }),
        )),
    ))
}

fn tabs(app: App, all: Vec<Tab>) -> impl IntoView {
    let options = {
        let all = all.clone();
        computed(move || {
            let dirty = app
                .summary()
                .map_or(0, |summary| dirty_count(&summary) + summary.conflict_count);
            all.iter()
                .map(|tab| {
                    if *tab == Tab::Changes && dirty > 0 {
                        format!("{} {dirty}", tab.label())
                    } else {
                        tab.label().to_owned()
                    }
                })
                .collect::<Vec<_>>()
        })
    };
    let strip = all.clone();
    widget(nana_ui::runtime::Stack::bar(0.0).padding_step(
        nana_ui::core::SpacingStep::Lg,
        nana_ui::core::SpacingStep::Xs,
    ))
    .children(
        widget(
            Tabs::new(app.tab.get_untracked().label())
                .label("仓库页面")
                .options(
                    all.iter()
                        .map(|tab| TabOption::new(tab.label(), tab.label())),
                ),
        )
        .bind(move |tabs| {
            let labels = options.get();
            tabs.options = strip
                .iter()
                .zip(labels)
                .map(|(tab, label)| TabOption::new(tab.label(), label))
                .collect();
        })
        .selected(move || Arc::<str>::from(app.tab.get().label()))
        .on(move |event: &TabsEvent| {
            if let TabsEvent::Select(value) = event
                && let Some(tab) = all.iter().find(|tab| tab.label() == &**value)
            {
                app.focus_number.set(None);
                app.tab.set(*tab);
            }
        }),
    )
}

// ---- 差异 ----

/// 一段统一格式的差异。没有文本差异(二进制、仅改名)时如实说明。
fn unified(patch: &str) -> AnyView {
    let hunks = DiffHunk::parse_unified(patch);
    if hunks.is_empty() {
        return kit::paragraph("没有可显示的文本差异").into_any();
    }
    widget(DiffView::new(hunks).review_actions(false)).into_any()
}

/// 提交、储藏与 PR 共用的文件差异列表。
///
/// `on_line` 存在时每个改动行都可以评论。
fn file_changes(files: Vec<FileChange>, on_line: Option<LineAction>) -> impl IntoView {
    let files = computed(move || files.clone());
    each(
        files,
        |file: &FileChange| file.path.clone(),
        move |file: FileChange| {
            let hunks = file.hunks;
            let path = file.path.clone();
            column().gap(6).children((
                kit::line().children((
                    widget(Text::new(file.path).truncating()),
                    kit::spacer(),
                    kit::meta(format!("+{}", file.additions))
                        .foreground(Some(SemanticColorRole::Success)),
                    kit::meta(format!("−{}", file.deletions))
                        .foreground(Some(SemanticColorRole::Danger)),
                )),
                if hunks.is_empty() {
                    kit::paragraph("没有可显示的文本差异").into_any()
                } else {
                    diff(path, hunks, on_line.clone()).into_any()
                },
            ))
        },
    )
    .gap(20)
}

/// 对某个文件的一行改动执行的操作。
type LineAction = Arc<dyn Fn(&str, &DiffLine) + Send + Sync>;

fn diff(path: String, hunks: Vec<DiffHunk>, on_line: Option<LineAction>) -> impl IntoView {
    let Some(act) = on_line else {
        return widget(DiffView::new(hunks).review_actions(false)).into_any();
    };
    let shown = hunks.clone();
    widget(
        DiffView::new(hunks)
            .review_actions(DiffReviewActions::HunkAndLine)
            .accept_label("评论")
            .allow_reject(false),
    )
    .on(move |event: &DiffEvent| {
        let line = match event {
            DiffEvent::LineAccepted { hunk, line } => {
                shown.get(*hunk).and_then(|hunk| hunk.lines.get(*line))
            }
            // 对整段的评论落在这段最后一行。
            DiffEvent::HunkAccepted { hunk } => shown.get(*hunk).and_then(|hunk| hunk.lines.last()),
            _ => None,
        };
        if let Some(line) = line {
            act(&path, line);
        }
    })
    .into_any()
}

#[derive(Clone, PartialEq)]
struct FileChange {
    path: String,
    additions: u64,
    deletions: u64,
    hunks: Vec<DiffHunk>,
}

impl From<&CommitFileChange> for FileChange {
    fn from(file: &CommitFileChange) -> Self {
        Self {
            path: file.path.clone(),
            additions: file.additions.max(0) as u64,
            deletions: file.deletions.max(0) as u64,
            hunks: file.hunks.iter().map(diff_hunk).collect(),
        }
    }
}

fn diff_hunk(hunk: &CommitDiffHunk) -> DiffHunk {
    let number = |line: Option<i32>| line.unwrap_or_default().max(0) as u32;
    DiffHunk::new(
        hunk.header.clone(),
        hunk.lines
            .iter()
            .map(|line| match line.kind.as_str() {
                "add" | "added" => DiffLine::added(number(line.new_line), line.content.clone()),
                "delete" | "remove" | "removed" | "deleted" => {
                    DiffLine::removed(number(line.old_line), line.content.clone())
                }
                _ => DiffLine::context(
                    number(line.old_line),
                    number(line.new_line),
                    line.content.clone(),
                ),
            })
            .collect::<Vec<_>>(),
    )
}

// ---- 通知订阅 ----

impl App {
    fn edit_subscription(self, full_name: String) {
        let name = full_name.clone();
        self.operate_github(
            "读取通知设置",
            move |context| github::github_get_repo_subscription(context, name),
            move |current| {
                self.present(move |app| subscription(app, full_name.clone(), current.mode));
            },
        );
    }
}

fn subscription(
    app: App,
    full_name: String,
    current: GitHubRepositorySubscriptionMode,
) -> impl IntoView {
    use GitHubRepositorySubscriptionMode as Mode;
    let mode = signal(current);
    let unmuted = {
        let full_name = full_name.clone();
        move |settings: &InboxNotifications| !settings.is_muted(&full_name)
    };
    let notify = signal(app.notifications.with_untracked(&unmuted));
    let changed = {
        let unmuted = unmuted.clone();
        move || app.notifications.with(&unmuted) != notify.get()
    };
    let active = move || {
        app.notifier.with(Option::is_some) && app.notifications.with(|settings| settings.enabled)
    };
    let choice = move |value: Mode, label: &'static str| {
        segmented_option(label)
            .selected(move || mode.get() == value)
            .on_select(move || mode.set(value))
    };
    dialogs::form(
        app,
        "通知设置",
        column().gap(12).children((
            kit::paragraph(full_name.clone()),
            settings_row("有新事项需要处理时通知我")
                .control(switch("").model(notify).disabled(move || !active())),
            kit::heading("GitHub 动态"),
            segmented().children((
                choice(Mode::Participating, "与我有关"),
                choice(Mode::Watching, "全部动态"),
                choice(Mode::Ignored, "忽略"),
            )),
            kit::paragraph(move || {
                match mode.get() {
                    Mode::Participating => "只在参与或被提到时,由 GitHub 发送通知",
                    Mode::Watching => "仓库的所有动态,由 GitHub 发送通知",
                    Mode::Ignored => "GitHub 不发送这个仓库的通知",
                }
                .to_owned()
            }),
        )),
        "保存",
        move || mode.get() != current || changed(),
        move || {
            let full_name = full_name.clone();
            let mode = mode.get_untracked();
            let notify = notify.get_untracked();
            if notify != app.notifications.with_untracked(&unmuted) {
                app.mute_notifications(full_name.clone(), !notify);
            }
            if mode == current {
                app.overlay.set(None);
                return;
            }
            app.operate_github(
                "保存通知设置",
                move |context| github::github_update_repo_subscription(context, full_name, mode),
                move |_| app.overlay.set(None),
            );
        },
    )
}
