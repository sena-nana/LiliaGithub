//! 收件箱契约:从 GitHub 读到的事实、用户对事项的标记,以及归类后的事项。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InboxMergeability {
    Mergeable,
    Conflicting,
    /// GitHub 还没有算完。
    Unknown,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InboxReviewDecision {
    Approved,
    ChangesRequested,
    ReviewRequired,
}

/// 检查和审查以外的合并限制。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InboxMergeBlock {
    Protection,
    /// 目标分支有新提交,而规则要求先更新。
    Behind,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxChecks {
    pub passed: u32,
    pub failed: u32,
    pub running: u32,
}

impl InboxChecks {
    pub const fn total(self) -> u32 {
        self.passed + self.failed + self.running
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxPullRequest {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub author_is_bot: bool,
    pub viewer_is_author: bool,
    pub draft: bool,
    pub head_branch: String,
    pub base_branch: String,
    pub head_sha: String,
    /// 最新提交的时间,Unix 秒。
    pub head_committed_at: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub mergeability: InboxMergeability,
    pub merge_block: Option<InboxMergeBlock>,
    pub checks: InboxChecks,
    pub unresolved_threads: u32,
    pub review_decision: Option<InboxReviewDecision>,
    /// 维护者已经评论或审查过。
    pub answered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxIssue {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub author_is_bot: bool,
    pub viewer_is_author: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub answered: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InboxRunState {
    Passed,
    Failed,
    Running,
}

/// 默认分支上某个 workflow 当前的结果。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxRun {
    pub id: u64,
    pub workflow_id: u64,
    pub workflow_name: String,
    pub state: InboxRunState,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxRepository {
    /// 工作区里的名字,来自本地远端地址。
    pub full_name: String,
    /// GitHub 上的正式名字。大小写可能不同,改名后也会不同。
    pub canonical_name: String,
    pub default_branch: String,
    pub viewer_can_write: bool,
    pub viewer_can_administer: bool,
    pub runs: Vec<InboxRun>,
    pub pull_requests: Vec<InboxPullRequest>,
    pub issues: Vec<InboxIssue>,
}

/// 不限于工作区仓库的条目。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxElsewhere<T> {
    pub repo_full_name: String,
    pub entry: T,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxFailure {
    pub repo_full_name: String,
    pub message: String,
}

/// 一次读取的全部结果。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxRemote {
    pub login: String,
    pub checked_at: i64,
    pub repositories: Vec<InboxRepository>,
    pub review_requests: Vec<InboxElsewhere<InboxPullRequest>>,
    pub assigned_issues: Vec<InboxElsewhere<InboxIssue>>,
    pub failures: Vec<InboxFailure>,
}

/// 忽略或稍后提醒。事项的 `version` 变化后标记自动失效。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxMark {
    pub version: String,
    /// 稍后提醒的时间,Unix 秒;为空表示忽略。
    pub until: Option<i64>,
    pub marked_at: i64,
}

/// 最近交给 LiliaCode 的任务。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxHandoff {
    pub id: String,
    pub repo_full_name: String,
    pub branch: String,
    pub pull_number: Option<u64>,
    pub run_id: Option<u64>,
    /// 交出时 PR 的最新提交。
    pub head_sha: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxState {
    pub marks: HashMap<String, InboxMark>,
    pub handoffs: Vec<InboxHandoff>,
}

/// 哪些新事项要弹系统通知。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct InboxNotifications {
    pub enabled: bool,
    /// 单独关闭通知的仓库。
    pub muted: Vec<String>,
}

impl Default for InboxNotifications {
    fn default() -> Self {
        Self {
            enabled: true,
            muted: Vec::new(),
        }
    }
}

impl InboxNotifications {
    pub fn is_muted(&self, full_name: &str) -> bool {
        self.muted
            .iter()
            .any(|muted| muted.eq_ignore_ascii_case(full_name))
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InboxGroup {
    /// 现在就需要处理。
    Action,
    /// 等检查或 LiliaCode。
    Active,
    Local,
    Today,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InboxAction {
    ResolveLocalConflict,
    ViewFailure,
    ResolvePullConflict,
    ViewThreads,
    /// 目标分支有新提交,规则要求先更新 PR 分支。
    UpdateBranch,
    Merge,
    Review,
    Reply,
    ViewProgress,
    Commit,
    Sync,
    Open,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InboxTarget {
    Changes { repo_id: String },
    PullRequest { full_name: String, number: u64 },
    Issue { full_name: String, number: u64 },
    Run { full_name: String, run_id: u64 },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxItem {
    pub id: String,
    pub version: String,
    pub group: InboxGroup,
    pub action: InboxAction,
    pub title: String,
    pub reason: String,
    pub repository: String,
    pub timestamp: i64,
    pub target: InboxTarget,
    pub pull_request: Option<InboxPullRequest>,
    /// 交给 LiliaCode 之后有了新提交的那次任务。
    pub handoff: Option<InboxHandoff>,
    /// 依赖更新机器人开的 PR。
    pub dependency_update: bool,
    /// 用户忽略了它,或还没到提醒时间。
    pub hidden: bool,
}
