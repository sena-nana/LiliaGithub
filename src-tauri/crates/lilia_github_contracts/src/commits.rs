//! 按段暂存与修改上次提交。

use serde::{Deserialize, Serialize};

/// 对差异里的一段执行的操作。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RepoHunkAction {
    Stage,
    Unstage,
    /// 从工作目录里去掉这段改动。
    Discard,
}

/// 当前分支上最近的一次提交。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoLastCommit {
    pub hash: String,
    pub short_hash: String,
    pub message: String,
    /// 已经包含这次提交的远端分支,例如 `origin/main`。为空说明还没有推送。
    pub published: Vec<String>,
    /// 推送目标上正好停在这次提交的分支名。只有它能用修改后的提交替换。
    pub replaceable: Option<String>,
}

/// 修改提交之后怎样处理远端。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RepoAmendPush {
    None,
    /// 普通推送,用于还没有推送过的提交。
    Push,
    /// 替换远端上原来的提交。远端有别的新提交时不覆盖。
    Replace,
}
