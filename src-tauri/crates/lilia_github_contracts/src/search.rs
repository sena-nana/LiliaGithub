//! 跨仓库搜索。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodeSearch {
    /// 搜索过的本地仓库数。
    pub repositories: usize,
    /// 读不出来的仓库。
    pub failed: Vec<String>,
    pub files: Vec<CodeSearchFile>,
    /// 结果太多,只给出了一部分。
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodeSearchFile {
    pub repo_id: String,
    pub repo_name: String,
    pub path: String,
    pub lines: Vec<CodeSearchLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodeSearchLine {
    pub number: u32,
    pub text: String,
}

/// 文件里某一行附近的内容。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CodeExcerpt {
    /// 当前分支,没有时为空。
    pub branch: Option<String>,
    pub lines: Vec<CodeSearchLine>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IssueSearch {
    pub hits: Vec<IssueSearchHit>,
    /// 有仓库没有搜索成功。
    pub incomplete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IssueSearchHit {
    pub repo_full_name: String,
    pub number: u64,
    pub title: String,
    pub pull_request: bool,
    pub state: IssueSearchState,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IssueSearchState {
    Open,
    Draft,
    Closed,
    Merged,
}
