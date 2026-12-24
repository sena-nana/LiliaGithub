//! 哪些事项刚进入「需要处理」。只看 GitHub 上的事项,本地改动都是用户自己做的。

use std::collections::{HashMap, HashSet};

use lilia_github_contracts::inbox::{
    InboxGroup, InboxItem, InboxMergeability, InboxRemote, InboxState,
};
use serde::{Deserialize, Serialize};

use super::rules;

/// 上次刷新时看到的情况。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Seen {
    login: String,
    checked_at: i64,
    repositories: HashSet<String>,
    /// 当时在「需要处理」里的事项,值为是否被忽略或稍后提醒。
    items: HashMap<String, bool>,
}

/// 返回新的记录和刚进入「需要处理」的事项。
///
/// 第一次读取某个账号或仓库时,已有的事项只记下来。留在清单里的事项换了状态不算新事项,
/// 离开后又回来的算。
pub(super) fn update(
    seen: Option<Seen>,
    remote: &InboxRemote,
    state: &InboxState,
    now: i64,
) -> (Seen, Vec<InboxItem>) {
    let first = seen.as_ref().is_none_or(|seen| seen.login != remote.login);
    let seen = seen.unwrap_or_default();
    let mut items = HashMap::new();
    let mut news = Vec::new();
    for item in rules::build(&[], Some(remote), state, now) {
        let baseline = first
            || remote
                .repositories
                .iter()
                .any(|repo| repo.full_name == item.repository)
                && !seen.repositories.contains(&item.repository);
        let known = seen.items.get(&item.id).copied().filter(|_| !first);
        if item.group != InboxGroup::Action {
            // GitHub 还没算出能否合并的 PR 不算离开。
            let undecided = item.pull_request.as_ref().is_some_and(|pull| {
                pull.mergeability == InboxMergeability::Unknown && pull.checks.running == 0
            });
            if undecided {
                if let Some(hidden) = known.or(baseline.then_some(false)) {
                    items.insert(item.id, hidden);
                }
            }
            continue;
        }
        items.insert(item.id.clone(), item.hidden);
        // 标记还在而事项已经露出来:到了提醒时间,或忽略之后有了变化。手动移回会删掉标记。
        let returned = known.is_some_and(|hidden| {
            state
                .marks
                .get(&item.id)
                .is_some_and(|mark| hidden || mark.marked_at > seen.checked_at)
        });
        if !item.hidden && !baseline && (known.is_none() || returned) {
            news.push(item);
        }
    }
    let seen = Seen {
        login: remote.login.clone(),
        checked_at: now,
        repositories: remote
            .repositories
            .iter()
            .map(|repo| repo.full_name.clone())
            .collect(),
        items,
    };
    (seen, news)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lilia_github_contracts::inbox::{InboxMark, InboxRepository, InboxRun, InboxRunState};
    use serde_json::json;
    use InboxRunState::{Failed, Passed, Running};

    const NOW: i64 = 1_000_000;

    /// 一个仓库,默认分支最近一次运行的编号与结果。
    fn repo(name: &str, run: u64, state: InboxRunState) -> InboxRepository {
        InboxRepository {
            full_name: name.into(),
            canonical_name: name.into(),
            default_branch: "main".into(),
            viewer_can_write: true,
            viewer_can_administer: true,
            runs: vec![InboxRun {
                id: run,
                workflow_id: 1,
                workflow_name: "CI".into(),
                state,
                created_at: NOW,
                updated_at: NOW,
            }],
            pull_requests: Vec::new(),
            issues: Vec::new(),
        }
    }

    #[derive(Default)]
    struct Watcher {
        seen: Option<Seen>,
        state: InboxState,
    }

    impl Watcher {
        /// 刷新一次,返回应当通知的仓库。
        fn refresh(&mut self, login: &str, repos: &[InboxRepository], now: i64) -> Vec<String> {
            let remote = InboxRemote {
                login: login.into(),
                checked_at: now,
                repositories: repos.to_vec(),
                review_requests: Vec::new(),
                assigned_issues: Vec::new(),
                failures: Vec::new(),
            };
            let (seen, news) = update(self.seen.take(), &remote, &self.state, now);
            self.seen = Some(seen);
            news.into_iter().map(|item| item.repository).collect()
        }

        fn mark(&mut self, version: &str, until: Option<i64>, marked_at: i64) {
            self.state.marks.insert(
                "run:me/a:1".into(),
                InboxMark {
                    version: version.into(),
                    until,
                    marked_at,
                },
            );
        }
    }

    #[test]
    fn an_item_is_news_each_time_it_starts_waiting() {
        let mut watcher = Watcher::default();
        let told: Vec<_> = [
            (1, Failed),
            (2, Passed),
            (3, Failed),
            (4, Failed),
            // 重跑沿用原来的编号。
            (4, Running),
            (4, Failed),
        ]
        .into_iter()
        .map(|(run, state)| {
            !watcher
                .refresh("me", &[repo("me/a", run, state)], NOW)
                .is_empty()
        })
        .collect();
        assert_eq!(told, [false, false, true, false, false, true]);
    }

    #[test]
    fn a_pull_request_github_is_still_deciding_on_has_not_left() {
        let with = |mergeability: &str| {
            let mut repo = repo("me/a", 1, Passed);
            repo.pull_requests = vec![serde_json::from_value(json!({
                "number": 1, "title": "", "author": "me", "authorIsBot": false,
                "viewerIsAuthor": true, "answered": false, "draft": false,
                "createdAt": 0, "updatedAt": 0, "headSha": "a", "headBranch": "b",
                "headCommittedAt": 0, "baseBranch": "main", "mergeability": mergeability,
                "checks": {"passed": 1, "failed": 0, "running": 0, "skipped": 0},
                "unresolvedThreads": 0
            }))
            .unwrap()];
            [repo]
        };
        let mut watcher = Watcher::default();
        for mergeability in ["unknown", "mergeable", "unknown", "mergeable"] {
            assert!(watcher.refresh("me", &with(mergeability), NOW).is_empty());
        }
    }

    #[test]
    fn what_a_new_repository_or_account_already_had_is_not_news() {
        let mut watcher = Watcher::default();
        let a = |run, state| repo("me/a", run, state);
        let b = || repo("me/b", 1, Failed);
        assert!(watcher.refresh("me", &[a(1, Passed)], NOW).is_empty());
        assert_eq!(watcher.refresh("me", &[a(2, Failed), b()], NOW), ["me/a"]);
        // 移走再加回来也一样。
        assert!(watcher.refresh("me", &[a(2, Failed)], NOW).is_empty());
        assert!(watcher.refresh("me", &[a(2, Failed), b()], NOW).is_empty());
        assert!(watcher.refresh("you", &[a(3, Failed)], NOW).is_empty());
    }

    #[test]
    fn a_snoozed_item_is_news_once_when_its_time_comes() {
        let failed = [repo("me/a", 1, Failed)];
        // 稍后提醒期间有没有刷新过都一样。
        for during in [&[NOW + 20][..], &[]] {
            let mut watcher = Watcher::default();
            watcher.refresh("me", &failed, NOW);
            watcher.mark("1:Failed", Some(NOW + 60), NOW + 10);
            for at in during {
                assert!(watcher.refresh("me", &failed, *at).is_empty());
            }
            assert_eq!(watcher.refresh("me", &failed, NOW + 70), ["me/a"]);
            assert!(watcher.refresh("me", &failed, NOW + 80).is_empty());
        }
    }

    #[test]
    fn an_ignored_item_is_news_when_it_changes_but_not_when_put_back_by_hand() {
        let mut watcher = Watcher::default();
        watcher.refresh("me", &[repo("me/a", 1, Failed)], NOW);
        watcher.mark("1:Failed", None, NOW + 10);
        let failed = [repo("me/a", 1, Failed)];
        assert!(watcher.refresh("me", &failed, NOW + 20).is_empty());
        let next = [repo("me/a", 2, Failed)];
        assert_eq!(watcher.refresh("me", &next, NOW + 30), ["me/a"]);

        watcher.mark("2:Failed", None, NOW + 40);
        assert!(watcher.refresh("me", &next, NOW + 50).is_empty());
        watcher.state.marks.clear();
        assert!(watcher.refresh("me", &next, NOW + 60).is_empty());
    }
}
