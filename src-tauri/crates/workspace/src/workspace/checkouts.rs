//! 把 PR 检出到本地:在用户的仓库里切换分支,或用 Git worktree 准备单独的目录。
//! 单独的目录放在应用数据目录里,PR 结束后只清理没有留下任何东西的。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lilia_github_contracts::checkouts::{
    CheckoutPlace, PullCheckout, PullCheckoutMode, PullCheckoutRepository, PullCheckoutState,
    PullMergeAttempt, PullMergeRequest,
};
use lilia_github_contracts::workspace::{
    GitHubMergePullRequestRequest, GitHubPullRequest, RepoConflictOperation,
};
use serde::{Deserialize, Serialize};

use crate::runtime::WorkspaceContext as AppHandle;
use crate::workspace::bulk::repo_dirty_count;
use crate::workspace::github::{
    build_client, github_delete_branch, github_fetch_pull_request_response, github_headers,
    github_json, github_merge_pull_request_only, github_pull_request_from_response,
    github_repo_api_url, github_require_token, github_send, parse_github_datetime,
    GitHubPullRequestResponse,
};
use crate::workspace::inbox::visible_repos;
use crate::workspace::operations::OperationKind;
use crate::workspace::repo_guard::{with_repo_guard, RepoAccess};
use crate::workspace::repos::{
    canonical_repo_path, conflict_operation, ensure_repo_has_no_conflicts,
    ensure_repo_ready_for_rewrite, git_auth_for_repo, git_command, git_command_lossy,
    git_common_dir, git_worktree_entries, github_full_name_from_remote, local_branch_exists,
    repo_remotes, sanitize_clone_path_segment, summarize_repo,
};
use crate::workspace::run_core_operation;
use crate::workspace::settings::workspace_root_for_path;
use crate::workspace::shared::{compatible_path_text, now_millis};

const STORE: &str = "lilia-github-checkouts.json";
const KEY: &str = "checkouts";
/// 没有产生任何提交、也没有对应 PR 的目录保留多久。
const UNUSED_AFTER_MS: i64 = 7 * 86_400 * 1_000;
/// 前一个合并之后,GitHub 要过一会儿才算出下一个能否合并。
const MERGE_ATTEMPTS: usize = 8;
const MERGE_INTERVAL: Duration = Duration::from_secs(2);

/// 应用创建的一个单独目录。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Checkout {
    repo_full_name: String,
    /// 为失败的运行准备的目录还没有 PR。
    pull_number: Option<u64>,
    branch: String,
    path: PathBuf,
    /// worktree 所属的仓库。
    source: PathBuf,
    /// 分支是随目录一起创建的,清理时一并删除。
    owns_branch: bool,
    /// 创建时所在的提交。
    start: String,
    created_at: i64,
}

/// 执行 Git 命令的仓库。
#[derive(Clone)]
struct Source {
    path: PathBuf,
    remote: String,
    auth: Option<String>,
}

impl Source {
    fn git(&self, args: &[&str]) -> Result<String, String> {
        Ok(git_command(&self.path, args, None)?.trim().to_string())
    }

    fn commit(&self, reference: &str) -> Option<String> {
        git_command_lossy(
            &self.path,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{reference}^{{commit}}"),
            ],
        )
        .filter(|sha| !sha.is_empty())
    }

    fn contains(&self, descendant: &str, ancestor: &str) -> bool {
        git_command_lossy(
            &self.path,
            &["merge-base", "--is-ancestor", ancestor, descendant],
        )
        .is_some()
    }

    fn fetch(&self, remote_ref: &str, tracking: &str) -> Result<(), String> {
        let refspec = format!("+{remote_ref}:{tracking}");
        git_command(
            &self.path,
            &["fetch", "--no-tags", "--", &self.remote, &refspec],
            self.auth.as_deref(),
        )
        .map(|_| ())
        .map_err(|error| {
            let message = error.message.clone();
            String::from(error.with_mapped_message(format!("读取远端分支失败：{message}")))
        })
    }

    fn tracking(&self, branch: &str) -> String {
        format!("refs/remotes/{}/{branch}", self.remote)
    }

    /// 正在使用这个分支的目录。
    fn directory_on(&self, branch: &str) -> Option<PathBuf> {
        git_worktree_entries(&self.path)
            .into_iter()
            .find(|entry| entry.branch.as_deref() == Some(branch) && entry.path.is_dir())
            .map(|entry| entry.path)
    }
}

/// 要检出的分支从哪里来、推到哪里去。
struct Subject {
    branch: String,
    remote_ref: String,
    tracking: String,
    push_remote: Option<String>,
    push_branch: String,
}

impl Subject {
    fn branch(source: &Source, branch: &str) -> Self {
        Self {
            branch: branch.to_string(),
            remote_ref: format!("refs/heads/{branch}"),
            tracking: source.tracking(branch),
            push_remote: Some(source.remote.clone()),
            push_branch: branch.to_string(),
        }
    }

    fn pull(source: &Source, pull: &GitHubPullRequest) -> Self {
        if !pull.cross_repository {
            return Self::branch(source, &pull.head_branch);
        }
        Self {
            branch: local_branch(pull),
            remote_ref: pull_ref(pull.number),
            tracking: kept_pull_ref(pull.number),
            push_remote: pull
                .head_repo_full_name
                .as_ref()
                .map(|name| format!("https://github.com/{name}.git")),
            push_branch: pull.head_branch.clone(),
        }
    }
}

/// 来自 fork 的分支名可能与自己的分支重名,本地另起名字。
fn local_branch(pull: &GitHubPullRequest) -> String {
    if pull.cross_repository {
        format!("pr-{}", pull.number)
    } else {
        pull.head_branch.clone()
    }
}

/// GitHub 在 PR 关闭、分支删除后仍然保留它。
fn pull_ref(number: u64) -> String {
    format!("refs/pull/{number}/head")
}

/// 不放在 `refs/remotes` 下,免得出现在分支列表里。
fn kept_pull_ref(number: u64) -> String {
    format!("refs/lilia/pull/{number}")
}

// ---- 检出 ----

fn commit_of(directory: &Path) -> Option<String> {
    git_command_lossy(directory, &["rev-parse", "--verify", "HEAD"])
}

/// 取回最新提交,并让本地分支跟上。已经有自己的提交时不改动它。
///
/// 返回分支是否是这次新建的。
fn bring_up_to_date(source: &Source, subject: &Subject) -> Result<bool, String> {
    let branch = &subject.branch;
    source.fetch(&subject.remote_ref, &subject.tracking)?;
    let latest = source
        .commit(&subject.tracking)
        .ok_or_else(|| format!("远端没有 {branch}"))?;
    let local = format!("refs/heads/{branch}");
    let Some(tip) = source.commit(&local) else {
        source.git(&["branch", "--no-track", branch, &latest])?;
        if let Some(remote) = &subject.push_remote {
            source.git(&["config", &format!("branch.{branch}.remote"), remote])?;
            let merge = format!("refs/heads/{}", subject.push_branch);
            source.git(&["config", &format!("branch.{branch}.merge"), &merge])?;
        }
        return Ok(true);
    };
    if source.contains(&tip, &latest) {
        return Ok(false);
    }
    if !source.contains(&latest, &tip) {
        return Err(format!(
            "本地的 {branch} 与 GitHub 上的不一致，请先在仓库的「分支」页处理"
        ));
    }
    match source.directory_on(branch) {
        Some(directory) => git_command(&directory, &["merge", "--ff-only", &latest], None)?,
        None => git_command(&source.path, &["update-ref", &local, &latest, &tip], None)?,
    };
    Ok(false)
}

fn add_worktree(
    source: &Source,
    branch: &str,
    parent: &Path,
    name: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(parent).map_err(|error| format!("无法创建目录：{error}"))?;
    let path = (1..)
        .map(|index| match index {
            1 => parent.join(name),
            _ => parent.join(format!("{name}-{index}")),
        })
        .find(|path| !path.exists())
        .unwrap_or_else(|| parent.join(name));
    // 目录被手动删掉后登记还在,先清掉才能重新创建。
    source.git(&["worktree", "prune"])?;
    source.git(&["worktree", "add", &compatible_path_text(&path), branch])?;
    Ok(canonical_repo_path(&path))
}

/// 在用户的仓库里切换过去。`stash` 时先收起改动,切换不成会放回来。
fn switch_to(root: &Path, path: &Path, branch: &str, stash: Option<&str>) -> Result<(), String> {
    let mut stashed = false;
    match stash {
        None => ensure_repo_ready_for_rewrite(root, path, "切换分支")?,
        Some(message) => {
            ensure_repo_has_no_conflicts(root, path, "切换分支")?;
            if conflict_operation(path) != RepoConflictOperation::None {
                return Err("仓库里有没有完成的操作，请先继续或中止".to_string());
            }
            if repo_dirty_count(&summarize_repo(root, path)) == 0 {
                return switch_to(root, path, branch, None);
            }
            let latest = || git_command_lossy(path, &["rev-parse", "--verify", "refs/stash"]);
            let before = latest();
            git_command(path, &["stash", "push", "-u", "-m", message], None)?;
            // 没有存下新的储藏时,切换失败也不能动用户更早的那些。
            stashed = latest() != before;
        }
    }
    let Err(error) = git_command(path, &["checkout", branch, "--"], None) else {
        return Ok(());
    };
    // 钩子返回失败时,分支其实已经切换过去。
    if current_branch(path).as_deref() == Some(branch) {
        return Ok(());
    }
    if stashed && git_command(path, &["stash", "pop", "--index"], None).is_err() {
        return Err("切换分支失败，改动还在储藏里，可以在「改动」页恢复".to_string());
    }
    Err(error.into())
}

fn current_branch(directory: &Path) -> Option<String> {
    git_command_lossy(directory, &["symbolic-ref", "--quiet", "--short", "HEAD"])
}

// ---- 清理 ----

/// 目录里没有任何只存在于本地的东西:没有改动,提交都在 `kept` 里。
fn leaves_nothing(source: &Source, directory: &Path, branch: &str, kept: &str) -> bool {
    current_branch(directory).as_deref() == Some(branch)
        && conflict_operation(directory) == RepoConflictOperation::None
        && git_command_lossy(directory, &["status", "--porcelain", "-uall"])
            .is_some_and(|status| status.is_empty())
        && commit_of(directory).is_some_and(|head| source.contains(kept, &head))
}

/// 目录里有被忽略的单个文件,例如 `.env`。被忽略的整个文件夹当作构建产物。
fn has_ignored_files(directory: &Path) -> bool {
    git_command_lossy(
        directory,
        &["status", "--porcelain", "--ignored=matching", "-unormal"],
    )
    .is_none_or(|status| {
        status
            .lines()
            .filter_map(|line| line.strip_prefix("!! "))
            .map(|path| path.trim_matches('"'))
            .any(|path| {
                !path.ends_with('/')
                    && !matches!(
                        path.rsplit('/').next(),
                        Some(".DS_Store" | "Thumbs.db" | "desktop.ini")
                    )
            })
    })
}

fn remove_worktree(source: &Source, directory: &Path) -> Result<(), String> {
    // 先改名:有程序占用时整个目录都不会动,不会只删掉一半。
    let mut discarded = directory.as_os_str().to_owned();
    discarded.push(".removing");
    let discarded = PathBuf::from(discarded);
    fs::rename(directory, &discarded).map_err(|error| format!("目录正在使用：{error}"))?;
    source.git(&[
        "worktree",
        "remove",
        "--force",
        &compatible_path_text(directory),
    ])?;
    let _ = fs::remove_dir_all(discarded);
    Ok(())
}

/// 合并之后整理本地:更新目标分支,删除来源分支。返回没能完成的部分。
fn settle_local(
    source: &Source,
    worktrees: Option<&Path>,
    pull: &GitHubPullRequest,
    request: &PullMergeRequest,
) -> Vec<String> {
    let mut left = Vec::new();
    let base = &pull.base_branch;
    if request.update_base {
        if let Err(message) = update_base(source, base) {
            left.push(message);
        }
    }
    let branch = local_branch(pull);
    if request.delete_branch && local_branch_exists(&source.path, &branch) {
        if let Err(message) = delete_merged(source, worktrees, pull, &branch) {
            left.push(message);
        }
    }
    left
}

fn update_base(source: &Source, base: &str) -> Result<(), String> {
    let tracking = source.tracking(base);
    source.fetch(&format!("refs/heads/{base}"), &tracking)?;
    let local = format!("refs/heads/{base}");
    let (Some(tip), Some(latest)) = (source.commit(&local), source.commit(&tracking)) else {
        return Ok(());
    };
    if source.contains(&tip, &latest) {
        return Ok(());
    }
    if !source.contains(&latest, &tip) {
        return Err(format!("本地的 {base} 有自己的提交，没有更新"));
    }
    match source.directory_on(base) {
        Some(directory) => git_command(&directory, &["merge", "--ff-only", &latest], None)
            .map(|_| ())
            .map_err(|_| format!("本地的 {base} 有未提交的改动，没有更新")),
        None => source
            .git(&["update-ref", &local, &latest, &tip])
            .map(|_| ()),
    }
}

fn delete_merged(
    source: &Source,
    worktrees: Option<&Path>,
    pull: &GitHubPullRequest,
    branch: &str,
) -> Result<(), String> {
    let kept = kept_pull_ref(pull.number);
    source.fetch(&pull_ref(pull.number), &kept)?;
    let tip = source.commit(&format!("refs/heads/{branch}"));
    if !tip.is_some_and(|tip| source.contains(&kept, &tip)) {
        return Err(format!("本地的 {branch} 还有没推送的提交，已保留"));
    }
    // 目录被手动删掉时,登记会让分支删不掉。
    source.git(&["worktree", "prune"])?;
    if let Some(directory) = source.directory_on(branch) {
        if !leaves_nothing(source, &directory, branch, &kept) {
            return Err(format!("本地的 {branch} 还有没提交的改动，已保留"));
        }
        if worktrees.is_some_and(|root| directory.starts_with(root)) {
            if has_ignored_files(&directory) {
                return Err(format!("{branch} 的目录里有不受 Git 管理的文件，已保留"));
            }
            remove_worktree(source, &directory)?;
        } else if directory == canonical_repo_path(&source.path)
            && local_branch_exists(&source.path, &pull.base_branch)
        {
            source
                .git(&["checkout", &pull.base_branch, "--"])
                .map_err(|_| format!("本地正在使用 {branch}，已保留"))?;
        } else {
            return Err(format!("本地正在使用 {branch}，已保留"));
        }
    }
    source.git(&["branch", "-D", "--", branch])?;
    if !pull.cross_repository {
        let _ = source.git(&["update-ref", "-d", &source.tracking(branch)]);
    }
    Ok(())
}

// ---- 与工作区的衔接 ----

fn worktrees_root(app: &AppHandle) -> Result<PathBuf, String> {
    let root = app
        .data_dir()
        .ok_or_else(|| "当前应用不能准备单独的目录".to_string())?
        .join("worktrees");
    fs::create_dir_all(&root).map_err(|error| format!("无法创建目录：{error}"))?;
    Ok(canonical_repo_path(&root))
}

fn owner_and_name(repo_full_name: &str) -> Result<(String, String), String> {
    let (owner, name) = repo_full_name
        .split_once('/')
        .ok_or_else(|| "仓库名不合法".to_string())?;
    Ok((
        sanitize_clone_path_segment(owner)?,
        sanitize_clone_path_segment(name)?,
    ))
}

/// 工作区里这个仓库的本地克隆,编号与路径。优先用主工作树。
fn local_clone(app: &AppHandle, repo_full_name: &str) -> Result<Option<(String, PathBuf)>, String> {
    let mut found: Vec<_> = visible_repos(app)?
        .into_iter()
        .map(|repo| repo.summary)
        .filter(|repo| {
            repo.github_full_name
                .as_deref()
                .is_some_and(|name| name.eq_ignore_ascii_case(repo_full_name))
                && Path::new(&repo.path).is_dir()
        })
        .collect();
    found.sort_by_key(|repo| (repo.worktree.role == "linked", repo.path.clone()));
    Ok(found
        .into_iter()
        .next()
        .map(|repo| (repo.id, PathBuf::from(repo.path))))
}

fn source_at(app: &AppHandle, path: PathBuf, repo_full_name: &str) -> Result<Source, String> {
    let remote = repo_remotes(&path)?
        .into_iter()
        .find(|remote| {
            github_full_name_from_remote(&remote.fetch_url)
                .is_some_and(|name| name.eq_ignore_ascii_case(repo_full_name))
        })
        .ok_or_else(|| format!("本地仓库没有指向 {repo_full_name} 的远端"))?;
    Ok(Source {
        auth: git_auth_for_repo(app, &path)?,
        remote: remote.name,
        path,
    })
}

fn own_clone_path(app: &AppHandle, repo_full_name: &str) -> Result<PathBuf, String> {
    let (owner, name) = owner_and_name(repo_full_name)?;
    Ok(worktrees_root(app)?.join(owner).join(format!("{name}.git")))
}

/// 可以在其中取分支的仓库:工作区里的克隆,或应用自己保存的那份。`create` 时没有就新建。
fn find_source(
    app: &AppHandle,
    repo_full_name: &str,
    create: bool,
) -> Result<Option<Source>, String> {
    if let Some((_, path)) = local_clone(app, repo_full_name)? {
        return source_at(app, path, repo_full_name).map(Some);
    }
    if app.data_dir().is_none() && !create {
        return Ok(None);
    }
    let path = own_clone_path(app, repo_full_name)?;
    if !path.is_dir() {
        if !create {
            return Ok(None);
        }
        let parent = path.parent().unwrap_or(&path);
        fs::create_dir_all(parent).map_err(|error| format!("无法创建目录：{error}"))?;
        git_command(
            parent,
            &["init", "--quiet", "--bare", &compatible_path_text(&path)],
            None,
        )?;
        let url = format!("https://github.com/{repo_full_name}.git");
        git_command(&path, &["remote", "add", "origin", &url], None)?;
    }
    source_at(app, path, repo_full_name).map(Some)
}

fn guarded<T>(app: &AppHandle, path: &Path, access: RepoAccess, run: impl FnOnce() -> T) -> T {
    let common = git_common_dir(path).unwrap_or_else(|| path.to_path_buf());
    with_repo_guard(app, common, access, run)
}

fn checkouts(app: &AppHandle) -> Result<Vec<Checkout>, String> {
    app.store(STORE)?
        .get(KEY)?
        .map(serde_json::from_value)
        .transpose()
        .map(Option::unwrap_or_default)
        .map_err(|error| format!("读取检出记录失败：{error}"))
}

fn change_checkouts(
    app: &AppHandle,
    change: impl FnOnce(&mut Vec<Checkout>),
) -> Result<(), String> {
    let _guard = app
        .checkouts_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut all = checkouts(app)?;
    change(&mut all);
    let store = app.store(STORE)?;
    store.set(
        KEY,
        serde_json::to_value(&all).map_err(|error| error.to_string())?,
    )?;
    store.save()?;
    Ok(())
}

/// 在单独的目录里检出,并记下来以便清理。
fn check_out_separately(
    app: &AppHandle,
    source: &Source,
    repo_full_name: &str,
    pull_number: Option<u64>,
    subject: &Subject,
    label: &str,
) -> Result<PathBuf, String> {
    let owns_branch = bring_up_to_date(source, subject)?;
    let (owner, name) = owner_and_name(repo_full_name)?;
    let parent = worktrees_root(app)?.join(owner);
    let path = add_worktree(source, &subject.branch, &parent, &format!("{name}-{label}"))?;
    let checkout = Checkout {
        repo_full_name: repo_full_name.to_string(),
        pull_number,
        branch: subject.branch.clone(),
        start: commit_of(&path).unwrap_or_default(),
        path,
        source: source.path.clone(),
        owns_branch,
        created_at: now_millis(),
    };
    let path = checkout.path.clone();
    change_checkouts(app, |all| {
        all.retain(|known| known.path != checkout.path);
        all.push(checkout);
    })?;
    Ok(path)
}

/// PR 是否已经在本地检出,以及用户自己的仓库现在是什么状态。
pub async fn pull_checkout_state(
    app: AppHandle,
    repo_full_name: String,
    pull: GitHubPullRequest,
) -> Result<PullCheckoutState, String> {
    run_core_operation(
        app.clone(),
        OperationKind::LocalRead,
        "读取本地分支",
        move || {
            let clone = local_clone(&app, &repo_full_name)?;
            let Some(source) = find_source(&app, &repo_full_name, false)? else {
                return Ok(PullCheckoutState::default());
            };
            let path = source.path.clone();
            guarded(&app, &path, RepoAccess::Read, || {
                let branch = local_branch(&pull);
                let checkout = source.directory_on(&branch).map(|directory| PullCheckout {
                    separate: worktrees_root(&app).is_ok_and(|root| directory.starts_with(root)),
                    outdated: pull.head_sha.as_ref().is_some_and(|latest| {
                        // 没取回来过的提交一定更新。
                        commit_of(&directory).is_some_and(|head| {
                            head != *latest
                                && (source.commit(latest).is_none()
                                    || source.contains(latest, &head))
                        })
                    }),
                    path: compatible_path_text(&directory),
                });
                let repository = clone
                    .map(|(repo_id, path)| -> Result<_, String> {
                        let root = workspace_root_for_path(&app, &path)?;
                        let summary = summarize_repo(&root, &path);
                        Ok(PullCheckoutRepository {
                            repo_id,
                            dirty: repo_dirty_count(&summary),
                            conflicted: summary.conflict_count > 0
                                || summary.conflict_operation != RepoConflictOperation::None,
                            has_head: local_branch_exists(&path, &branch),
                            has_base: local_branch_exists(&path, &pull.base_branch),
                            name: summary.name,
                            branch: summary.current_branch,
                        })
                    })
                    .transpose()?;
                Ok(PullCheckoutState {
                    checkout,
                    repository,
                })
            })
        },
    )
    .await
}

/// 检出 PR 分支并取回最新提交,返回所在的目录。已经检出时只更新。
pub async fn pull_checkout(
    app: AppHandle,
    repo_full_name: String,
    pull: GitHubPullRequest,
    mode: PullCheckoutMode,
) -> Result<String, String> {
    run_core_operation(
        app.clone(),
        OperationKind::LocalWrite,
        "检出 Pull Request",
        move || {
            check_out(&app, &repo_full_name, &pull, mode).map(|path| compatible_path_text(&path))
        },
    )
    .await
}

fn check_out(
    app: &AppHandle,
    repo_full_name: &str,
    pull: &GitHubPullRequest,
    mode: PullCheckoutMode,
) -> Result<PathBuf, String> {
    let source =
        find_source(app, repo_full_name, true)?.ok_or_else(|| "没有可用的本地仓库".to_string())?;
    let subject = Subject::pull(&source, pull);
    let path = source.path.clone();
    guarded(app, &path, RepoAccess::Write, || {
        if let Some(directory) = source.directory_on(&subject.branch) {
            bring_up_to_date(&source, &subject)?;
            return Ok(directory);
        }
        let own_clone = local_clone(app, repo_full_name)?.is_none();
        let stash = match mode {
            PullCheckoutMode::Switch if !own_clone => None,
            PullCheckoutMode::Stash if !own_clone => {
                Some(format!("检出 #{} 之前的改动", pull.number))
            }
            _ => {
                return check_out_separately(
                    app,
                    &source,
                    repo_full_name,
                    Some(pull.number),
                    &subject,
                    &pull.number.to_string(),
                )
            }
        };
        let root = workspace_root_for_path(app, &source.path)?;
        bring_up_to_date(&source, &subject)?;
        switch_to(&root, &source.path, &subject.branch, stash.as_deref())?;
        Ok(source.path.clone())
    })
}

fn place(source: &Source, directory: &Path, branch: &str) -> CheckoutPlace {
    CheckoutPlace {
        path: compatible_path_text(directory),
        branch: branch.to_string(),
        remote_url: git_command_lossy(&source.path, &["remote", "get-url", &source.remote]),
    }
}

/// 为 PR 准备可以工作的目录:已经检出的直接用,否则准备单独的目录。
pub async fn handoff_place_for_pull(
    app: AppHandle,
    repo_full_name: String,
    pull: GitHubPullRequest,
) -> Result<CheckoutPlace, String> {
    run_core_operation(
        app.clone(),
        OperationKind::LocalWrite,
        "准备工作目录",
        move || {
            let directory = check_out(&app, &repo_full_name, &pull, PullCheckoutMode::Separate)?;
            let source = find_source(&app, &repo_full_name, false)?
                .ok_or_else(|| "没有可用的本地仓库".to_string())?;
            Ok(place(&source, &directory, &local_branch(&pull)))
        },
    )
    .await
}

/// 为修复失败的运行准备目录。
///
/// 默认分支没有在本地检出时另开一个分支:占住它会让用户自己的仓库切换不过去。
pub async fn handoff_place_for_run(
    app: AppHandle,
    repo_full_name: String,
    branch: String,
    run_id: u64,
) -> Result<CheckoutPlace, String> {
    run_core_operation(
        app.clone(),
        OperationKind::LocalWrite,
        "准备工作目录",
        move || {
            let source = find_source(&app, &repo_full_name, true)?
                .ok_or_else(|| "没有可用的本地仓库".to_string())?;
            let path = source.path.clone();
            guarded(&app, &path, RepoAccess::Write, || {
                if let Some(directory) = source.directory_on(&branch) {
                    return Ok(place(&source, &directory, &branch));
                }
                let mut subject = Subject::branch(&source, &branch);
                if is_default_branch(&source, &branch)? {
                    subject.branch = format!("fix/run-{run_id}");
                    subject.push_branch.clone_from(&subject.branch);
                }
                let directory = match source.directory_on(&subject.branch) {
                    Some(directory) => directory,
                    None => check_out_separately(
                        &app,
                        &source,
                        &repo_full_name,
                        None,
                        &subject,
                        &format!("run-{run_id}"),
                    )?,
                };
                Ok(place(&source, &directory, &subject.branch))
            })
        },
    )
    .await
}

fn is_default_branch(source: &Source, branch: &str) -> Result<bool, String> {
    let output = git_command(
        &source.path,
        &["ls-remote", "--symref", "--", &source.remote, "HEAD"],
        source.auth.as_deref(),
    )?;
    let expected = format!("ref: refs/heads/{branch}\tHEAD");
    Ok(output.lines().any(|line| line == expected))
}

// ---- 合并 ----

/// 合并 PR,再按 `request` 删除来源分支、更新本地的目标分支。
///
/// 合并之后的步骤各自独立,没能完成的在返回值里说明。
pub async fn pull_merge(
    app: AppHandle,
    repo_full_name: String,
    pull: GitHubPullRequest,
    request: PullMergeRequest,
) -> Result<Vec<String>, String> {
    github_merge_pull_request_only(
        app.clone(),
        repo_full_name.clone(),
        pull.number,
        GitHubMergePullRequestRequest {
            method: Some(request.method.clone()),
            sha: request.sha.clone(),
            ..Default::default()
        },
    )
    .await?;
    let mut left = Vec::new();
    if request.delete_branch && !pull.cross_repository {
        if let Err(message) = delete_remote_branch(&app, &repo_full_name, &pull.head_branch).await {
            left.push(message);
        }
    }
    if request.delete_branch || request.update_base {
        let local = run_core_operation(
            app.clone(),
            OperationKind::LocalWrite,
            "整理本地分支",
            move || {
                let Some(source) = find_source(&app, &repo_full_name, false)? else {
                    return Ok(Vec::new());
                };
                let path = source.path.clone();
                let worktrees = worktrees_root(&app).ok();
                Ok(guarded(&app, &path, RepoAccess::Write, || {
                    let left = settle_local(&source, worktrees.as_deref(), &pull, &request);
                    drop_unused_clone(&app, &source);
                    left
                }))
            },
        )
        .await;
        match local {
            Ok(more) => left.extend(more),
            Err(message) => left.push(message),
        }
    }
    Ok(left)
}

/// 仓库可能设置了合并后自动删除分支,已经不在的算作完成。
async fn delete_remote_branch(
    app: &AppHandle,
    repo_full_name: &str,
    branch: &str,
) -> Result<(), String> {
    let result =
        github_delete_branch(app.clone(), repo_full_name.to_string(), branch.to_string()).await;
    match result {
        Err(message)
            if message.contains("Reference does not exist")
                || message.starts_with("github_repository_not_accessible") =>
        {
            Ok(())
        }
        other => other,
    }
}

/// 批量合并里的一个:压缩合并并删除来源分支。
///
/// PR 自身的问题记为跳过;登录失效、限流和断网返回错误,后面的不应该再试。
pub async fn dependency_merge(
    app: AppHandle,
    repo_full_name: String,
    pull_number: u64,
    sha: String,
) -> Result<PullMergeAttempt, String> {
    for attempt in 1.. {
        let (reader, full_name) = (app.clone(), repo_full_name.clone());
        let pull = run_core_operation(
            app.clone(),
            OperationKind::GitHubRead,
            "读取 Pull Request",
            move || read_pull(&reader, &full_name, pull_number),
        )
        .await?;
        let last = attempt == MERGE_ATTEMPTS;
        match readiness(&pull, &sha) {
            Readiness::Skip { conflict, reason } => {
                return Ok(PullMergeAttempt::Skipped {
                    conflict,
                    reason: reason.to_string(),
                })
            }
            Readiness::Undecided if last => {
                return Ok(PullMergeAttempt::Skipped {
                    conflict: false,
                    reason: "GitHub 还没有确认能否合并".to_string(),
                })
            }
            Readiness::Undecided => {}
            Readiness::Ready => {
                let request = GitHubMergePullRequestRequest {
                    method: Some("squash".to_string()),
                    sha: Some(sha.clone()),
                    ..Default::default()
                };
                let merged = github_merge_pull_request_only(
                    app.clone(),
                    repo_full_name.clone(),
                    pull_number,
                    request,
                )
                .await;
                match merged {
                    Ok(_) => {
                        // 分支删不掉不影响合并结果,机器人也会自己清理。
                        let _ =
                            delete_remote_branch(&app, &repo_full_name, &pull.head_branch).await;
                        return Ok(PullMergeAttempt::Merged);
                    }
                    Err(message) if stops_everything(&message) => return Err(message),
                    Err(message) if last || message.starts_with("github_") => {
                        return Ok(PullMergeAttempt::Skipped {
                            conflict: false,
                            reason: message,
                        })
                    }
                    // 目标分支刚变化时 GitHub 会拒绝一次,重新读取再判断。
                    Err(_) => {}
                }
            }
        }
        tokio::time::sleep(MERGE_INTERVAL).await;
    }
    unreachable!("最后一次尝试总会返回")
}

fn stops_everything(message: &str) -> bool {
    [
        "github_network_error",
        "github_authentication_required",
        "github_rate_limited",
        "GitHub 绑定已失效",
    ]
    .iter()
    .any(|code| message.starts_with(code))
}

#[derive(Debug, PartialEq, Eq)]
enum Readiness {
    Ready,
    Undecided,
    Skip {
        conflict: bool,
        reason: &'static str,
    },
}

fn readiness(pull: &GitHubPullRequest, sha: &str) -> Readiness {
    let skip = |reason| Readiness::Skip {
        conflict: false,
        reason,
    };
    if pull.merged {
        return skip("已经合并");
    }
    if pull.state != "open" {
        return skip("已经关闭");
    }
    if pull.head_sha.as_deref() != Some(sha) {
        return skip("有新的提交");
    }
    match (pull.mergeable, pull.mergeable_state.as_deref()) {
        (Some(false), _) | (_, Some("dirty")) => Readiness::Skip {
            conflict: true,
            reason: "有冲突",
        },
        (None, _) | (_, None | Some("unknown")) => Readiness::Undecided,
        (_, Some("blocked")) => skip("还不满足分支保护要求"),
        (_, Some("behind")) => skip("需要先更新分支"),
        (_, Some("unstable")) => skip("检查没有通过"),
        _ => Readiness::Ready,
    }
}

fn read_pull(
    app: &AppHandle,
    repo_full_name: &str,
    pull_number: u64,
) -> Result<GitHubPullRequest, String> {
    let (_binding, token) = github_require_token(app)?;
    github_fetch_pull_request_response(
        app,
        repo_full_name,
        pull_number,
        &token,
        "读取 Pull Request 失败",
    )
    .map(github_pull_request_from_response)
}

// ---- 自动清理 ----

/// 清理 PR 已经合并或关闭、并且没有留下改动和提交的目录。
pub(super) async fn sweep(app: AppHandle) -> Result<(), String> {
    if app.data_dir().is_none() || checkouts(&app)?.is_empty() {
        return Ok(());
    }
    run_core_operation(
        app.clone(),
        OperationKind::LocalRead,
        "清理工作目录",
        move || {
            for checkout in checkouts(&app)? {
                // 读不到 PR 或目录正在使用时下次再试。
                if sweep_one(&app, &checkout).unwrap_or(false) {
                    change_checkouts(&app, |all| all.retain(|known| *known != checkout))?;
                }
            }
            Ok(())
        },
    )
    .await
}

/// 返回这条记录是否可以忘掉。
fn sweep_one(app: &AppHandle, checkout: &Checkout) -> Result<bool, String> {
    if !checkout.path.is_dir() {
        if let Ok(source) = source_at(app, checkout.source.clone(), &checkout.repo_full_name) {
            guarded(app, &checkout.source, RepoAccess::Write, || {
                let _ = source.git(&["worktree", "prune"]);
                drop_unused_clone(app, &source);
            });
        }
        return Ok(true);
    }
    let pull = match checkout.pull_number {
        Some(number) => Some(read_pull(app, &checkout.repo_full_name, number)?),
        None => pull_from_branch(app, checkout)?,
    };
    if pull.as_ref().is_some_and(|pull| pull.state == "open") {
        return Ok(false);
    }
    if pull.is_none() && now_millis() - checkout.created_at < UNUSED_AFTER_MS {
        return Ok(false);
    }
    let source = source_at(app, checkout.source.clone(), &checkout.repo_full_name)?;
    guarded(app, &checkout.source, RepoAccess::Write, || {
        let kept = match &pull {
            Some(pull) => {
                let kept = kept_pull_ref(pull.number);
                source.fetch(&pull_ref(pull.number), &kept)?;
                kept
            }
            None => checkout.start.clone(),
        };
        if !leaves_nothing(&source, &checkout.path, &checkout.branch, &kept)
            || has_ignored_files(&checkout.path)
        {
            return Ok(false);
        }
        remove_worktree(&source, &checkout.path)?;
        if checkout.owns_branch {
            source.git(&["branch", "-D", "--", &checkout.branch])?;
        }
        drop_unused_clone(app, &source);
        Ok(true)
    })
}

/// 应用自己保存的仓库,没有目录和分支再用到时删除。
fn drop_unused_clone(app: &AppHandle, source: &Source) {
    let own = worktrees_root(app).is_ok_and(|root| source.path.starts_with(root));
    let unused = git_worktree_entries(&source.path).len() == 1
        && git_command_lossy(&source.path, &["for-each-ref", "refs/heads"])
            .is_some_and(|branches| branches.is_empty());
    if own && unused {
        let _ = fs::remove_dir_all(&source.path);
    }
}

#[derive(Deserialize)]
struct BranchPull {
    closed_at: Option<String>,
    #[serde(flatten)]
    pull: GitHubPullRequestResponse,
}

/// 从目录所在的分支提出的 PR。同一分支上在准备目录之前就结束的不算。
fn pull_from_branch(
    app: &AppHandle,
    checkout: &Checkout,
) -> Result<Option<GitHubPullRequest>, String> {
    const FAILURE: &str = "读取 Pull Request 失败";
    let Checkout {
        repo_full_name,
        branch,
        created_at,
        ..
    } = checkout;
    let (_binding, token) = github_require_token(app)?;
    let owner = repo_full_name.split('/').next().unwrap_or_default();
    let request = build_client(app)?
        .get(format!("{}/pulls", github_repo_api_url(repo_full_name)?))
        .query(&[
            ("state", "all"),
            ("head", format!("{owner}:{branch}").as_str()),
            ("per_page", "1"),
        ]);
    let pulls: Vec<BranchPull> = github_json(
        FAILURE,
        github_send(app, FAILURE, github_headers(request, Some(&token)))?,
    )?;
    Ok(pulls
        .into_iter()
        .next()
        .filter(|found| {
            found
                .closed_at
                .as_deref()
                .and_then(parse_github_datetime)
                .is_none_or(|ended| ended * 1_000 >= *created_at)
        })
        .map(|found| github_pull_request_from_response(found.pull)))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        root: PathBuf,
        source: Source,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn git(path: &Path, args: &[&str]) -> String {
        let identity = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ];
        let args: Vec<&str> = identity.iter().chain(args).copied().collect();
        git_command(path, &args, None).unwrap().trim().to_string()
    }

    fn commit(path: &Path, file: &str, content: &str) -> String {
        fs::write(path.join(file), content).unwrap();
        git(path, &["add", "-A"]);
        git(path, &["commit", "-q", "-m", content]);
        git(path, &["rev-parse", "HEAD"])
    }

    impl Fixture {
        /// 远端有 `main` 和 PR #7 的 `topic`,用户的克隆停在 `main`。
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "lilia-checkouts-{name}-{}-{}",
                std::process::id(),
                now_millis()
            ));
            fs::create_dir_all(&root).unwrap();
            let root = canonical_repo_path(&root);
            git(&root, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
            git(&root, &["clone", "-q", "remote.git", "agent"]);
            let agent = root.join("agent");
            git(&agent, &["checkout", "-q", "-b", "main"]);
            commit(&agent, "a.txt", "one");
            git(&agent, &["push", "-q", "origin", "main"]);
            git(&root, &["clone", "-q", "remote.git", "mine"]);
            let fixture = Self {
                source: Source {
                    path: root.join("mine"),
                    remote: "origin".into(),
                    auth: None,
                },
                root,
            };
            for (key, value) in [("user.name", "t"), ("user.email", "t@example.invalid")] {
                git(&fixture.source.path, &["config", key, value]);
            }
            git(&agent, &["checkout", "-q", "-b", "topic"]);
            fixture.agent_pushes("two");
            fixture
        }

        fn agent_pushes(&self, content: &str) -> String {
            let agent = self.root.join("agent");
            let head = commit(&agent, "topic.txt", content);
            git(
                &agent,
                &["push", "-q", "origin", "topic", "topic:refs/pull/7/head"],
            );
            head
        }

        /// 远端以压缩合并的方式合入 `topic`。
        fn squash_merge(&self) -> String {
            let agent = self.root.join("agent");
            git(&agent, &["checkout", "-q", "main"]);
            git(&agent, &["merge", "-q", "--squash", "topic"]);
            git(&agent, &["commit", "-q", "-m", "squashed"]);
            git(&agent, &["push", "-q", "origin", "main"]);
            git(&agent, &["rev-parse", "HEAD"])
        }

        fn separate(&self) -> PathBuf {
            let subject = Subject::pull(&self.source, &pull());
            bring_up_to_date(&self.source, &subject).unwrap();
            add_worktree(&self.source, "topic", &self.worktrees(), "app-7").unwrap()
        }

        fn worktrees(&self) -> PathBuf {
            self.root.join("worktrees")
        }

        fn mine(&self, args: &[&str]) -> String {
            git(&self.source.path, args)
        }
    }

    fn pull() -> GitHubPullRequest {
        serde_json::from_value(serde_json::json!({
            "number": 7, "title": "", "state": "open", "draft": false, "htmlUrl": "",
            "updatedAt": "", "createdAt": "", "author": "me", "baseBranch": "main",
            "headBranch": "topic", "merged": false
        }))
        .unwrap()
    }

    fn everything() -> PullMergeRequest {
        PullMergeRequest {
            method: "squash".into(),
            sha: None,
            delete_branch: true,
            update_base: true,
        }
    }

    #[test]
    fn a_separate_directory_follows_the_pull_request_and_leaves_the_repository_alone() {
        let fixture = Fixture::new("separate");
        fs::write(fixture.source.path.join("a.txt"), "mine").unwrap();
        let directory = fixture.separate();
        assert_eq!(
            fs::read_to_string(directory.join("topic.txt")).unwrap(),
            "two"
        );
        assert_eq!(fixture.mine(&["branch", "--show-current"]), "main");
        assert_eq!(
            fs::read_to_string(fixture.source.path.join("a.txt")).unwrap(),
            "mine"
        );
        // 有新提交时在原来的目录里跟上。
        let latest = fixture.agent_pushes("three");
        let subject = Subject::pull(&fixture.source, &pull());
        assert!(!bring_up_to_date(&fixture.source, &subject).unwrap());
        assert_eq!(commit_of(&directory), Some(latest));
        assert_eq!(
            git(&directory, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
            "origin/topic"
        );
        // 手动删掉目录后还能再检出。
        fs::remove_dir_all(&directory).unwrap();
        assert_eq!(fixture.source.directory_on("topic"), None);
        assert!(fixture.separate().join("topic.txt").exists());
    }

    #[test]
    fn a_branch_with_its_own_history_is_not_overwritten() {
        let fixture = Fixture::new("diverged");
        let directory = fixture.separate();
        let own = commit(&directory, "own.txt", "own");
        let subject = Subject::pull(&fixture.source, &pull());
        // 只是领先时照常使用。
        assert!(!bring_up_to_date(&fixture.source, &subject).unwrap());
        fixture.agent_pushes("three");
        assert!(bring_up_to_date(&fixture.source, &subject).is_err());
        assert_eq!(commit_of(&directory), Some(own));
    }

    #[test]
    fn a_fork_gets_its_own_branch_name_and_pushes_back_to_the_fork() {
        let fixture = Fixture::new("fork");
        let fork = GitHubPullRequest {
            cross_repository: true,
            head_repo_full_name: Some("guest/app".into()),
            head_branch: "main".into(),
            ..pull()
        };
        let subject = Subject::pull(&fixture.source, &fork);
        assert!(bring_up_to_date(&fixture.source, &subject).unwrap());
        assert_eq!(fixture.mine(&["log", "-1", "--format=%s", "pr-7"]), "two");
        assert_eq!(
            fixture.mine(&["config", "branch.pr-7.remote"]),
            "https://github.com/guest/app.git"
        );
        assert_eq!(
            fixture.mine(&["config", "branch.pr-7.merge"]),
            "refs/heads/main"
        );
    }

    #[test]
    fn switching_stashes_changes_only_when_asked() {
        let fixture = Fixture::new("switch");
        let (root, path) = (&fixture.root, &fixture.source.path);
        let subject = Subject::pull(&fixture.source, &pull());
        bring_up_to_date(&fixture.source, &subject).unwrap();
        fs::write(path.join("a.txt"), "mine").unwrap();
        assert!(switch_to(root, path, "topic", None).is_err());
        assert_eq!(fixture.mine(&["branch", "--show-current"]), "main");
        switch_to(root, path, "topic", Some("之前的改动")).unwrap();
        assert_eq!(fixture.mine(&["branch", "--show-current"]), "topic");
        assert_eq!(
            fixture.mine(&["stash", "list", "--format=%gs"]),
            "On main: 之前的改动"
        );
        // 切换不了时改动放回原处。
        fs::write(path.join("a.txt"), "again").unwrap();
        assert!(switch_to(root, path, "missing", Some("x")).is_err());
        assert_eq!(fs::read_to_string(path.join("a.txt")).unwrap(), "again");
        assert_eq!(
            fixture.mine(&["stash", "list", "--format=%gs"]),
            "On main: 之前的改动"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_hook_does_not_move_changes_to_the_new_branch() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = Fixture::new("hook");
        let (root, path) = (&fixture.root, &fixture.source.path);
        let subject = Subject::pull(&fixture.source, &pull());
        bring_up_to_date(&fixture.source, &subject).unwrap();
        let hook = path.join(".git/hooks/post-checkout");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(path.join("a.txt"), "mine").unwrap();
        switch_to(root, path, "topic", Some("之前的改动")).unwrap();
        assert_eq!(fixture.mine(&["branch", "--show-current"]), "topic");
        assert_eq!(fixture.mine(&["status", "--porcelain"]), "");
        assert_eq!(fixture.mine(&["stash", "list"]).lines().count(), 1);
    }

    #[test]
    fn a_branch_being_rebased_elsewhere_is_not_checked_out_again() {
        let fixture = Fixture::new("rebase");
        let subject = Subject::pull(&fixture.source, &pull());
        bring_up_to_date(&fixture.source, &subject).unwrap();
        commit(&fixture.source.path, "topic.txt", "另一份内容");
        fixture.mine(&["checkout", "-q", "topic"]);
        assert!(git_command(&fixture.source.path, &["rebase", "main"], None).is_err());
        let worktrees = fixture.worktrees();
        assert!(add_worktree(&fixture.source, "topic", &worktrees, "app-7").is_err());
    }

    #[test]
    fn merging_updates_the_target_and_removes_the_finished_branch() {
        let fixture = Fixture::new("settle");
        let directory = fixture.separate();
        let merged = fixture.squash_merge();
        let worktrees = fixture.worktrees();
        let left = settle_local(&fixture.source, Some(&worktrees), &pull(), &everything());
        assert_eq!(left, Vec::<String>::new());
        assert!(!directory.exists());
        assert_eq!(fixture.mine(&["rev-parse", "main"]), merged);
        assert_eq!(fixture.mine(&["branch", "--list", "topic"]), "");
    }

    #[test]
    fn merging_leaves_the_branch_the_user_was_on() {
        let fixture = Fixture::new("current");
        let subject = Subject::pull(&fixture.source, &pull());
        bring_up_to_date(&fixture.source, &subject).unwrap();
        fixture.mine(&["checkout", "-q", "topic"]);
        let merged = fixture.squash_merge();
        assert_eq!(
            settle_local(&fixture.source, None, &pull(), &everything()),
            Vec::<String>::new()
        );
        assert_eq!(fixture.mine(&["branch", "--show-current"]), "main");
        assert_eq!(fixture.mine(&["rev-parse", "HEAD"]), merged);
    }

    #[test]
    fn unpushed_work_is_never_removed() {
        let fixture = Fixture::new("unpushed");
        let directory = fixture.separate();
        fixture.squash_merge();
        let worktrees = fixture.worktrees();
        let settle = || settle_local(&fixture.source, Some(&worktrees), &pull(), &everything());

        // 本地的目标分支有自己的提交时也不动它。
        let mine = commit(&fixture.source.path, "mine.txt", "mine");
        fs::write(directory.join("note.txt"), "草稿").unwrap();
        assert_eq!(settle().len(), 2);
        assert!(directory.join("note.txt").exists());
        assert_eq!(fixture.mine(&["rev-parse", "main"]), mine);

        let own = commit(&directory, "note.txt", "没有推送");
        assert_eq!(settle().len(), 2);
        assert_eq!(commit_of(&directory), Some(own));
    }

    #[test]
    fn a_directory_with_an_ignored_file_is_kept_but_build_output_is_not() {
        let fixture = Fixture::new("ignored");
        let directory = fixture.separate();
        fixture.squash_merge();
        let exclude = fixture.source.path.join(".git/info/exclude");
        fs::create_dir_all(exclude.parent().unwrap()).unwrap();
        fs::write(exclude, ".env\ntarget/\n").unwrap();
        fs::create_dir(directory.join("target")).unwrap();
        fs::write(directory.join("target/out"), "产物").unwrap();
        fs::write(directory.join(".env"), "KEY=1").unwrap();
        let worktrees = fixture.worktrees();
        let settle = || settle_local(&fixture.source, Some(&worktrees), &pull(), &everything());
        assert_eq!(settle().len(), 1);
        assert!(directory.join(".env").exists());
        fs::remove_file(directory.join(".env")).unwrap();
        assert_eq!(settle(), Vec::<String>::new());
        assert!(!directory.exists());
    }

    #[test]
    fn a_branch_is_removed_after_its_directory_was_deleted_by_hand() {
        let fixture = Fixture::new("gone");
        let directory = fixture.separate();
        fixture.squash_merge();
        fs::remove_dir_all(&directory).unwrap();
        let worktrees = fixture.worktrees();
        assert_eq!(
            settle_local(&fixture.source, Some(&worktrees), &pull(), &everything()),
            Vec::<String>::new()
        );
        assert_eq!(fixture.mine(&["branch", "--list", "topic"]), "");
    }

    #[test]
    fn a_dependency_update_is_merged_only_in_the_state_that_was_confirmed() {
        let ready = GitHubPullRequest {
            head_sha: Some("a".into()),
            mergeable: Some(true),
            mergeable_state: Some("clean".into()),
            ..pull()
        };
        assert_eq!(readiness(&ready, "a"), Readiness::Ready);
        let skipped = |pull: GitHubPullRequest| match readiness(&pull, "a") {
            Readiness::Skip { conflict, .. } => Some(conflict),
            _ => None,
        };
        assert_eq!(
            readiness(
                &GitHubPullRequest {
                    mergeable: None,
                    mergeable_state: Some("unknown".into()),
                    ..ready.clone()
                },
                "a"
            ),
            Readiness::Undecided
        );
        assert_eq!(
            skipped(GitHubPullRequest {
                mergeable: Some(false),
                mergeable_state: Some("dirty".into()),
                ..ready.clone()
            }),
            Some(true)
        );
        for changed in [
            GitHubPullRequest {
                head_sha: Some("b".into()),
                ..ready.clone()
            },
            GitHubPullRequest {
                state: "closed".into(),
                ..ready.clone()
            },
            GitHubPullRequest {
                mergeable_state: Some("unstable".into()),
                ..ready
            },
        ] {
            assert_eq!(skipped(changed), Some(false));
        }
    }
}
