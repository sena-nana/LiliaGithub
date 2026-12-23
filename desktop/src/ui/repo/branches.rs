//! 分支:切换、合并、删除与新建。

use std::path::Path;

use lilia_github_contracts::workspace::{BranchSummary, RepoMergePullResult};
use lilia_github_workspace::workspace::repos;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{IntoView, computed, dynamic, each_virtual, row};

use super::super::kit::{self, Record};
use super::super::repositories::{menu_item, more_menu};
use crate::format::relative_time;
use crate::state::{App, Outcome, Overlay};

pub fn view(app: App) -> impl IntoView {
    let branches = computed(move || {
        app.detail.with(|detail| {
            let mut entries: Vec<Entry> = detail
                .iter()
                .flat_map(|detail| &detail.branches)
                .map(|branch| {
                    Entry::new(
                        branch,
                        detail.as_ref().map(|detail| detail.summary.path.as_str()),
                    )
                })
                .collect();
            entries.sort_by_key(|entry| {
                (
                    !entry.current,
                    entry.remote,
                    std::cmp::Reverse(entry.time),
                    entry.name.clone(),
                )
            });
            entries
        })
    });
    kit::fill().children((
        kit::bar().children((
            kit::meta(move || branches.with(|branches| format!("{} 个分支", branches.len()))),
            kit::spacer(),
            kit::action("新建分支", icons::PLUS)
                .on_activate(move || app.overlay.set(Some(Overlay::NewBranch))),
        )),
        dynamic(
            move || app.detail.with(Option::is_some),
            move |ready: &bool| {
                if !*ready {
                    return kit::loading();
                }
                kit::inset(
                    each_virtual(branches, Entry::clone, kit::RECORD_HEIGHT, move |entry| {
                        branch_row(app, entry)
                    })
                    .gap(2.0)
                    .grow(),
                )
                .into_any()
            },
        )
        .grow(),
    ))
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Entry {
    name: String,
    remote: bool,
    current: bool,
    protected: bool,
    /// 已经在另一个工作树里检出,Git 不允许再次检出。
    elsewhere: bool,
    detail: String,
    mark: String,
    time: i64,
}

impl Entry {
    fn new(branch: &BranchSummary, repo_path: Option<&str>) -> Self {
        let mut mark = Vec::new();
        if branch.behind > 0 {
            mark.push(format!("↓{}", branch.behind));
        }
        if branch.ahead > 0 {
            mark.push(format!("↑{}", branch.ahead));
        }
        let time = branch.tip_timestamp.unwrap_or_default();
        if time > 0 {
            mark.push(relative_time(time));
        }
        let elsewhere = branch
            .checked_out_worktree_paths
            .iter()
            .any(|path| repo_path.is_none_or(|own| Path::new(path) != Path::new(own)));
        Self {
            name: branch.name.clone(),
            remote: branch.remote,
            current: branch.current,
            protected: branch.protected,
            elsewhere,
            detail: if branch.current {
                "当前分支".to_owned()
            } else if elsewhere {
                "已在其他工作树中打开".to_owned()
            } else if branch.remote {
                "远端".to_owned()
            } else {
                branch.upstream.clone().map_or_else(
                    || "未发布".to_owned(),
                    |upstream| format!("跟踪 {upstream}"),
                )
            },
            mark: mark.join("  "),
            time,
        }
    }
}

fn branch_row(app: App, entry: Entry) -> impl IntoView {
    let record = Record {
        key: entry.name.clone(),
        title: entry.name.clone(),
        detail: entry.detail.clone(),
        trailing: entry.mark.clone(),
        icon: if entry.remote {
            icons::CLOUD
        } else {
            icons::GIT_BRANCH
        },
        tone: if entry.current {
            StatusTone::Info
        } else {
            StatusTone::Neutral
        },
    };
    let (checkout, merge, remove) = (entry.name.clone(), entry.name.clone(), entry.name.clone());
    let item = kit::record(&record).read_only(true).selected(entry.current);
    if entry.current {
        return item.into_any();
    }
    let removable = !entry.remote && !entry.protected && !entry.elsewhere;
    item.trailing(
        row().gap(4).children((
            kit::action("切换", icons::ARROW_RIGHT)
                .disabled(move || entry.elsewhere || app.busy.with(Option::is_some))
                .on_activate(move || {
                    let branch = checkout.clone();
                    app.operate(
                        "切换分支",
                        move |context, id| repos::repo_checkout_branch(context, id, branch),
                        |_| None,
                    );
                }),
            more_menu().children((
                menu_item("合并到当前分支", false, move || {
                    let branch = merge.clone();
                    app.operate(
                        "合并",
                        move |context, id| repos::repo_merge_branch(context, id, branch),
                        |result: &RepoMergePullResult| {
                            Some(Outcome::sync("合并", &result.status, &result.message))
                        },
                    );
                }),
                removable.then(|| {
                    menu_item("删除分支", true, move || {
                        let branch = remove.clone();
                        app.confirm(
                            format!("删除分支 {branch}"),
                            "只删除本地分支。",
                            "删除",
                            true,
                            move || {
                                let branch = branch.clone();
                                app.operate(
                                    "删除分支",
                                    move |context, id| {
                                        repos::repo_delete_branch(context, id, branch)
                                    },
                                    |_| None,
                                );
                            },
                        );
                    })
                }),
            )),
        )),
    )
    .into_any()
}
