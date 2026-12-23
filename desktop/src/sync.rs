//! 仓库页唯一的主同步按钮:根据仓库状态决定下一步做什么。

use lilia_github_contracts::workspace::{
    RepoPullLocalChangesMode, RepoSummary, RepoSyncOperationResult,
};
use lilia_github_workspace::workspace::inbox::{conflict_pending, dirty_count};
use lilia_github_workspace::workspace::repos;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::{Icon, StatusTone};

use crate::state::{App, Outcome};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextSync {
    /// 冲突未处理完,同步没有意义。
    Blocked,
    /// 游离 HEAD 或没有远端。
    Unavailable,
    Publish,
    Pull,
    /// 本地与远端都有新提交,先合并远端再推送。
    Merge,
    Push,
    Fetch,
}

pub fn next(summary: &RepoSummary, has_upstream: bool) -> NextSync {
    if conflict_pending(summary) {
        return NextSync::Blocked;
    }
    if summary.current_branch.is_none() || summary.remote_url.is_none() {
        return NextSync::Unavailable;
    }
    if !has_upstream {
        return NextSync::Publish;
    }
    match (summary.behind > 0, summary.ahead > 0) {
        (true, true) => NextSync::Merge,
        (true, false) => NextSync::Pull,
        (false, true) => NextSync::Push,
        (false, false) => NextSync::Fetch,
    }
}

impl NextSync {
    pub fn label(self, summary: &RepoSummary) -> String {
        match self {
            Self::Blocked => "先处理冲突".to_owned(),
            Self::Unavailable => "没有远端".to_owned(),
            Self::Publish => "发布分支".to_owned(),
            Self::Pull => format!("拉取 {}", summary.behind),
            Self::Merge => format!("合并远端 {}", summary.behind),
            Self::Push => format!("推送 {}", summary.ahead),
            Self::Fetch => "检查更新".to_owned(),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Blocked => icons::ALERT_TRIANGLE,
            Self::Unavailable => icons::CLOUD_OFF,
            Self::Publish => icons::CLOUD_UP,
            Self::Pull => icons::ARROW_DOWN,
            Self::Merge => icons::GIT_MERGE,
            Self::Push => icons::ARROW_UP,
            Self::Fetch => icons::REFRESH,
        }
    }

    pub fn available(self) -> bool {
        !matches!(self, Self::Blocked | Self::Unavailable)
    }

    /// 需要用户马上注意的操作才用强调色。
    pub fn prominent(self) -> bool {
        matches!(self, Self::Publish | Self::Pull | Self::Merge | Self::Push)
    }
}

impl App {
    pub fn next_sync(self) -> Option<(NextSync, RepoSummary)> {
        let summary = self.summary()?;
        let has_upstream = self.detail.with(|detail| {
            detail.as_ref().is_none_or(|detail| {
                detail
                    .branches
                    .iter()
                    .any(|branch| branch.current && branch.upstream.is_some())
            })
        });
        Some((next(&summary, has_upstream), summary))
    }

    pub fn run_next_sync(self) {
        let Some((step, summary)) = self.next_sync() else {
            return;
        };
        match step {
            NextSync::Blocked | NextSync::Unavailable => {}
            NextSync::Publish => self.operate(
                "发布",
                |context, id| repos::repo_push_new_branch(context, id, None, None),
                sync_outcome("发布"),
            ),
            NextSync::Push => self.push(),
            NextSync::Fetch => self.fetch(),
            NextSync::Pull | NextSync::Merge => self.pull(step == NextSync::Merge, &summary),
        }
    }

    pub fn push(self) {
        self.operate(
            "推送",
            |context, id| repos::repo_push(context, id, None),
            sync_outcome("推送"),
        );
    }

    pub fn fetch(self) {
        self.operate(
            "检查更新",
            repos::repo_fetch,
            |result: &RepoSyncOperationResult| {
                (result.status != "success")
                    .then(|| Outcome::sync("检查更新", &result.status, &result.message))
            },
        );
    }

    pub fn pull(self, merge: bool, summary: &RepoSummary) {
        self.keeping_changes("拉取", summary, move |mode| self.pull_with(merge, mode));
    }

    /// 工作区不干净时先说明会发生什么,再暂存、执行、恢复。
    pub fn keeping_changes(
        self,
        name: &'static str,
        summary: &RepoSummary,
        action: impl Fn(RepoPullLocalChangesMode) + Send + Sync + 'static,
    ) {
        let dirty = dirty_count(summary);
        if dirty == 0 {
            action(RepoPullLocalChangesMode::Reject);
            return;
        }
        self.confirm(
            "工作区有未提交的改动",
            format!("会先暂存这 {dirty} 个文件,{name}完成后再恢复。"),
            format!("暂存并{name}"),
            false,
            move || action(RepoPullLocalChangesMode::Stash),
        );
    }

    /// 在收件箱里直接推送或拉取,不离开清单。分叉需要先看清楚,不在这里处理。
    pub fn sync_from_inbox(self, summary: &RepoSummary) {
        let id = summary.id.clone();
        if summary.behind == 0 {
            self.operate_on(
                id,
                "推送",
                |context, id| repos::repo_push(context, id, None),
                sync_outcome("推送"),
            );
        } else {
            self.keeping_changes("拉取", summary, move |mode| {
                self.operate_on(
                    id.clone(),
                    "拉取",
                    move |context, id| repos::repo_pull(context, id, Some(mode)),
                    sync_outcome("拉取"),
                );
            });
        }
    }

    fn pull_with(self, merge: bool, mode: RepoPullLocalChangesMode) {
        if merge {
            self.operate(
                "合并远端",
                move |context, id| repos::repo_merge_pull(context, id, Some(mode)),
                sync_outcome("合并远端"),
            );
        } else {
            self.operate(
                "拉取",
                move |context, id| repos::repo_pull(context, id, Some(mode)),
                sync_outcome("拉取"),
            );
        }
    }
}

fn sync_outcome(
    name: &'static str,
) -> impl FnOnce(&RepoSyncOperationResult) -> Option<Outcome> + 'static {
    move |result| Some(Outcome::sync(name, &result.status, &result.message))
}

/// 仓库状态的短标记与语气,侧栏和仓库列表共用。
pub fn marks(summary: &RepoSummary) -> (String, StatusTone) {
    if conflict_pending(summary) {
        return ("冲突".to_owned(), StatusTone::Danger);
    }
    let mut parts = Vec::new();
    if summary.behind > 0 {
        parts.push(format!("↓{}", summary.behind));
    }
    if summary.ahead > 0 {
        parts.push(format!("↑{}", summary.ahead));
    }
    let dirty = dirty_count(summary);
    if dirty > 0 {
        parts.push(format!("±{dirty}"));
    }
    (parts.join(" "), StatusTone::Neutral)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn repo(branch: Option<&str>, ahead: i32, behind: i32, conflicts: usize) -> RepoSummary {
        serde_json::from_value(json!({
            "id": "app", "name": "app", "path": "app", "relativePath": "app",
            "currentBranch": branch, "remoteUrl": "https://example.com/app.git",
            "ahead": ahead, "behind": behind,
            "stagedCount": 0, "unstagedCount": 0, "untrackedCount": 0,
            "conflictCount": conflicts, "lastCommitAt": 10,
            "worktree": { "role": "main", "sharedRepoKey": "app" }
        }))
        .unwrap()
    }

    #[test]
    fn the_sync_button_follows_the_repository_state() {
        let main = Some("main");
        for (summary, upstream, expected) in [
            (repo(main, 1, 1, 1), true, NextSync::Blocked),
            (repo(None, 1, 0, 0), true, NextSync::Unavailable),
            (repo(main, 0, 0, 0), false, NextSync::Publish),
            (repo(main, 1, 2, 0), true, NextSync::Merge),
            (repo(main, 0, 2, 0), true, NextSync::Pull),
            (repo(main, 1, 0, 0), true, NextSync::Push),
            (repo(main, 0, 0, 0), true, NextSync::Fetch),
        ] {
            assert_eq!(next(&summary, upstream), expected);
        }
        let mut local = repo(main, 0, 0, 0);
        local.remote_url = None;
        assert_eq!(next(&local, false), NextSync::Unavailable);
    }
}
