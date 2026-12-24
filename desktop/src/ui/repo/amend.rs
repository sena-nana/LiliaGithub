//! 修改上次提交。

use lilia_github_contracts::commits::{RepoAmendPush, RepoLastCommit};
use lilia_github_contracts::workspace::RepoCommitResult;
use lilia_github_workspace::workspace::amend;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{IntoView, checkbox, column, signal, spawn_local, untrack};

use super::super::{dialogs, kit};
use super::changes::commit_outcome;
use crate::state::{Amending, App};

/// 提交已经推送时先问怎样处理远端。
fn published(app: App, commit: RepoLastCommit, name: String, branch: String) -> impl IntoView {
    let replace = signal(false);
    let facts = kit::facts([name, branch, commit.short_hash.clone()]);
    let explanation = match &commit.replaceable {
        Some(branch) => format!(
            "修改后,GitHub 上的 {branch} 仍是原来的提交,需要强制推送才能替换它。已经拉取过的人会遇到分叉。"
        ),
        None => format!(
            "{} 里仍是原来的提交,修改后当前分支会和它分叉。",
            commit.published.join("、")
        ),
    };
    dialogs::form(
        app,
        "修改已经推送的提交",
        (
            facts,
            kit::paragraph(explanation),
            commit.replaceable.is_some().then(|| {
                column().gap(2).children((
                    checkbox("修改后强制推送").model(replace),
                    kit::meta("GitHub 上出现新提交时不会覆盖"),
                ))
            }),
        ),
        "修改提交",
        || true,
        move || {
            app.overlay.set(None);
            app.amend(
                commit.clone(),
                if replace.get_untracked() {
                    RepoAmendPush::Replace
                } else {
                    RepoAmendPush::None
                },
            );
        },
    )
}

impl App {
    /// 勾选时换上那次提交的说明,取消时换回原先写的。
    pub fn set_amending(self, on: bool) {
        if !on {
            self.stop_amending();
            return;
        }
        self.with_last_commit("读取上次提交", move |app, commit| {
            let draft = app.commit_message.get_untracked();
            app.commit_message.set(commit.message.clone());
            app.amending.set(Some(Amending { commit, draft }));
        });
    }

    fn stop_amending(self) {
        if let Some(amending) = self.amending.get_untracked() {
            self.commit_message.set(amending.draft);
            self.amending.set(None);
        }
    }

    /// 上次提交已经是另一次。改过的说明留给用户,不跟着丢掉。
    fn lose_amending(self) {
        let Some(Amending { commit, draft }) = self.amending.get_untracked() else {
            return;
        };
        self.commit_message.update(|message| {
            if message.trim() == commit.message {
                *message = draft;
            } else if !draft.trim().is_empty() {
                *message = format!("{}\n\n{draft}", message.trim_end());
            }
        });
        self.amending.set(None);
        self.notify(
            StatusTone::Warning,
            "上次提交已经变化",
            "请重新确认后再修改",
        );
    }

    /// 说明没有改,也没有暂存任何文件。
    pub fn nothing_to_amend(self) -> bool {
        self.amending.with(|amending| {
            amending.as_ref().is_some_and(|amending| {
                self.summary()
                    .is_none_or(|summary| summary.staged_count == 0)
                    && self
                        .commit_message
                        .with(|message| message.trim() == amending.commit.message)
            })
        })
    }

    /// 仓库重新读取之后,要改写的已经不是最近一次提交时停止修改。
    pub fn check_amending(self) {
        let Some(hash) = self
            .amending
            .with_untracked(|amending| Some(amending.as_ref()?.commit.hash.clone()))
        else {
            return;
        };
        let Some(id) = self.local_id() else { return };
        let latest = self.call(move |context| amend::repo_get_last_commit(context, id));
        spawn_local(async move {
            let Ok(latest) = latest.await else { return };
            let same = |hash: &String| {
                self.amending.with_untracked(|amending| {
                    amending
                        .as_ref()
                        .is_some_and(|amending| amending.commit.hash == *hash)
                })
            };
            // 等待期间可能已经改完,或者换了仓库。
            if !same(&hash) {
                return;
            }
            match latest {
                Some(latest) if latest.hash == hash => self.amending.update(|amending| {
                    if let Some(amending) = amending {
                        amending.commit = latest;
                    }
                }),
                _ => self.lose_amending(),
            }
        });
    }

    /// 读取此刻最近一次提交再继续 `next`。
    fn with_last_commit(
        self,
        name: &'static str,
        next: impl FnOnce(App, RepoLastCommit) + 'static,
    ) {
        let Some(id) = self.local_id() else { return };
        if self.busy.with_untracked(Option::is_some) {
            return;
        }
        self.busy.set(Some(name.to_owned()));
        let own = id.clone();
        let commit = self.call(move |context| amend::repo_get_last_commit(context, id));
        spawn_local(async move {
            let commit = commit.await;
            self.busy.set(None);
            if self.local_id().as_ref() != Some(&own) {
                return;
            }
            match commit {
                Ok(Some(commit)) => next(self, commit),
                Ok(None) => self.notify(StatusTone::Danger, "还没有提交", ""),
                Err(message) => self.notify(StatusTone::Danger, format!("{name}失败"), message),
            }
        });
    }

    /// 修改之前再确认一次:提交没有变,推送过的要先问。
    pub fn start_amend(self, push_after: bool) {
        if untrack(|| self.nothing_to_amend()) {
            return;
        }
        self.with_last_commit("修改提交", move |app, commit| {
            let same = app.amending.with_untracked(|amending| {
                amending
                    .as_ref()
                    .is_some_and(|amending| amending.commit.hash == commit.hash)
            });
            if !same {
                app.lose_amending();
            } else if commit.published.is_empty() {
                app.amend(
                    commit,
                    if push_after {
                        RepoAmendPush::Push
                    } else {
                        RepoAmendPush::None
                    },
                );
            } else {
                let summary = app.summary_untracked();
                let (name, branch) = summary.map_or_else(Default::default, |summary| {
                    (summary.name, summary.current_branch.unwrap_or_default())
                });
                app.present(move |app| {
                    published(app, commit.clone(), name.clone(), branch.clone())
                });
            }
        });
    }

    fn amend(self, commit: RepoLastCommit, push: RepoAmendPush) {
        let message = self.commit_message.get_untracked();
        self.operate(
            "修改提交",
            move |context, id| amend::repo_amend_commit(context, id, commit, message, push),
            move |result: &RepoCommitResult| {
                self.stop_amending();
                Some(commit_outcome("已修改提交", result))
            },
        );
    }
}
