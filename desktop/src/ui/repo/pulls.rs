//! Pull Requests:讨论、检查、文件差异、审查与合并。

use std::sync::Arc;

use lilia_github_contracts::code_review::{
    GitHubCreatePullRequestLineCommentRequest, GitHubPullRequestCodeReviewDetail,
    GitHubPullRequestCodeReviewEvent, GitHubPullRequestDiffSide, GitHubPullRequestReviewThread,
    GitHubReplyPullRequestReviewThreadRequest, GitHubSubmitPullRequestCodeReviewRequest,
};
use lilia_github_contracts::inbox::InboxAction;
use lilia_github_contracts::workspace::{
    GitHubMergePullRequestRequest, GitHubPullRequest, GitHubPullRequestCheck,
    GitHubPullRequestDiscussion, GitHubUpdatePullRequestRequest,
};
use lilia_github_workspace::workspace::{code_review, github};
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    AnyView, IntoView, column, computed, dynamic, each, resource, row, segmented, segmented_option,
    signal, text_area, untrack, when,
};
use nana_ui::runtime::{DiffHunk, DiffLine, DiffLineKind, Icon, StatusTone};

use super::super::dialogs;
use super::super::kit::{self, Loaded, Record, loaded};
use super::super::repositories::{menu_item, more_menu};
use super::conversation::{self, Editable};
use super::{FileChange, LineAction};
use crate::format::relative_github_time;
use crate::state::{App, Overlay, RepoKey, Tab};
use crate::ui::inbox::{self, Context};

pub fn view(app: App, full_name: String) -> impl IntoView {
    let state = signal("open");
    let list = {
        let full_name = full_name.clone();
        resource(
            move || (state.get(), app.refresh_tick.get()),
            move |(state, tick)| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    github::github_list_pull_requests(
                        context,
                        full_name,
                        Some(state.to_owned()),
                        Some(100),
                        Some("updated".to_owned()),
                        Some("desc".to_owned()),
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                        Some(tick > 0),
                    )
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    let items = computed(move || {
        list.with(|list| {
            list.and_then(Loaded::ok)
                .map(|pulls| pulls.iter().map(record).collect::<Vec<_>>())
                .unwrap_or_default()
        })
    });
    let query = signal(String::new());
    let is_local = app.local_id().is_some();
    kit::master_detail(kit::MasterDetail {
        app,
        items,
        query,
        status: kit::list_status(list),
        retry: Box::new(move || list.refetch()),
        filter: kit::state_filter(state, &[("open", "开放"), ("closed", "已关闭")]).into_any(),
        create: is_local
            .then(|| kit::Create::overlay("新建 Pull Request", Overlay::NewPullRequest)),
        empty: (icons::GIT_PULL_REQUEST, "没有 Pull Request"),
        detail: Box::new(move |key| {
            key.parse().map_or_else(
                |_| ().into_any(),
                |number| detail(app, full_name.clone(), number, None).into_any(),
            )
        }),
    })
}

fn state_label(pull: &GitHubPullRequest) -> (&'static str, StatusTone, Icon) {
    if pull.merged {
        ("已合并", StatusTone::Info, icons::GIT_MERGE)
    } else if pull.state != "open" {
        ("已关闭", StatusTone::Danger, icons::GIT_PULL_REQUEST_CLOSED)
    } else if pull.draft {
        ("草稿", StatusTone::Neutral, icons::GIT_PULL_REQUEST_DRAFT)
    } else {
        ("开放", StatusTone::Success, icons::GIT_PULL_REQUEST)
    }
}

fn record(pull: &GitHubPullRequest) -> Record {
    let (label, tone, icon) = state_label(pull);
    let mut detail = vec![format!("#{}", pull.number), pull.author.clone()];
    if label != "开放" {
        detail.push(label.to_owned());
    }
    detail.push(format!("{} → {}", pull.head_branch, pull.base_branch));
    Record {
        key: pull.number.to_string(),
        title: pull.title.clone(),
        detail: detail.join(" · "),
        trailing: relative_github_time(&pull.updated_at),
        icon,
        tone,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Discussion,
    Checks,
    Files,
}

pub fn detail(app: App, full_name: String, number: u64, context: Option<Context>) -> impl IntoView {
    // 从收件箱打开时先看与待办有关的那一页。
    let action = untrack(|| context.and_then(Context::action));
    let page = signal(match action {
        None | Some(InboxAction::Reply) => Page::Discussion,
        Some(InboxAction::ViewFailure | InboxAction::ViewProgress) => Page::Checks,
        Some(_) => Page::Files,
    });
    // 收件箱据此做决定,不使用上次保存的内容。
    let fresh = context.is_some();
    let data = {
        let full_name = full_name.clone();
        resource(
            move || app.refresh_tick.get(),
            move |tick| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    github::github_get_pull_request_discussion(
                        context,
                        full_name,
                        number,
                        Some(tick > 0 || fresh),
                    )
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    inbox::loaded(
        context,
        data,
        move |discussion: &GitHubPullRequestDiscussion| {
            let pull = &discussion.pull_request;
            let discussion = Arc::new(discussion.clone());
            let full_name = full_name.clone();
            let choice = move |value: Page, label: &'static str| {
                segmented_option(label)
                    .selected(move || page.get() == value)
                    .on_select(move || page.set(value))
            };
            kit::fill().children((
                kit::bar().children((
                    kit::heading(pull.title.clone()),
                    kit::spacer(),
                    context.map(Context::controls),
                    actions(app, full_name.clone(), pull, context),
                )),
                context.map(Context::facts),
                kit::bar().children((
                    segmented().children((
                        choice(Page::Discussion, "讨论"),
                        choice(Page::Checks, "检查"),
                        choice(Page::Files, "文件"),
                    )),
                    kit::badge(state_label(pull).0, state_label(pull).1),
                    kit::facts([
                        format!("#{number}"),
                        pull.author.clone(),
                        format!("{} → {}", pull.head_branch, pull.base_branch),
                    ]),
                )),
                dynamic(page, move |page: &Page| -> AnyView {
                    match page {
                        Page::Discussion => kit::scroll((
                            conversation::markdown(
                                app,
                                discussion.pull_request.body.as_deref().unwrap_or_default(),
                            ),
                            conversation::timeline(app, &full_name, &discussion.timeline),
                            conversation::reply(app, full_name.clone(), number),
                        ))
                        .into_any(),
                        Page::Checks => checks(app, full_name.clone(), number).into_any(),
                        Page::Files => files(app, full_name.clone(), number).into_any(),
                    }
                })
                .grow(),
            ))
        },
    )
}

fn actions(
    app: App,
    full_name: String,
    pull: &GitHubPullRequest,
    context: Option<Context>,
) -> impl IntoView + use<> {
    let number = pull.number;
    let open = pull.state == "open" && !pull.merged;
    let url = pull.html_url.clone();
    // GitHub 尚在计算可合并性时 `mergeable` 为空,此时交给服务端判定。
    let blocked = match (pull.draft, pull.mergeable, pull.mergeable_state.as_deref()) {
        (true, ..) => Some("草稿不能合并"),
        (_, Some(false), _) => Some("与目标分支有冲突"),
        (.., Some("blocked")) => Some("还不满足分支保护要求"),
        _ => None,
    };
    let editable = Editable {
        is_pull: true,
        number,
        title: pull.title.clone(),
        body: pull.body.clone().unwrap_or_default(),
        labels: pull.labels.clone(),
        assignees: pull.assignees.clone(),
    };
    let (edit_name, handoff_name, handoff_pull) =
        (full_name.clone(), full_name.clone(), pull.clone());
    // 只合并看过的提交;之后有新提交时 GitHub 会拒绝。
    let reviewed = untrack(|| context.and_then(Context::head_sha));
    let sha = reviewed.clone();
    let (update_name, update_sha) = (full_name.clone(), reviewed.clone());
    let merge_name = full_name.clone();
    let merge = move |method: &'static str| {
        let (full_name, sha) = (merge_name.clone(), sha.clone());
        move || {
            let (full_name, sha) = (full_name.clone(), sha.clone());
            app.confirm(
                format!("合并 #{number}"),
                match method {
                    "squash" => "所有提交会压缩成一个,再合入目标分支。",
                    "rebase" => "提交会逐个变基到目标分支。",
                    _ => "会在目标分支上新建一个合并提交。",
                },
                "合并",
                false,
                move || {
                    let full_name = full_name.clone();
                    let request = GitHubMergePullRequestRequest {
                        method: Some(method.to_owned()),
                        sha: sha.clone(),
                        ..Default::default()
                    };
                    app.operate_github(
                        "合并",
                        move |context| {
                            github::github_merge_pull_request(context, full_name, number, request)
                        },
                        |_| {},
                    );
                },
            );
        }
    };
    let close = close_pull(app, full_name.clone(), number);
    let squash = merge("squash");
    let (threads_name, threads_pull) = (full_name, pull.clone());
    let main = dynamic(
        move || {
            let outdated = context.is_some_and(|context| context.head_sha() != reviewed);
            (context.and_then(Context::action), outdated)
        },
        move |(action, outdated): &(Option<InboxAction>, bool)| {
            if !open {
                return ().into_any();
            }
            let busy = move || app.busy.with(Option::is_some);
            if *outdated {
                return kit::primary("有新提交,重新载入", icons::REFRESH)
                    .on_activate(move || app.refresh_tick.update(|tick| *tick += 1))
                    .into_any();
            }
            match (action, blocked) {
                // 还有别的事没处理完时,合并留在菜单里。
                (Some(InboxAction::ViewThreads), _) => {
                    let (full_name, pull) = (threads_name.clone(), threads_pull.clone());
                    kit::primary("交给 LiliaCode", icons::SEND)
                        .disabled(busy)
                        .on_activate(move || app.hand_off_review(full_name.clone(), pull.clone()))
                        .into_any()
                }
                (Some(InboxAction::UpdateBranch), _) => {
                    let (full_name, sha) = (update_name.clone(), update_sha.clone());
                    kit::primary("更新分支", icons::REFRESH)
                        .disabled(busy)
                        .on_activate(move || {
                            let (full_name, sha) = (full_name.clone(), sha.clone());
                            app.operate_github(
                                "更新分支",
                                move |context| {
                                    github::github_update_pull_request_branch(
                                        context, full_name, number, sha,
                                    )
                                },
                                |()| {},
                            );
                        })
                        .into_any()
                }
                (Some(InboxAction::ResolvePullConflict), _) => match app.key_for(&threads_name) {
                    key @ RepoKey::Local(_) => kit::primary("打开本地仓库", icons::FOLDER_OPEN)
                        .on_activate(move || app.open_repo(key.clone(), Tab::Branches))
                        .into_any(),
                    RepoKey::Remote(_) => ().into_any(),
                },
                (Some(action), _) if *action != InboxAction::Merge => ().into_any(),
                (_, Some(reason)) => kit::badge(reason, StatusTone::Warning).into_any(),
                (_, None) => kit::primary("压缩合并", icons::GIT_MERGE)
                    .disabled(busy)
                    .on_activate(squash.clone())
                    .into_any(),
            }
        },
    );
    row().gap(8).children((
        main,
        more_menu().children((
            (open && blocked.is_none()).then(|| {
                (
                    context.map(|_| menu_item("压缩合并", false, merge("squash"))),
                    menu_item("创建合并提交", false, merge("merge")),
                    menu_item("变基合并", false, merge("rebase")),
                )
            }),
            menu_item("编辑…", false, move || {
                let (full_name, editable) = (edit_name.clone(), editable.clone());
                app.present(move |app| {
                    conversation::edit(app, full_name.clone(), editable.clone())
                });
            }),
            open.then(|| {
                menu_item("把审查意见交给 LiliaCode", false, move || {
                    app.hand_off_review(handoff_name.clone(), handoff_pull.clone());
                })
            }),
            menu_item("在 GitHub 查看", false, move || {
                app.open_url(url.clone())
            }),
            open.then(|| menu_item("关闭", true, close)),
        )),
    ))
}

fn close_pull(app: App, full_name: String, number: u64) -> impl Fn() + Send + 'static {
    move || {
        let full_name = full_name.clone();
        app.confirm(
            format!("关闭 #{number}"),
            "不会合并,之后可以在 GitHub 重新打开。",
            "关闭",
            true,
            move || {
                let full_name = full_name.clone();
                let request = GitHubUpdatePullRequestRequest {
                    state: Some("closed".to_owned()),
                    ..Default::default()
                };
                app.operate_github(
                    "关闭 Pull Request",
                    move |context| {
                        github::github_update_pull_request(context, full_name, number, request)
                    },
                    |_| {},
                );
            },
        );
    }
}

/// 检查与运行共用的结果语气。
pub fn conclusion(status: &str, conclusion: Option<&str>) -> (&'static str, StatusTone, Icon) {
    if status != "completed" {
        return match status {
            "queued" | "waiting" | "pending" | "requested" => {
                ("排队中", StatusTone::Neutral, icons::CLOCK)
            }
            _ => ("运行中", StatusTone::Info, icons::LOADER_2),
        };
    }
    match conclusion {
        Some("success") => ("成功", StatusTone::Success, icons::CIRCLE_CHECK),
        Some("skipped") => ("已跳过", StatusTone::Neutral, icons::CIRCLE_MINUS),
        Some("neutral") => ("已完成", StatusTone::Neutral, icons::CIRCLE_MINUS),
        Some("cancelled") => ("已取消", StatusTone::Neutral, icons::CIRCLE_X),
        Some("action_required") => ("需要处理", StatusTone::Warning, icons::ALERT_TRIANGLE),
        _ => ("失败", StatusTone::Danger, icons::CIRCLE_X),
    }
}

fn checks(app: App, full_name: String, number: u64) -> impl IntoView {
    let request_name = full_name.clone();
    let data = resource(
        move || app.refresh_tick.get(),
        move |_| {
            let full_name = request_name.clone();
            let request = app.call(move |context| {
                github::github_list_pull_request_checks(context, full_name, number, Some(true))
            });
            async move { Loaded::new(request.await) }
        },
    );
    loaded(data, move |checks: &Vec<GitHubPullRequestCheck>| {
        if checks.is_empty() {
            return kit::empty(icons::CIRCLE_CHECK, "没有检查", "");
        }
        let (checks, full_name) = (checks.clone(), full_name.clone());
        let checks = computed(move || checks.clone());
        kit::scroll(
            each(
                checks,
                |check: &GitHubPullRequestCheck| check.id,
                move |check: GitHubPullRequestCheck| {
                    let (label, tone, icon) =
                        conclusion(&check.status, check.conclusion.as_deref());
                    let url = check.html_url.clone().or(check.details_url.clone());
                    kit::record(&Record {
                        key: check.id.to_string(),
                        title: check.name.clone(),
                        detail: label.to_owned(),
                        trailing: check
                            .completed_at
                            .as_deref()
                            .map(relative_github_time)
                            .unwrap_or_default(),
                        icon,
                        tone,
                    })
                    .read_only(url.is_none())
                    .on_activate({
                        let full_name = full_name.clone();
                        move || {
                            let Some(url) = &url else { return };
                            match run_id(url) {
                                Some(run_id) => app.open_run(&full_name, run_id),
                                None => app.open_url(url.clone()),
                            }
                        }
                    })
                },
            )
            .gap(2),
        )
        .into_any()
    })
}

/// 检查属于 GitHub Actions 时,从链接里取出运行编号。
fn run_id(url: &str) -> Option<u64> {
    let (_, rest) = url
        .strip_prefix("https://github.com/")?
        .split_once("/actions/runs/")?;
    rest.split('/').next()?.parse().ok()
}

fn files(app: App, full_name: String, number: u64) -> impl IntoView {
    let data = {
        let full_name = full_name.clone();
        resource(
            move || app.refresh_tick.get(),
            move |_| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    code_review::github_get_pull_request_code_review(context, full_name, number)
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    loaded(data, move |review: &GitHubPullRequestCodeReviewDetail| {
        let changes = review
            .files
            .iter()
            .map(|file| FileChange {
                path: file.filename.clone(),
                additions: file.additions,
                deletions: file.deletions,
                hunks: DiffHunk::parse_unified(file.patch.as_deref().unwrap_or_default()),
            })
            .collect();
        let threads: Vec<_> = review
            .threads
            .iter()
            .filter(|thread| !thread.is_resolved)
            .map(|thread| review_thread(app, full_name.clone(), thread))
            .collect();
        let on_line: LineAction = {
            let (full_name, head) = (full_name.clone(), review.head_sha.clone());
            Arc::new(move |path, line| {
                app.comment_line(full_name.clone(), number, head.clone(), path, line);
            })
        };
        let has_threads = !threads.is_empty();
        kit::scroll((
            submit_review(app, full_name.clone(), number),
            has_threads.then(|| {
                column()
                    .gap(12)
                    .children((kit::heading("未解决的讨论"), threads))
            }),
            super::file_changes(changes, Some(on_line)),
        ))
    })
}

fn review_thread(app: App, full_name: String, thread: &GitHubPullRequestReviewThread) -> AnyView {
    let place = thread.line.or(thread.original_line).map_or_else(
        || thread.path.clone(),
        |line| format!("{}:{line}", thread.path),
    );
    let comments: Vec<_> = thread
        .comments
        .iter()
        .map(|comment| {
            conversation::comment(
                app,
                [
                    comment.author.clone(),
                    relative_github_time(&comment.created_at),
                ],
                &comment.body,
                (),
            )
        })
        .collect();
    let thread_id = thread.id.clone();
    column()
        .gap(6)
        .children((
            kit::line().children((
                kit::facts([place]),
                kit::spacer(),
                kit::action("回复", icons::CORNER_DOWN_RIGHT).on_activate(move || {
                    app.reply_thread(full_name.clone(), thread_id.clone());
                }),
            )),
            comments,
        ))
        .into_any()
}

impl App {
    fn reply_thread(self, full_name: String, thread_id: String) {
        self.present(move |app| {
            let (full_name, thread_id) = (full_name.clone(), thread_id.clone());
            dialogs::editor(app, "回复讨论", String::new(), "发送", move |body| {
                let full_name = full_name.clone();
                let request = GitHubReplyPullRequestReviewThreadRequest {
                    thread_id: thread_id.clone(),
                    body,
                };
                app.operate_github(
                    "回复",
                    move |context| {
                        code_review::github_reply_pull_request_review_thread(
                            context, full_name, request,
                        )
                    },
                    move |_| app.overlay.set(None),
                );
            })
        });
    }

    fn comment_line(
        self,
        full_name: String,
        number: u64,
        commit_id: String,
        path: &str,
        line: &DiffLine,
    ) {
        // 删除的行只存在于旧版本,其余的按新版本定位。
        let (side, line) = if line.kind == DiffLineKind::Removed {
            (GitHubPullRequestDiffSide::Left, line.old_number)
        } else {
            (GitHubPullRequestDiffSide::Right, line.new_number)
        };
        let Some(line) = line.map(u64::from) else {
            return;
        };
        let path = path.to_owned();
        self.present(move |app| {
            let (full_name, commit_id, path) = (full_name.clone(), commit_id.clone(), path.clone());
            let body = signal(String::new());
            dialogs::form(
                app,
                "评论这一行",
                (
                    kit::facts([format!("{path}:{line}")]),
                    dialogs::paragraphs("内容", body),
                ),
                "发送",
                move || dialogs::filled(body),
                move || {
                    let full_name = full_name.clone();
                    let request = GitHubCreatePullRequestLineCommentRequest {
                        body: dialogs::taken(body),
                        commit_id: commit_id.clone(),
                        path: path.clone(),
                        line,
                        side,
                        start_line: None,
                        start_side: None,
                    };
                    app.operate_github(
                        "评论",
                        move |context| {
                            code_review::github_create_pull_request_line_comment(
                                context, full_name, number, request,
                            )
                        },
                        move |_| app.overlay.set(None),
                    );
                },
            )
        });
    }
}

fn submit_review(app: App, full_name: String, number: u64) -> impl IntoView {
    let body = signal(String::new());
    let submit = move |name: &'static str, event: GitHubPullRequestCodeReviewEvent| {
        let full_name = full_name.clone();
        move || {
            let full_name = full_name.clone();
            let request = GitHubSubmitPullRequestCodeReviewRequest {
                event,
                body: Some(body.get_untracked().trim().to_owned()).filter(|body| !body.is_empty()),
            };
            app.operate_github(
                name,
                move |context| {
                    code_review::github_submit_pull_request_code_review(
                        context, full_name, number, request,
                    )
                },
                move |_| body.set(String::new()),
            );
        }
    };
    let busy = move || app.busy.with(Option::is_some);
    let silent = move || busy() || body.with(|body| body.trim().is_empty());
    let open = signal(false);
    column().gap(8).children((
        kit::line().children((
            kit::spacer(),
            kit::action(
                move || {
                    if open.get() {
                        "收起审查"
                    } else {
                        "提交审查"
                    }
                    .to_owned()
                },
                icons::EYE_CHECK,
            )
            .on_activate(move || open.update(|open| *open = !*open)),
        )),
        when(
            move || open.get(),
            move || {
                column().gap(8).children((
                    text_area()
                        .label(Some(Arc::from("审查意见")))
                        .placeholder("审查意见")
                        .height(kit::px(88.0))
                        .model(body),
                    kit::line().children((
                        kit::spacer(),
                        kit::action("评论", icons::MESSAGE)
                            .disabled(silent)
                            .on_activate(submit("评论", GitHubPullRequestCodeReviewEvent::Comment)),
                        kit::action("要求修改", icons::X)
                            .disabled(silent)
                            .on_activate(submit(
                                "要求修改",
                                GitHubPullRequestCodeReviewEvent::RequestChanges,
                            )),
                        kit::primary("批准", icons::CHECK)
                            .disabled(busy)
                            .on_activate(submit("批准", GitHubPullRequestCodeReviewEvent::Approve)),
                    )),
                ))
            },
        ),
    ))
}
