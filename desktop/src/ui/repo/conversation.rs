//! Issue、PR 与 Discussions 共用的正文、时间线、回复与编辑。

use std::collections::BTreeSet;
use std::sync::Arc;

use lilia_github_contracts::workspace::{
    GitHubDiscussionTimelineItem, GitHubIssueCommentRequest, GitHubUpdateIssueRequest,
    GitHubUpdatePullRequestRequest,
};
use lilia_github_workspace::workspace::{conversations, github};
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    AnyView, IntoView, Signal, chip, column, dynamic, resource, signal, text_area, widget,
};
use nana_ui::runtime::{Activate, NativeMarkdown, RichTextEvent};

use super::super::dialogs;
use super::super::kit;
use super::super::repositories::{menu_item, more_menu};
use crate::format::relative_github_time;
use crate::state::App;

const SUGGESTION_LIMIT: usize = 20;

/// Issue 与 PR 正文;链接交给系统浏览器。
pub fn markdown(app: App, source: &str) -> AnyView {
    if source.trim().is_empty() {
        return kit::paragraph("没有说明").into_any();
    }
    widget(NativeMarkdown::parse(source))
        .on(move |event: &RichTextEvent| {
            if let RichTextEvent::LinkActivated(url) = event {
                app.open_url(url.to_string());
            }
        })
        .into_any()
}

/// 一条评论:署名在左、自己能做的操作在右,下面是正文。
pub fn comment(
    app: App,
    facts: impl IntoIterator<Item = String>,
    body: &str,
    actions: impl IntoView,
) -> AnyView {
    column()
        .gap(6)
        .children((
            kit::line().children((kit::facts(facts), kit::spacer(), actions)),
            markdown(app, body),
        ))
        .into_any()
}

/// 讨论时间线:有正文的是评论,其余压成一行。
pub fn timeline(app: App, full_name: &str, items: &[GitHubDiscussionTimelineItem]) -> Vec<AnyView> {
    let login = app.login();
    items
        .iter()
        .filter(|item| item.kind != "body")
        .filter_map(|item| {
            let actor = item.actor.clone().unwrap_or_else(|| "有人".to_owned());
            let time = relative_github_time(&item.created_at);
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
            let own = item
                .database_id
                .filter(|_| item.kind == "comment" && login.is_some() && item.actor == login);
            match item.body.as_deref().filter(|body| !body.trim().is_empty()) {
                Some(body) => Some(comment(
                    app,
                    [format!("{actor}{state}"), place, time],
                    body,
                    own.map(|id| own_comment(app, full_name.to_owned(), id, body.to_owned())),
                )),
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

fn own_comment(app: App, full_name: String, id: u64, body: String) -> impl IntoView {
    let target = full_name.clone();
    comment_menu(
        app,
        body,
        move |body| {
            let full_name = full_name.clone();
            app.operate_github(
                "编辑评论",
                move |context| {
                    conversations::github_update_issue_comment(
                        context,
                        full_name,
                        id,
                        GitHubIssueCommentRequest { body },
                    )
                },
                move |_| app.overlay.set(None),
            );
        },
        move || {
            let full_name = target.clone();
            app.operate_github(
                "删除评论",
                move |context| conversations::github_delete_issue_comment(context, full_name, id),
                |()| {},
            );
        },
    )
}

/// 自己写的评论可以编辑和删除。
pub fn comment_menu(
    app: App,
    body: String,
    save: impl Fn(String) + Clone + Send + Sync + 'static,
    delete: impl Fn() + Clone + Send + Sync + 'static,
) -> impl IntoView {
    more_menu().children((
        menu_item("编辑…", false, move || {
            let (body, save) = (body.clone(), save.clone());
            app.present(move |app| {
                dialogs::editor(app, "编辑评论", body.clone(), "保存", save.clone())
            });
        }),
        menu_item("删除", true, move || {
            app.confirm("删除评论", "删除后无法恢复。", "删除", true, delete.clone());
        }),
    ))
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

/// Issue 与 PR 的回复框。
pub fn reply(app: App, full_name: String, number: u64, draft: Signal<String>) -> impl IntoView {
    reply_box(app, "回复", 88.0, draft, move |body| {
        let full_name = full_name.clone();
        app.operate_github(
            "回复",
            move |context| {
                conversations::github_create_issue_comment(
                    context,
                    full_name,
                    number,
                    GitHubIssueCommentRequest { body },
                )
            },
            // 发送期间可能已经离开这一页。
            move |_| {
                draft.try_set_if_changed(String::new());
            },
        );
    })
}

/// 输入框与发送按钮。`send` 在成功后清空 `draft`,失败时草稿保留。
pub fn reply_box(
    app: App,
    label: &'static str,
    height: f32,
    draft: Signal<String>,
    send: impl Fn(String) + Send + 'static,
) -> impl IntoView {
    column().gap(8).children((
        text_area()
            .label(Some(Arc::from(label)))
            .placeholder("写下回复")
            .height(kit::px(height))
            .model(draft),
        kit::line().children((
            kit::spacer(),
            kit::action("发送", icons::SEND)
                .disabled(move || {
                    draft.with(|draft| draft.trim().is_empty()) || app.busy.with(Option::is_some)
                })
                .on(move |_: &Activate| {
                    send(draft.get_untracked().trim().to_owned());
                }),
        )),
    ))
}

// ---- 编辑 ----

#[derive(Clone)]
pub struct Editable {
    pub is_pull: bool,
    pub number: u64,
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
}

pub fn edit(app: App, full_name: String, target: Editable) -> impl IntoView {
    let title = signal(target.title.clone());
    let body = signal(target.body.clone());
    let labels = signal(target.labels.join(", "));
    let assignees = signal(target.assignees.join(", "));
    let (is_pull, number) = (target.is_pull, target.number);
    dialogs::form(
        app,
        if is_pull {
            "编辑 Pull Request"
        } else {
            "编辑 Issue"
        },
        (
            dialogs::line("标题", title, ""),
            dialogs::paragraphs("说明", body),
            names_field(app, full_name.clone(), Names::Labels, labels),
            names_field(app, full_name.clone(), Names::Assignees, assignees),
        ),
        "保存",
        move || dialogs::filled(title),
        move || {
            let full_name = full_name.clone();
            let title = Some(dialogs::taken(title));
            let body = Some(body.get_untracked());
            let labels = Some(names(&labels.get_untracked()));
            let assignees = Some(names(&assignees.get_untracked()));
            if is_pull {
                let request = GitHubUpdatePullRequestRequest {
                    title,
                    body,
                    labels,
                    assignees,
                    ..Default::default()
                };
                app.operate_github(
                    "保存",
                    move |context| {
                        github::github_update_pull_request(context, full_name, number, request)
                    },
                    move |_| app.overlay.set(None),
                );
            } else {
                let request = GitHubUpdateIssueRequest {
                    title,
                    body,
                    labels,
                    assignees,
                    ..Default::default()
                };
                app.operate_github(
                    "保存",
                    move |context| github::github_update_issue(context, full_name, number, request),
                    move |_| app.overlay.set(None),
                );
            }
        },
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Names {
    Labels,
    Assignees,
}

/// 用逗号分隔的名字;仓库里已有的列在下面,点一下加入或移除。
pub fn names_field(
    app: App,
    full_name: String,
    kind: Names,
    value: Signal<String>,
) -> impl IntoView {
    let known = resource(
        || (),
        move |()| {
            let full_name = full_name.clone();
            let request = app.call(move |context| async move {
                match kind {
                    Names::Labels => {
                        github::github_list_issue_labels(context, full_name, None).await
                    }
                    Names::Assignees => {
                        github::github_list_issue_assignees(context, full_name, None).await
                    }
                }
            });
            async move {
                let mut known = request.await.unwrap_or_default();
                known.truncate(SUGGESTION_LIMIT);
                known
            }
        },
    );
    let label = match kind {
        Names::Labels => "标签",
        Names::Assignees => "负责人",
    };
    column().gap(6).children((
        dialogs::line(label, value, "用逗号分隔"),
        dynamic(
            move || known.get().unwrap_or_default(),
            move |known: &Vec<String>| {
                let known = known.clone();
                kit::wrap_row().with(move |row| {
                    for name in known {
                        let own = name.clone();
                        row.add(
                            chip(name.clone())
                                .bind(move |chip| {
                                    chip.selected = value.with(|value| names(value).contains(&own));
                                })
                                .on(move |_: &Activate| {
                                    value.update(|value| *value = toggled(value, &name));
                                }),
                        );
                    }
                })
            },
        ),
    ))
}

/// 去掉空白与重复,保留填写顺序。
pub fn names(value: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    value
        .split([',', '，'])
        .map(str::trim)
        .filter(|name| !name.is_empty() && seen.insert(name.to_lowercase()))
        .map(str::to_owned)
        .collect()
}

fn toggled(value: &str, name: &str) -> String {
    let mut all = names(value);
    match all.iter().position(|known| known == name) {
        Some(index) => {
            all.remove(index);
        }
        None => all.push(name.to_owned()),
    }
    all.join(", ")
}
