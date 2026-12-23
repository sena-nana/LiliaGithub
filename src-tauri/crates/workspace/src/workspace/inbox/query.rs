//! 收件箱的 GraphQL 查询与返回值解析。

use std::collections::HashMap;

use lilia_github_contracts::inbox::{
    InboxChecks, InboxElsewhere, InboxFailure, InboxIssue, InboxMergeBlock, InboxMergeability,
    InboxPullRequest, InboxRepository, InboxReviewDecision, InboxRun, InboxRunState,
};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::workspace::github::parse_github_datetime;

/// 更早的失败不再提醒。
pub(super) const RUN_WINDOW: i64 = 30 * 86_400;
const PULL_LIMIT: usize = 50;

const FRAGMENTS: &str = r#"
fragment PullFields on PullRequest {
  number title isDraft createdAt updatedAt headRefName baseRefName headRefOid
  viewerDidAuthor mergeable mergeStateStatus reviewDecision
  author { __typename login }
  viewerLatestReview { state }
  comments(last: 20) { nodes { viewerDidAuthor authorAssociation author { login } } }
  reviewThreads(first: 100) { nodes { isResolved } }
  commits(last: 1) { nodes { commit {
    committedDate
    statusCheckRollup { state contexts(first: 1) {
      checkRunCountsByState { state count }
      statusContextCountsByState { state count }
    } }
  } } }
}
fragment IssueFields on Issue {
  number title createdAt updatedAt viewerDidAuthor
  author { __typename login }
  comments(last: 20) { nodes { viewerDidAuthor authorAssociation author { login } } }
}
"#;

const REPOSITORY_FIELDS: &str = r#"
  nameWithOwner viewerPermission viewerCanAdminister
  defaultBranchRef { name target { ... on Commit { history(first: 10) { nodes {
    checkSuites(last: 30) { nodes {
      status conclusion updatedAt
      branch { name }
      workflowRun { databaseId event createdAt workflow { databaseId name } }
    } }
  } } } } }
  pullRequests(states: OPEN, first: 50, orderBy: { field: UPDATED_AT, direction: DESC }) {
    totalCount nodes { ...PullFields }
  }
  issues(states: OPEN, first: 30, orderBy: { field: CREATED_AT, direction: DESC }) {
    nodes { ...IssueFields }
  }
"#;

pub(super) fn repositories_request(names: &[String]) -> Value {
    let mut variables = Map::new();
    let mut parameters = Vec::new();
    let mut fields = String::new();
    for (index, name) in names.iter().enumerate() {
        let (owner, repo) = name.split_once('/').unwrap_or((name, ""));
        parameters.push(format!("$o{index}: String!, $n{index}: String!"));
        fields.push_str(&format!(
            "r{index}: repository(owner: $o{index}, name: $n{index}) {{ {REPOSITORY_FIELDS} }}\n"
        ));
        variables.insert(format!("o{index}"), json!(owner));
        variables.insert(format!("n{index}"), json!(repo));
    }
    json!({
        "query": format!("query InboxRepositories({}) {{ {fields} }}{FRAGMENTS}", parameters.join(", ")),
        "variables": variables,
    })
}

pub(super) fn personal_request() -> Value {
    json!({ "query": format!(r#"query InboxPersonal {{
  reviews: search(type: ISSUE, first: 50, query: "is:open is:pr archived:false review-requested:@me") {{
    nodes {{ ... on PullRequest {{ repository {{ nameWithOwner }} ...PullFields }} }}
  }}
  assigned: search(type: ISSUE, first: 50, query: "is:open is:issue archived:false assignee:@me sort:updated-desc") {{
    nodes {{ ... on Issue {{ repository {{ nameWithOwner }} ...IssueFields }} }}
  }}
}}{FRAGMENTS}"#) })
}

#[derive(Deserialize)]
pub(super) struct Response {
    #[serde(default)]
    data: Option<HashMap<String, Value>>,
    #[serde(default)]
    errors: Vec<ResponseError>,
}

#[derive(Deserialize)]
struct ResponseError {
    #[serde(default)]
    message: String,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    path: Vec<Value>,
}

impl Response {
    fn into_data(self) -> Result<(HashMap<String, Value>, Vec<ResponseError>), String> {
        if self
            .errors
            .iter()
            .any(|error| error.kind.as_deref() == Some("RATE_LIMITED"))
        {
            return Err("github_rate_limited：GitHub 请求过于频繁，请稍后重试".to_owned());
        }
        match self.data {
            Some(data) => Ok((data, self.errors)),
            None => Err(self
                .errors
                .into_iter()
                .next()
                .map_or_else(|| "GitHub 没有返回数据".to_owned(), |error| error.message)),
        }
    }
}

#[derive(Default)]
pub(super) struct Parsed {
    pub repositories: Vec<InboxRepository>,
    pub failures: Vec<InboxFailure>,
    /// 查询过重或 GitHub 暂时出错,单独再读可能成功。
    pub retry: Vec<InboxFailure>,
}

/// 有任何字段读取失败的仓库都算失败:缺了检查结果的 PR 看起来会像可以合并。
pub(super) fn parse_repositories(
    names: &[String],
    response: Response,
    now: i64,
) -> Result<Parsed, String> {
    let (mut data, errors) = response.into_data()?;
    // 说不清属于哪个仓库的错误,可能让任何一个仓库缺数据。
    if let Some(error) = errors.iter().find(|error| error.path.is_empty()) {
        return Err(error.message.clone());
    }
    let mut repositories = Vec::new();
    let mut failures = Vec::new();
    let mut retry = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let alias = format!("r{index}");
        let error = errors
            .iter()
            .find(|error| error.path.first().and_then(Value::as_str) == Some(alias.as_str()));
        let mut fail = |message: String| {
            failures.push(InboxFailure {
                repo_full_name: name.clone(),
                message,
            });
        };
        if let Some(error) = error {
            match error.kind.as_deref() {
                Some("NOT_FOUND") => fail("仓库不存在或没有访问权限".to_owned()),
                Some("FORBIDDEN") => fail(error.message.clone()),
                _ => retry.push(InboxFailure {
                    repo_full_name: name.clone(),
                    message: error.message.clone(),
                }),
            }
            continue;
        }
        let parsed = data
            .remove(&alias)
            .and_then(|value| serde_json::from_value::<RepositoryNode>(value).ok());
        let Some(node) = parsed else {
            fail("GitHub 返回的数据无法识别".to_owned());
            continue;
        };
        if node.pull_requests.total_count > PULL_LIMIT {
            fail(format!(
                "有 {} 个开放的 PR,只读取了最近更新的 {PULL_LIMIT} 个",
                node.pull_requests.total_count
            ));
        }
        repositories.push(node.into_repository(name, now));
    }
    Ok(Parsed {
        repositories,
        failures,
        retry,
    })
}

pub(super) type Personal = (
    Vec<InboxElsewhere<InboxPullRequest>>,
    Vec<InboxElsewhere<InboxIssue>>,
);

pub(super) fn parse_personal(response: Response) -> Result<Personal, String> {
    let (mut data, errors) = response.into_data()?;
    let mut nodes = |alias: &str| {
        data.remove(alias)
            .and_then(|value| serde_json::from_value::<Nodes<Value>>(value).ok())
            .map(|nodes| nodes.into_iter().collect::<Vec<_>>())
            .ok_or_else(|| {
                errors.first().map_or_else(
                    || "GitHub 返回的数据无法识别".to_owned(),
                    |error| error.message.clone(),
                )
            })
    };
    // 无权访问的组织会让个别条目为空,其余的仍然有效。
    let reviews = nodes("reviews")?
        .into_iter()
        .filter_map(elsewhere::<PullNode>)
        .map(|(repo_full_name, node)| InboxElsewhere {
            repo_full_name,
            entry: node.into_pull(),
        })
        .collect();
    let assigned = nodes("assigned")?
        .into_iter()
        .filter_map(elsewhere::<IssueNode>)
        .map(|(repo_full_name, node)| InboxElsewhere {
            repo_full_name,
            entry: node.into_issue(),
        })
        .collect();
    Ok((reviews, assigned))
}

fn elsewhere<T: for<'de> Deserialize<'de>>(value: Value) -> Option<(String, T)> {
    let name = value
        .pointer("/repository/nameWithOwner")?
        .as_str()?
        .to_owned();
    Some((name, serde_json::from_value(value).ok()?))
}

// ---- 返回值 ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Nodes<T> {
    #[serde(default)]
    total_count: usize,
    #[serde(default = "Vec::new")]
    nodes: Vec<Option<T>>,
}

impl<T> Nodes<T> {
    fn into_iter(self) -> impl Iterator<Item = T> {
        self.nodes.into_iter().flatten()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepositoryNode {
    name_with_owner: String,
    viewer_permission: Option<String>,
    viewer_can_administer: bool,
    default_branch_ref: Option<BranchNode>,
    pull_requests: Nodes<PullNode>,
    issues: Nodes<IssueNode>,
}

#[derive(Deserialize)]
struct BranchNode {
    name: String,
    target: Option<TargetNode>,
}

#[derive(Deserialize)]
struct TargetNode {
    history: Option<Nodes<CommitNode>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommitNode {
    check_suites: Option<Nodes<SuiteNode>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SuiteNode {
    status: String,
    conclusion: Option<String>,
    updated_at: String,
    branch: Option<NameNode>,
    workflow_run: Option<RunNode>,
}

#[derive(Deserialize)]
struct NameNode {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunNode {
    database_id: u64,
    event: String,
    created_at: String,
    workflow: WorkflowNode,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkflowNode {
    database_id: u64,
    name: String,
}

#[derive(Deserialize)]
struct AuthorNode {
    #[serde(rename = "__typename", default)]
    kind: String,
    login: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommentNode {
    viewer_did_author: bool,
    author_association: String,
    author: Option<AuthorNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssueNode {
    number: u64,
    title: String,
    created_at: String,
    updated_at: String,
    viewer_did_author: bool,
    author: Option<AuthorNode>,
    comments: Nodes<CommentNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullNode {
    number: u64,
    title: String,
    is_draft: bool,
    created_at: String,
    updated_at: String,
    head_ref_name: String,
    base_ref_name: String,
    head_ref_oid: String,
    viewer_did_author: bool,
    mergeable: String,
    merge_state_status: String,
    review_decision: Option<String>,
    author: Option<AuthorNode>,
    viewer_latest_review: Option<Value>,
    comments: Nodes<CommentNode>,
    review_threads: Nodes<ThreadNode>,
    commits: Nodes<PullCommitNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadNode {
    is_resolved: bool,
}

#[derive(Deserialize)]
struct PullCommitNode {
    commit: HeadCommitNode,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeadCommitNode {
    committed_date: String,
    status_check_rollup: Option<RollupNode>,
}

#[derive(Deserialize)]
struct RollupNode {
    state: String,
    contexts: ContextsNode,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContextsNode {
    check_run_counts_by_state: Option<Vec<CountNode>>,
    status_context_counts_by_state: Option<Vec<CountNode>>,
}

#[derive(Deserialize)]
struct CountNode {
    state: String,
    count: u32,
}

fn seconds(value: &str) -> i64 {
    parse_github_datetime(value).unwrap_or_default()
}

/// 作者账号已删除时显示 GitHub 的占位名。
fn author(node: Option<AuthorNode>) -> (String, bool) {
    node.map_or_else(
        || ("ghost".to_owned(), false),
        |author| (author.login, author.kind == "Bot"),
    )
}

/// 当前用户或其他维护者回复过。作者自己的补充不算。
fn answered(comments: Nodes<CommentNode>, author: &str) -> bool {
    comments.into_iter().any(|comment| {
        comment.viewer_did_author
            || (matches!(
                comment.author_association.as_str(),
                "OWNER" | "MEMBER" | "COLLABORATOR"
            ) && comment
                .author
                .is_some_and(|commenter| commenter.kind != "Bot" && commenter.login != author))
    })
}

impl RepositoryNode {
    fn into_repository(self, name: &str, now: i64) -> InboxRepository {
        let (default_branch, runs) = self
            .default_branch_ref
            .map(|branch| {
                let suites = branch
                    .target
                    .and_then(|target| target.history)
                    .into_iter()
                    .flat_map(Nodes::into_iter)
                    .filter_map(|commit| commit.check_suites)
                    .flat_map(Nodes::into_iter);
                let runs = current_runs(&branch.name, suites, now);
                (branch.name, runs)
            })
            .unwrap_or_default();
        InboxRepository {
            // 沿用工作区里的名字,仓库改名后仍能对上本地目录。
            full_name: name.to_owned(),
            canonical_name: self.name_with_owner,
            default_branch,
            viewer_can_write: matches!(
                self.viewer_permission.as_deref(),
                Some("ADMIN" | "MAINTAIN" | "WRITE")
            ),
            viewer_can_administer: self.viewer_can_administer,
            runs,
            pull_requests: self
                .pull_requests
                .into_iter()
                .map(PullNode::into_pull)
                .collect(),
            issues: self.issues.into_iter().map(IssueNode::into_issue).collect(),
        }
    }
}

/// 取消、跳过和还没开始的运行没有结论,返回空。GraphQL 用大写,REST 用小写。
pub(super) fn run_state(status: &str, conclusion: Option<&str>) -> Option<InboxRunState> {
    let conclusion = conclusion.map(str::to_ascii_uppercase);
    match (status.to_ascii_uppercase().as_str(), conclusion.as_deref()) {
        ("QUEUED" | "IN_PROGRESS", _) => Some(InboxRunState::Running),
        ("COMPLETED", Some("FAILURE" | "TIMED_OUT" | "STARTUP_FAILURE" | "ACTION_REQUIRED")) => {
            Some(InboxRunState::Failed)
        }
        ("COMPLETED", Some("SUCCESS" | "NEUTRAL")) => Some(InboxRunState::Passed),
        _ => None,
    }
}

/// 每个 workflow 在默认分支上的最近一次有效结果。
///
/// 取消、跳过和还没开始的运行不能说明问题已经消失,因此不会盖住之前的失败。
fn current_runs(branch: &str, suites: impl Iterator<Item = SuiteNode>, now: i64) -> Vec<InboxRun> {
    let mut latest = HashMap::<u64, InboxRun>::new();
    for suite in suites {
        let Some(run) = suite.workflow_run else {
            continue;
        };
        // 同一个提交也可能在合并前的分支上跑过。
        if suite.branch.is_none_or(|suite| suite.name != branch)
            || run.event.starts_with("pull_request")
        {
            continue;
        }
        let Some(state) = run_state(&suite.status, suite.conclusion.as_deref()) else {
            continue;
        };
        let created_at = seconds(&run.created_at);
        if latest
            .get(&run.workflow.database_id)
            .is_some_and(|known| (known.created_at, known.id) >= (created_at, run.database_id))
        {
            continue;
        }
        let run = InboxRun {
            id: run.database_id,
            workflow_id: run.workflow.database_id,
            workflow_name: run.workflow.name,
            state,
            created_at,
            updated_at: seconds(&suite.updated_at),
        };
        latest.insert(run.workflow_id, run);
    }
    latest
        .into_values()
        .filter(|run| now - run.created_at < RUN_WINDOW)
        .collect()
}

impl IssueNode {
    fn into_issue(self) -> InboxIssue {
        let (author, author_is_bot) = author(self.author);
        InboxIssue {
            number: self.number,
            title: self.title,
            author_is_bot,
            viewer_is_author: self.viewer_did_author,
            created_at: seconds(&self.created_at),
            updated_at: seconds(&self.updated_at),
            answered: answered(self.comments, &author),
            author,
        }
    }
}

impl PullNode {
    fn into_pull(self) -> InboxPullRequest {
        let (author, author_is_bot) = author(self.author);
        let commit = self.commits.into_iter().next().map(|node| node.commit);
        InboxPullRequest {
            number: self.number,
            title: self.title,
            author_is_bot,
            viewer_is_author: self.viewer_did_author,
            draft: self.is_draft,
            head_branch: self.head_ref_name,
            base_branch: self.base_ref_name,
            head_sha: self.head_ref_oid,
            head_committed_at: commit
                .as_ref()
                .map(|commit| seconds(&commit.committed_date))
                .unwrap_or_default(),
            created_at: seconds(&self.created_at),
            updated_at: seconds(&self.updated_at),
            mergeability: match self.mergeable.as_str() {
                "MERGEABLE" => InboxMergeability::Mergeable,
                "CONFLICTING" => InboxMergeability::Conflicting,
                _ => InboxMergeability::Unknown,
            },
            merge_block: match self.merge_state_status.as_str() {
                "BLOCKED" => Some(InboxMergeBlock::Protection),
                "BEHIND" => Some(InboxMergeBlock::Behind),
                _ => None,
            },
            checks: commit
                .and_then(|commit| commit.status_check_rollup)
                .map(checks)
                .unwrap_or_default(),
            unresolved_threads: self
                .review_threads
                .into_iter()
                .filter(|thread| !thread.is_resolved)
                .count() as u32,
            review_decision: match self.review_decision.as_deref() {
                Some("APPROVED") => Some(InboxReviewDecision::Approved),
                Some("CHANGES_REQUESTED") => Some(InboxReviewDecision::ChangesRequested),
                Some("REVIEW_REQUIRED") => Some(InboxReviewDecision::ReviewRequired),
                _ => None,
            },
            answered: self.viewer_latest_review.is_some() || answered(self.comments, &author),
            author,
        }
    }
}

fn checks(rollup: RollupNode) -> InboxChecks {
    let mut checks = InboxChecks::default();
    let mut cancelled = 0;
    let counts = [
        rollup.contexts.check_run_counts_by_state,
        rollup.contexts.status_context_counts_by_state,
    ];
    for CountNode { state, count } in counts.into_iter().flatten().flatten() {
        match state.as_str() {
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => checks.passed += count,
            "FAILURE" | "ERROR" | "TIMED_OUT" | "STARTUP_FAILURE" | "ACTION_REQUIRED" => {
                checks.failed += count
            }
            "CANCELLED" | "STALE" => cancelled += count,
            _ => checks.running += count,
        }
    }
    // 被取消的检查是否挡住合并,以 GitHub 的汇总为准。
    if checks.failed == 0 && matches!(rollup.state.as_str(), "FAILURE" | "ERROR") {
        checks.failed = cancelled.max(1);
        return checks;
    }
    checks.passed += cancelled;
    // 必需的检查还没有上报时,汇总是等待,计数里却看不到。
    if checks.failed + checks.running == 0 && rollup.state != "SUCCESS" {
        checks.running = 1;
    }
    checks
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_767_225_600; // 2026-01-01

    fn suite(run: u64, workflow: u64, status: &str, conclusion: Option<&str>) -> Value {
        json!({
            "status": status, "conclusion": conclusion, "updatedAt": "2025-12-31T00:00:00Z",
            "branch": { "name": "main" },
            "workflowRun": {
                "databaseId": run, "event": "push",
                "createdAt": format!("2025-12-30T00:00:{run:02}Z"),
                "workflow": { "databaseId": workflow, "name": "CI" }
            }
        })
    }

    fn failing_runs(suites: Vec<Value>) -> Vec<u64> {
        let suites = suites
            .into_iter()
            .map(|value| serde_json::from_value(value).unwrap());
        let mut runs: Vec<_> = current_runs("main", suites, NOW)
            .into_iter()
            .filter(|run| run.state == InboxRunState::Failed)
            .map(|run| run.id)
            .collect();
        runs.sort_unstable();
        runs
    }

    #[test]
    fn only_a_later_result_of_the_same_workflow_clears_a_failure() {
        let failure = || suite(1, 7, "COMPLETED", Some("FAILURE"));
        assert_eq!(failing_runs(vec![failure()]), [1]);
        for (status, conclusion) in [("COMPLETED", Some("SUCCESS")), ("IN_PROGRESS", None)] {
            assert!(failing_runs(vec![suite(2, 7, status, conclusion), failure()]).is_empty());
        }
        for (status, conclusion) in [
            ("COMPLETED", Some("CANCELLED")),
            ("COMPLETED", Some("SKIPPED")),
            ("WAITING", None),
            ("PENDING", None),
        ] {
            assert_eq!(
                failing_runs(vec![suite(2, 7, status, conclusion), failure()]),
                [1]
            );
        }
        assert_eq!(
            failing_runs(vec![suite(2, 8, "COMPLETED", Some("SUCCESS")), failure()]),
            [1]
        );
    }

    #[test]
    fn runs_from_other_branches_and_pull_requests_are_not_the_default_branch() {
        let mut elsewhere = suite(1, 7, "COMPLETED", Some("FAILURE"));
        elsewhere["branch"]["name"] = json!("fix");
        let mut deleted = suite(2, 7, "COMPLETED", Some("FAILURE"));
        deleted["branch"] = Value::Null;
        let mut pull = suite(3, 7, "COMPLETED", Some("FAILURE"));
        pull["workflowRun"]["event"] = json!("pull_request_target");
        assert!(failing_runs(vec![elsewhere, deleted, pull]).is_empty());
    }

    fn rollup(state: &str, runs: Value) -> InboxChecks {
        checks(
            serde_json::from_value(json!({
                "state": state,
                "contexts": { "checkRunCountsByState": runs, "statusContextCountsByState": null }
            }))
            .unwrap(),
        )
    }

    #[test]
    fn cancelled_checks_block_only_when_github_says_so() {
        let counts =
            json!([{ "state": "SUCCESS", "count": 2 }, { "state": "CANCELLED", "count": 1 }]);
        assert_eq!(rollup("FAILURE", counts.clone()).failed, 1);
        assert_eq!(rollup("SUCCESS", counts).failed, 0);
        assert_eq!(
            rollup("PENDING", json!([{ "state": "WAITING", "count": 1 }])).running,
            1
        );
        let passed = json!([{ "state": "SUCCESS", "count": 1 }]);
        assert_eq!(rollup("EXPECTED", passed.clone()).running, 1);
        assert_eq!(rollup("SUCCESS", passed).running, 0);
    }

    fn repository() -> Value {
        json!({
            "nameWithOwner": "me/a", "viewerPermission": "ADMIN", "viewerCanAdminister": true, "defaultBranchRef": null,
            "pullRequests": { "totalCount": 0, "nodes": [] }, "issues": { "nodes": [] }
        })
    }

    #[test]
    fn a_partly_unreadable_repository_is_reported_instead_of_shown() {
        let names = ["me/a", "me/b", "me/c"].map(str::to_owned);
        let response = serde_json::from_value(json!({
            "data": { "r0": repository(), "r1": repository(), "r2": null },
            "errors": [
                { "type": "FORBIDDEN", "message": "no", "path": ["r1", "pullRequests", "nodes", 0, "commits"] },
                { "type": "NOT_FOUND", "message": "gone", "path": ["r2"] }
            ]
        }))
        .unwrap();
        let parsed = parse_repositories(&names, response, NOW).unwrap();
        assert_eq!(parsed.repositories.len(), 1);
        assert_eq!(parsed.repositories[0].full_name, "me/a");
        assert_eq!(
            parsed
                .failures
                .iter()
                .map(|failure| failure.repo_full_name.as_str())
                .collect::<Vec<_>>(),
            ["me/b", "me/c"]
        );
    }

    #[test]
    fn only_a_maintainer_other_than_the_author_counts_as_an_answer() {
        let comment = |login: &str, association: &str, viewer: bool| {
            serde_json::from_value::<Nodes<CommentNode>>(json!({ "nodes": [{
                "viewerDidAuthor": viewer, "authorAssociation": association,
                "author": { "__typename": "User", "login": login }
            }] }))
            .unwrap()
        };
        assert!(answered(comment("me", "NONE", true), "guest"));
        assert!(answered(comment("mate", "MEMBER", false), "guest"));
        assert!(!answered(comment("guest", "MEMBER", false), "guest"));
        assert!(!answered(comment("other", "NONE", false), "guest"));
    }
}
