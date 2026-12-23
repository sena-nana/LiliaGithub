//! 收件箱:今天先处理什么。

use nana_ui::core::ControlSize;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    IntoView, callout, column, computed, dynamic, each, icon_button, when,
};
use nana_ui::runtime::{Icon, StatusTone};

use super::kit::{self, Record};
use crate::attention::{Bucket, Item, Kind, Tone};
use crate::format::relative_time;
use crate::state::{App, Overlay, RepoKey, Route, Tab};
use crate::sync::marks;

const CONTINUE_LIMIT: usize = 6;

pub fn view(app: App) -> impl IntoView {
    let items = computed(move || app.inbox());
    let is_empty = computed(move || items.with(Vec::is_empty));
    kit::fill().children((
        kit::bar().children((
            kit::title("收件箱"),
            kit::spacer(),
            icon_button(icons::REFRESH, "刷新")
                .disabled(move || app.inbox_loading.get() || app.scanning.get())
                .on_activate(move || {
                    app.load_repos();
                    app.load_inbox(true);
                }),
        )),
        dynamic(is_empty, move |is_empty: &bool| {
            let notice = when(
                move || app.inbox_error.with(Option::is_some),
                move || {
                    callout(icons::ALERT_TRIANGLE, StatusTone::Warning, move || {
                        app.inbox_error.get().unwrap_or_default()
                    })
                },
            );
            let sign_in = when(
                move || app.ready.get() && !app.signed_in.get(),
                move || {
                    kit::line().children((
                        kit::paragraph(
                            "登录 GitHub 后,审查请求、Issue 和失败的运行也会出现在这里。",
                        ),
                        kit::spacer(),
                        kit::action("登录 GitHub", icons::BRAND_GITHUB)
                            .on_activate(move || app.overlay.set(Some(Overlay::SignIn))),
                    ))
                },
            );
            let content = if *is_empty {
                column()
                    .children(
                        nana_ui::runtime::view::empty_state("没有待处理的事项")
                            .icon(Some(icons::CIRCLE_CHECK)),
                    )
                    .into_any()
            } else {
                column()
                    .gap(20)
                    .children((
                        bucket(app, "需要处理", items, Bucket::Attention),
                        bucket(app, "今天可以推进", items, Bucket::Today),
                    ))
                    .into_any()
            };
            kit::scroll((notice, sign_in, content, recent(app)))
        })
        .grow(),
    ))
}

fn bucket(
    app: App,
    label: &'static str,
    items: nana_ui::runtime::view::Computed<Vec<Item>>,
    bucket: Bucket,
) -> impl IntoView {
    let items = computed(move || {
        items.with(|items| {
            items
                .iter()
                .filter(|item| item.bucket == bucket)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    when(
        move || items.with(|items| !items.is_empty()),
        move || {
            column().gap(4).children((
                kit::heading(move || format!("{label} · {}", items.with(Vec::len))),
                each(
                    items,
                    |item: &Item| (item.id.clone(), item.title.clone(), item.reason.clone()),
                    move |item: Item| {
                        kit::record(&record_of(&item)).on_activate(move || app.open_item(&item))
                    },
                )
                .gap(2),
            ))
        },
    )
}

fn record_of(item: &Item) -> Record {
    Record {
        key: item.id.clone(),
        title: item.title.clone(),
        detail: format!("{} · {}", item.repository, item.reason),
        trailing: if item.timestamp > 0 {
            relative_time(item.timestamp)
        } else {
            String::new()
        },
        icon: kind_icon(item.kind),
        tone: match item.tone {
            Tone::Danger => StatusTone::Danger,
            Tone::Warning => StatusTone::Warning,
            Tone::Neutral => StatusTone::Neutral,
        },
    }
}

fn kind_icon(kind: Kind) -> Icon {
    match kind {
        Kind::Conflict => icons::ALERT_TRIANGLE,
        Kind::Changes => icons::FILE_DIFF,
        Kind::Sync => icons::REFRESH,
        Kind::Review => icons::EYE_CHECK,
        Kind::PullRequest => icons::GIT_PULL_REQUEST,
        Kind::Issue => icons::CIRCLE_DOT,
        Kind::Workflow => icons::PLAYER_PLAY,
    }
}

/// 最近打开过的仓库,方便接着上次的工作。
fn recent(app: App) -> impl IntoView {
    let repos = computed(move || {
        app.settings.with(|settings| {
            app.repos.with(|repos| {
                let mut visits: Vec<_> = settings.recent_local_repos.iter().collect();
                visits.sort_by_key(|visit| std::cmp::Reverse(visit.opened_at));
                visits
                    .iter()
                    .filter_map(|visit| repos.iter().find(|repo| repo.id == visit.repo_id))
                    .take(CONTINUE_LIMIT)
                    .map(|repo| Record {
                        key: repo.id.clone(),
                        title: repo.name.clone(),
                        detail: format!(
                            "{} · {}",
                            repo.current_branch.as_deref().unwrap_or("游离 HEAD"),
                            repo.last_commit_message.as_deref().unwrap_or("还没有提交")
                        ),
                        trailing: marks(repo).0,
                        icon: icons::GIT_BRANCH,
                        tone: marks(repo).1,
                    })
                    .collect::<Vec<_>>()
            })
        })
    });
    when(
        move || repos.with(|repos| !repos.is_empty()),
        move || {
            column().gap(4).children((
                kit::line().children((
                    kit::heading("继续上次的工作"),
                    kit::spacer(),
                    nana_ui::runtime::view::widget(
                        nana_ui::runtime::Button::new("全部仓库")
                            .size(ControlSize::Small)
                            .kind(nana_ui::core::ButtonKind::Text),
                    )
                    .on_activate(move || app.route.set(Route::Repositories)),
                )),
                each(
                    repos,
                    |repo: &Record| (repo.key.clone(), repo.detail.clone(), repo.trailing.clone()),
                    move |repo: Record| {
                        let key = RepoKey::Local(repo.key.clone());
                        kit::record(&repo)
                            .on_activate(move || app.open_repo(key.clone(), Tab::Changes))
                    },
                )
                .gap(2),
            ))
        },
    )
}
