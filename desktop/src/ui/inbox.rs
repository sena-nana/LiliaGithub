//! 收件箱:左边是清单,右边直接处理选中的事项。

use lilia_github_contracts::inbox::{
    InboxAction, InboxGroup, InboxItem, InboxMergeability, InboxPullRequest, InboxTarget,
};
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    AnyView, Computed, IntoView, Resource, callout, column, computed, dynamic, each, icon, row,
    signal, untrack, watch_effect, when, widget,
};
use nana_ui::runtime::{ActionMenu, Icon, StatusTone};

use super::kit::{self, Loaded, Record};
use super::repo::{actions, issues, pulls};
use super::repositories::menu_item;
use crate::format::relative_time;
use crate::inbox::{Entry, entries, follow, locate};
use crate::state::{App, Overlay};

const HOUR: i64 = 3_600;
const LIST_WIDTH: f32 = 312.0;

/// 嵌在 PR、运行和 Issue 详情里的收件箱信息。
#[derive(Clone, Copy)]
pub struct Context {
    app: App,
}

impl Context {
    pub fn action(self) -> Option<InboxAction> {
        self.app
            .inbox_shown
            .with(|entry| entry.as_ref().map(|entry| entry.items()[0].action))
    }

    /// 清单所依据的最新提交。
    pub fn head_sha(self) -> Option<String> {
        self.app.inbox_shown.with(|entry| {
            let pull = entry.as_ref()?.items()[0].pull_request.as_ref()?;
            Some(pull.head_sha.clone())
        })
    }

    /// 放在详情标题旁边的「稍后」与「忽略」。
    pub fn controls(self) -> AnyView {
        let app = self.app;
        let shown = app.inbox_shown;
        let hidden =
            computed(move || shown.with(|entry| entry.as_ref().is_some_and(Entry::hidden)));
        let act = move |action: fn(App, &Entry)| {
            move || {
                if let Some(entry) = shown.get_untracked() {
                    action(app, &entry);
                }
            }
        };
        dynamic(hidden, move |hidden: &bool| {
            if *hidden {
                return kit::action("移回收件箱", icons::ARROW_BACK_UP)
                    .on_activate(act(|app, entry| app.restore_entry(entry)))
                    .into_any();
            }
            row()
                .gap(4)
                .children((
                    widget(ActionMenu::new()).label("稍后").children((
                        menu_item(
                            "一小时后",
                            false,
                            act(|app, entry| app.hide_entry(entry, Some(HOUR))),
                        ),
                        menu_item(
                            "一天后",
                            false,
                            act(|app, entry| app.hide_entry(entry, Some(24 * HOUR))),
                        ),
                        menu_item(
                            "一周后",
                            false,
                            act(|app, entry| app.hide_entry(entry, Some(7 * 24 * HOUR))),
                        ),
                    )),
                    kit::action("忽略", icons::X)
                        .on_activate(act(|app, entry| app.hide_entry(entry, None))),
                ))
                .into_any()
        })
        .into_any()
    }

    /// PR 的检查、讨论与冲突。
    pub fn facts(self) -> AnyView {
        let shown = self.app.inbox_shown;
        let pull = computed(move || {
            shown.with(|entry| {
                entry
                    .as_ref()
                    .and_then(|entry| entry.items()[0].pull_request.clone())
            })
        });
        dynamic(pull, |pull: &Option<InboxPullRequest>| {
            pull.as_ref().map_or_else(
                || ().into_any(),
                |pull| {
                    kit::bar()
                        .gap(16)
                        .children(
                            facts(pull)
                                .into_iter()
                                .map(|(glyph, tone, text)| {
                                    row()
                                        .gap(6)
                                        .children((
                                            icon(glyph).foreground(Some(kit::tone_color(tone))),
                                            kit::meta(text),
                                        ))
                                        .into_any()
                                })
                                .collect::<Vec<_>>(),
                        )
                        .into_any()
                },
            )
        })
        .into_any()
    }
}

/// 同 [`kit::loaded`];读取失败时仍然可以忽略或稍后处理。
pub fn loaded<T, V>(
    inbox: Option<Context>,
    data: Resource<Loaded<T>>,
    view: impl Fn(&T) -> V + Send + 'static,
) -> impl IntoView
where
    T: Send + Sync + 'static,
    V: IntoView,
{
    kit::loaded_or(
        data,
        move || inbox.map(|inbox| kit::bar().children((kit::spacer(), inbox.controls()))),
        view,
    )
}

fn facts(pull: &InboxPullRequest) -> [(Icon, StatusTone, String); 3] {
    let checks = pull.checks;
    let total = checks.total();
    [
        if total == 0 {
            (
                icons::CIRCLE_MINUS,
                StatusTone::Neutral,
                "没有检查".to_owned(),
            )
        } else if checks.failed > 0 {
            (
                icons::CIRCLE_X,
                StatusTone::Danger,
                format!("检查失败 {} / {total}", checks.failed),
            )
        } else if checks.running > 0 {
            (
                icons::CLOCK,
                StatusTone::Info,
                format!("检查运行中 {} / {total}", checks.running),
            )
        } else {
            (
                icons::CIRCLE_CHECK,
                StatusTone::Success,
                format!("检查通过 {total} / {total}"),
            )
        },
        if pull.unresolved_threads == 0 {
            (
                icons::MESSAGE,
                StatusTone::Neutral,
                "没有未解决的讨论".to_owned(),
            )
        } else {
            (
                icons::MESSAGE,
                StatusTone::Warning,
                format!("{} 条讨论未解决", pull.unresolved_threads),
            )
        },
        match pull.mergeability {
            InboxMergeability::Mergeable => (
                icons::GIT_MERGE,
                StatusTone::Neutral,
                format!("与 {} 没有冲突", pull.base_branch),
            ),
            InboxMergeability::Conflicting => (
                icons::GIT_MERGE,
                StatusTone::Danger,
                format!("与 {} 有冲突", pull.base_branch),
            ),
            InboxMergeability::Unknown => (
                icons::GIT_MERGE,
                StatusTone::Neutral,
                "正在确认是否有冲突".to_owned(),
            ),
        },
    ]
}

pub fn view(app: App) -> impl IntoView {
    let show_hidden = signal(false);
    let all = computed(move || {
        let items = app.inbox();
        (entries(items.clone(), false), entries(items, true))
    });
    let visible = computed(move || all.with(|(visible, _)| visible.clone()));
    let hidden = computed(move || all.with(|(_, hidden)| hidden.clone()));
    let hidden_count = computed::<usize>(move || {
        hidden.with(|all| all.iter().map(|entry| entry.items().len()).sum())
    });
    let shown = app.inbox_shown;
    // 离开期间已经处理掉的事项,回来时不再停留。
    if shown.with_untracked(|entry| {
        entry.as_ref().is_some_and(|entry| {
            untrack(|| {
                all.with(|(visible, hidden)| {
                    locate(visible, &entry.key())
                        .or_else(|| locate(hidden, &entry.key()))
                        .is_none()
                })
            })
        })
    }) {
        shown.set(None);
    }
    let before = signal(Vec::<Entry>::new());
    watch_effect(move || {
        let (visible, hidden) = all.get();
        let current = shown.get();
        let next =
            before.with_untracked(|before| follow(current.as_ref(), before, &visible, &hidden));
        before.set(visible);
        if next != current {
            shown.set(next);
        }
    });

    let list = kit::fill().children((
        kit::bar().children((
            kit::title("收件箱"),
            kit::spacer(),
            kit::meta(move || {
                app.inbox_clock.get();
                app.inbox_remote.with(|remote| {
                    remote.as_ref().map_or_else(String::new, |remote| {
                        format!("{}更新", relative_time(remote.checked_at))
                    })
                })
            }),
            nana_ui::runtime::view::icon_button(icons::REFRESH, "刷新")
                .disabled(move || app.inbox_loading.get() || app.scanning.get())
                .on_activate(move || app.refresh()),
        )),
        notices(app),
        dynamic(
            move || visible.with(Vec::is_empty) && !(show_hidden.get() && hidden_count.get() > 0),
            move |empty: &bool| {
                if *empty {
                    return kit::empty(icons::CIRCLE_CHECK, "没有待处理的事项", "");
                }
                kit::scroll_list(
                    [
                        ("需要处理", InboxGroup::Action),
                        ("进行中", InboxGroup::Active),
                        ("本地", InboxGroup::Local),
                        ("今天可以推进", InboxGroup::Today),
                    ]
                    .into_iter()
                    .map(|(label, group)| {
                        let own = computed(move || {
                            visible.with(|all| {
                                all.iter()
                                    .filter(|entry| entry.group() == group)
                                    .cloned()
                                    .collect::<Vec<_>>()
                            })
                        });
                        section(app, label, own).into_any()
                    })
                    .chain([when(
                        move || show_hidden.get(),
                        move || section(app, "已忽略与稍后", hidden),
                    )
                    .into_any()])
                    .collect::<Vec<_>>(),
                )
                .into_any()
            },
        )
        .grow(),
        when(
            move || hidden_count.get() > 0,
            move || {
                kit::bar().children(
                    kit::action(
                        move || {
                            if show_hidden.get() {
                                "收起已忽略与稍后".to_owned()
                            } else {
                                format!("已忽略与稍后 {}", hidden_count.get())
                            }
                        },
                        icons::EYE_OFF,
                    )
                    .on_activate(move || show_hidden.update(|show| *show = !*show)),
                )
            },
        ),
    ));

    // 只在换了事项时重建详情,后台刷新不会清掉写了一半的回复。
    let target = computed(move || {
        shown.with(|entry| {
            entry.as_ref().map(|entry| match entry {
                Entry::Single(item) => Shown::Target(item.target.clone()),
                Entry::Dependencies(_) => Shown::Dependencies,
            })
        })
    });
    let context = Context { app };
    kit::split(
        LIST_WIDTH,
        list,
        dynamic(target, move |target: &Option<Shown>| match target {
            None => ().into_any(),
            Some(Shown::Dependencies) => dependencies(app, context).into_any(),
            Some(Shown::Target(target)) => match target.clone() {
                InboxTarget::Changes { repo_id } => local(app, context, repo_id).into_any(),
                InboxTarget::PullRequest { full_name, number } => {
                    pulls::detail(app, full_name, number, Some(context)).into_any()
                }
                InboxTarget::Issue { full_name, number } => {
                    issues::detail(app, full_name, number, Some(context)).into_any()
                }
                InboxTarget::Run { full_name, run_id } => {
                    actions::detail(app, full_name, run_id, Some(context)).into_any()
                }
            },
        })
        .grow(),
    )
}

#[derive(Clone, PartialEq)]
enum Shown {
    Target(InboxTarget),
    Dependencies,
}

fn notices(app: App) -> impl IntoView {
    let problem = computed(move || {
        app.inbox_error.get().or_else(|| {
            app.inbox_remote.with(|remote| {
                let failures = &remote.as_ref()?.failures;
                let first = failures.first()?;
                Some(match failures.len() {
                    1 => format!("{}:{}", first.repo_full_name, first.message),
                    count => format!(
                        "{} 等 {count} 个仓库没有读取完整:{}",
                        first.repo_full_name, first.message
                    ),
                })
            })
        })
    });
    column().children((
        when(
            move || problem.with(Option::is_some),
            move || {
                kit::bar().children(callout(
                    icons::ALERT_TRIANGLE,
                    StatusTone::Warning,
                    move || problem.get().unwrap_or_default(),
                ))
            },
        ),
        when(
            move || app.ready.get() && !app.signed_in.get(),
            move || {
                kit::bar().children(
                    column().gap(8).children((
                        kit::paragraph(
                            "登录 GitHub 后,审查请求、Issue 和失败的运行也会出现在这里。",
                        ),
                        kit::action("登录 GitHub", icons::BRAND_GITHUB)
                            .on_activate(move || app.overlay.set(Some(Overlay::SignIn))),
                    )),
                )
            },
        ),
    ))
}

fn section(app: App, label: &'static str, own: Computed<Vec<Entry>>) -> impl IntoView {
    let shown = app.inbox_shown;
    when(
        move || own.with(|own| !own.is_empty()),
        move || {
            column().gap(2).children((
                kit::meta(move || format!("{label} · {}", own.with(Vec::len))),
                each(
                    own,
                    |entry: &Entry| {
                        let record = record_of(entry);
                        (record.key, record.title, record.detail, record.trailing)
                    },
                    move |entry: Entry| {
                        let (key, target) = (entry.key(), entry.key());
                        // 从依赖更新里打开的单个 PR 仍然属于这一行。
                        kit::record(&record_of(&entry))
                            .selected(move || {
                                own.with(|own| {
                                    shown.with(|shown| {
                                        shown.as_ref().is_some_and(|shown| {
                                            shown.key() == key
                                                || own
                                                    .iter()
                                                    .find(|entry| entry.key() == key)
                                                    .is_some_and(|entry| {
                                                        entry
                                                            .items()
                                                            .iter()
                                                            .any(|item| item.id == shown.key())
                                                    })
                                        })
                                    })
                                })
                            })
                            .on_activate(move || {
                                if let Some(entry) = own.with(|own| locate(own, &target)) {
                                    shown.set(Some(entry));
                                }
                            })
                    },
                )
                .gap(2),
            ))
        },
    )
}

fn record_of(entry: &Entry) -> Record {
    let item = &entry.items()[0];
    match entry {
        Entry::Single(item) => {
            let number = match &item.target {
                InboxTarget::PullRequest { number, .. } | InboxTarget::Issue { number, .. } => {
                    format!(" #{number}")
                }
                _ => String::new(),
            };
            Record {
                key: entry.key(),
                title: item.title.clone(),
                detail: format!("{}{number} · {}", short_name(&item.repository), item.reason),
                trailing: time(item.timestamp),
                icon: action_icon(item.action),
                tone: action_tone(item.action),
            }
        }
        Entry::Dependencies(items) => {
            let ready = items
                .iter()
                .filter(|item| item.action == InboxAction::Merge)
                .count();
            Record {
                key: entry.key(),
                title: format!("依赖更新 {} 个", items.len()),
                detail: match (item.group, ready) {
                    (InboxGroup::Active, _) => "等待检查".to_owned(),
                    (_, 0) => "需要看".to_owned(),
                    (_, ready) => format!("{ready} 个可以合并"),
                },
                trailing: time(items.iter().map(|item| item.timestamp).max().unwrap_or(0)),
                icon: icons::PACKAGE,
                tone: if ready > 0 {
                    StatusTone::Success
                } else {
                    StatusTone::Neutral
                },
            }
        }
    }
}

fn short_name(repository: &str) -> &str {
    repository.rsplit('/').next().unwrap_or(repository)
}

fn time(timestamp: i64) -> String {
    if timestamp > 0 {
        relative_time(timestamp)
    } else {
        String::new()
    }
}

fn action_icon(action: InboxAction) -> Icon {
    match action {
        InboxAction::ResolveLocalConflict | InboxAction::ResolvePullConflict => {
            icons::ALERT_TRIANGLE
        }
        InboxAction::ViewFailure => icons::CIRCLE_X,
        InboxAction::ViewThreads | InboxAction::Reply => icons::MESSAGE,
        InboxAction::Merge => icons::GIT_MERGE,
        InboxAction::UpdateBranch => icons::REFRESH,
        InboxAction::Review => icons::EYE_CHECK,
        InboxAction::ViewProgress => icons::CLOCK,
        InboxAction::Commit => icons::FILE_DIFF,
        InboxAction::Sync => icons::REFRESH,
        InboxAction::Open => icons::CIRCLE_DOT,
    }
}

fn action_tone(action: InboxAction) -> StatusTone {
    match action {
        InboxAction::ResolveLocalConflict
        | InboxAction::ResolvePullConflict
        | InboxAction::ViewFailure => StatusTone::Danger,
        InboxAction::ViewThreads
        | InboxAction::UpdateBranch
        | InboxAction::Review
        | InboxAction::Reply => StatusTone::Warning,
        InboxAction::Merge => StatusTone::Success,
        InboxAction::ViewProgress => StatusTone::Info,
        InboxAction::Commit | InboxAction::Sync | InboxAction::Open => StatusTone::Neutral,
    }
}

// ---- 详情 ----

/// 落后、领先的提交数,以及最近一次提交的说明。
type SyncState = (i32, i32, Option<String>);

fn local(app: App, context: Context, repo_id: String) -> impl IntoView {
    let shown = app.inbox_shown;
    let item =
        computed(move || shown.with(|entry| entry.as_ref().map(|entry| entry.items()[0].clone())));
    let find = move |app: App| {
        app.repos
            .with(|repos| repos.iter().find(|repo| repo.id == repo_id).cloned())
    };
    let sync = {
        let find = find.clone();
        computed(move || find(app).map(|repo| (repo.behind, repo.ahead, repo.last_commit_message)))
    };
    dynamic(
        move || (item.get(), sync.get()),
        move |(item, state): &(Option<InboxItem>, Option<SyncState>)| {
            let (Some(item), Some((behind, ahead, message))) = (item, state) else {
                return ().into_any();
            };
            let sync = (item.action == InboxAction::Sync)
                .then(|| match (*behind, *ahead) {
                    (0, ahead) if ahead > 0 => Some((format!("推送 {ahead}"), icons::ARROW_UP)),
                    (behind, 0) if behind > 0 => {
                        Some((format!("拉取 {behind}"), icons::ARROW_DOWN))
                    }
                    _ => None,
                })
                .flatten();
            let direct = sync.is_some();
            let open = {
                let item = item.clone();
                let button = if direct {
                    kit::action("打开仓库", icons::FOLDER_OPEN)
                } else {
                    kit::primary(
                        match item.action {
                            InboxAction::ResolveLocalConflict => "处理冲突",
                            InboxAction::Commit => "查看改动",
                            _ => "打开仓库",
                        },
                        icons::FOLDER_OPEN,
                    )
                };
                button.on_activate(move || app.open_item(&item))
            };
            let find = find.clone();
            kit::fill()
                .children((
                    kit::bar().children((
                        kit::heading(item.title.clone()),
                        kit::spacer(),
                        context.controls(),
                        open,
                        sync.map(|(label, glyph)| {
                            kit::primary(label, glyph)
                                .disabled(move || app.busy.with(Option::is_some))
                                .on_activate(move || {
                                    if let Some(repo) = find(app) {
                                        app.sync_from_inbox(&repo);
                                    }
                                })
                        }),
                    )),
                    kit::bar().children(kit::facts([
                        item.repository.clone(),
                        item.reason.clone(),
                        message.clone().unwrap_or_default(),
                    ])),
                ))
                .into_any()
        },
    )
    .grow()
}

fn dependencies(app: App, context: Context) -> impl IntoView {
    let items = computed(move || {
        app.inbox_shown
            .with(|entry| entry.as_ref().map(|entry| entry.items().to_vec()))
            .unwrap_or_default()
    });
    let part = move |label: &'static str, ready: bool| {
        let own = computed(move || {
            items.with(|items| {
                items
                    .iter()
                    .filter(|item| (item.action == InboxAction::Merge) == ready)
                    .cloned()
                    .collect::<Vec<_>>()
            })
        });
        when(
            move || own.with(|own| !own.is_empty()),
            move || {
                column().gap(4).children((
                    kit::heading(move || format!("{label} · {}", own.with(Vec::len))),
                    each(
                        own,
                        |item: &InboxItem| {
                            (item.id.clone(), item.title.clone(), item.reason.clone())
                        },
                        move |item: InboxItem| {
                            let entry = Entry::Single(Box::new(item));
                            kit::record(&record_of(&entry))
                                .on_activate(move || app.inbox_shown.set(Some(entry.clone())))
                        },
                    )
                    .gap(2),
                ))
            },
        )
    };
    kit::fill().children((
        kit::bar().children((
            kit::heading(move || format!("依赖更新 {} 个", items.with(Vec::len))),
            kit::spacer(),
            context.controls(),
        )),
        kit::scroll((part("可以合并", true), part("需要看", false))),
    ))
}
