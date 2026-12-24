//! 依赖更新:勾选后一次合并,过程和结果都在这一页。

use std::collections::HashSet;

use lilia_github_contracts::inbox::{InboxAction, InboxGroup, InboxItem};
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    AnyView, Computed, IntoView, checkbox, column, computed, dynamic, each, icon_button, row,
    signal, when, widget,
};
use nana_ui::runtime::{Icon, StatusTone, Text, ToggleChanged};

use super::dialogs;
use super::inbox::{Context, check_fact, repository_count, short_name};
use super::kit;
use crate::dependencies::{Batch, Progress, parse_title};
use crate::inbox::Entry;
use crate::state::App;

pub fn view(app: App, context: Context) -> impl IntoView {
    let items = computed(move || {
        app.inbox_shown
            .with(|entry| entry.as_ref().map(|entry| entry.items().to_vec()))
            .unwrap_or_default()
    });
    // 已经在这次合并里的不再重复列出。
    let part = move |ready: bool| {
        computed(move || {
            items.with(|items| {
                app.batch.with(|batch| {
                    items
                        .iter()
                        .filter(|item| (item.action == InboxAction::Merge) == ready)
                        .filter(|item| batch.as_ref().is_none_or(|batch| !batch.holds(&item.id)))
                        .cloned()
                        .collect::<Vec<_>>()
                })
            })
        })
    };
    let (ready, attention) = (part(true), part(false));
    let unchecked = signal(HashSet::<String>::new());
    let chosen = computed(move || {
        ready.with(|ready| {
            unchecked.with(|unchecked| {
                ready
                    .iter()
                    .filter(|item| !unchecked.contains(&item.id))
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    });
    let running = computed(move || {
        app.batch
            .with(|batch| batch.as_ref().is_some_and(|batch| batch.running))
    });
    let count = computed(move || chosen.with(Vec::len));
    kit::fill().children((
        kit::bar().children((
            column()
                .gap(2)
                .min_width(kit::px(0.0))
                .flex_grow(Some(1.0))
                .flex_shrink(Some(1.0))
                .children((
                    kit::heading("依赖更新"),
                    kit::meta(move || {
                        items.with(|items| {
                            format!(
                                "{} 个仓库 · {} 个 Pull Request",
                                repository_count(items),
                                items.len()
                            )
                        })
                    }),
                )),
            context.controls(),
            dynamic(
                move || (running.get(), count.get() > 0),
                move |(running, any): &(bool, bool)| match (running, any) {
                    (true, _) => kit::action("停止", icons::PLAYER_STOP)
                        .disabled(move || {
                            app.batch
                                .with(|batch| batch.as_ref().is_some_and(|batch| batch.stopping))
                        })
                        .on_activate(move || app.stop_dependencies())
                        .into_any(),
                    (false, true) => {
                        kit::primary(move || format!("合并 {} 个", count.get()), icons::GIT_MERGE)
                            .on_activate(move || {
                                let items = nana_ui::runtime::view::untrack(|| chosen.get());
                                app.present(move |app| confirm(app, items.clone()));
                            })
                            .into_any()
                    }
                    (false, false) => ().into_any(),
                },
            ),
        )),
        dynamic(
            move || app.batch.with(|batch| batch.as_ref().map(summary)),
            |facts: &Option<Vec<Fact>>| {
                facts.as_ref().map(|facts| {
                    kit::bar().children(
                        row().gap(16).children(
                            facts
                                .iter()
                                .map(|(glyph, tone, text)| kit::fact(*glyph, *tone, text.clone()))
                                .collect::<Vec<_>>(),
                        ),
                    )
                })
            },
        ),
        kit::scroll((
            batch_section(app),
            section("可以合并", ready, move |item: InboxItem| {
                let (id, own) = (item.id.clone(), item.id.clone());
                let choose = checkbox(parse_title(&item.title).0)
                    .checked(move || !unchecked.with(|unchecked| unchecked.contains(&own)))
                    .disabled(running)
                    .on_change(move |event: &ToggleChanged| {
                        unchecked.update(|unchecked| {
                            if event.checked {
                                unchecked.remove(&id);
                            } else {
                                unchecked.insert(id.clone());
                            }
                        });
                    });
                let state = ready_fact(&item);
                line(app, &item, choose, state, true)
            }),
            section("需要看", attention, move |item: InboxItem| {
                let name = checkbox(parse_title(&item.title).0).disabled(true);
                let (glyph, tone) = match (item.group, item.action) {
                    (InboxGroup::Active, _) => (icons::CLOCK, StatusTone::Info),
                    (_, InboxAction::ViewFailure) => (icons::CIRCLE_X, StatusTone::Danger),
                    _ => (icons::ALERT_TRIANGLE, StatusTone::Warning),
                };
                let state = kit::fact(glyph, tone, item.reason.clone());
                line(app, &item, name, state, true)
            }),
        )),
    ))
}

type Fact = (Icon, StatusTone, String);

fn ready_fact(item: &InboxItem) -> impl IntoView + use<> {
    let (glyph, tone, text) = check_fact(
        item.pull_request
            .as_ref()
            .map(|pull| pull.checks)
            .unwrap_or_default(),
    );
    kit::fact(glyph, tone, text)
}

fn summary(batch: &Batch) -> Vec<Fact> {
    let total = batch.rows.len();
    let mut facts = vec![if batch.running {
        (
            icons::REFRESH,
            StatusTone::Info,
            format!("正在合并 {} / {total}", batch.position()),
        )
    } else {
        (
            icons::CIRCLE_MINUS,
            StatusTone::Neutral,
            format!("处理了 {} / {total}", batch.merged() + batch.skipped()),
        )
    }];
    facts.push((
        icons::CIRCLE_CHECK,
        StatusTone::Success,
        format!("已合并 {}", batch.merged()),
    ));
    if batch.skipped() > 0 {
        facts.push((
            icons::GIT_MERGE,
            StatusTone::Warning,
            format!("跳过 {}", batch.skipped()),
        ));
    }
    facts
}

fn section<V: IntoView>(
    label: &'static str,
    items: Computed<Vec<InboxItem>>,
    view: impl Fn(InboxItem) -> V + Clone + Send + 'static,
) -> impl IntoView {
    when(
        move || items.with(|items| !items.is_empty()),
        move || {
            column().gap(6).children((
                kit::heading(move || format!("{label} · {}", items.with(Vec::len))),
                each(
                    items,
                    |item: &InboxItem| (item.id.clone(), item.title.clone(), item.reason.clone()),
                    view.clone(),
                )
                .gap(6),
            ))
        },
    )
}

fn batch_section(app: App) -> impl IntoView {
    let rows = computed(move || {
        app.batch
            .with(|batch| batch.as_ref().map(|batch| batch.rows.clone()))
            .unwrap_or_default()
    });
    when(
        move || rows.with(|rows| !rows.is_empty()),
        move || {
            column().gap(6).children((
                kit::heading(move || format!("这次合并 · {}", rows.with(Vec::len))),
                each(
                    rows,
                    |(item, progress): &(InboxItem, Progress)| {
                        (item.id.clone(), format!("{progress:?}"))
                    },
                    move |(item, progress): (InboxItem, Progress)| {
                        let name = widget(Text::new(parse_title(&item.title).0).truncating());
                        let (glyph, tone, text) = progress_fact(&progress);
                        let skipped = matches!(progress, Progress::Skipped { .. } | Progress::Left);
                        line(app, &item, name, kit::fact(glyph, tone, text), skipped)
                    },
                )
                .gap(6),
            ))
        },
    )
}

fn progress_fact(progress: &Progress) -> Fact {
    match progress {
        Progress::Waiting => (icons::CLOCK, StatusTone::Neutral, "等待".to_owned()),
        Progress::Merging => (icons::REFRESH, StatusTone::Info, "合并中".to_owned()),
        Progress::Merged => (
            icons::CIRCLE_CHECK,
            StatusTone::Success,
            "已合并".to_owned(),
        ),
        Progress::Skipped { conflict: true, .. } => (
            icons::GIT_MERGE,
            StatusTone::Warning,
            "有冲突,已跳过".to_owned(),
        ),
        Progress::Skipped { reason, .. } => (
            icons::ALERT_TRIANGLE,
            StatusTone::Warning,
            format!("{reason},已跳过"),
        ),
        Progress::Left => (
            icons::CIRCLE_MINUS,
            StatusTone::Neutral,
            "没有处理".to_owned(),
        ),
    }
}

/// 一行:名字、版本、仓库、状态。`open` 时可以打开那个 PR。
fn line(
    app: App,
    item: &InboxItem,
    name: impl IntoView,
    state: impl IntoView,
    open: bool,
) -> AnyView {
    let cell = |width: f32, content: AnyView| {
        row()
            .width(kit::px(width))
            .flex_shrink(Some(0.0))
            .children(content)
    };
    let entry = Entry::Single(Box::new(item.clone()));
    kit::line()
        .min_height(kit::px(32.0))
        .children((
            row()
                .min_width(kit::px(0.0))
                .flex_grow(Some(1.0))
                .flex_shrink(Some(1.0))
                .children(name),
            cell(150.0, kit::meta(parse_title(&item.title).1).into_any()),
            cell(
                100.0,
                kit::meta(short_name(&item.repository).to_owned()).into_any(),
            ),
            cell(170.0, state.into_any()),
            cell(
                32.0,
                open.then(|| {
                    icon_button(icons::CHEVRON_RIGHT, "查看")
                        .on_activate(move || app.inbox_shown.set(Some(entry.clone())))
                })
                .into_any(),
            ),
        ))
        .into_any()
}

fn confirm(app: App, items: Vec<InboxItem>) -> impl IntoView {
    let rows: Vec<_> = items
        .iter()
        .map(|item| {
            let (name, versions) = parse_title(&item.title);
            kit::line().children((
                widget(Text::new(name).truncating()),
                kit::spacer(),
                kit::facts([versions, short_name(&item.repository).to_owned()])
                    .flex_shrink(Some(0.0)),
            ))
        })
        .collect();
    dialogs::form(
        app,
        format!("合并 {} 个依赖更新", items.len()),
        (
            kit::meta("按顺序压缩合并,并删除来源分支"),
            column().gap(6).children(rows),
            kit::paragraph("前一个合并后产生冲突的会跳过,留在清单里。"),
        ),
        "合并",
        || true,
        move || {
            app.overlay.set(None);
            app.merge_dependencies(items.clone());
        },
    )
}
