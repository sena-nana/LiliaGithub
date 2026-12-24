//! 修改上次提交。已经推送的提交只在用户选择时替换远端,并且从不覆盖别人的新提交。

use std::path::Path;

use lilia_github_contracts::commits::{RepoAmendPush, RepoLastCommit};
use lilia_github_contracts::workspace::{
    RepoCommitResult, RepoConflictOperation, RepoRemoteSyncConfig,
};

use crate::runtime::WorkspaceContext as AppHandle;
use crate::workspace::operations::OperationKind;
use crate::workspace::repos::{
    conflict_operation, git_command, git_command_lossy, git_state_file_exists, push_outcome,
    push_to_remotes, remote_target_branch, require_valid_remote_sync_config, run_repo_blocking,
    summarize_repo,
};
use crate::workspace::settings::repo_root_and_path_by_id;

const MOVED: &str = "上次提交已经变化，请重新确认后再修改";

/// 还没有任何提交时返回空。
pub async fn repo_get_last_commit(
    app: AppHandle,
    repo_id: String,
) -> Result<Option<RepoLastCommit>, String> {
    run_repo_blocking(
        app.clone(),
        repo_id.clone(),
        OperationKind::LocalRead,
        "读取上次提交",
        move || {
            let (_, path) = repo_root_and_path_by_id(&app, &repo_id)?;
            check_idle(&path)?;
            // 没有远端或远端设置有误时仍然可以修改本地提交。
            let config = require_valid_remote_sync_config(&app, &repo_id, &path).ok();
            last_commit(&path, config.as_ref())
        },
    )
    .await
}

/// `commit` 是用户看到的那次提交;它已经不是最新的,或者推送状态变了,就不执行。
pub async fn repo_amend_commit(
    app: AppHandle,
    repo_id: String,
    commit: RepoLastCommit,
    message: String,
    push: RepoAmendPush,
) -> Result<RepoCommitResult, String> {
    run_repo_blocking(
        app.clone(),
        repo_id.clone(),
        OperationKind::LocalWrite,
        "修改提交",
        move || {
            let (root, path) = repo_root_and_path_by_id(&app, &repo_id)?;
            let config = require_valid_remote_sync_config(&app, &repo_id, &path);
            amend(&path, config.as_ref().ok(), &commit, &message, push)?;
            let push_result = (push != RepoAmendPush::None).then(|| {
                let pushed = config.and_then(|config| {
                    let old = &commit.hash;
                    push_to_remotes(
                        &app,
                        &path,
                        &config,
                        None,
                        None,
                        false,
                        &|remote, branch| {
                            if push == RepoAmendPush::Replace {
                                replaced(&path, remote, branch, old)
                            } else {
                                Ok(None)
                            }
                        },
                    )
                });
                push_outcome(&root, &path, pushed, "提交已修改，推送已执行")
            });
            Ok(RepoCommitResult {
                summary: summarize_repo(&root, &path),
                push_result,
            })
        },
    )
    .await
}

/// 操作进行到一半时,上次提交不是正在写的那一次。
fn check_idle(path: &Path) -> Result<(), String> {
    if conflict_operation(path) != RepoConflictOperation::None
        || git_state_file_exists(path, "REVERT_HEAD")
    {
        return Err("请先完成或中止正在进行的合并、变基或还原".to_string());
    }
    Ok(())
}

fn last_commit(
    path: &Path,
    config: Option<&RepoRemoteSyncConfig>,
) -> Result<Option<RepoLastCommit>, String> {
    let Some(hash) = git_command_lossy(path, &["rev-parse", "--verify", "--quiet", "HEAD"]) else {
        return Ok(None);
    };
    let details = git_command(
        path,
        &["log", "-1", "--no-show-signature", "--format=%h%n%B"],
        None,
    )?;
    let (short_hash, message) = details.split_once('\n').unwrap_or((&details, ""));
    let published = git_command(
        path,
        &[
            "for-each-ref",
            "--contains",
            &hash,
            "--format=%(if)%(symref)%(then)%(else)%(refname:short)%(end)",
            "refs/remotes",
        ],
        None,
    )?
    .lines()
    .filter(|name| !name.is_empty())
    .map(str::to_string)
    .collect::<Vec<_>>();
    Ok(Some(RepoLastCommit {
        replaceable: config.and_then(|config| replaceable(path, config, &hash)),
        short_hash: short_hash.to_string(),
        message: message.trim().to_string(),
        published,
        hash,
    }))
}

fn tracked(path: &Path, remote: &str, branch: &str) -> Option<String> {
    let name = format!("refs/remotes/{remote}/{branch}");
    git_command_lossy(path, &["rev-parse", "--verify", "--quiet", &name])
}

fn contains(path: &Path, descendant: &str, ancestor: &str) -> bool {
    git_command(
        path,
        &["merge-base", "--is-ancestor", ancestor, descendant],
        None,
    )
    .is_ok()
}

/// 任何一个推送目标上有更新的提交时都不能替换。
fn replaceable(path: &Path, config: &RepoRemoteSyncConfig, head: &str) -> Option<String> {
    let local = git_command_lossy(path, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    let mut found = None;
    for remote in &config.resolved_policy.push_remotes {
        let branch = remote_target_branch(path, remote, &local);
        match tracked(path, remote, &branch) {
            Some(tip) if tip == head => {
                found.get_or_insert(branch);
            }
            Some(tip) if !contains(path, head, &tip) => return None,
            _ => {}
        }
    }
    found
}

/// 推送时远端分支应当停在哪次提交。它之后多出来的提交不属于这次修改,不能丢掉。
fn replaced(path: &Path, remote: &str, branch: &str, old: &str) -> Result<Option<String>, String> {
    match tracked(path, remote, branch) {
        Some(tip) if contains(path, old, &tip) => Ok(Some(tip)),
        Some(_) => Err(format!("{remote}/{branch} 上有新的提交，没有覆盖")),
        None => Ok(None),
    }
}

fn amend(
    path: &Path,
    config: Option<&RepoRemoteSyncConfig>,
    commit: &RepoLastCommit,
    message: &str,
    push: RepoAmendPush,
) -> Result<(), String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("提交说明不能为空".to_string());
    }
    check_idle(path)?;
    let current = last_commit(path, config)?.ok_or(MOVED)?;
    let republished = !current.published.is_empty() && commit.published.is_empty();
    let blocked = push == RepoAmendPush::Replace && current.replaceable.is_none();
    if current.hash != commit.hash || republished || blocked {
        return Err(MOVED.to_string());
    }
    git_command(path, &["commit", "--amend", "-m", message], None)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{
        git_stdout, init_git_repo, run_git, temp_dir, NoopWorkspaceRuntime,
    };
    use lilia_github_contracts::workspace::{RepoRemoteOperationStep, RepoRemoteSyncPolicy};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;

    struct Fixture {
        root: PathBuf,
        repo: PathBuf,
        config: RepoRemoteSyncConfig,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    impl Fixture {
        /// `main` 上有两次提交,都已经推送。
        fn new(name: &str) -> Self {
            let root = temp_dir(name);
            let (repo, bare) = (root.join("repo"), root.join("remote.git"));
            fs::create_dir_all(&bare).unwrap();
            run_git(&bare, &["init", "-q", "--bare"]);
            init_git_repo(&repo);
            run_git(&repo, &["checkout", "-q", "-b", "main"]);
            run_git(&repo, &["remote", "add", "origin", &bare.to_string_lossy()]);
            let fixture = Self {
                root,
                repo,
                config: RepoRemoteSyncConfig {
                    remotes: Vec::new(),
                    policy: None,
                    resolved_policy: RepoRemoteSyncPolicy {
                        primary_remote: "origin".to_string(),
                        pull_remotes: vec!["origin".to_string()],
                        push_remotes: vec!["origin".to_string()],
                    },
                    validation_errors: Vec::new(),
                },
            };
            fixture.commit("one");
            fixture.commit("two");
            run_git(&fixture.repo, &["push", "-q", "-u", "origin", "main"]);
            fixture
        }

        fn commit(&self, name: &str) {
            fs::write(self.repo.join(name), name).unwrap();
            run_git(&self.repo, &["add", "."]);
            run_git(&self.repo, &["commit", "-q", "-m", name]);
        }

        fn last(&self) -> RepoLastCommit {
            last_commit(&self.repo, Some(&self.config))
                .unwrap()
                .unwrap()
        }

        fn amend(&self, commit: &RepoLastCommit, push: RepoAmendPush) -> Result<(), String> {
            amend(&self.repo, Some(&self.config), commit, "新的说明", push)
        }

        fn replace(&self, old: &str) -> Vec<RepoRemoteOperationStep> {
            let app = AppHandle::new(Arc::new(NoopWorkspaceRuntime));
            push_to_remotes(
                &app,
                &self.repo,
                &self.config,
                None,
                None,
                false,
                &|remote, branch| replaced(&self.repo, remote, branch, old),
            )
            .unwrap()
        }

        fn remote_tip(&self) -> String {
            git_stdout(&self.root.join("remote.git"), &["rev-parse", "main"])
        }

        /// 别人在远端添加一次提交,本地还没有抓取。
        fn push_from_elsewhere(&self) -> String {
            let other = self.root.join("other");
            let remote = self.root.join("remote.git");
            run_git(
                &self.root,
                &[
                    "clone",
                    "-q",
                    "-b",
                    "main",
                    &remote.to_string_lossy(),
                    "other",
                ],
            );
            for (key, value) in [("user.name", "t"), ("user.email", "t@example.invalid")] {
                run_git(&other, &["config", key, value]);
            }
            fs::write(other.join("theirs"), "theirs").unwrap();
            run_git(&other, &["add", "."]);
            run_git(&other, &["commit", "-q", "-m", "theirs"]);
            run_git(&other, &["push", "-q"]);
            self.remote_tip()
        }
    }

    #[test]
    fn amending_adds_only_what_is_staged_and_keeps_the_parent() {
        let fixture = Fixture::new("amend-local");
        fixture.commit("three");
        let commit = fixture.last();
        assert_eq!(commit.message, "three");
        assert!(commit.published.is_empty() && commit.replaceable.is_none());
        let parent = git_stdout(&fixture.repo, &["rev-parse", "HEAD~1"]);
        fs::write(fixture.repo.join("staged"), "staged").unwrap();
        run_git(&fixture.repo, &["add", "staged"]);
        fs::write(fixture.repo.join("one"), "未暂存").unwrap();

        fixture.amend(&commit, RepoAmendPush::None).unwrap();
        assert_eq!(
            git_stdout(&fixture.repo, &["log", "-1", "--format=%s"]),
            "新的说明"
        );
        assert_eq!(git_stdout(&fixture.repo, &["rev-parse", "HEAD~1"]), parent);
        assert_eq!(
            git_stdout(&fixture.repo, &["show", "--name-only", "--format=", "HEAD"]),
            "staged\nthree"
        );
        // 同一份说明不能用来改写另一次提交。
        assert!(fixture.amend(&commit, RepoAmendPush::None).is_err());
    }

    #[test]
    fn signatures_and_an_unfinished_revert_do_not_get_mixed_in() {
        let fixture = Fixture::new("amend-revert");
        run_git(&fixture.repo, &["config", "log.showSignature", "true"]);
        let commit = fixture.last();
        assert_eq!(commit.message, "two");
        run_git(&fixture.repo, &["revert", "--no-commit", "HEAD~1"]);
        assert!(fixture.amend(&commit, RepoAmendPush::None).is_err());
        assert_eq!(fixture.last().hash, commit.hash);
    }

    #[test]
    fn a_pushed_commit_is_replaced_only_while_the_remote_still_ends_there() {
        let fixture = Fixture::new("amend-replace");
        let commit = fixture.last();
        assert_eq!(commit.published, ["origin/main"]);
        assert_eq!(commit.replaceable.as_deref(), Some("main"));
        fixture.amend(&commit, RepoAmendPush::Replace).unwrap();
        assert_eq!(fixture.replace(&commit.hash)[0].status, "success");
        assert_eq!(
            fixture.remote_tip(),
            git_stdout(&fixture.repo, &["rev-parse", "HEAD"])
        );

        // 还没有抓取到的新提交由远端拒绝。
        let commit = fixture.last();
        let theirs = fixture.push_from_elsewhere();
        fixture.amend(&commit, RepoAmendPush::Replace).unwrap();
        let refused = fixture.replace(&commit.hash).remove(0);
        assert_eq!(refused.status, "error");
        assert_eq!(fixture.remote_tip(), theirs);

        // 抓取之后仍然不覆盖,说法也一样。
        run_git(&fixture.repo, &["fetch", "-q"]);
        let again = fixture.replace(&commit.hash).remove(0);
        assert_eq!(
            (again.status, again.message),
            (refused.status, refused.message)
        );
        assert_eq!(fixture.remote_tip(), theirs);
    }

    #[test]
    fn a_remote_with_newer_commits_cannot_be_replaced() {
        let fixture = Fixture::new("amend-behind");
        fixture.push_from_elsewhere();
        run_git(&fixture.repo, &["fetch", "-q"]);
        let commit = fixture.last();
        assert_eq!(commit.published, ["origin/main"]);
        assert_eq!(commit.replaceable, None);
        assert!(fixture.amend(&commit, RepoAmendPush::Replace).is_err());
        assert_eq!(fixture.last().hash, commit.hash);
    }

    #[test]
    fn a_commit_pushed_after_it_was_shown_is_not_amended_silently() {
        let fixture = Fixture::new("amend-late-push");
        fixture.commit("three");
        let commit = fixture.last();
        run_git(&fixture.repo, &["push", "-q"]);
        assert!(fixture.amend(&commit, RepoAmendPush::None).is_err());
        assert_eq!(fixture.last().hash, commit.hash);
    }

    #[test]
    fn a_new_branch_on_a_published_commit_replaces_nothing() {
        let fixture = Fixture::new("amend-branch");
        run_git(
            &fixture.repo,
            &["checkout", "-q", "-b", "topic", "--no-track"],
        );
        let commit = fixture.last();
        assert_eq!(commit.published, ["origin/main"]);
        assert_eq!(commit.replaceable, None);
    }
}
