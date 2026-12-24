//! PR 在本地的检出位置,以及合并之后的收尾。

use serde::{Deserialize, Serialize};

/// 一个 PR 目前在本地的情况。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullCheckoutState {
    pub checkout: Option<PullCheckout>,
    pub repository: Option<PullCheckoutRepository>,
}

/// 已经检出了 PR 分支的目录。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullCheckout {
    pub path: String,
    /// 应用为这个 PR 单独准备的目录,不是用户自己的仓库。
    pub separate: bool,
    /// GitHub 上有更新的提交。
    pub outdated: bool,
}

/// 用户自己的本地仓库。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullCheckoutRepository {
    pub repo_id: String,
    pub name: String,
    pub branch: Option<String>,
    pub dirty: usize,
    /// 有冲突或没有完成的合并、变基,此时不能切换分支。
    pub conflicted: bool,
    pub has_head: bool,
    pub has_base: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PullCheckoutMode {
    /// 在用户的仓库里切换分支。
    Switch,
    /// 先把改动存为储藏,再切换。
    Stash,
    /// 单独的目录,不动用户的仓库。
    Separate,
}

/// 可以在里面工作的目录,交给 LiliaCode 时使用。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutPlace {
    pub path: String,
    pub branch: String,
    pub remote_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullMergeRequest {
    pub method: String,
    pub sha: Option<String>,
    pub delete_branch: bool,
    pub update_base: bool,
}

/// 批量合并里一个 PR 的结果。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PullMergeAttempt {
    Merged,
    Skipped { conflict: bool, reason: String },
}
