//! 归类规则。每个 PR、运行或 Issue 只出现一次,取第一个符合的情况。规则说明见 docs/product.md。

use std::cmp::Reverse;
use std::collections::HashSet;

use lilia_github_contracts::inbox::{
    InboxAction, InboxGroup, InboxHandoff, InboxIssue, InboxItem, InboxMergeBlock,
    InboxMergeability, InboxPullRequest, InboxRemote, InboxRepository, InboxReviewDecision,
    InboxRun, InboxRunState, InboxState, InboxTarget,
};
use lilia_github_contracts::workspace::{RepoConflictOperation, RepoSummary};

const DAY: i64 = 86_400;
/// 更早的来信不再算「新开」。
const REPLY_WINDOW: i64 = 30 * DAY;
/// 推送后检查要过一会儿才出现,这段时间不能当作没有检查。
const CHECKS_GRACE: i64 = 5 * 60;
/// 交出后一直没有新提交时,事项回到清单里。
const HANDOFF_WINDOW: i64 = DAY;
/// 交出后有了新提交的事项,在这段时间里写明是 LiliaCode 推送的。
pub(super) const HANDOFF_RESULT_WINDOW: i64 = 3 * DAY;

pub fn dirty_count(repo: &RepoSummary) -> usize {
    repo.staged_count + repo.unstaged_count + repo.untracked_count
}

pub fn conflict_pending(repo: &RepoSummary) -> bool {
    repo.conflict_count > 0 || repo.conflict_operation != RepoConflictOperation::None
}

/// 合成收件箱清单。被忽略的事项也在里面,带 `hidden` 标记。
pub fn build(
    repos: &[RepoSummary],
    remote: Option<&InboxRemote>,
    state: &InboxState,
    now: i64,
) -> Vec<InboxItem> {
    let mut items: Vec<_> = repos.iter().flat_map(local_items).collect();
    if let Some(remote) = remote {
        remote_items(remote, &state.handoffs, now, &mut items);
    }
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.id.clone()));
    for item in &mut items {
        item.hidden = state.marks.get(&item.id).is_some_and(|mark| {
            mark.version == item.version && mark.until.is_none_or(|until| now < until)
        });
    }
    items.sort_by_key(|item| {
        (
            item.group as u8,
            item.action as u8,
            Reverse(item.timestamp),
            item.id.clone(),
        )
    });
    items
}

fn remote_items(
    remote: &InboxRemote,
    handoffs: &[InboxHandoff],
    now: i64,
    items: &mut Vec<InboxItem>,
) {
    let review_requests: HashSet<_> = remote
        .review_requests
        .iter()
        .map(|request| {
            (
                request.repo_full_name.to_ascii_lowercase(),
                request.entry.number,
            )
        })
        .collect();
    for repo in &remote.repositories {
        let handoffs: Vec<_> = handoffs
            .iter()
            .filter(|handoff| {
                handoff.repo_full_name.eq_ignore_ascii_case(&repo.full_name)
                    && now - handoff.created_at < HANDOFF_RESULT_WINDOW
            })
            .collect();
        items.extend(
            repo.runs
                .iter()
                .filter(|run| run.state != InboxRunState::Passed)
                .map(|run| run_item(repo, run, &handoffs, now)),
        );
        items.extend(repo.pull_requests.iter().filter_map(|pull| {
            let requested =
                review_requests.contains(&(repo.full_name.to_ascii_lowercase(), pull.number));
            let handoff = handoffs
                .iter()
                .filter(|handoff| match handoff.pull_number {
                    Some(number) => number == pull.number,
                    None => handoff.branch == pull.head_branch,
                })
                .max_by_key(|handoff| handoff.created_at);
            let pushed = handoff.filter(|handoff| pull.head_committed_at > handoff.created_at);
            let working = pushed.is_none()
                && handoff.is_some_and(|handoff| now - handoff.created_at < HANDOFF_WINDOW);
            let (group, action, reason) = classify_pull(repo, pull, requested, working, now)?;
            let mut item = pull_item(&repo.full_name, pull, group, action, reason);
            if let Some(handoff) = pushed {
                if group == InboxGroup::Action {
                    item.reason = format!("LiliaCode 已推送,{}", item.reason);
                }
                item.handoff = Some((*handoff).clone());
            }
            Some(item)
        }));
        items.extend(
            repo.issues
                .iter()
                .filter(|issue| {
                    repo.viewer_can_administer
                        && !issue.viewer_is_author
                        && !issue.author_is_bot
                        && !issue.answered
                        && now - issue.created_at < REPLY_WINDOW
                })
                .map(|issue| {
                    issue_item(
                        &repo.full_name,
                        issue,
                        InboxGroup::Action,
                        InboxAction::Reply,
                        format!("{} 等你回复", issue.author),
                    )
                }),
        );
    }
    items.extend(
        remote
            .review_requests
            .iter()
            .filter(|request| !request.entry.draft)
            .map(|request| {
                pull_item(
                    &request.repo_full_name,
                    &request.entry,
                    InboxGroup::Action,
                    InboxAction::Review,
                    "等你审查".to_owned(),
                )
            }),
    );
    items.extend(remote.assigned_issues.iter().map(|issue| {
        issue_item(
            &issue.repo_full_name,
            &issue.entry,
            InboxGroup::Today,
            InboxAction::Open,
            "分配给你".to_owned(),
        )
    }));
}

fn classify_pull(
    repo: &InboxRepository,
    pull: &InboxPullRequest,
    review_requested: bool,
    handed_off: bool,
    now: i64,
) -> Option<(InboxGroup, InboxAction, String)> {
    use InboxGroup::{Action, Active};
    if pull.draft {
        return None;
    }
    let mine = pull.viewer_is_author || (pull.author_is_bot && repo.viewer_can_write);
    if !mine {
        if review_requested {
            return Some((Action, InboxAction::Review, "等你审查".to_owned()));
        }
        let waiting = repo.viewer_can_administer
            && !pull.author_is_bot
            && !pull.answered
            && now - pull.created_at < REPLY_WINDOW;
        return waiting.then(|| {
            let reason = format!("{} 等你回复", pull.author);
            (Action, InboxAction::Reply, reason)
        });
    }
    let checks = pull.checks;
    Some(if handed_off {
        (
            Active,
            InboxAction::ViewProgress,
            "LiliaCode 处理中".to_owned(),
        )
    } else if pull.mergeability == InboxMergeability::Conflicting {
        (
            Action,
            InboxAction::ResolvePullConflict,
            format!("与 {} 有冲突", pull.base_branch),
        )
    } else if checks.failed > 0 {
        (Action, InboxAction::ViewFailure, "检查失败".to_owned())
    } else if pull.unresolved_threads > 0 {
        (
            Action,
            InboxAction::ViewThreads,
            format!("{} 条讨论未解决", pull.unresolved_threads),
        )
    } else if pull.review_decision == Some(InboxReviewDecision::ChangesRequested) {
        (Action, InboxAction::ViewThreads, "被要求修改".to_owned())
    } else if checks.running > 0 {
        (Active, InboxAction::ViewProgress, "检查运行中".to_owned())
    } else if !repo.viewer_can_write {
        return None;
    } else if pull.review_decision == Some(InboxReviewDecision::ReviewRequired) {
        (Active, InboxAction::ViewProgress, "等待别人审查".to_owned())
    } else if pull.mergeability == InboxMergeability::Unknown {
        (
            Active,
            InboxAction::ViewProgress,
            "正在确认能否合并".to_owned(),
        )
    } else if let Some(block) = pull.merge_block {
        match block {
            InboxMergeBlock::Protection => (
                Active,
                InboxAction::ViewProgress,
                "还不满足分支保护要求".to_owned(),
            ),
            InboxMergeBlock::Behind => (
                Action,
                InboxAction::UpdateBranch,
                format!("需要先并入最新的 {}", pull.base_branch),
            ),
        }
    } else if checks.total() == 0
        && now - pull.head_committed_at.max(pull.updated_at) < CHECKS_GRACE
    {
        (Active, InboxAction::ViewProgress, "等待检查开始".to_owned())
    } else if checks.total() == 0 {
        (Action, InboxAction::Merge, "可以合并,没有检查".to_owned())
    } else {
        (Action, InboxAction::Merge, "可以合并".to_owned())
    })
}

fn run_item(
    repo: &InboxRepository,
    run: &InboxRun,
    handoffs: &[&InboxHandoff],
    now: i64,
) -> InboxItem {
    let branch = &repo.default_branch;
    let name = &run.workflow_name;
    let handed_off = handoffs
        .iter()
        .any(|handoff| handoff.run_id == Some(run.id) && now - handoff.created_at < HANDOFF_WINDOW);
    let (group, action, title, reason) = if run.state == InboxRunState::Running {
        (
            InboxGroup::Active,
            InboxAction::ViewProgress,
            format!("{branch} 的 {name}"),
            "运行中",
        )
    } else if handed_off {
        (
            InboxGroup::Active,
            InboxAction::ViewProgress,
            format!("{branch} 的 {name} 失败"),
            "LiliaCode 处理中",
        )
    } else {
        (
            InboxGroup::Action,
            InboxAction::ViewFailure,
            format!("{branch} 的 {name} 失败"),
            "检查失败",
        )
    };
    InboxItem {
        id: format!("run:{}:{}", repo.full_name, run.workflow_id),
        version: format!("{}:{:?}", run.id, run.state),
        group,
        action,
        title,
        reason: reason.to_owned(),
        repository: repo.full_name.clone(),
        timestamp: run.updated_at,
        target: InboxTarget::Run {
            full_name: repo.full_name.clone(),
            run_id: run.id,
        },
        pull_request: None,
        dependency_update: false,
        handoff: None,
        hidden: false,
    }
}

fn pull_item(
    full_name: &str,
    pull: &InboxPullRequest,
    group: InboxGroup,
    action: InboxAction,
    reason: String,
) -> InboxItem {
    InboxItem {
        id: format!("pull:{full_name}#{}", pull.number),
        version: format!("{}:{reason}", pull.head_sha),
        group,
        action,
        title: pull.title.clone(),
        reason,
        repository: full_name.to_owned(),
        timestamp: pull.updated_at,
        target: InboxTarget::PullRequest {
            full_name: full_name.to_owned(),
            number: pull.number,
        },
        dependency_update: pull.author_is_bot
            && ["dependabot", "renovate"]
                .iter()
                .any(|name| pull.author.to_ascii_lowercase().starts_with(name)),
        pull_request: Some(pull.clone()),
        handoff: None,
        hidden: false,
    }
}

fn issue_item(
    full_name: &str,
    issue: &InboxIssue,
    group: InboxGroup,
    action: InboxAction,
    reason: String,
) -> InboxItem {
    InboxItem {
        id: format!("issue:{full_name}#{}", issue.number),
        version: issue.updated_at.to_string(),
        group,
        action,
        title: issue.title.clone(),
        reason,
        repository: full_name.to_owned(),
        timestamp: issue.updated_at,
        target: InboxTarget::Issue {
            full_name: full_name.to_owned(),
            number: issue.number,
        },
        pull_request: None,
        dependency_update: false,
        handoff: None,
        hidden: false,
    }
}

fn local_items(repo: &RepoSummary) -> Vec<InboxItem> {
    let commit = repo.last_commit_at.unwrap_or_default();
    let item =
        |kind: &str, group, action, state: String, title: String, reason: String| InboxItem {
            id: format!("{kind}:{}", repo.id),
            version: format!("{commit}:{state}"),
            group,
            action,
            title,
            reason,
            repository: repo
                .github_full_name
                .clone()
                .unwrap_or_else(|| repo.name.clone()),
            timestamp: commit,
            target: InboxTarget::Changes {
                repo_id: repo.id.clone(),
            },
            pull_request: None,
            dependency_update: false,
            handoff: None,
            hidden: false,
        };
    if conflict_pending(repo) {
        let (title, reason) = if repo.conflict_count > 0 {
            (
                format!("{} 个文件有冲突", repo.conflict_count),
                "解决后才能继续同步",
            )
        } else {
            ("冲突已解决,等待继续".to_owned(), "继续或中止当前操作")
        };
        return vec![item(
            "conflict",
            InboxGroup::Action,
            InboxAction::ResolveLocalConflict,
            repo.conflict_count.to_string(),
            title,
            reason.to_owned(),
        )];
    }
    let branch = repo
        .current_branch
        .clone()
        .unwrap_or_else(|| "游离 HEAD".to_owned());
    let mut items = Vec::new();
    let dirty = dirty_count(repo);
    if dirty > 0 {
        items.push(item(
            "changes",
            InboxGroup::Local,
            InboxAction::Commit,
            dirty.to_string(),
            format!("{dirty} 个文件未提交"),
            branch.clone(),
        ));
    }
    let title = match (repo.behind.max(0), repo.ahead.max(0)) {
        (0, 0) => return items,
        (0, ahead) => format!("{ahead} 个提交待推送"),
        (behind, 0) => format!("{behind} 个提交待拉取"),
        (behind, ahead) => format!("待拉取 {behind},待推送 {ahead}"),
    };
    items.push(item(
        "sync",
        InboxGroup::Local,
        InboxAction::Sync,
        format!("{}:{}", repo.behind, repo.ahead),
        title,
        branch,
    ));
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use lilia_github_contracts::inbox::{InboxChecks, InboxElsewhere, InboxMark};
    use serde_json::{json, Value};

    const NOW: i64 = 1_000 * DAY;

    fn pull(number: u64) -> InboxPullRequest {
        InboxPullRequest {
            number,
            title: "标题".into(),
            author: "me".into(),
            author_is_bot: false,
            viewer_is_author: true,
            draft: false,
            head_branch: format!("fix-{number}"),
            base_branch: "main".into(),
            head_sha: "a".into(),
            head_committed_at: NOW - 7_200,
            created_at: NOW - DAY,
            updated_at: NOW - 3_600,
            mergeability: InboxMergeability::Mergeable,
            merge_block: None,
            checks: InboxChecks {
                passed: 3,
                ..InboxChecks::default()
            },
            unresolved_threads: 0,
            review_decision: None,
            answered: false,
        }
    }

    fn by_other(number: u64) -> InboxPullRequest {
        InboxPullRequest {
            author: "guest".into(),
            viewer_is_author: false,
            ..pull(number)
        }
    }

    fn remote(pull_requests: Vec<InboxPullRequest>) -> InboxRemote {
        InboxRemote {
            login: "me".into(),
            checked_at: NOW,
            repositories: vec![InboxRepository {
                full_name: "me/app".into(),
                canonical_name: "Me/App".into(),
                default_branch: "main".into(),
                viewer_can_write: true,
                viewer_can_administer: true,
                runs: Vec::new(),
                pull_requests,
                issues: Vec::new(),
            }],
            review_requests: Vec::new(),
            assigned_issues: Vec::new(),
            failures: Vec::new(),
        }
    }

    fn only(pull: InboxPullRequest, state: &InboxState) -> Option<(InboxGroup, InboxAction)> {
        let items = build(&[], Some(&remote(vec![pull])), state, NOW);
        assert!(items.len() <= 1);
        items.first().map(|item| (item.group, item.action))
    }

    fn repo(patch: Value) -> RepoSummary {
        let mut value = json!({
            "id": "app", "name": "app", "path": "app", "relativePath": "app",
            "currentBranch": "main", "ahead": 0, "behind": 0,
            "stagedCount": 0, "unstagedCount": 0, "untrackedCount": 0, "conflictCount": 0,
            "lastCommitAt": 10, "worktree": { "role": "main", "sharedRepoKey": "app" }
        });
        value
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn my_pull_request_is_filed_under_its_first_obstacle() {
        let state = InboxState::default();
        let mut subject = pull(1);
        subject.mergeability = InboxMergeability::Conflicting;
        subject.checks.failed = 1;
        subject.checks.running = 1;
        subject.unresolved_threads = 2;
        let action = |action| Some((InboxGroup::Action, action));
        let waiting = Some((InboxGroup::Active, InboxAction::ViewProgress));
        assert_eq!(
            only(subject.clone(), &state),
            action(InboxAction::ResolvePullConflict)
        );
        subject.mergeability = InboxMergeability::Unknown;
        assert_eq!(
            only(subject.clone(), &state),
            action(InboxAction::ViewFailure)
        );
        subject.checks.failed = 0;
        assert_eq!(
            only(subject.clone(), &state),
            action(InboxAction::ViewThreads)
        );
        subject.unresolved_threads = 0;
        assert_eq!(only(subject.clone(), &state), waiting);
        subject.checks.running = 0;
        assert_eq!(only(subject.clone(), &state), waiting);
        subject.mergeability = InboxMergeability::Mergeable;
        subject.review_decision = Some(InboxReviewDecision::ReviewRequired);
        assert_eq!(only(subject.clone(), &state), waiting);
        subject.review_decision = None;
        subject.merge_block = Some(InboxMergeBlock::Protection);
        assert_eq!(only(subject.clone(), &state), waiting);
        subject.merge_block = Some(InboxMergeBlock::Behind);
        assert_eq!(
            only(subject.clone(), &state),
            action(InboxAction::UpdateBranch)
        );
        subject.merge_block = None;
        assert_eq!(only(subject.clone(), &state), action(InboxAction::Merge));
        subject.checks = InboxChecks::default();
        assert_eq!(only(subject.clone(), &state), action(InboxAction::Merge));
        subject.updated_at = NOW - 10;
        assert_eq!(only(subject.clone(), &state), waiting);
        subject.draft = true;
        assert_eq!(only(subject, &state), None);
    }

    #[test]
    fn only_someone_with_write_access_is_offered_the_merge() {
        let mut upstream = remote(vec![pull(1)]);
        upstream.repositories[0].viewer_can_write = false;
        assert!(build(&[], Some(&upstream), &InboxState::default(), NOW).is_empty());
        let bot = InboxPullRequest {
            author: "dependabot".into(),
            author_is_bot: true,
            ..by_other(2)
        };
        upstream.repositories[0].pull_requests = vec![bot];
        upstream.repositories[0].viewer_can_administer = false;
        assert!(build(&[], Some(&upstream), &InboxState::default(), NOW).is_empty());
        upstream.repositories[0].viewer_can_write = true;
        let items = build(&[], Some(&upstream), &InboxState::default(), NOW);
        assert_eq!(items[0].action, InboxAction::Merge);
        assert!(items[0].dependency_update);
    }

    #[test]
    fn a_requested_review_is_listed_once_and_outranks_a_reply() {
        let mut remote = remote(vec![by_other(1), by_other(2)]);
        for (repo, number) in [("me/app", 1), ("team/lib", 9)] {
            remote.review_requests.push(InboxElsewhere {
                repo_full_name: repo.into(),
                entry: by_other(number),
            });
        }
        let items = build(&[], Some(&remote), &InboxState::default(), NOW);
        let mut found: Vec<_> = items
            .iter()
            .map(|item| (item.repository.as_str(), item.action))
            .collect();
        found.sort_by_key(|(repo, action)| (*repo, *action as u8));
        assert_eq!(
            found,
            [
                ("me/app", InboxAction::Review),
                ("me/app", InboxAction::Reply),
                ("team/lib", InboxAction::Review),
            ]
        );
    }

    #[test]
    fn answered_or_old_contributions_do_not_ask_for_a_reply() {
        let state = InboxState::default();
        let mut subject = by_other(1);
        assert_eq!(
            only(subject.clone(), &state),
            Some((InboxGroup::Action, InboxAction::Reply))
        );
        subject.answered = true;
        assert_eq!(only(subject.clone(), &state), None);
        subject.answered = false;
        subject.created_at = NOW - REPLY_WINDOW;
        assert_eq!(only(subject, &state), None);
    }

    #[test]
    fn a_handed_off_pull_request_returns_with_new_commits_or_after_a_day() {
        let mut state = InboxState::default();
        state.handoffs.push(InboxHandoff {
            id: "h".into(),
            head_sha: None,
            repo_full_name: "Me/App".into(),
            branch: "fix-1".into(),
            pull_number: None,
            run_id: Some(5),
            created_at: NOW - 3_600,
        });
        let mut subject = pull(1);
        subject.checks.failed = 1;
        assert_eq!(
            only(subject.clone(), &state),
            Some((InboxGroup::Active, InboxAction::ViewProgress))
        );
        let failure = Some((InboxGroup::Action, InboxAction::ViewFailure));
        let mut pushed = subject.clone();
        pushed.head_committed_at = NOW - 60;
        assert_eq!(only(pushed.clone(), &state), failure);
        // 有新提交时带着那次任务一起回来。
        let result = |pull| {
            let items = build(&[], Some(&remote(vec![pull])), &state, NOW);
            items[0].handoff.as_ref().map(|handoff| handoff.id.clone())
        };
        assert_eq!(result(pushed), Some("h".to_owned()));
        assert_eq!(result(subject.clone()), None);
        state.handoffs[0].created_at = NOW - HANDOFF_WINDOW;
        subject.head_committed_at = NOW - 2 * DAY;
        assert_eq!(only(subject, &state), failure);
    }

    #[test]
    fn a_marked_item_returns_when_it_changes_or_its_time_comes() {
        let hidden = |pull: InboxPullRequest, until, now| {
            let subject = build(
                &[],
                Some(&remote(vec![super::tests::pull(1)])),
                &InboxState::default(),
                NOW,
            )
            .remove(0);
            let mark = InboxMark {
                version: subject.version,
                until,
                marked_at: NOW,
            };
            let state = InboxState {
                marks: [(subject.id, mark)].into(),
                handoffs: Vec::new(),
            };
            build(&[], Some(&remote(vec![pull])), &state, now)[0].hidden
        };
        assert!(hidden(pull(1), None, NOW));
        assert!(hidden(pull(1), Some(NOW + 60), NOW));
        assert!(!hidden(pull(1), Some(NOW + 60), NOW + 60));
        let mut failed = pull(1);
        failed.checks.failed = 1;
        assert!(!hidden(failed, None, NOW));
    }

    #[test]
    fn a_conflict_hides_lesser_local_state() {
        let conflicted = repo(json!({ "conflictCount": 1, "unstagedCount": 3, "ahead": 2 }));
        let resolved = repo(json!({ "id": "b", "conflictOperation": "merge" }));
        let dirty = repo(json!({ "id": "c", "unstagedCount": 2, "behind": 1 }));
        let items = build(
            &[dirty, conflicted, resolved],
            None,
            &InboxState::default(),
            NOW,
        );
        assert_eq!(
            items.iter().map(|item| item.action).collect::<Vec<_>>(),
            [
                InboxAction::ResolveLocalConflict,
                InboxAction::ResolveLocalConflict,
                InboxAction::Commit,
                InboxAction::Sync
            ]
        );
    }
}
