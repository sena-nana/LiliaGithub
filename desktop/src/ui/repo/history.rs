//! 历史:提交清单与所选提交的差异。

use lilia_github_contracts::workspace::{CommitDetail, CommitSummary};
use lilia_github_workspace::workspace::repos;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{IntoView, column, computed, dynamic, resource, signal};

use super::super::kit::{self, Loaded, Record, Records, loaded};
use super::super::repositories::{menu_item, more_menu};
use super::changes::operation_outcome;
use crate::format::relative_time;
use crate::state::App;

pub fn view(app: App) -> impl IntoView {
    let selected = signal(None::<String>);
    let items = computed(move || {
        app.detail.with(|detail| {
            detail
                .iter()
                .flat_map(|detail| &detail.commits)
                .map(record)
                .collect::<Vec<_>>()
        })
    });
    let current = computed(move || {
        selected
            .get()
            .or_else(|| items.with(|items| items.first().map(|item| item.key.clone())))
    });
    kit::split(
        380.0,
        dynamic(
            move || app.detail.with(Option::is_some),
            move |ready: &bool| {
                if !*ready {
                    return kit::loading();
                }
                kit::records(Records {
                    items,
                    selected,
                    current,
                    empty: (icons::GIT_COMMIT, "还没有提交"),
                })
                .into_any()
            },
        )
        .grow(),
        dynamic(current, move |hash: &Option<String>| match hash {
            Some(hash) => detail(app, hash.clone()).into_any(),
            None => ().into_any(),
        })
        .grow(),
    )
}

fn record(commit: &CommitSummary) -> Record {
    let mut detail = vec![commit.author.clone(), commit.short_hash.clone()];
    detail.extend(commit.refs.iter().cloned());
    Record {
        key: commit.hash.clone(),
        title: commit.subject.clone(),
        detail: detail.join(" · "),
        trailing: relative_time(commit.timestamp),
        icon: if commit.parents.len() > 1 {
            icons::GIT_MERGE
        } else {
            icons::GIT_COMMIT
        },
        tone: StatusTone::Neutral,
    }
}

fn detail(app: App, hash: String) -> impl IntoView {
    let source = hash.clone();
    let data = resource(
        move || source.clone(),
        move |hash| async move {
            let Some(id) = app.local_id() else {
                return Loaded::new(Err("仓库已关闭".to_owned()));
            };
            Loaded::new(
                app.call(move |context| repos::repo_get_commit_detail(context, id, hash))
                    .await,
            )
        },
    );
    loaded(data, move |commit: &CommitDetail| {
        let (revert, pick) = (commit.hash.clone(), commit.hash.clone());
        let (keep, discard) = (commit.hash.clone(), commit.hash.clone());
        let hash = commit.hash.clone();
        kit::fill().children((
            kit::bar().children((
                kit::heading(commit.subject.clone()),
                kit::spacer(),
                kit::action("复制哈希", icons::COPY)
                    .on_activate(move || app.copy(&hash, "已复制提交哈希")),
                more_menu().children((
                    menu_item("还原这个提交", false, move || {
                        let hash = revert.clone();
                        app.confirm(
                            "还原这个提交",
                            "会新建一个提交,抵消它带来的改动。",
                            "还原",
                            false,
                            move || {
                                let hash = hash.clone();
                                app.operate(
                                    "还原",
                                    move |context, id| repos::repo_revert_commit(context, id, hash),
                                    operation_outcome("还原"),
                                );
                            },
                        );
                    }),
                    menu_item("拣选到当前分支", false, move || {
                        let hash = pick.clone();
                        app.operate(
                            "拣选",
                            move |context, id| repos::repo_cherry_pick_commit(context, id, hash),
                            operation_outcome("拣选"),
                        );
                    }),
                    menu_item("重置到这里,保留改动", false, move || {
                        app.reset_to(
                            keep.clone(),
                            "mixed",
                            "之后的提交会从当前分支移除,它们的改动留在工作区。",
                        );
                    }),
                    menu_item("重置到这里,丢弃改动", true, move || {
                        app.reset_to(
                            discard.clone(),
                            "hard",
                            "之后的提交和所有未提交的改动都会丢失。",
                        );
                    }),
                )),
            )),
            kit::scroll((
                kit::facts([
                    commit.author.clone(),
                    commit.short_hash.clone(),
                    relative_time(commit.timestamp),
                    format!("{} 个文件", commit.files.len()),
                ]),
                (!commit.body.trim().is_empty()).then(|| {
                    column().children(nana_ui::runtime::view::text(commit.body.trim().to_owned()))
                }),
                super::file_changes(commit.files.iter().map(Into::into).collect(), None),
            )),
        ))
    })
}

impl App {
    fn reset_to(self, hash: String, mode: &'static str, consequence: &'static str) {
        self.confirm(
            "重置当前分支",
            consequence,
            "重置",
            true,
            move || {
                let hash = hash.clone();
                self.operate(
                    "重置",
                    move |context, id| {
                        repos::repo_reset_to_commit(context, id, hash, Some(mode.to_owned()))
                    },
                    |_| None,
                );
            },
        );
    }
}
