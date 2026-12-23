//! 单个仓库:头部一个主操作,下面是带文字的页签。

mod actions;
mod branches;
mod changes;
mod files;
mod history;
mod issues;
mod pulls;
mod releases;
mod run;

use std::sync::Arc;

use lilia_github_contracts::workspace::{CommitDiffHunk, CommitFileChange};
use lilia_github_workspace::workspace as backend;
use nana_ui::core::ButtonKind;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{AnyView, IntoView, column, computed, dynamic, each, when, widget};
use nana_ui::runtime::{
    Activate, DiffHunk, DiffLine, DiffView, NativeMarkdown, SemanticColorRole, TabOption, Tabs,
    TabsEvent, Text,
};

use super::kit;
use super::repositories::{menu_item, more_menu};
use crate::attention::dirty_count;
use crate::state::{App, Overlay, RepoKey, Tab};
use crate::sync::NextSync;

pub fn view(app: App, key: RepoKey) -> impl IntoView {
    let local = matches!(key, RepoKey::Local(_));
    kit::fill().children((
        header(app, key),
        tabs(app, local),
        dynamic(app.tab, move |tab: &Tab| match tab {
            Tab::Changes => changes::view(app).into_any(),
            Tab::History => history::view(app).into_any(),
            Tab::Branches => branches::view(app).into_any(),
            Tab::Files => files::view(app).into_any(),
            Tab::Run => run::view(app).into_any(),
            Tab::Issues => on_github(app, issues::view),
            Tab::PullRequests => on_github(app, pulls::view),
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
                menu_item("在 GitHub 查看", false, move || {
                    if let Some(name) = app.full_name_untracked() {
                        app.open_url(format!("https://github.com/{name}"));
                    }
                })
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
        kit::action("在 GitHub 查看", icons::EXTERNAL_LINK)
            .on_activate(move || app.open_url(url.clone())),
    ))
}

fn tabs(app: App, local: bool) -> impl IntoView {
    let all: Vec<Tab> = if local {
        Tab::LOCAL.into_iter().chain(Tab::GITHUB).collect()
    } else {
        Tab::GITHUB.to_vec()
    };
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
fn file_changes(files: Vec<FileChange>) -> impl IntoView {
    let files = computed(move || files.clone());
    each(
        files,
        |file: &FileChange| file.path.clone(),
        |file: FileChange| {
            let hunks = file.hunks;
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
                    widget(DiffView::new(hunks).review_actions(false)).into_any()
                },
            ))
        },
    )
    .gap(20)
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

// ---- 讨论 ----

/// Issue 与 PR 正文;链接交给系统浏览器。
fn markdown(app: App, source: &str) -> AnyView {
    if source.trim().is_empty() {
        return kit::paragraph("没有说明").into_any();
    }
    widget(NativeMarkdown::parse(source))
        .on(move |event: &nana_ui::runtime::RichTextEvent| {
            if let nana_ui::runtime::RichTextEvent::LinkActivated(url) = event {
                app.open_url(url.to_string());
            }
        })
        .into_any()
}

/// 讨论时间线:有正文的是评论,其余压成一行。
fn timeline(
    app: App,
    items: &[lilia_github_contracts::workspace::GitHubDiscussionTimelineItem],
) -> Vec<AnyView> {
    items
        .iter()
        .filter(|item| item.kind != "body")
        .filter_map(|item| {
            let actor = item.actor.clone().unwrap_or_else(|| "有人".to_owned());
            let time = crate::format::relative_github_time(&item.created_at);
            let state = match item.state.as_deref() {
                Some("APPROVED") => "批准了改动",
                Some("CHANGES_REQUESTED") => "要求修改",
                Some("DISMISSED") => "的审查已撤销",
                _ => "",
            };
            let place = match (&item.path, item.line.or(item.original_line)) {
                (Some(path), Some(line)) => format!("{path}:{line}"),
                (Some(path), None) => path.clone(),
                _ => String::new(),
            };
            match item.body.as_deref().filter(|body| !body.trim().is_empty()) {
                Some(body) => Some(
                    column()
                        .gap(6)
                        .children((
                            kit::facts([format!("{actor}{state}"), place, time]),
                            markdown(app, body),
                        ))
                        .into_any(),
                ),
                None => {
                    let text = item
                        .title
                        .clone()
                        .or_else(|| (!state.is_empty()).then(|| state.to_owned()))
                        .or_else(|| {
                            item.event
                                .as_deref()
                                .and_then(event_text)
                                .map(str::to_owned)
                        })?;
                    Some(kit::facts([format!("{actor} {text}"), time]).into_any())
                }
            }
        })
        .collect()
}

fn event_text(event: &str) -> Option<&'static str> {
    Some(match event {
        "closed" => "关闭了它",
        "reopened" => "重新打开了它",
        "merged" => "合并了它",
        "labeled" => "添加了标签",
        "unlabeled" => "移除了标签",
        "assigned" => "调整了负责人",
        "unassigned" => "移除了负责人",
        "review_requested" => "请求了审查",
        "ready_for_review" => "标记为可审查",
        "convert_to_draft" => "转为草稿",
        "renamed" => "修改了标题",
        "referenced" | "cross-referenced" => "引用了它",
        "head_ref_force_pushed" => "强制推送了分支",
        "head_ref_deleted" => "删除了来源分支",
        _ => return None,
    })
}

/// 回复框。发送成功后清空,失败时草稿保留。
fn reply(app: App, full_name: String, number: u64) -> impl IntoView {
    let draft = nana_ui::runtime::view::signal(String::new());
    column().gap(8).children((
        nana_ui::runtime::view::text_area()
            .label(Some(Arc::from("回复")))
            .placeholder("写下回复")
            .height(kit::px(88.0))
            .model(draft),
        kit::line().children((
            kit::spacer(),
            kit::action("发送", icons::SEND)
                .disabled(move || {
                    draft.with(|draft| draft.trim().is_empty()) || app.busy.with(Option::is_some)
                })
                .on(move |_: &Activate| {
                    let full_name = full_name.clone();
                    let body = draft.get_untracked().trim().to_owned();
                    app.operate_github(
                        "回复",
                        move |context| {
                            backend::conversations::github_create_issue_comment(
                                context,
                                full_name,
                                number,
                                lilia_github_contracts::workspace::GitHubIssueCommentRequest {
                                    body,
                                },
                            )
                        },
                        move |_| draft.set(String::new()),
                    );
                }),
        )),
    ))
}
