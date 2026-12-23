//! 收件箱:把本地仓库状态与 GitHub 事项合成一份按处理顺序排好的清单。

use std::collections::HashSet;

use lilia_github_contracts::home_attention::{
    GitHubHomeAttentionPullRequestReason, GitHubHomeAttentionResult,
};
use lilia_github_contracts::workspace::{
    GitHubAccountIssueItem, GitHubActionNotification, GitHubWorkflowRun, RepoConflictOperation,
    RepoSummary,
};

use crate::format::parse_github_time;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    /// 现在就挡着别人或挡着自己。
    Attention,
    /// 今天可以推进。
    Today,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Danger,
    Warning,
    Neutral,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Conflict,
    Changes,
    Sync,
    Review,
    PullRequest,
    Issue,
    Workflow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Changes {
        repo_id: String,
    },
    PullRequest {
        full_name: String,
        number: u64,
    },
    Issue {
        full_name: String,
        number: u64,
    },
    Workflow {
        full_name: String,
        run_id: Option<u64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub bucket: Bucket,
    pub tone: Tone,
    pub title: String,
    pub reason: String,
    pub repository: String,
    pub timestamp: i64,
    pub target: Target,
    priority: u16,
}

#[derive(Default)]
pub struct Sources<'a> {
    pub repos: &'a [RepoSummary],
    pub attention: Option<&'a GitHubHomeAttentionResult>,
    pub account_items: &'a [GitHubAccountIssueItem],
    pub notifications: &'a [GitHubActionNotification],
}

pub fn dirty_count(repo: &RepoSummary) -> usize {
    repo.staged_count + repo.unstaged_count + repo.untracked_count
}

pub fn conflict_pending(repo: &RepoSummary) -> bool {
    repo.conflict_count > 0 || repo.conflict_operation != RepoConflictOperation::None
}

pub fn run_active(run: &GitHubWorkflowRun) -> bool {
    matches!(
        run.status.as_str(),
        "queued" | "in_progress" | "waiting" | "pending" | "requested"
    )
}

fn run_failed(run: &GitHubWorkflowRun) -> bool {
    matches!(
        run.conclusion.as_deref(),
        Some("failure" | "timed_out" | "startup_failure" | "action_required")
    )
}

/// 每个事项只出现一次:同一个 PR 或运行从多个来源拿到时,保留信息最具体的那份。
pub fn build(sources: &Sources<'_>) -> Vec<Item> {
    let mut items = Vec::new();
    for repo in sources.repos {
        local_items(repo, &mut items);
    }

    let mut pull_requests = HashSet::new();
    let mut runs = HashSet::new();
    if let Some(attention) = sources.attention {
        for entry in &attention.pending_pull_requests.items {
            let pull = &entry.pull_request;
            if pull.state != "open" || pull.merged || pull.draft {
                continue;
            }
            pull_requests.insert((entry.repo_full_name.clone(), pull.number));
            let review = entry
                .reasons
                .contains(&GitHubHomeAttentionPullRequestReason::ReviewRequested);
            items.push(Item {
                id: format!("pull:{}#{}", entry.repo_full_name, pull.number),
                kind: if review {
                    Kind::Review
                } else {
                    Kind::PullRequest
                },
                bucket: Bucket::Attention,
                tone: if review { Tone::Warning } else { Tone::Neutral },
                title: pull.title.clone(),
                reason: if review {
                    "等你审查"
                } else {
                    "已分配给你"
                }
                .to_owned(),
                repository: entry.repo_full_name.clone(),
                timestamp: parse_github_time(&pull.updated_at).unwrap_or_default(),
                target: Target::PullRequest {
                    full_name: entry.repo_full_name.clone(),
                    number: pull.number,
                },
                priority: if review { 470 } else { 400 },
            });
        }
        for entry in &attention.workflow_runs.items {
            let run = &entry.run;
            runs.insert(run.id);
            let (reason, tone, priority) = if run_active(run) {
                ("运行中", Tone::Neutral, 475)
            } else if run_failed(run) {
                ("运行失败", Tone::Danger, 480)
            } else {
                continue;
            };
            items.push(Item {
                id: format!("run:{}", run.id),
                kind: Kind::Workflow,
                bucket: if tone == Tone::Danger {
                    Bucket::Attention
                } else {
                    Bucket::Today
                },
                tone,
                title: if run.display_title.is_empty() {
                    run.name.clone()
                } else {
                    run.display_title.clone()
                },
                reason: format!("{} · {}", run.branch, reason),
                repository: entry.repo_full_name.clone(),
                timestamp: parse_github_time(&run.updated_at).unwrap_or_default(),
                target: Target::Workflow {
                    full_name: entry.repo_full_name.clone(),
                    run_id: Some(run.id),
                },
                priority,
            });
        }
    }

    for notification in sources.notifications {
        let run_id = notification_run_id(notification);
        if run_id.is_some_and(|id| runs.contains(&id)) {
            continue;
        }
        items.push(Item {
            id: format!("notification:{}", notification.id),
            kind: Kind::Workflow,
            bucket: Bucket::Attention,
            tone: Tone::Warning,
            title: notification.title.clone(),
            reason: "Actions 通知".to_owned(),
            repository: notification.repo_full_name.clone(),
            timestamp: parse_github_time(&notification.updated_at).unwrap_or_default(),
            target: Target::Workflow {
                full_name: notification.repo_full_name.clone(),
                run_id,
            },
            priority: 450,
        });
    }

    for entry in sources.account_items {
        let issue = &entry.issue;
        if issue.state != "open"
            || pull_requests.contains(&(entry.repo_full_name.clone(), issue.number))
        {
            continue;
        }
        let full_name = entry.repo_full_name.clone();
        items.push(Item {
            id: format!(
                "{}:{full_name}#{}",
                if entry.pull_request { "pull" } else { "issue" },
                issue.number
            ),
            kind: if entry.pull_request {
                Kind::PullRequest
            } else {
                Kind::Issue
            },
            bucket: Bucket::Today,
            tone: Tone::Neutral,
            title: issue.title.clone(),
            reason: if entry.pull_request {
                "开放的 PR"
            } else {
                "开放的 Issue"
            }
            .to_owned(),
            repository: full_name.clone(),
            timestamp: parse_github_time(&issue.updated_at).unwrap_or_default(),
            target: if entry.pull_request {
                Target::PullRequest {
                    full_name,
                    number: issue.number,
                }
            } else {
                Target::Issue {
                    full_name,
                    number: issue.number,
                }
            },
            priority: if entry.pull_request { 320 } else { 260 },
        });
    }

    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.id.clone()));
    items.sort_by(|left, right| {
        right
            .priority
            .cmp(&left.priority)
            .then(right.timestamp.cmp(&left.timestamp))
            .then_with(|| left.id.cmp(&right.id))
    });
    items
}

fn local_items(repo: &RepoSummary, items: &mut Vec<Item>) {
    let item = |suffix: &str, kind, bucket, tone, title: String, reason: String, priority| Item {
        id: format!("{suffix}:{}", repo.id),
        kind,
        bucket,
        tone,
        title,
        reason,
        repository: repo
            .github_full_name
            .clone()
            .unwrap_or_else(|| repo.name.clone()),
        timestamp: repo.last_commit_at.unwrap_or_default(),
        target: Target::Changes {
            repo_id: repo.id.clone(),
        },
        priority,
    };
    let dirty = dirty_count(repo);
    if repo.conflict_count > 0 {
        items.push(item(
            "conflict",
            Kind::Conflict,
            Bucket::Attention,
            Tone::Danger,
            format!("{} 个文件有冲突", repo.conflict_count),
            "解决后才能继续同步".to_owned(),
            500,
        ));
        return;
    }
    if repo.conflict_operation != RepoConflictOperation::None {
        items.push(item(
            "conflict",
            Kind::Conflict,
            Bucket::Attention,
            Tone::Danger,
            "冲突已解决,等待继续".to_owned(),
            "继续或中止当前操作".to_owned(),
            500,
        ));
        return;
    }
    if dirty > 0 {
        items.push(item(
            "changes",
            Kind::Changes,
            Bucket::Today,
            Tone::Neutral,
            format!("{dirty} 个文件未提交"),
            repo.current_branch
                .clone()
                .unwrap_or_else(|| "游离 HEAD".to_owned()),
            380,
        ));
    }
    if repo.ahead > 0 || repo.behind > 0 {
        let title = match (repo.behind, repo.ahead) {
            (0, ahead) => format!("{ahead} 个提交待推送"),
            (behind, 0) => format!("{behind} 个提交待拉取"),
            (behind, ahead) => format!("待拉取 {behind},待推送 {ahead}"),
        };
        items.push(item(
            "sync",
            Kind::Sync,
            Bucket::Today,
            Tone::Neutral,
            title,
            repo.current_branch.clone().unwrap_or_default(),
            180,
        ));
    }
}

fn notification_run_id(notification: &GitHubActionNotification) -> Option<u64> {
    let url = notification
        .subject_url
        .as_deref()
        .or(notification.latest_comment_url.as_deref())?;
    url.split("/actions/runs/")
        .nth(1)?
        .split('/')
        .next()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn repo(name: &str, patch: Value) -> RepoSummary {
        let mut value = json!({
            "id": name, "name": name, "path": name, "relativePath": name,
            "currentBranch": "main", "ahead": 0, "behind": 0,
            "stagedCount": 0, "unstagedCount": 0, "untrackedCount": 0, "conflictCount": 0,
            "lastCommitAt": 10, "languageStats": [], "languageStatsUpdatedAt": 0,
            "remoteBranchStates": [], "remotesNeedingPull": 0, "remotesNeedingPush": 0,
            "conflictOperation": "none",
            "worktree": { "role": "main", "sharedRepoKey": name }
        });
        value
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        serde_json::from_value(value).unwrap()
    }

    fn issue(name: &str, number: u64, pull_request: bool) -> GitHubAccountIssueItem {
        serde_json::from_value(json!({
            "repoFullName": name, "pullRequest": pull_request,
            "issue": {
                "number": number, "title": "标题", "state": "open", "labels": [], "assignees": [],
                "comments": 0, "htmlUrl": "", "projectItems": [], "developmentItems": [],
                "updatedAt": "2026-01-02T00:00:00Z", "createdAt": "2026-01-01T00:00:00Z"
            }
        }))
        .unwrap()
    }

    fn attention() -> GitHubHomeAttentionResult {
        let section = |items: Value| {
            json!({ "items": items, "failures": [], "truncated": false,
                "requestedRepositoryCount": 1, "successfulRepositoryCount": 1 })
        };
        serde_json::from_value(json!({
            "pendingPullRequests": section(json!([{
                "repoFullName": "me/app", "reasons": ["review_requested", "assigned"],
                "pullRequest": {
                    "number": 7, "title": "修复登录", "state": "open", "draft": false, "labels": [],
                    "assignees": [], "comments": 0, "projectItems": [], "reviewers": [],
                    "developmentItems": [], "htmlUrl": "", "updatedAt": "2026-01-02T00:00:00Z",
                    "createdAt": "2026-01-01T00:00:00Z", "author": "a", "baseBranch": "main",
                    "headBranch": "fix", "merged": false
                }
            }])),
            "workflowRuns": section(json!([{
                "repoFullName": "me/app",
                "run": {
                    "id": 99, "name": "CI", "displayTitle": "构建", "status": "completed",
                    "conclusion": "failure", "branch": "main", "event": "push", "htmlUrl": "",
                    "createdAt": "2026-01-01T00:00:00Z", "updatedAt": "2026-01-02T00:00:00Z"
                }
            }]))
        }))
        .unwrap()
    }

    #[test]
    fn blocking_work_comes_first_and_conflicts_hide_lesser_local_state() {
        let repos = [
            repo("b", json!({ "unstagedCount": 2, "behind": 1 })),
            repo(
                "a",
                json!({ "conflictCount": 1, "unstagedCount": 3, "ahead": 2 }),
            ),
        ];
        let attention = attention();
        let items = build(&Sources {
            repos: &repos,
            attention: Some(&attention),
            ..Sources::default()
        });
        let order: Vec<_> = items.iter().map(|item| item.kind).collect();
        assert_eq!(
            order,
            [
                Kind::Conflict,
                Kind::Workflow,
                Kind::Review,
                Kind::Changes,
                Kind::Sync
            ]
        );
        assert!(
            items[..3]
                .iter()
                .all(|item| item.bucket == Bucket::Attention)
        );
        assert!(items[3..].iter().all(|item| item.bucket == Bucket::Today));
    }

    #[test]
    fn the_same_pull_request_or_run_is_listed_once() {
        let attention = attention();
        let account_items = [issue("me/app", 7, true), issue("me/app", 8, false)];
        let notifications: Vec<GitHubActionNotification> = serde_json::from_value(json!([
            { "id": "1", "repoFullName": "me/app", "title": "CI", "reason": "ci_activity",
              "subjectType": "CheckSuite", "unread": true, "updatedAt": "2026-01-02T00:00:00Z",
              "subjectUrl": "https://api.github.com/repos/me/app/actions/runs/99/attempts/1" }
        ]))
        .unwrap();
        let items = build(&Sources {
            attention: Some(&attention),
            account_items: &account_items,
            notifications: &notifications,
            ..Sources::default()
        });
        assert_eq!(
            items.iter().map(|item| item.kind).collect::<Vec<_>>(),
            [Kind::Workflow, Kind::Review, Kind::Issue]
        );
    }

    #[test]
    fn a_resolved_merge_still_waits_to_be_finished() {
        let repos = [repo("a", json!({ "conflictOperation": "merge" }))];
        let items = build(&Sources {
            repos: &repos,
            ..Sources::default()
        });
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].bucket, Bucket::Attention);
    }
}
