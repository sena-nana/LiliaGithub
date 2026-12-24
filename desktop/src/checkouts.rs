//! 检出 PR、合并 PR,以及它们在本地仓库上的收尾。

use lilia_github_contracts::checkouts::{PullCheckoutMode, PullMergeRequest};
use lilia_github_contracts::workspace::GitHubPullRequest;
use lilia_github_workspace::workspace::checkouts;
use nana_ui::runtime::StatusTone;

use crate::state::{App, error_text};

impl App {
    /// 检出 PR。`repo_id` 是用户自己的仓库,切换分支后要重新读取它。
    pub fn check_out(
        self,
        full_name: String,
        pull: GitHubPullRequest,
        mode: PullCheckoutMode,
        repo_id: Option<String>,
    ) {
        self.operate_github(
            "检出",
            move |context| checkouts::pull_checkout(context, full_name, pull, mode),
            move |_| {
                self.overlay.set(None);
                match mode {
                    PullCheckoutMode::Separate => {}
                    PullCheckoutMode::Switch => {
                        self.notify(StatusTone::Success, "已切换到这个分支", "");
                    }
                    PullCheckoutMode::Stash => self.notify(
                        StatusTone::Success,
                        "已切换到这个分支",
                        "原来的改动已存为储藏,可以在「改动」页恢复。",
                    ),
                }
                if let Some(id) = repo_id {
                    self.reload_repo(id);
                }
            },
        );
    }

    pub fn merge_pull(
        self,
        full_name: String,
        pull: GitHubPullRequest,
        request: PullMergeRequest,
        repo_id: Option<String>,
    ) {
        self.operate_github(
            "合并",
            move |context| checkouts::pull_merge(context, full_name, pull, request),
            move |left: Vec<String>| {
                self.overlay.set(None);
                if !left.is_empty() {
                    self.notify(
                        StatusTone::Warning,
                        "已合并,收尾没有全部完成",
                        left.into_iter()
                            .map(error_text)
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                }
                if let Some(id) = repo_id {
                    self.reload_repo(id);
                }
            },
        );
    }
}
