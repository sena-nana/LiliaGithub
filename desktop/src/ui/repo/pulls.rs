//! Pull Requests:讨论、检查、文件差异、审查与合并。

use std::sync::Arc;

use lilia_github_contracts::checkouts::{PullCheckoutMode, PullCheckoutState};
use lilia_github_contracts::code_review::GitHubCommitComparison;
use lilia_github_contracts::inbox::{InboxAction, InboxHandoff, InboxPullRequest};
use lilia_github_contracts::workspace::{
    GitHubPullRequest, GitHubPullRequestCheck, GitHubPullRequestDiscussion,
    GitHubUpdatePullRequestRequest,
};
use lilia_github_workspace::workspace::{checkouts, code_review, github};
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    AnyView, Computed, IntoView, Signal, column, computed, dynamic, each, resource, row, segmented,
    segmented_option, signal, untrack, watch_effect, when, widget,
};
use nana_ui::runtime::{Icon, SemanticColorRole, StatusTone, Text};

use super::super::kit::{self, Latest, Loaded, Record, loaded};
use super::super::repositories::{menu_item, more_menu};
use super::conversation::{self, Editable};
use super::pull_dialogs;
use super::review::Review;
use crate::format::{relative_github_time, relative_time};
use crate::state::{App, Overlay, RepoKey, Tab};
use crate::ui::inbox::{Context, Fact, pull_facts};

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
    let review = Review::default();
    kit::master_detail(kit::MasterDetail {
        app,
        review: Some((review, "返回列表")),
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
                |number| detail(app, full_name.clone(), number, review, None).into_any(),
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
    Files,
    Discussion,
    Checks,
}

pub fn detail(
    app: App,
    full_name: String,
    number: u64,
    review: Review,
    context: Option<Context>,
) -> impl IntoView {
    review.reset();
    // 从收件箱打开时先看与待办有关的那一页。
    let action = untrack(|| context.and_then(Context::action));
    let page = signal(match action {
        None | Some(InboxAction::Reply) => Page::Discussion,
        Some(InboxAction::ViewFailure | InboxAction::ViewProgress) => Page::Checks,
        Some(_) => Page::Files,
    });
    // 切换分页和重新读取都不清掉写了一半的内容。
    let (reply_draft, review_draft) = (signal(String::new()), signal(String::new()));
    let known = {
        let full_name = full_name.clone();
        computed(move || app.known_pull(&full_name, number))
    };
    let known_at_first = untrack(|| known.get()).map(|pull| pull.head_sha);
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
    kit::live(
        data,
        move || context.map(Context::fallback),
        move |discussion: Latest<GitHubPullRequestDiscussion>| {
            let pull = computed(move || discussion.with(|it| it.pull_request.clone()));
            // 用户看过的提交。后来的提交要用户确认重新载入后才算看过。
            let reviewed = signal(None::<String>);
            watch_effect(move || {
                let head = discussion.with(|it| it.pull_request.head_sha.clone());
                if reviewed.with_untracked(Option::is_none) {
                    reviewed.set(head);
                }
            });
            let outdated = {
                let known_at_first = known_at_first.clone();
                computed(move || {
                    let reviewed = reviewed.get();
                    let known = known
                        .with(|known| known.as_ref().map(|known| known.head_sha.clone()))
                        .filter(|head| Some(head) != known_at_first.as_ref());
                    pull.with(|pull| pull.head_sha != reviewed)
                        || known.is_some_and(|head| Some(head) != reviewed)
                })
            };
            let head = Head { reviewed, outdated };
            let local = {
                let full_name = full_name.clone();
                resource(
                    move || (app.refresh_tick.get(), pull.get()),
                    move |(_, pull)| {
                        let full_name = full_name.clone();
                        let request = app.call(move |context| {
                            checkouts::pull_checkout_state(context, full_name, pull)
                        });
                        // 读不到时不显示检出位置,检出时会给出原因。
                        async move { request.await.unwrap_or_default() }
                    },
                )
            };
            let local = computed(move || local.get());
            let choice = move |value: Page, label: AnyLabel| {
                segmented_option(move || Arc::from(label()))
                    .selected(move || page.get() == value)
                    .on_select(move || {
                        page.set(value);
                        review.open.set_if_changed(value == Page::Files);
                    })
            };
            let (header_name, result_name, body_name) =
                (full_name.clone(), full_name.clone(), full_name.clone());
            kit::fill().children((
                dynamic(pull, move |pull: &GitHubPullRequest| {
                    let state = state_label(pull);
                    let repository = header_name.rsplit('/').next().unwrap_or(&header_name);
                    kit::bar().children((
                        column()
                            .gap(2)
                            .min_width(kit::px(0.0))
                            .flex_grow(Some(1.0))
                            .flex_shrink(Some(1.0))
                            .children((
                                kit::heading(pull.title.clone()),
                                kit::facts([
                                    format!("{repository} #{number}"),
                                    pull.author.clone(),
                                    format!("{} → {}", pull.head_branch, pull.base_branch),
                                ]),
                            )),
                        (state.0 != "开放").then(|| kit::badge(state.0, state.1)),
                        context.map(Context::controls),
                        actions(
                            app,
                            header_name.clone(),
                            pull,
                            local,
                            review,
                            context,
                            known,
                            head,
                        ),
                    ))
                }),
                facts(known, local),
                context.map(|context| {
                    handoff_result(app, context, result_name, review, move || {
                        page.set(Page::Files)
                    })
                }),
                kit::bar().children(segmented().children((
                    choice(
                        Page::Files,
                        Box::new(move || {
                            pull.with(|pull| match pull.changed_files {
                                Some(count) => format!("改动 {count}"),
                                None => "改动".to_owned(),
                            })
                        }),
                    ),
                    choice(Page::Discussion, Box::new(|| "说明与讨论".to_owned())),
                    choice(Page::Checks, Box::new(|| "检查".to_owned())),
                ))),
                dynamic(page, move |page: &Page| -> AnyView {
                    let full_name = body_name.clone();
                    match page {
                        Page::Discussion => {
                            conversation_page(app, full_name, number, discussion, reply_draft)
                        }
                        Page::Checks => checks(app, full_name, number).into_any(),
                        Page::Files => {
                            let own = pull.with(|pull| app.login().as_ref() == Some(&pull.author));
                            review
                                .page(app, full_name, number, own, review_draft)
                                .into_any()
                        }
                    }
                })
                .grow(),
            ))
        },
    )
}

type AnyLabel = Box<dyn Fn() -> String + Send>;

fn conversation_page(
    app: App,
    full_name: String,
    number: u64,
    discussion: Latest<GitHubPullRequestDiscussion>,
    draft: Signal<String>,
) -> AnyView {
    let name = full_name.clone();
    kit::scroll((
        dynamic(
            discussion.changes(),
            move |loaded: &Loaded<GitHubPullRequestDiscussion>| {
                loaded.ok().map(|discussion| {
                    column().gap(16).children((
                        conversation::markdown(
                            app,
                            discussion.pull_request.body.as_deref().unwrap_or_default(),
                        ),
                        conversation::timeline(app, &name, &discussion.timeline),
                    ))
                })
            },
        ),
        conversation::reply(app, full_name, number, draft),
    ))
    .into_any()
}

/// 检查、讨论、冲突,以及检出在哪里。
fn facts(
    known: Computed<Option<InboxPullRequest>>,
    local: Computed<Option<PullCheckoutState>>,
) -> impl IntoView {
    let checkout =
        computed(move || local.with(|local| Some(local.as_ref()?.checkout.as_ref()?.separate)));
    dynamic(
        move || {
            (
                checkout.get(),
                known.with(|pull| pull.as_ref().map(pull_facts)),
            )
        },
        move |(checkout, facts): &(Option<bool>, Option<[Fact; 3]>)| {
            let place = checkout.map(|separate| {
                kit::fact(
                    icons::FOLDER_OPEN,
                    StatusTone::Neutral,
                    if separate {
                        "已检出到单独的目录"
                    } else {
                        "已检出到本地仓库"
                    },
                )
            });
            if place.is_none() && facts.is_none() {
                return ().into_any();
            }
            let facts: Vec<_> = facts
                .iter()
                .flatten()
                .map(|(icon, tone, text)| kit::fact(*icon, *tone, text.clone()))
                .collect();
            kit::bar()
                .children(row().gap(16).children((facts, place)))
                .into_any()
        },
    )
}

const COMMITS_SHOWN: usize = 5;

/// LiliaCode 交回来的提交。
fn handoff_result(
    app: App,
    context: Context,
    full_name: String,
    review: Review,
    show_files: impl Fn() + Clone + Send + 'static,
) -> impl IntoView {
    let result = computed(move || context.handoff());
    let compared = resource(
        move || result.get(),
        move |result| {
            let request = result.and_then(|(handoff, pull)| {
                let (full_name, base) = (full_name.clone(), handoff.head_sha?);
                Some(app.call(move |context| {
                    code_review::github_compare_commits(context, full_name, base, pull.head_sha)
                }))
            });
            async move {
                match request {
                    Some(request) => Some(Loaded::new(request.await)),
                    None => None,
                }
            }
        },
    );
    dynamic(
        move || (result.get(), compared.get().flatten()),
        move |(result, compared): &(
            Option<(InboxHandoff, InboxPullRequest)>,
            Option<Loaded<GitHubCommitComparison>>,
        )| {
            let Some((handoff, pull)) = result else {
                return ().into_any();
            };
            let comparison = compared.as_ref().and_then(Loaded::ok);
            let commits = comparison.map_or(&[][..], |comparison| &comparison.commits);
            let title = if commits.is_empty() {
                "LiliaCode 推送了新提交".to_owned()
            } else {
                format!("LiliaCode 推送了 {} 个提交", commits.len())
            };
            let shown: Vec<_> = commits
                .iter()
                .rev()
                .take(COMMITS_SHOWN)
                .rev()
                .map(|commit| {
                    kit::line().children((
                        kit::code_line(commit.sha.chars().take(7).collect(), false)
                            .foreground(Some(SemanticColorRole::Muted)),
                        widget(Text::new(commit.subject.clone()).truncating()),
                    ))
                })
                .collect();
            let more = commits.len().saturating_sub(COMMITS_SHOWN);
            let since = handoff.head_sha.clone().filter(|_| {
                comparison
                    .is_some_and(|comparison| comparison.continuous && !comparison.files.is_empty())
            });
            let (id, show_files) = (handoff.id.clone(), show_files.clone());
            kit::bar()
                .children(
                    kit::card().children(
                        column().gap(8).children((
                            kit::line().children((
                                column()
                                    .gap(2)
                                    .min_width(kit::px(0.0))
                                    .flex_shrink(Some(1.0))
                                    .children((
                                        widget(Text::new(title).truncating()),
                                        kit::meta(format!(
                                            "{}交出,{}推送",
                                            relative_time(handoff.created_at),
                                            relative_time(pull.head_committed_at)
                                        )),
                                    )),
                                kit::spacer(),
                                kit::action("在 LiliaCode 中查看", icons::EXTERNAL_LINK)
                                    .on_activate(move || app.open_task(id.clone())),
                                since.map(|since| {
                                    kit::action("只看新改动", icons::FILE_DIFF)
                                        .disabled(move || review.since.with(Option::is_some))
                                        .on_activate(move || {
                                            review.since.set(Some(since.clone()));
                                            review.open.set(true);
                                            show_files();
                                        })
                                }),
                            )),
                            (more > 0).then(|| kit::meta(format!("更早的 {more} 个提交"))),
                            shown,
                        )),
                    ),
                )
                .into_any()
        },
    )
}

/// 看过的提交,以及之后是否又有新的。
#[derive(Clone, Copy)]
struct Head {
    reviewed: Signal<Option<String>>,
    outdated: Computed<bool>,
}

/// 不在收件箱里打开时,按检查和讨论判断还有没有别的事要先处理。
fn pending_action(pull: &InboxPullRequest) -> Option<InboxAction> {
    if pull.checks.failed > 0 {
        Some(InboxAction::ViewFailure)
    } else if pull.unresolved_threads > 0 {
        Some(InboxAction::ViewThreads)
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn actions(
    app: App,
    full_name: String,
    pull: &GitHubPullRequest,
    local: Computed<Option<PullCheckoutState>>,
    review: Review,
    context: Option<Context>,
    known: Computed<Option<InboxPullRequest>>,
    head: Head,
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
    let edit_name = full_name.clone();
    let (handoff_name, handoff_pull) = (full_name.clone(), pull.clone());
    // 只合并看过的提交;之后有新提交时 GitHub 会拒绝。
    let merge = {
        let (full_name, pull) = (full_name.clone(), pull.clone());
        move || {
            let sha = head.reviewed.get_untracked();
            pull_dialogs::start_merge(app, full_name.clone(), pull.clone(), sha);
        }
    };
    let close = close_pull(app, full_name.clone(), number);
    let checkout = open.then(|| checkout_button(app, full_name.clone(), pull.clone(), local));
    let refresh = {
        let (full_name, pull) = (full_name.clone(), pull.clone());
        move || {
            app.check_out(
                full_name.clone(),
                pull.clone(),
                PullCheckoutMode::Separate,
                None,
            );
        }
    };
    let menu_merge = merge.clone();
    let (main_name, main_pull) = (full_name, pull.clone());
    let main = dynamic(
        move || {
            let action = match context {
                Some(context) => context.action(),
                None => known.with(|pull| pull.as_ref().and_then(pending_action)),
            };
            (action, head.outdated.get())
        },
        move |(action, outdated): &(Option<InboxAction>, bool)| {
            if !open {
                return ().into_any();
            }
            let busy = move || app.busy.with(Option::is_some);
            if *outdated {
                return kit::primary("有新提交,重新载入", icons::REFRESH)
                    .on_activate(move || {
                        head.reviewed.set(None);
                        app.refresh();
                    })
                    .into_any();
            }
            let (full_name, pull) = (main_name.clone(), main_pull.clone());
            match (action, blocked) {
                // 还有别的事没处理完时,合并留在菜单里。
                (Some(InboxAction::ViewThreads), _) => kit::primary("交给 LiliaCode", icons::SEND)
                    .disabled(busy)
                    .on_activate(move || app.hand_off_review(full_name.clone(), pull.clone()))
                    .into_any(),
                (Some(InboxAction::UpdateBranch), _) => kit::primary("更新分支", icons::REFRESH)
                    .disabled(busy)
                    .on_activate(move || {
                        let (full_name, sha) = (full_name.clone(), pull.head_sha.clone());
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
                    .into_any(),
                (Some(InboxAction::ResolvePullConflict), _) => match app.key_for(&full_name) {
                    key @ RepoKey::Local(_) => kit::primary("打开本地仓库", icons::FOLDER_OPEN)
                        .on_activate(move || app.open_repo(key.clone(), Tab::Branches))
                        .into_any(),
                    RepoKey::Remote(_) => ().into_any(),
                },
                (Some(action), _) if *action != InboxAction::Merge => ().into_any(),
                (_, Some(reason)) => kit::badge(reason, StatusTone::Warning).into_any(),
                (_, None) => kit::primary("合并", icons::GIT_MERGE)
                    .disabled(busy)
                    .on_activate(merge.clone())
                    .into_any(),
            }
        },
    );
    row().gap(8).flex_shrink(Some(0.0)).children((
        checkout,
        main,
        more_menu().children((
            (open && blocked.is_none()).then(|| {
                when(
                    move || !head.outdated.get(),
                    move || menu_item("合并…", false, menu_merge.clone()),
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
            open.then(|| {
                when(
                    move || {
                        local.with(|local| {
                            local
                                .as_ref()
                                .and_then(|local| local.checkout.as_ref())
                                .is_some_and(|checkout| checkout.outdated)
                        })
                    },
                    move || menu_item("更新本地目录", false, refresh.clone()),
                )
            }),
            when(
                move || review.split.get(),
                move || menu_item("新旧合在一栏", false, move || review.split.set(false)),
            ),
            when(
                move || !review.split.get(),
                move || menu_item("新旧并排", false, move || review.split.set(true)),
            ),
            menu_item("在 GitHub 查看", false, move || {
                app.open_url(url.clone())
            }),
            open.then(|| menu_item("关闭", true, close)),
        )),
    ))
}

/// 还没检出时是「检出」,检出后是「打开目录」。
fn checkout_button(
    app: App,
    full_name: String,
    pull: GitHubPullRequest,
    local: Computed<Option<PullCheckoutState>>,
) -> impl IntoView {
    dynamic(local, move |state: &Option<PullCheckoutState>| {
        let Some(state) = state else {
            return ().into_any();
        };
        if let Some(checkout) = state.checkout.clone() {
            return kit::action("打开目录", icons::FOLDER_OPEN)
                .on_activate(move || app.open_path(checkout.path.clone(), "folder"))
                .into_any();
        }
        let (full_name, pull) = (full_name.clone(), pull.clone());
        kit::action("检出", icons::DOWNLOAD)
            .disabled(move || app.busy.with(Option::is_some))
            .on_activate(move || pull_dialogs::start_checkout(app, full_name.clone(), pull.clone()))
            .into_any()
    })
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
