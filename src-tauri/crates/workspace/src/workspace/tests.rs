use super::bulk::{remote_sync_needs, sync_repo};
use super::file_browser::{
    delete_repo_file, repo_file_entries, repo_file_preview, MAX_FILE_PREVIEW_BYTES,
};
use super::github::{
    add_pull_request_reviewers_from_reviews, forget_remote_repo_shortcut,
    github_actions_permissions_payload, github_artifact_entry_path, github_artifact_file_from_zip,
    github_artifact_preview_from_bytes, github_branch_from_response, github_commit_file_changes,
    github_content_items_to_file_entries, github_contribution_result,
    github_development_items_from_timeline, github_file_preview_from_content,
    github_graphql_errors_require_read_project, github_issue_cache_key, github_issue_from_response,
    github_issue_project_items_from_graphql, github_organization_graphql_repositories,
    github_organization_profile_from_response, github_project_cache_repo_key,
    github_pull_request_cache_key, github_pull_request_reviewers_from_requested,
    github_pull_request_search_query, github_pull_request_search_required, github_readme_endpoint,
    github_readme_image_path, github_readme_image_paths, github_release_asset_name,
    github_release_from_response, github_release_upload_base_url,
    github_release_validate_asset_file_size, github_repo_management_from_response,
    github_repository_visibility_is_public, github_require_scope,
    github_review_comment_timeline_item_from_response, github_review_timeline_item_from_response,
    github_ruleset_summary_from_response, github_timeline_item_from_response,
    github_update_repo_settings_payload, github_validate_release_for_artifact_asset,
    github_workflow_artifact_from_response, github_workflow_definition_from_file,
    github_workflow_job_from_response, github_workflow_permissions_payload,
    github_workflow_run_from_response, github_workflow_runs_cache_key,
    normalize_github_content_path, normalize_github_repo_input, normalize_github_topics,
    normalize_scope_list, parse_github_datetime, parse_next_page, remember_remote_repo_shortcut,
    sort_github_discussion_timeline, GitHubAssigneeResponse, GitHubBranchResponse,
    GitHubCommitFileResponse, GitHubContentFileResponse, GitHubContentListItem, GitHubGraphQlError,
    GitHubIssueMilestoneResponse, GitHubIssueProjectsGraphQlData, GitHubIssueResponse,
    GitHubIssueTimelineResponse, GitHubIssueTimelineSourceIssueResponse,
    GitHubIssueTimelineSourceResponse, GitHubLabelResponse, GitHubOrganizationGraphQlOrganization,
    GitHubOrganizationGraphQlRepositoryConnection, GitHubOrganizationProfileResponse,
    GitHubPullRequestReviewCommentResponse, GitHubPullRequestReviewResponse,
    GitHubPullRequestSearchQuery, GitHubPullRequestUserResponse, GitHubReadmeLocation,
    GitHubReleaseAssetResponse, GitHubReleaseResponse, GitHubReleaseUserResponse,
    GitHubRepoLicenseResponse, GitHubRepoOwnerResponse, GitHubRepoResponse,
    GitHubRepositoryVisibilityResponse, GitHubRequestedReviewersResponse,
    GitHubRulesetSummaryResponse, GitHubRuntimeState, GitHubTeamResponse,
    GitHubWorkflowActorResponse, GitHubWorkflowArtifactResponse, GitHubWorkflowJobResponse,
    GitHubWorkflowJobStepResponse, GitHubWorkflowResponse, GitHubWorkflowRunResponse,
    GITHUB_DELETE_REPO_SCOPE, GITHUB_READ_PROJECT_SCOPE, GITHUB_RELEASE_ASSET_MAX_BYTES,
    GITHUB_REPO_SCOPE, GITHUB_SCOPE,
};
use super::launch::{
    clear_launch_logs, complete_launch_status, current_launch_status, idle_launch_status,
    infer_launch_candidates, infer_launch_config, push_launch_log, remember_launch_start,
    repo_get_launch_logs, repo_list_launch_history, set_launch_status_for_tests,
    LaunchOutputParser,
};
#[cfg(target_os = "macos")]
use super::launch::{macos_launch_process, resolve_macos_launch_shell, stop_launch_process_tree};

use super::readme::readme_image_data_urls;
use super::repos::{
    add_repo_files_to_gitignore, bootstrap_unborn_from_remotes, cached_managed_repos,
    canonical_repo_path, checkout_branch_at, commit_file_change_from_status,
    commit_file_changes_from_outputs, commit_file_numstats, commit_file_patches,
    commit_file_statuses, configured_rebase_target, conflict_operation, conflict_operation_args,
    create_branch_at, create_clone_parent_directories, current_branch_upstream, delete_branch_at,
    discard_all_repo_local_changes, discard_repo_files, ensure_clone_checkout,
    expand_repo_paths_with_root_worktrees, filter_hidden_repos, git_common_dir,
    git_worktree_entries, infer_clone_directory_name, inspect_clone_target, is_conflict_status,
    language_for_path, lightweight_managed_repos, local_branch_exists, managed_repo_paths,
    managed_repo_paths_and_prune_stale, merge_branch_at, normalize_clone_directory_name,
    normalize_git_remote_error, normalize_stash_id, parse_conflict_hunks, parse_github_remote,
    parse_status_snapshot, plan_workspace_clone, prepare_pull_local_changes,
    remove_created_empty_directories, rename_branch_at, repo_branches, repo_changes,
    repo_conflicts, repo_has_head, repo_head_language_stats, repo_history, repo_id,
    repo_status_entries, resolve_conflict_content, resolve_remote_sync_config,
    resolve_repo_worktree, restore_pull_local_changes, run_configured_pull_with_config,
    run_multi_remote_push, sanitize_clone_path_segment, save_conflict_file, selected_repo_files,
    should_retry_clone_with_system_git, should_skip_language_path, status_pair, summarize_repo,
    summarize_workspace_repo, sync_result, upsert_workspace_repo_binding,
    validate_clone_directory_name, CloneTargetDisposition, RepoStatusEntry,
};
#[cfg(target_os = "windows")]
use super::repos::{validate_clone_target_length, MAX_PORTABLE_CLONE_TARGET_UTF16};
use super::settings::{
    add_managed_repo_id, apply_repo_placement, create_repo_group, delete_repo_group, load_settings,
    migrate_remote_repo_shortcuts, move_repo_to_group, prune_deleted_repo_settings,
    reconcile_organization_repo_groups, remove_managed_repo_path, remove_system_git_repo_id,
    rename_repo_group, repo_path_from_id, save_settings,
    scan_contribution_identity_recommendations, visible_workspace_settings,
};
use super::shared::{
    cached_local_contribution_count, collect_local_contribution_counts, compatible_path_text,
    contribution_identity_matches, current_utc_day_index, days_from_civil, format_day_index,
    local_contribution_identities, normalize_local_contribution_repo_id, now_millis,
    remove_local_contribution_cache, write_local_contribution_cache,
};
use super::tasks::task_priority_rank;
use crate::runtime::{WorkspaceContext, WorkspaceRuntime};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use lilia_github_contracts::workspace::{
    CachedRepoSummary, ContributionIdentity, ContributionIdentityRecommendationConfidence,
    GitHubBindingMetadata, GitHubContributionDay, GitHubDiscussionTimelineItem, GitHubIssue,
    GitHubOrganizationProfileView, GitHubOwnerKind, GitHubProjectCache, GitHubPullRequest,
    GitHubRelease, GitHubReleaseAsset, GitHubRepoActionsPermissionsRequest,
    GitHubRepoWorkflowPermissionsRequest, GitHubRepositoryOwner, GitHubUpdateRepoSettingsRequest,
    LanguageStat, LocalContributionDayCache, ProjectLaunchConfig, ProjectLaunchState,
    ProjectLaunchStatus, RemoteRepoShortcut, RepoConflictChoice, RepoConflictChoiceSide,
    RepoConflictOperation, RepoPullLocalChangesMode, RepoRemoteBranchState,
    RepoRemoteOperationStep, RepoRemoteSyncConfig, RepoRemoteSyncPolicy, RepoSummary, RepoWorktree,
    WorkspaceCloneRepoRequest, WorkspaceCloneRepositoryRef, WorkspaceCloneTarget,
    WorkspaceRepoGroup, WorkspaceRepoPlacement, WorkspaceRepositoryBinding, WorkspaceSettings,
    WorkspaceStartupCache,
};
use lilia_github_github::{GitHubIssueCacheQuery, GitHubPullRequestCacheQuery};
use std::collections::{HashMap, HashSet};
#[cfg(target_os = "macos")]
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
#[cfg(target_os = "macos")]
use std::os::unix::fs::PermissionsExt;
#[cfg(target_os = "macos")]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(target_os = "macos")]
use std::process::Stdio;
use std::sync::{Arc, Mutex};

pub(super) struct NoopWorkspaceRuntime;

impl WorkspaceRuntime for NoopWorkspaceRuntime {
    fn store_get(
        &self,
        _file: &str,
        _key: &str,
    ) -> Result<Option<serde_json::Value>, crate::runtime::StoreError> {
        Ok(None)
    }

    fn store_set(
        &self,
        _file: &str,
        _key: &str,
        _value: serde_json::Value,
    ) -> Result<(), crate::runtime::StoreError> {
        Ok(())
    }

    fn store_delete(&self, _file: &str, _key: &str) -> Result<(), crate::runtime::StoreError> {
        Ok(())
    }

    fn store_save(&self, _file: &str) -> Result<(), crate::runtime::StoreError> {
        Ok(())
    }

    fn pick_folder(&self, _title: Option<&str>) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn pick_files(&self, _title: Option<&str>) -> Result<Option<Vec<String>>, String> {
        Ok(None)
    }

    fn open_path(&self, _path: &str, _with: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    fn open_url(&self, _url: &str, _with: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    fn emit(&self, _event: &str, _payload: serde_json::Value) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Default)]
struct SettingsStoreRuntime {
    values: Mutex<HashMap<(String, String), serde_json::Value>>,
    events: Mutex<Vec<serde_json::Value>>,
}

impl WorkspaceRuntime for SettingsStoreRuntime {
    fn store_get(
        &self,
        file: &str,
        key: &str,
    ) -> Result<Option<serde_json::Value>, crate::runtime::StoreError> {
        Ok(self
            .values
            .lock()
            .unwrap()
            .get(&(file.to_string(), key.to_string()))
            .cloned())
    }

    fn store_set(
        &self,
        file: &str,
        key: &str,
        value: serde_json::Value,
    ) -> Result<(), crate::runtime::StoreError> {
        self.values
            .lock()
            .unwrap()
            .insert((file.to_string(), key.to_string()), value);
        Ok(())
    }

    fn store_delete(&self, file: &str, key: &str) -> Result<(), crate::runtime::StoreError> {
        self.values
            .lock()
            .unwrap()
            .remove(&(file.to_string(), key.to_string()));
        Ok(())
    }

    fn store_save(&self, _file: &str) -> Result<(), crate::runtime::StoreError> {
        Ok(())
    }

    fn pick_folder(&self, _title: Option<&str>) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn pick_files(&self, _title: Option<&str>) -> Result<Option<Vec<String>>, String> {
        Ok(None)
    }

    fn open_path(&self, _path: &str, _with: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    fn open_url(&self, _url: &str, _with: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    fn emit(&self, _event: &str, payload: serde_json::Value) -> Result<(), String> {
        self.events.lock().unwrap().push(payload);
        Ok(())
    }
}

fn launch_effect_counts(
    app: &WorkspaceContext,
    runtime: &SettingsStoreRuntime,
    repo_id: &str,
) -> (usize, usize, usize) {
    (
        repo_get_launch_logs(app.clone(), repo_id.to_string(), None)
            .unwrap()
            .len(),
        repo_list_launch_history(app.clone(), repo_id.to_string())
            .unwrap()
            .len(),
        runtime.events.lock().unwrap().len(),
    )
}

#[test]
fn launch_stop_returns_canonical_status_after_watcher_completion() {
    let runtime = Arc::new(SettingsStoreRuntime::default());
    let app = WorkspaceContext::new(runtime.clone());
    let repo_id = "repo-a";
    let pid = 41;
    set_launch_status_for_tests(
        &app,
        ProjectLaunchStatus {
            state: ProjectLaunchState::Running,
            pid: Some(pid),
            command: Some("yarn dev".to_string()),
            started_at: Some(1),
            ..idle_launch_status(repo_id)
        },
    );
    remember_launch_start(&app, repo_id, "yarn dev", Path::new(".")).unwrap();

    complete_launch_status(
        &app,
        repo_id,
        pid,
        ProjectLaunchState::Exited,
        Some(143),
        None,
        "watcher completion".to_string(),
    )
    .unwrap();
    let effect_counts = launch_effect_counts(&app, &runtime, repo_id);
    assert_eq!(effect_counts, (1, 1, 1));
    let history = repo_list_launch_history(app.clone(), repo_id.to_string()).unwrap();
    assert_eq!(history[0].state, ProjectLaunchState::Exited);

    let _ = complete_launch_status(
        &app,
        repo_id,
        pid,
        ProjectLaunchState::Exited,
        Some(0),
        None,
        "stop completion".to_string(),
    );
    let stop_status = current_launch_status(&app, repo_id);
    assert_eq!(stop_status.state, ProjectLaunchState::Exited);
    assert_eq!(stop_status.exit_code, Some(143));
    assert_eq!(launch_effect_counts(&app, &runtime, repo_id), effect_counts);

    set_launch_status_for_tests(
        &app,
        ProjectLaunchStatus {
            state: ProjectLaunchState::Running,
            pid: Some(pid + 1),
            started_at: Some(2),
            exit_code: None,
            ..stop_status
        },
    );
    let _ = complete_launch_status(
        &app,
        repo_id,
        pid,
        ProjectLaunchState::Exited,
        Some(0),
        None,
        "stale completion".to_string(),
    );
    let stale_status = current_launch_status(&app, repo_id);
    assert_eq!(stale_status.state, ProjectLaunchState::Running);
    assert_eq!(stale_status.pid, Some(pid + 1));
    assert_eq!(launch_effect_counts(&app, &runtime, repo_id), effect_counts);
}

pub(super) fn temp_dir(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("lilia-github-{name}-{}", now_millis()));
    fs::create_dir_all(&path).unwrap();
    path
}

fn write_package(path: &Path, body: &str) {
    fs::write(path.join("package.json"), body).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn macos_launch_process_loads_user_shell_profiles() {
    let resolution_home = temp_dir("macos-launch-shell-resolution");
    let non_executable_shell = resolution_home.join("non-executable");
    fs::write(&non_executable_shell, "#!/bin/sh\n").unwrap();
    assert_eq!(
        resolve_macos_launch_shell(Some(OsStr::new("/bin/zsh"))),
        PathBuf::from("/bin/zsh")
    );
    for shell in [
        Some(OsStr::new("zsh")),
        Some(OsStr::new("/missing/lilia-shell")),
        Some(non_executable_shell.as_os_str()),
        None,
    ] {
        assert_eq!(resolve_macos_launch_shell(shell), PathBuf::from("/bin/zsh"));
    }
    fs::remove_dir_all(resolution_home).unwrap();

    for (name, shell, profiles) in [
        (
            "zsh",
            "/bin/zsh",
            &[
                (".zprofile", "export LILIA_PROFILE=loaded\n"),
                (".zshrc", "export PATH=\"$HOME/bin:$PATH\"\n"),
            ][..],
        ),
        (
            "bash",
            "/bin/bash",
            &[(
                ".bash_profile",
                "export LILIA_PROFILE=loaded\nexport PATH=\"$HOME/bin:$PATH\"\n",
            )][..],
        ),
    ] {
        let home = temp_dir(&format!("macos-launch-{name}-profile"));
        let bin = home.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let yarn = bin.join("yarn");
        fs::write(
            &yarn,
            "#!/bin/sh\nprintf '%s:lilia-yarn\\n' \"$LILIA_PROFILE\"\n",
        )
        .unwrap();
        fs::set_permissions(&yarn, fs::Permissions::from_mode(0o755)).unwrap();
        for (file, contents) in profiles {
            fs::write(home.join(file), contents).unwrap();
        }

        let output = macos_launch_process(Path::new(shell), "yarn --version")
            .env_clear()
            .env("HOME", &home)
            .env("USER", "lilia-test")
            .env("LOGNAME", "lilia-test")
            .env("SHELL", shell)
            .env("PATH", "/usr/bin:/bin")
            .env("ZDOTDIR", &home)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{name} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "loaded:lilia-yarn"
        );
        fs::remove_dir_all(home).unwrap();
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_stop_launch_forces_stubborn_shell_process_group_to_exit() {
    let home = temp_dir("macos-stubborn-launch-process");
    let ready = home.join("ready");
    let mut process = macos_launch_process(
        Path::new("/bin/dash"),
        "trap '' TERM; : > \"$LILIA_READY\"; while :; do sleep 1; done",
    );
    unsafe {
        process.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = process
        .env("LILIA_READY", &ready)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    for _ in 0..100 {
        if ready.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ready.exists(), "stubborn shell did not become ready");
    stop_launch_process_tree(child.id()).unwrap();
    assert!(!child.wait().unwrap().success());
    fs::remove_dir_all(home).unwrap();
}

pub(super) fn run_git(path: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
}

pub(super) fn git_stdout(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

pub(super) fn init_git_repo(path: &Path) {
    fs::create_dir_all(path).unwrap();
    run_git(path, &["init"]);
    run_git(path, &["config", "user.email", "test@example.com"]);
    run_git(path, &["config", "user.name", "Test User"]);
}

fn init_merge_conflict_repo(name: &str) -> PathBuf {
    let repo = temp_dir(name);
    init_git_repo(&repo);
    fs::write(repo.join("one.txt"), "base one\n").unwrap();
    fs::write(repo.join("two.txt"), "base two\n").unwrap();
    fs::write(repo.join("safe.txt"), "unchanged\n").unwrap();
    run_git(&repo, &["add", "."]);
    run_git(&repo, &["commit", "-m", "base"]);
    run_git(&repo, &["branch", "-M", "main"]);

    run_git(&repo, &["checkout", "-b", "feature"]);
    fs::write(repo.join("one.txt"), "feature one\n").unwrap();
    fs::write(repo.join("two.txt"), "feature two\n").unwrap();
    run_git(&repo, &["commit", "-am", "feature"]);

    run_git(&repo, &["checkout", "main"]);
    fs::write(repo.join("one.txt"), "main one\n").unwrap();
    fs::write(repo.join("two.txt"), "main two\n").unwrap();
    run_git(&repo, &["commit", "-am", "main"]);

    let output = Command::new("git")
        .args(["merge", "--no-ff", "feature"])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert!(!output.status.success(), "merge should create conflicts");
    assert_eq!(repo_conflicts(&repo).files.len(), 2);
    repo
}

#[test]
fn remote_sync_defaults_to_upstream_without_origin() {
    let root = temp_dir("remote-policy-upstream");
    let repo = root.join("repo");
    let remote = root.join("fork.git");
    init_git_repo(&repo);
    fs::write(repo.join("tracked.txt"), "initial\n").unwrap();
    run_git(&repo, &["add", "tracked.txt"]);
    run_git(&repo, &["commit", "-m", "initial"]);
    run_git(&repo, &["branch", "-M", "main"]);
    fs::create_dir_all(&remote).unwrap();
    run_git(&remote, &["init", "--bare"]);
    run_git(
        &repo,
        &["remote", "add", "fork", remote.to_string_lossy().as_ref()],
    );
    run_git(&repo, &["push", "--set-upstream", "fork", "main"]);

    let config = resolve_remote_sync_config(&WorkspaceSettings::default(), "repo", &repo).unwrap();

    assert_eq!(config.policy, None);
    assert_eq!(config.resolved_policy.primary_remote, "fork");
    assert_eq!(config.resolved_policy.pull_remotes, vec!["fork"]);
    assert_eq!(config.resolved_policy.push_remotes, vec!["fork"]);
    assert!(config.validation_errors.is_empty());
    assert_eq!(
        summarize_repo(&root, &repo).remote_url.as_deref(),
        Some(remote.to_string_lossy().as_ref())
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn saved_remote_sync_policy_reports_deleted_remote() {
    let root = temp_dir("remote-policy-stale");
    let repo = root.join("repo");
    init_git_repo(&repo);
    let mut settings = WorkspaceSettings::default();
    settings.repo_remote_sync_policies.insert(
        "repo".to_string(),
        RepoRemoteSyncPolicy {
            primary_remote: "missing".to_string(),
            pull_remotes: vec!["missing".to_string()],
            push_remotes: Vec::new(),
        },
    );

    let config = resolve_remote_sync_config(&settings, "repo", &repo).unwrap();

    assert!(!config.validation_errors.is_empty());
    assert!(config
        .validation_errors
        .iter()
        .any(|message| message.contains("missing")));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn remote_sync_needs_only_counts_configured_roles() {
    let summary = test_repo_summary(|summary| {
        summary.remote_branch_states = vec![
            RepoRemoteBranchState {
                remote: "source".to_string(),
                remote_branch: "main".to_string(),
                exists: true,
                ahead: 1,
                behind: 2,
                needs_pull: true,
                needs_push: true,
                upstream: true,
            },
            RepoRemoteBranchState {
                remote: "mirror".to_string(),
                remote_branch: "main".to_string(),
                exists: true,
                ahead: 1,
                behind: 0,
                needs_pull: false,
                needs_push: true,
                upstream: false,
            },
        ];
    });
    let policy = RepoRemoteSyncPolicy {
        primary_remote: "source".to_string(),
        pull_remotes: vec!["source".to_string()],
        push_remotes: vec!["mirror".to_string()],
    };

    let needs = remote_sync_needs(&summary, &policy);

    assert!(needs.pull);
    assert!(needs.push);
    assert!(needs.divergent);
    assert!(needs.unpushable_commits);
}

#[test]
fn default_rebase_target_uses_configured_pull_remote() {
    let root = temp_dir("configured-rebase-target");
    let repo = root.join("repo");
    init_git_repo(&repo);
    fs::write(repo.join("tracked.txt"), "initial\n").unwrap();
    run_git(&repo, &["add", "tracked.txt"]);
    run_git(&repo, &["commit", "-m", "initial"]);
    run_git(&repo, &["branch", "-M", "topic"]);
    run_git(
        &repo,
        &["remote", "add", "old", "https://example.com/old.git"],
    );
    run_git(
        &repo,
        &["remote", "add", "new", "https://example.com/new.git"],
    );
    run_git(&repo, &["config", "branch.topic.remote", "old"]);
    run_git(
        &repo,
        &["config", "branch.topic.merge", "refs/heads/review"],
    );

    assert_eq!(
        configured_rebase_target(&repo, "new", None).unwrap(),
        "new/topic"
    );
    assert_eq!(
        configured_rebase_target(&repo, "new", Some("old/review".to_string())).unwrap(),
        "old/review"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn multi_remote_fetch_failure_does_not_change_head() {
    let root = temp_dir("multi-fetch-atomic");
    let repo = root.join("repo");
    let primary = root.join("primary.git");
    init_git_repo(&repo);
    fs::write(repo.join("tracked.txt"), "initial\n").unwrap();
    run_git(&repo, &["add", "tracked.txt"]);
    run_git(&repo, &["commit", "-m", "initial"]);
    run_git(&repo, &["branch", "-M", "main"]);
    fs::create_dir_all(&primary).unwrap();
    run_git(&primary, &["init", "--bare"]);
    run_git(
        &repo,
        &[
            "remote",
            "add",
            "primary",
            primary.to_string_lossy().as_ref(),
        ],
    );
    run_git(&repo, &["push", "--set-upstream", "primary", "main"]);
    let initial_head = git_stdout(&repo, &["rev-parse", "HEAD"]);
    fs::write(repo.join("tracked.txt"), "remote update\n").unwrap();
    run_git(&repo, &["add", "tracked.txt"]);
    run_git(&repo, &["commit", "-m", "remote update"]);
    run_git(&repo, &["push", "primary", "main"]);
    run_git(&repo, &["reset", "--hard", &initial_head]);
    run_git(
        &repo,
        &[
            "remote",
            "add",
            "broken",
            root.join("missing.git").to_string_lossy().as_ref(),
        ],
    );
    let config = RepoRemoteSyncConfig {
        remotes: Vec::new(),
        policy: None,
        resolved_policy: RepoRemoteSyncPolicy {
            primary_remote: "primary".to_string(),
            pull_remotes: vec!["primary".to_string(), "broken".to_string()],
            push_remotes: Vec::new(),
        },
        validation_errors: Vec::new(),
    };
    let app = WorkspaceContext::new(Arc::new(NoopWorkspaceRuntime));

    let result = run_configured_pull_with_config(
        &app,
        &root,
        &repo,
        &config,
        Some(RepoPullLocalChangesMode::Reject),
        true,
    )
    .unwrap();

    assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), initial_head);
    assert_eq!(result.status, "partial");
    assert!(result
        .steps
        .iter()
        .any(|step| step.remote == "primary" && step.status == "success"));
    assert!(result
        .steps
        .iter()
        .any(|step| step.remote == "broken" && step.status == "error"));
    assert!(!result.steps.iter().any(|step| step.operation == "merge"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn pull_bootstraps_unborn_branch_and_preserves_untracked_files() {
    let root = temp_dir("pull-unborn-bootstrap");
    let source = root.join("source");
    let repo = root.join("repo");
    let remote = root.join("remote.git");
    init_git_repo(&source);
    fs::write(source.join("tracked.txt"), "remote content\n").unwrap();
    run_git(&source, &["add", "tracked.txt"]);
    run_git(&source, &["commit", "-m", "initial"]);
    run_git(&source, &["branch", "-M", "main"]);
    fs::create_dir_all(&remote).unwrap();
    run_git(&remote, &["init", "--bare"]);
    run_git(
        &source,
        &["remote", "add", "origin", remote.to_string_lossy().as_ref()],
    );
    run_git(&source, &["push", "origin", "main"]);

    init_git_repo(&repo);
    run_git(
        &repo,
        &["remote", "add", "origin", remote.to_string_lossy().as_ref()],
    );
    fs::write(repo.join("local.txt"), "local content\n").unwrap();
    let config = RepoRemoteSyncConfig {
        remotes: Vec::new(),
        policy: None,
        resolved_policy: RepoRemoteSyncPolicy {
            primary_remote: "origin".to_string(),
            pull_remotes: vec!["origin".to_string()],
            push_remotes: vec!["origin".to_string()],
        },
        validation_errors: Vec::new(),
    };
    let app = WorkspaceContext::new(Arc::new(NoopWorkspaceRuntime));

    let result = run_configured_pull_with_config(
        &app,
        &root,
        &repo,
        &config,
        Some(RepoPullLocalChangesMode::Stash),
        false,
    )
    .unwrap();

    assert_eq!(result.status, "success");
    assert!(repo_has_head(&repo));
    assert_eq!(result.summary.current_branch.as_deref(), Some("main"));
    assert_eq!(
        fs::read_to_string(repo.join("tracked.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "remote content\n"
    );
    assert_eq!(
        fs::read_to_string(repo.join("local.txt")).unwrap(),
        "local content\n"
    );
    assert!(result.steps.iter().all(|step| step.status != "error"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unborn_bootstrap_rejects_or_discards_local_files_by_selected_mode() {
    let root = temp_dir("pull-unborn-local-modes");
    let source = root.join("source");
    let remote = root.join("remote.git");
    init_git_repo(&source);
    fs::write(source.join("tracked.txt"), "remote\n").unwrap();
    run_git(&source, &["add", "tracked.txt"]);
    run_git(&source, &["commit", "-m", "initial"]);
    run_git(&source, &["branch", "-M", "main"]);
    fs::create_dir_all(&remote).unwrap();
    run_git(&remote, &["init", "--bare"]);
    run_git(
        &source,
        &["remote", "add", "origin", remote.to_string_lossy().as_ref()],
    );
    run_git(&source, &["push", "origin", "main"]);
    let remotes = vec!["origin".to_string()];

    let rejected = root.join("rejected");
    init_git_repo(&rejected);
    run_git(
        &rejected,
        &["remote", "add", "origin", remote.to_string_lossy().as_ref()],
    );
    run_git(&rejected, &["fetch", "origin"]);
    fs::write(rejected.join("local.txt"), "keep\n").unwrap();
    let rejected_summary = summarize_repo(&root, &rejected);
    assert!(bootstrap_unborn_from_remotes(
        &rejected,
        &rejected_summary,
        &remotes,
        Some(RepoPullLocalChangesMode::Reject),
        "pull",
    )
    .is_err());
    assert!(!repo_has_head(&rejected));
    assert!(rejected.join("local.txt").exists());

    let discarded = root.join("discarded");
    init_git_repo(&discarded);
    run_git(
        &discarded,
        &["remote", "add", "origin", remote.to_string_lossy().as_ref()],
    );
    run_git(&discarded, &["fetch", "origin"]);
    fs::write(discarded.join("local.txt"), "discard\n").unwrap();
    run_git(&discarded, &["add", "local.txt"]);
    let discarded_summary = summarize_repo(&root, &discarded);
    assert!(bootstrap_unborn_from_remotes(
        &discarded,
        &discarded_summary,
        &remotes,
        Some(RepoPullLocalChangesMode::Discard),
        "pull",
    )
    .unwrap()
    .is_some());
    assert!(repo_has_head(&discarded));
    assert!(!discarded.join("local.txt").exists());
    assert!(discarded.join("tracked.txt").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn multi_remote_push_continues_after_non_fast_forward_failure() {
    let root = temp_dir("multi-push-partial");
    let repo = root.join("repo");
    let competing = root.join("competing");
    let primary = root.join("primary.git");
    let mirror = root.join("mirror.git");
    for bare in [&primary, &mirror] {
        fs::create_dir_all(bare).unwrap();
        run_git(bare, &["init", "--bare"]);
    }
    init_git_repo(&repo);
    fs::write(repo.join("tracked.txt"), "local\n").unwrap();
    run_git(&repo, &["add", "tracked.txt"]);
    run_git(&repo, &["commit", "-m", "local"]);
    run_git(&repo, &["branch", "-M", "main"]);
    init_git_repo(&competing);
    fs::write(competing.join("tracked.txt"), "remote\n").unwrap();
    run_git(&competing, &["add", "tracked.txt"]);
    run_git(&competing, &["commit", "-m", "remote"]);
    run_git(&competing, &["branch", "-M", "main"]);
    run_git(
        &competing,
        &[
            "remote",
            "add",
            "primary",
            primary.to_string_lossy().as_ref(),
        ],
    );
    run_git(&competing, &["push", "primary", "main"]);
    run_git(
        &repo,
        &[
            "remote",
            "add",
            "primary",
            primary.to_string_lossy().as_ref(),
        ],
    );
    run_git(
        &repo,
        &["remote", "add", "mirror", mirror.to_string_lossy().as_ref()],
    );
    let config = RepoRemoteSyncConfig {
        remotes: Vec::new(),
        policy: None,
        resolved_policy: RepoRemoteSyncPolicy {
            primary_remote: "primary".to_string(),
            pull_remotes: vec!["primary".to_string()],
            push_remotes: vec!["primary".to_string(), "mirror".to_string()],
        },
        validation_errors: Vec::new(),
    };
    let app = WorkspaceContext::new(Arc::new(NoopWorkspaceRuntime));

    let steps = run_multi_remote_push(&app, &repo, &config, None, None, false).unwrap();
    let result = sync_result(&root, &repo, steps, "push");

    assert_eq!(result.status, "partial");
    assert!(result.message.starts_with("primary："));
    assert!(result.message.contains("failed to push some refs"));
    assert!(result
        .steps
        .iter()
        .any(|step| step.remote == "primary" && step.status == "error"));
    assert!(result
        .steps
        .iter()
        .any(|step| step.remote == "mirror" && step.status == "success"));
    assert_eq!(
        git_stdout(&mirror, &["rev-parse", "refs/heads/main"]),
        git_stdout(&repo, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        git_stdout(
            &repo,
            &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]
        ),
        "mirror/main"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repo_discards_tracked_worktree_changes() {
    let path = temp_dir("discard-tracked");
    init_git_repo(&path);
    fs::write(path.join("app.ts"), "before\n").unwrap();
    run_git(&path, &["add", "app.ts"]);
    run_git(&path, &["commit", "-m", "initial"]);
    fs::write(path.join("app.ts"), "after\n").unwrap();

    discard_repo_files(&path, vec!["app.ts".to_string()]).unwrap();

    assert_eq!(
        fs::read_to_string(path.join("app.ts"))
            .unwrap()
            .replace("\r\n", "\n"),
        "before\n"
    );
    assert!(repo_status_entries(&path).is_empty());
}

#[test]
fn repo_discards_untracked_files() {
    let path = temp_dir("discard-untracked");
    init_git_repo(&path);
    fs::write(path.join("tracked.ts"), "tracked\n").unwrap();
    run_git(&path, &["add", "tracked.ts"]);
    run_git(&path, &["commit", "-m", "initial"]);
    fs::write(path.join("scratch.ts"), "scratch\n").unwrap();

    discard_repo_files(&path, vec!["scratch.ts".to_string()]).unwrap();

    assert!(!path.join("scratch.ts").exists());
    assert!(repo_status_entries(&path).is_empty());
}

#[test]
fn pull_local_changes_stash_cleans_and_restores_worktree() {
    let path = temp_dir("pull-stash-local-changes");
    init_git_repo(&path);
    fs::write(path.join("tracked.ts"), "tracked\n").unwrap();
    run_git(&path, &["add", "tracked.ts"]);
    run_git(&path, &["commit", "-m", "initial"]);
    fs::write(path.join("tracked.ts"), "changed\n").unwrap();
    fs::write(path.join("scratch.ts"), "scratch\n").unwrap();

    let summary = summarize_repo(&path, &path);
    let local_changes = prepare_pull_local_changes(
        &path,
        &summary,
        Some(RepoPullLocalChangesMode::Stash),
        "pull",
    )
    .unwrap();

    assert!(repo_status_entries(&path).is_empty());
    restore_pull_local_changes(&path, local_changes).unwrap();
    let entries = repo_status_entries(&path);
    assert!(entries.iter().any(|entry| entry.path == "tracked.ts"));
    assert!(entries.iter().any(|entry| entry.path == "scratch.ts"));
    assert_eq!(
        fs::read_to_string(path.join("tracked.ts"))
            .unwrap()
            .replace("\r\n", "\n"),
        "changed\n"
    );
}

#[test]
fn pull_local_changes_discard_removes_tracked_staged_and_untracked_but_keeps_ignored() {
    let path = temp_dir("pull-discard-local-changes");
    init_git_repo(&path);
    fs::write(path.join(".gitignore"), "ignored.log\n").unwrap();
    fs::write(path.join("tracked.ts"), "tracked\n").unwrap();
    fs::write(path.join("staged.ts"), "staged\n").unwrap();
    run_git(&path, &["add", ".gitignore", "tracked.ts", "staged.ts"]);
    run_git(&path, &["commit", "-m", "initial"]);
    fs::write(path.join("tracked.ts"), "changed\n").unwrap();
    fs::write(path.join("staged.ts"), "changed staged\n").unwrap();
    run_git(&path, &["add", "staged.ts"]);
    fs::write(path.join("scratch.ts"), "scratch\n").unwrap();
    fs::write(path.join("ignored.log"), "ignored\n").unwrap();

    discard_all_repo_local_changes(&path).unwrap();

    assert_eq!(
        fs::read_to_string(path.join("tracked.ts"))
            .unwrap()
            .replace("\r\n", "\n"),
        "tracked\n"
    );
    assert_eq!(
        fs::read_to_string(path.join("staged.ts"))
            .unwrap()
            .replace("\r\n", "\n"),
        "staged\n"
    );
    assert!(!path.join("scratch.ts").exists());
    assert!(path.join("ignored.log").exists());
    assert!(repo_status_entries(&path).is_empty());
}

#[test]
fn repo_adds_untracked_files_to_gitignore_once() {
    let path = temp_dir("gitignore-untracked");
    init_git_repo(&path);
    fs::write(path.join("tracked.ts"), "tracked\n").unwrap();
    run_git(&path, &["add", "tracked.ts"]);
    run_git(&path, &["commit", "-m", "initial"]);
    fs::create_dir_all(path.join("logs")).unwrap();
    fs::write(path.join("logs").join("output.log"), "log\n").unwrap();

    add_repo_files_to_gitignore(
        &path,
        vec!["logs/output.log".to_string(), "logs/output.log".to_string()],
    )
    .unwrap();

    assert_eq!(
        fs::read_to_string(path.join(".gitignore")).unwrap(),
        "logs/output.log\n"
    );
}

#[test]
fn repo_changes_include_untracked_file_diff() {
    let path = temp_dir("untracked-diff");
    init_git_repo(&path);
    fs::write(path.join("tracked.ts"), "tracked\n").unwrap();
    run_git(&path, &["add", "tracked.ts"]);
    run_git(&path, &["commit", "-m", "initial"]);
    fs::create_dir_all(path.join("src")).unwrap();
    fs::write(
        path.join("src").join("new.ts"),
        "export const added = true;\n",
    )
    .unwrap();

    let changes = repo_changes(&path);
    let change = changes
        .iter()
        .find(|change| change.path == "src/new.ts")
        .expect("untracked file should be listed");

    assert!(change.untracked);
    assert!(change.diff.contains("diff --git a/src/new.ts b/src/new.ts"));
    assert!(change.diff.contains("--- /dev/null"));
    assert!(change.diff.contains("+++ b/src/new.ts"));
    assert!(change.diff.contains("+export const added = true;"));
}

fn test_repo_summary(overrides: impl FnOnce(&mut RepoSummary)) -> RepoSummary {
    let mut summary = RepoSummary {
        id: "repo".to_string(),
        name: "repo".to_string(),
        path: "C:/repo".to_string(),
        relative_path: "repo".to_string(),
        current_branch: Some("main".to_string()),
        remote_url: Some("https://github.com/a/repo.git".to_string()),
        github_full_name: Some("a/repo".to_string()),
        github_repository_id: None,
        canonical_remote_url: Some("https://github.com/a/repo.git".to_string()),
        ahead: 0,
        behind: 0,
        remote_branch_states: Vec::new(),
        remotes_needing_pull: 0,
        remotes_needing_push: 0,
        staged_count: 0,
        unstaged_count: 0,
        untracked_count: 0,
        conflict_count: 0,
        conflict_operation: RepoConflictOperation::None,
        last_commit_at: None,
        last_commit_message: None,
        language_stats: Vec::new(),
        language_stats_updated_at: 0,
        worktree: RepoWorktree {
            role: "standalone".to_string(),
            shared_repo_key: "repo:repo".to_string(),
            main_repo_id: None,
        },
    };
    overrides(&mut summary);
    summary
}

#[test]
fn parses_github_remote_variants() {
    assert_eq!(
        parse_github_remote("https://github.com/sena-nana/Lilia.git"),
        Some("sena-nana/Lilia".to_string())
    );
    assert_eq!(
        parse_github_remote("git@github.com:sena-nana/Lilia.git"),
        Some("sena-nana/Lilia".to_string())
    );
    assert_eq!(parse_github_remote("https://example.com/a/b.git"), None);
}

#[test]
fn normalizes_local_contribution_repo_input_only() {
    assert_eq!(
        normalize_local_contribution_repo_id(" local:repo-id "),
        Some("repo-id".to_string())
    );
    assert_eq!(
        normalize_local_contribution_repo_id("repo-id"),
        Some("repo-id".to_string())
    );
    assert_eq!(
        normalize_local_contribution_repo_id("github:sena-nana/LiliaGithub"),
        None
    );
    assert_eq!(
        normalize_local_contribution_repo_id("https://github.com/a/b"),
        None
    );
    assert_eq!(normalize_local_contribution_repo_id(""), None);
}

fn test_remote_shortcut(full_name: &str) -> RemoteRepoShortcut {
    let repo = normalize_github_repo_input(full_name).unwrap();
    RemoteRepoShortcut {
        account_login: Some("account-a".to_string()),
        repository_id: None,
        full_name: repo.full_name,
        name: repo.name,
        private: false,
        archived: false,
        default_branch: Some("main".to_string()),
        html_url: format!("https://github.com/{full_name}"),
        clone_url: format!("https://github.com/{full_name}.git"),
        canonical_remote_url: None,
        favorite: false,
        opened_at: 1,
    }
}

#[test]
fn remote_repo_shortcuts_are_upserted_by_full_name() {
    let mut shortcuts = Vec::new();
    let mut favorite = test_remote_shortcut("sena-nana/Remote");
    favorite.favorite = true;
    remember_remote_repo_shortcut(&mut shortcuts, favorite).unwrap();
    let first_opened_at = shortcuts[0].opened_at;
    let mut updated = test_remote_shortcut("https://github.com/sena-nana/Remote.git");
    updated.private = true;
    updated.clone_url = "https://github.com/sena-nana/Remote-updated.git".to_string();

    remember_remote_repo_shortcut(&mut shortcuts, updated).unwrap();

    assert_eq!(shortcuts.len(), 1);
    assert_eq!(shortcuts[0].full_name, "sena-nana/Remote");
    assert!(shortcuts[0].private);
    assert!(shortcuts[0].favorite);
    assert_eq!(
        shortcuts[0].clone_url,
        "https://github.com/sena-nana/Remote-updated.git"
    );
    assert!(shortcuts[0].opened_at >= first_opened_at);
}

#[test]
fn favorites_and_workspace_groups_survive_settings_round_trip() {
    let runtime = Arc::new(SettingsStoreRuntime::default());
    let app = WorkspaceContext::new(runtime);
    let mut remote = test_remote_shortcut("sena-nana/Remote");
    remote.favorite = true;
    let settings = WorkspaceSettings {
        favorite_repo_ids: vec!["local/repo".to_string()],
        repo_groups: vec![WorkspaceRepoGroup {
            id: "daily".to_string(),
            name: "日常".to_string(),
            organization_login: None,
            repo_ids: vec!["local/repo".to_string()],
        }],
        remote_repo_shortcuts: vec![remote],
        ..WorkspaceSettings::default()
    };

    save_settings(&app, &settings).unwrap();
    let restored = load_settings(&app).unwrap();

    assert_eq!(restored.favorite_repo_ids, vec!["local/repo"]);
    assert_eq!(restored.repo_groups.len(), 1);
    assert_eq!(restored.repo_groups[0].repo_ids, vec!["local/repo"]);
    assert!(restored.remote_repo_shortcuts[0].favorite);
}

#[test]
fn forget_remote_repo_shortcut_removes_only_matching_repo() {
    let mut shortcuts = vec![
        test_remote_shortcut("sena-nana/Keep"),
        test_remote_shortcut("sena-nana/Remove"),
    ];

    forget_remote_repo_shortcut(
        &mut shortcuts,
        "https://github.com/sena-nana/Remove",
        "account-a",
    )
    .unwrap();

    assert_eq!(shortcuts.len(), 1);
    assert_eq!(shortcuts[0].full_name, "sena-nana/Keep");
}

#[test]
fn forget_remote_repo_shortcut_removes_matching_when_stored_as_remote_url() {
    let mut shortcuts = vec![
        {
            let mut item = test_remote_shortcut("sena-nana/Keep");
            item.full_name = "https://github.com/sena-nana/Keep.git".to_string();
            item
        },
        test_remote_shortcut("sena-nana/Remove"),
    ];

    forget_remote_repo_shortcut(&mut shortcuts, "sena-nana/Keep", "account-a").unwrap();

    assert_eq!(shortcuts.len(), 1);
    assert_eq!(shortcuts[0].full_name, "sena-nana/Remove");
}

#[test]
fn remote_repo_shortcuts_are_isolated_by_account() {
    let mut first = test_remote_shortcut("sena-nana/Shared");
    first.repository_id = Some(1);
    let mut second = test_remote_shortcut("sena-nana/Shared");
    second.account_login = Some("account-b".to_string());
    second.repository_id = Some(2);
    let mut shortcuts = Vec::new();

    remember_remote_repo_shortcut(&mut shortcuts, first).unwrap();
    remember_remote_repo_shortcut(&mut shortcuts, second).unwrap();

    assert_eq!(shortcuts.len(), 2);
    assert!(shortcuts.iter().all(|shortcut| {
        shortcut.canonical_remote_url.as_deref() == Some("https://github.com/sena-nana/Shared.git")
    }));
    forget_remote_repo_shortcut(&mut shortcuts, "sena-nana/Shared", "ACCOUNT-A").unwrap();
    assert_eq!(shortcuts.len(), 1);
    assert_eq!(shortcuts[0].account_login.as_deref(), Some("account-b"));
    assert_eq!(shortcuts[0].repository_id, Some(2));
}

#[test]
fn legacy_remote_repo_shortcuts_migrate_to_current_account_and_filter_other_accounts() {
    let mut legacy = test_remote_shortcut("sena-nana/Legacy");
    legacy.account_login = None;
    legacy.canonical_remote_url = None;
    let mut other = test_remote_shortcut("sena-nana/Other");
    other.account_login = Some("account-b".to_string());
    let mut settings = WorkspaceSettings {
        github_binding: Some(GitHubBindingMetadata {
            login: "account-a".to_string(),
            avatar_url: None,
            bound_at: 1,
            scopes: Vec::new(),
            client_id_source: "test".to_string(),
        }),
        remote_repo_shortcuts: vec![legacy, other],
        ..WorkspaceSettings::default()
    };

    assert!(migrate_remote_repo_shortcuts(&mut settings));
    assert_eq!(
        settings.remote_repo_shortcuts[0].account_login.as_deref(),
        Some("account-a")
    );
    assert_eq!(
        settings.remote_repo_shortcuts[0]
            .canonical_remote_url
            .as_deref(),
        Some("https://github.com/sena-nana/Legacy.git")
    );
    assert!(!migrate_remote_repo_shortcuts(&mut settings));

    let visible = visible_workspace_settings(settings.clone());
    assert_eq!(visible.remote_repo_shortcuts.len(), 1);
    assert_eq!(
        visible.remote_repo_shortcuts[0].full_name,
        "sena-nana/Legacy"
    );
    assert_eq!(settings.remote_repo_shortcuts.len(), 2);
}

#[test]
fn legacy_remote_repo_shortcut_deserializes_without_identity_fields() {
    let shortcut: RemoteRepoShortcut = serde_json::from_value(serde_json::json!({
        "fullName": "sena-nana/Legacy",
        "name": "Legacy",
        "private": false,
        "archived": false,
        "defaultBranch": "main",
        "htmlUrl": "https://github.com/sena-nana/Legacy",
        "cloneUrl": "https://github.com/sena-nana/Legacy.git",
        "openedAt": 1
    }))
    .unwrap();

    assert_eq!(shortcut.account_login, None);
    assert_eq!(shortcut.repository_id, None);
    assert_eq!(shortcut.canonical_remote_url, None);
    assert!(!shortcut.favorite);
}

#[test]
fn github_repo_management_maps_license() {
    let management = github_repo_management_from_response(
        GitHubRepoResponse {
            id: 1,
            name: "repo".to_string(),
            full_name: "a/repo".to_string(),
            private: false,
            visibility: Some("public".to_string()),
            disabled: false,
            archived: false,
            fork: false,
            is_template: false,
            description: Some("Repository".to_string()),
            default_branch: Some("main".to_string()),
            created_at: "2026-06-18T08:00:00Z".to_string(),
            updated_at: "2026-06-18T08:00:00Z".to_string(),
            clone_url: "https://github.com/a/repo.git".to_string(),
            html_url: "https://github.com/a/repo".to_string(),
            language: Some("Rust".to_string()),
            topics: vec!["tauri".to_string()],
            owner: GitHubRepoOwnerResponse {
                login: "a".to_string(),
                account_type: None,
                avatar_url: None,
            },
            permissions: None,
            homepage: None,
            has_issues: true,
            has_wiki: false,
            has_projects: true,
            has_discussions: false,
            has_pull_requests: true,
            pull_request_creation_policy: None,
            allow_merge_commit: true,
            allow_squash_merge: true,
            allow_rebase_merge: true,
            allow_auto_merge: false,
            delete_branch_on_merge: false,
            allow_update_branch: false,
            allow_forking: true,
            web_commit_signoff_required: false,
            squash_merge_commit_title: None,
            squash_merge_commit_message: None,
            merge_commit_title: None,
            merge_commit_message: None,
            security_and_analysis: None,
            stargazers_count: 78,
            subscribers_count: 2,
            forks_count: 16,
            license: Some(GitHubRepoLicenseResponse {
                key: "bsd-3-clause".to_string(),
                name: "BSD 3-Clause \"New\" or \"Revised\" License".to_string(),
                spdx_id: Some("BSD-3-Clause".to_string()),
                url: Some("https://api.github.com/licenses/bsd-3-clause".to_string()),
            }),
        },
        vec!["tauri".to_string()],
    );

    assert_eq!(
        management.license.unwrap().spdx_id.as_deref(),
        Some("BSD-3-Clause")
    );
}

#[test]
fn github_organization_profile_maps_public_and_optional_fields() {
    let profile = github_organization_profile_from_response(GitHubOrganizationProfileResponse {
        login: "lilia".to_string(),
        name: Some(" Lilia Organization ".to_string()),
        avatar_url: Some("https://avatars.example/lilia".to_string()),
        description: Some(" ".to_string()),
        html_url: "https://github.com/lilia".to_string(),
        location: Some("Shanghai".to_string()),
        blog: Some("https://lilia.example".to_string()),
        email: Some("hello@lilia.example".to_string()),
        twitter_username: None,
        followers: 42,
        public_repos: 12,
        total_private_repos: Some(5),
        is_verified: true,
    });

    assert_eq!(profile.name.as_deref(), Some("Lilia Organization"));
    assert_eq!(profile.description, None);
    assert_eq!(profile.public_repo_count, 12);
    assert_eq!(profile.total_repo_count, Some(17));
    assert!(profile.is_verified);
}

#[test]
fn github_organization_public_view_excludes_internal_and_invalid_repositories() {
    let repositories = serde_json::json!({
        "nodes": [
            {
                "databaseId": 1,
                "name": "Public",
                "nameWithOwner": "lilia/Public",
                "visibility": "PUBLIC",
                "isPrivate": false,
                "isFork": true,
                "isTemplate": true,
                "description": "Public repository",
                "createdAt": "2026-07-01T00:00:00Z",
                "updatedAt": "2026-07-15T00:00:00Z",
                "url": "https://github.com/lilia/Public",
                "owner": { "__typename": "Organization", "login": "lilia", "avatarUrl": null },
                "primaryLanguage": { "name": "Rust" },
                "repositoryTopics": { "nodes": [{ "topic": { "name": "tauri" } }] },
                "stargazerCount": 12,
                "forkCount": 3,
                "licenseInfo": { "spdxId": "MIT" },
                "viewerPermission": "WRITE"
            },
            {
                "databaseId": 2,
                "name": "Internal",
                "nameWithOwner": "lilia/Internal",
                "visibility": "INTERNAL",
                "isPrivate": false,
                "createdAt": "2026-07-01T00:00:00Z",
                "updatedAt": "2026-07-14T00:00:00Z",
                "url": "https://github.com/lilia/Internal",
                "owner": { "__typename": "Organization", "login": "lilia", "avatarUrl": null },
                "repositoryTopics": { "nodes": [] }
            },
            {
                "databaseId": null,
                "name": "MissingId",
                "nameWithOwner": "lilia/MissingId",
                "visibility": "PUBLIC",
                "createdAt": "2026-07-01T00:00:00Z",
                "updatedAt": "2026-07-13T00:00:00Z",
                "url": "https://github.com/lilia/MissingId",
                "owner": { "__typename": "Organization", "login": "lilia", "avatarUrl": null },
                "repositoryTopics": { "nodes": [] }
            }
        ]
    });
    let public_connection: GitHubOrganizationGraphQlRepositoryConnection =
        serde_json::from_value(repositories.clone()).unwrap();
    let member_connection: GitHubOrganizationGraphQlRepositoryConnection =
        serde_json::from_value(repositories).unwrap();

    let public_repositories = github_organization_graphql_repositories(
        public_connection,
        GitHubOrganizationProfileView::Public,
    );
    assert_eq!(public_repositories.len(), 1);
    assert_eq!(public_repositories[0].full_name, "lilia/Public");
    assert_eq!(public_repositories[0].visibility.as_deref(), Some("public"));
    assert!(public_repositories[0].fork);
    assert!(public_repositories[0].is_template);
    assert_eq!(public_repositories[0].language.as_deref(), Some("Rust"));
    assert_eq!(public_repositories[0].topics, vec!["tauri"]);
    assert_eq!(public_repositories[0].stargazers_count, 12);
    assert_eq!(public_repositories[0].forks_count, 3);
    assert_eq!(
        public_repositories[0].license_spdx_id.as_deref(),
        Some("MIT")
    );

    let member_repositories = github_organization_graphql_repositories(
        member_connection,
        GitHubOrganizationProfileView::Member,
    );
    assert_eq!(member_repositories.len(), 2);
    assert!(member_repositories
        .iter()
        .any(|repo| repo.full_name == "lilia/Internal"));
}

#[test]
fn github_organization_partial_graphql_sections_deserialize_independently() {
    let organization: GitHubOrganizationGraphQlOrganization =
        serde_json::from_value(serde_json::json!({
            "itemShowcase": null,
            "popularRepositories": null,
            "recentRepositories": { "nodes": [] }
        }))
        .unwrap();

    assert!(organization.popular_repositories.is_none());
    assert!(organization.recent_repositories.is_some());
}

#[test]
fn github_readmes_require_public_repository_visibility() {
    let public = GitHubRepositoryVisibilityResponse {
        private: false,
        visibility: Some("public".to_string()),
    };
    let internal = GitHubRepositoryVisibilityResponse {
        private: false,
        visibility: Some("internal".to_string()),
    };
    let private = GitHubRepositoryVisibilityResponse {
        private: true,
        visibility: Some("private".to_string()),
    };
    let unknown = GitHubRepositoryVisibilityResponse {
        private: false,
        visibility: None,
    };

    assert!(github_repository_visibility_is_public(&public));
    assert!(!github_repository_visibility_is_public(&internal));
    assert!(!github_repository_visibility_is_public(&private));
    assert!(!github_repository_visibility_is_public(&unknown));
}

#[test]
fn github_readme_endpoints_support_profile_and_organization_sources() {
    assert_eq!(
        github_readme_endpoint("octocat/octocat", &GitHubReadmeLocation::RepositoryReadme).unwrap(),
        "https://api.github.com/repos/octocat/octocat/readme"
    );
    assert_eq!(
        github_readme_endpoint(
            "octo-org/.github",
            &GitHubReadmeLocation::Contents("profile/README.md".to_string())
        )
        .unwrap(),
        "https://api.github.com/repos/octo-org/.github/contents/profile/README.md"
    );
}

#[test]
fn github_readme_images_use_actual_path_and_stay_within_source_repository() {
    assert_eq!(
        github_readme_image_path("docs/PROFILE.md", "images/logo.png"),
        Some("docs/images/logo.png".to_string())
    );
    assert_eq!(
        github_readme_image_path("docs/PROFILE.md", "/assets/logo.png"),
        Some("assets/logo.png".to_string())
    );
    assert_eq!(
        github_readme_image_path("docs/PROFILE.md", "../../secret.png"),
        None
    );
}

#[test]
fn github_readme_image_proxy_is_limited_to_eight_sources() {
    let content = (0..10)
        .map(|index| format!("![image {index}](images/{index}.png)"))
        .collect::<Vec<_>>()
        .join("\n");

    let images = github_readme_image_paths("docs/PROFILE.md", &content);

    assert_eq!(images.len(), 8);
    assert!(images.iter().all(|(source, path)| {
        path == &format!("docs/{source}") && source.starts_with("images/")
    }));
}

#[test]
fn maps_github_discussion_timeline_items() {
    let comment = github_timeline_item_from_response(GitHubIssueTimelineResponse {
        id: Some(serde_json::json!(42)),
        node_id: None,
        event: Some("commented".to_string()),
        actor: None,
        user: Some(GitHubAssigneeResponse {
            login: "mika".to_string(),
        }),
        body: Some("**Confirmed**".to_string()),
        html_url: Some("https://github.com/a/repo/issues/1#issuecomment-42".to_string()),
        created_at: Some("2026-06-18T08:01:00Z".to_string()),
        updated_at: Some("2026-06-18T08:02:00Z".to_string()),
        source: None,
        commit_id: None,
    });
    assert_eq!(comment.kind, "comment");
    assert_eq!(comment.id, "42");
    assert_eq!(comment.actor.as_deref(), Some("mika"));
    assert_eq!(comment.body.as_deref(), Some("**Confirmed**"));

    let event = github_timeline_item_from_response(GitHubIssueTimelineResponse {
        id: None,
        node_id: Some("E_closed".to_string()),
        event: Some("closed".to_string()),
        actor: Some(GitHubAssigneeResponse {
            login: "sena".to_string(),
        }),
        user: None,
        body: None,
        html_url: None,
        created_at: Some("2026-06-18T08:03:00Z".to_string()),
        updated_at: None,
        source: None,
        commit_id: None,
    });
    assert_eq!(event.kind, "event");
    assert_eq!(event.title.as_deref(), Some("关闭了讨论"));
    assert_eq!(event.event.as_deref(), Some("closed"));

    let unknown = github_timeline_item_from_response(GitHubIssueTimelineResponse {
        id: Some(serde_json::json!("custom-id")),
        node_id: None,
        event: Some("custom_event".to_string()),
        actor: None,
        user: None,
        body: None,
        html_url: None,
        created_at: Some("2026-06-18T08:04:00Z".to_string()),
        updated_at: None,
        source: None,
        commit_id: None,
    });
    assert_eq!(unknown.kind, "event");
    assert_eq!(unknown.title.as_deref(), Some("custom event"));

    let review = github_review_timeline_item_from_response(GitHubPullRequestReviewResponse {
        id: 7,
        user: Some(GitHubPullRequestUserResponse {
            login: "reviewer".to_string(),
        }),
        body: Some("LGTM".to_string()),
        state: "APPROVED".to_string(),
        html_url: Some("https://github.com/a/repo/pull/1#pullrequestreview-7".to_string()),
        submitted_at: Some("2026-06-18T08:05:00Z".to_string()),
        commit_id: Some("abc123".to_string()),
    });
    assert_eq!(review.kind, "review");
    assert_eq!(review.state.as_deref(), Some("APPROVED"));
    assert_eq!(review.commit_id.as_deref(), Some("abc123"));

    let review_comment =
        github_review_comment_timeline_item_from_response(GitHubPullRequestReviewCommentResponse {
            id: 8,
            user: Some(GitHubPullRequestUserResponse {
                login: "reviewer".to_string(),
            }),
            body: Some("Inline note".to_string()),
            html_url: Some("https://github.com/a/repo/pull/1#discussion_r8".to_string()),
            path: Some("src/lib.rs".to_string()),
            line: Some(12),
            original_line: Some(10),
            commit_id: Some("def456".to_string()),
            created_at: "2026-06-18T08:06:00Z".to_string(),
            updated_at: Some("2026-06-18T08:07:00Z".to_string()),
        });
    assert_eq!(review_comment.kind, "reviewComment");
    assert_eq!(review_comment.path.as_deref(), Some("src/lib.rs"));
    assert_eq!(review_comment.line, Some(12));
}

#[test]
fn maps_github_development_items_from_timeline() {
    let items = github_development_items_from_timeline(
        "sena-nana/remote-repo",
        &[
            GitHubIssueTimelineResponse {
                id: Some(serde_json::json!(1)),
                node_id: None,
                event: Some("cross-referenced".to_string()),
                actor: None,
                user: None,
                body: None,
                html_url: None,
                created_at: Some("2026-06-18T08:00:00Z".to_string()),
                updated_at: None,
                source: Some(GitHubIssueTimelineSourceResponse {
                    issue: Some(GitHubIssueTimelineSourceIssueResponse {
                        number: 12,
                        title: "关联问题".to_string(),
                        state: "open".to_string(),
                        html_url: "https://github.com/sena-nana/remote-repo/issues/12".to_string(),
                        pull_request: None,
                    }),
                }),
                commit_id: None,
            },
            GitHubIssueTimelineResponse {
                id: Some(serde_json::json!(2)),
                node_id: None,
                event: Some("referenced".to_string()),
                actor: None,
                user: None,
                body: None,
                html_url: None,
                created_at: Some("2026-06-18T08:01:00Z".to_string()),
                updated_at: None,
                source: None,
                commit_id: Some("abcdef1234567890".to_string()),
            },
        ],
    );

    assert_eq!(items.len(), 2);
    assert_eq!(items[0].kind, "issue");
    assert_eq!(items[0].label, "Issue #12 关联问题");
    assert_eq!(
        items[0].repository_full_name.as_deref(),
        Some("sena-nana/remote-repo")
    );
    assert_eq!(items[1].kind, "commit");
    assert_eq!(items[1].sha.as_deref(), Some("abcdef1234567890"));
}

#[test]
fn maps_github_pull_request_reviewers() {
    let mut reviewers =
        github_pull_request_reviewers_from_requested(GitHubRequestedReviewersResponse {
            users: vec![GitHubPullRequestUserResponse {
                login: "mika".to_string(),
            }],
            teams: vec![GitHubTeamResponse {
                slug: Some("core".to_string()),
                name: Some("Core".to_string()),
            }],
        });
    add_pull_request_reviewers_from_reviews(
        &mut reviewers,
        &[GitHubPullRequestReviewResponse {
            id: 42,
            user: Some(GitHubPullRequestUserResponse {
                login: "mika".to_string(),
            }),
            body: None,
            state: "APPROVED".to_string(),
            html_url: None,
            submitted_at: Some("2026-06-18T08:00:00Z".to_string()),
            commit_id: None,
        }],
    );

    assert_eq!(reviewers.len(), 2);
    assert_eq!(reviewers[0].login, "mika");
    assert_eq!(reviewers[0].state, "APPROVED");
    assert_eq!(reviewers[1].login, "core");
    assert_eq!(reviewers[1].kind, "team");
    assert_eq!(reviewers[1].state, "requested");
}

#[test]
fn sorts_github_discussion_timeline_by_time_then_id() {
    let mut items = vec![
        GitHubDiscussionTimelineItem {
            id: "b".to_string(),
            database_id: None,
            kind: "event".to_string(),
            actor: None,
            body: None,
            url: None,
            event: Some("closed".to_string()),
            state: None,
            title: None,
            path: None,
            line: None,
            original_line: None,
            commit_id: None,
            created_at: "2026-06-18T08:02:00Z".to_string(),
            updated_at: None,
        },
        GitHubDiscussionTimelineItem {
            id: "a".to_string(),
            database_id: None,
            kind: "comment".to_string(),
            actor: None,
            body: Some("same time".to_string()),
            url: None,
            event: None,
            state: None,
            title: None,
            path: None,
            line: None,
            original_line: None,
            commit_id: None,
            created_at: "2026-06-18T08:02:00Z".to_string(),
            updated_at: None,
        },
        GitHubDiscussionTimelineItem {
            id: "body".to_string(),
            database_id: None,
            kind: "body".to_string(),
            actor: None,
            body: Some("first".to_string()),
            url: None,
            event: None,
            state: None,
            title: None,
            path: None,
            line: None,
            original_line: None,
            commit_id: None,
            created_at: "2026-06-18T08:00:00Z".to_string(),
            updated_at: None,
        },
    ];

    sort_github_discussion_timeline(&mut items);

    assert_eq!(
        items.into_iter().map(|item| item.id).collect::<Vec<_>>(),
        vec!["body", "a", "b"]
    );
}

fn test_github_issue(number: u64, state: &str) -> GitHubIssue {
    GitHubIssue {
        number,
        title: format!("Issue {number}"),
        state: state.to_string(),
        body: None,
        labels: Vec::new(),
        assignees: Vec::new(),
        author: Some("sena".to_string()),
        milestone: None,
        comments: 0,
        project_items: Vec::new(),
        development_items: Vec::new(),
        html_url: format!("https://github.com/a/repo/issues/{number}"),
        updated_at: "2026-06-18T08:00:00Z".to_string(),
        created_at: "2026-06-18T08:00:00Z".to_string(),
    }
}

fn test_github_pull_request(number: u64, state: &str) -> GitHubPullRequest {
    GitHubPullRequest {
        number,
        title: format!("PR {number}"),
        state: state.to_string(),
        draft: false,
        body: None,
        html_url: format!("https://github.com/a/repo/pull/{number}"),
        updated_at: "2026-06-18T08:00:00Z".to_string(),
        created_at: "2026-06-18T08:00:00Z".to_string(),
        author: "sena".to_string(),
        labels: Vec::new(),
        assignees: Vec::new(),
        milestone: None,
        comments: 0,
        project_items: Vec::new(),
        reviewers: Vec::new(),
        development_items: Vec::new(),
        commit_count: None,
        base_branch: "main".to_string(),
        head_branch: "feature/cache".to_string(),
        merged: false,
        mergeable: Some(true),
        mergeable_state: Some("clean".to_string()),
        head_sha: None,
        head_repo_full_name: None,
        cross_repository: false,
        changed_files: None,
    }
}

fn test_github_pull_request_cache_key(state: Option<&str>) -> String {
    github_pull_request_cache_key(GitHubPullRequestCacheQuery {
        state,
        ..GitHubPullRequestCacheQuery::default()
    })
}

fn test_github_release(id: u64, tag_name: &str) -> GitHubRelease {
    GitHubRelease {
        id,
        tag_name: tag_name.to_string(),
        target_commitish: "main".to_string(),
        name: Some(format!("Release {tag_name}")),
        body: Some("Release notes".to_string()),
        draft: false,
        prerelease: false,
        immutable: false,
        make_latest: Some("true".to_string()),
        html_url: format!("https://github.com/sena-nana/remote/releases/tag/{tag_name}"),
        upload_url: format!(
            "https://uploads.github.com/repos/sena-nana/remote/releases/{id}/assets{{?name,label}}"
        ),
        tarball_url: None,
        zipball_url: None,
        created_at: "2026-06-18T08:00:00Z".to_string(),
        published_at: Some("2026-06-18T08:05:00Z".to_string()),
        author: Some("sena".to_string()),
        assets: vec![GitHubReleaseAsset {
            id: id + 1000,
            name: "lilia-windows.zip".to_string(),
            label: Some("Windows".to_string()),
            content_type: "application/zip".to_string(),
            size: 2048,
            download_count: 3,
            state: "uploaded".to_string(),
            browser_download_url: format!(
                "https://github.com/sena-nana/remote/releases/download/{tag_name}/lilia-windows.zip"
            ),
            created_at: "2026-06-18T08:10:00Z".to_string(),
            updated_at: "2026-06-18T08:10:00Z".to_string(),
            uploader: Some("mika".to_string()),
        }],
    }
}

#[test]
fn github_project_cache_keys_are_normalized_and_parameterized() {
    assert_eq!(
        github_project_cache_repo_key("https://github.com/Sena-Nana/Remote.git").unwrap(),
        "sena-nana/remote"
    );
    let labels = vec!["bug".to_string(), "docs".to_string()];
    let key: serde_json::Value =
        serde_json::from_str(&github_issue_cache_key(GitHubIssueCacheQuery {
            state: Some("closed"),
            per_page: Some(200),
            sort: Some("updated"),
            direction: Some("asc"),
            since: Some(" 2026-01-01T00:00:00Z "),
            creator: Some("sena"),
            assignee: Some("mika"),
            labels: Some(&labels),
            milestone: Some("1"),
            project: Some("PVT_roadmap"),
            query: Some(" roadmap "),
        }))
        .unwrap();
    assert_eq!(
        key,
        serde_json::json!({
            "state": "closed",
            "perPage": 100,
            "sort": "updated",
            "direction": "asc",
            "since": "2026-01-01T00:00:00Z",
            "creator": "sena",
            "assignee": "mika",
            "labels": ["bug", "docs"],
            "milestone": "1",
            "project": "PVT_roadmap",
            "query": "roadmap",
        })
    );
    let fallback_key: serde_json::Value =
        serde_json::from_str(&github_issue_cache_key(GitHubIssueCacheQuery {
            sort: Some("invalid"),
            ..GitHubIssueCacheQuery::default()
        }))
        .unwrap();
    assert_eq!(fallback_key["state"], "open");
    assert_eq!(fallback_key["sort"], "created");
    assert_eq!(fallback_key["direction"], "desc");
    let pull_key: serde_json::Value = serde_json::from_str(&github_pull_request_cache_key(
        GitHubPullRequestCacheQuery {
            state: Some("merged"),
            per_page: Some(250),
            sort: Some("comments"),
            direction: Some("asc"),
            creator: Some("sena"),
            assignee: Some("none"),
            labels: Some(&labels),
            milestone: Some("2"),
            project: Some("PVT_prs"),
            review: Some("approved"),
            query: Some(" docs "),
        },
    ))
    .unwrap();
    assert_eq!(
        pull_key,
        serde_json::json!({
            "state": "merged",
            "perPage": 100,
            "sort": "comments",
            "direction": "asc",
            "creator": "sena",
            "assignee": "none",
            "labels": ["bug", "docs"],
            "milestone": "2",
            "project": "PVT_prs",
            "review": "approved",
            "query": "docs",
        })
    );
    let fallback_pull_key: serde_json::Value = serde_json::from_str(
        &github_pull_request_cache_key(GitHubPullRequestCacheQuery {
            state: Some("invalid"),
            sort: Some("invalid"),
            ..GitHubPullRequestCacheQuery::default()
        }),
    )
    .unwrap();
    assert_eq!(fallback_pull_key["state"], "open");
    assert_eq!(fallback_pull_key["sort"], "updated");
    assert_eq!(fallback_pull_key["direction"], "desc");
    assert_eq!(github_workflow_runs_cache_key(Some(0)), "1");
    assert_eq!(github_workflow_runs_cache_key(Some(200)), "100");
}

#[test]
fn github_release_response_maps_release_and_assets() {
    let release = github_release_from_response(GitHubReleaseResponse {
        id: 8001,
        tag_name: "v1.0.0".to_string(),
        target_commitish: Some(" main ".to_string()),
        name: Some(" Lilia v1.0.0 ".to_string()),
        body: Some(" Release notes ".to_string()),
        draft: false,
        prerelease: false,
        immutable: true,
        make_latest: Some("true".to_string()),
        html_url: "https://github.com/sena-nana/remote/releases/tag/v1.0.0".to_string(),
        upload_url:
            "https://uploads.github.com/repos/sena-nana/remote/releases/8001/assets{?name,label}"
                .to_string(),
        tarball_url: Some(" ".to_string()),
        zipball_url: Some(
            "https://api.github.com/repos/sena-nana/remote/zipball/v1.0.0".to_string(),
        ),
        created_at: "2026-06-18T08:00:00Z".to_string(),
        published_at: Some("2026-06-18T08:05:00Z".to_string()),
        author: Some(GitHubReleaseUserResponse {
            login: "sena".to_string(),
        }),
        assets: vec![GitHubReleaseAssetResponse {
            id: 9001,
            name: "lilia-windows.zip".to_string(),
            label: Some(" Windows ".to_string()),
            content_type: Some(" ".to_string()),
            size: 2048,
            download_count: 7,
            state: Some(" ".to_string()),
            browser_download_url:
                "https://github.com/sena-nana/remote/releases/download/v1.0.0/lilia-windows.zip"
                    .to_string(),
            created_at: "2026-06-18T08:10:00Z".to_string(),
            updated_at: "2026-06-18T08:11:00Z".to_string(),
            uploader: Some(GitHubReleaseUserResponse {
                login: "mika".to_string(),
            }),
        }],
    });

    assert_eq!(release.tag_name, "v1.0.0");
    assert_eq!(release.target_commitish, "main");
    assert_eq!(release.name.as_deref(), Some("Lilia v1.0.0"));
    assert_eq!(release.body.as_deref(), Some("Release notes"));
    assert!(release.immutable);
    assert_eq!(release.make_latest.as_deref(), Some("true"));
    assert_eq!(release.tarball_url, None);
    assert_eq!(release.author.as_deref(), Some("sena"));
    assert_eq!(release.assets[0].content_type, "application/octet-stream");
    assert_eq!(release.assets[0].state, "uploaded");
    assert_eq!(release.assets[0].uploader.as_deref(), Some("mika"));
}

#[test]
fn github_release_asset_upload_helpers_validate_paths_and_size() {
    assert_eq!(
        github_release_upload_base_url(
            "https://uploads.github.com/repos/sena-nana/remote/releases/8001/assets{?name,label}"
        )
        .unwrap(),
        "https://uploads.github.com/repos/sena-nana/remote/releases/8001/assets"
    );
    assert!(github_release_upload_base_url("  ").is_err());

    let asset_path = Path::new("release").join("lilia.zip");
    assert_eq!(
        github_release_asset_name(&asset_path.to_string_lossy()).unwrap(),
        "lilia.zip"
    );
    assert!(github_release_asset_name("").is_err());
    assert!(github_release_validate_asset_file_size(GITHUB_RELEASE_ASSET_MAX_BYTES).is_ok());
    assert!(github_release_validate_asset_file_size(GITHUB_RELEASE_ASSET_MAX_BYTES + 1).is_err());
}

#[test]
fn github_artifact_release_asset_helpers_validate_zip_entry_and_release_target() {
    let runtime = GitHubRuntimeState::default();
    let dir = temp_dir("github-artifact-release-asset");
    let zip_path = dir.join("artifact.zip");
    let file = fs::File::create(&zip_path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("packages/Lilia_1.1.0_x64.msi", options)
        .unwrap();
    zip.write_all(b"installer").unwrap();
    zip.add_directory("packages/empty/", options).unwrap();
    zip.finish().unwrap();

    let (entry_path, temporary) =
        github_artifact_file_from_zip(&runtime, &zip_path, "\\packages\\Lilia_1.1.0_x64.msi")
            .unwrap();
    assert_eq!(entry_path, "packages/Lilia_1.1.0_x64.msi");
    assert_eq!(fs::read(temporary.path()).unwrap(), b"installer");
    let temporary_path = temporary.path().to_path_buf();
    drop(temporary);
    assert!(!temporary_path.exists());
    assert!(github_artifact_file_from_zip(&runtime, &zip_path, "../secret.msi").is_err());
    assert!(github_artifact_file_from_zip(&runtime, &zip_path, "packages/empty").is_err());
    assert!(github_artifact_file_from_zip(&runtime, &zip_path, "missing.msi").is_err());

    let mut release = GitHubRelease {
        id: 8001,
        tag_name: "v1.1.0".to_string(),
        target_commitish: "main".to_string(),
        name: Some("Draft".to_string()),
        body: None,
        draft: true,
        prerelease: false,
        immutable: false,
        make_latest: None,
        html_url: "https://github.com/sena-nana/remote/releases/tag/v1.1.0".to_string(),
        upload_url:
            "https://uploads.github.com/repos/sena-nana/remote/releases/8001/assets{?name,label}"
                .to_string(),
        tarball_url: None,
        zipball_url: None,
        created_at: "2026-06-18T08:00:00Z".to_string(),
        published_at: None,
        author: Some("sena".to_string()),
        assets: vec![],
    };
    assert!(
        github_validate_release_for_artifact_asset(&release, "v1.1.0", "Lilia_1.1.0_x64.msi")
            .is_ok()
    );
    assert!(
        github_validate_release_for_artifact_asset(&release, "v1.2.0", "Lilia_1.1.0_x64.msi")
            .is_err()
    );
    release.draft = false;
    assert!(
        github_validate_release_for_artifact_asset(&release, "v1.1.0", "Lilia_1.1.0_x64.msi")
            .is_err()
    );
    release.draft = true;
    release.assets.push(GitHubReleaseAsset {
        id: 9001,
        name: "Lilia_1.1.0_x64.msi".to_string(),
        label: Some("Windows".to_string()),
        content_type: "application/octet-stream".to_string(),
        size: 9,
        download_count: 0,
        state: "uploaded".to_string(),
        browser_download_url:
            "https://github.com/sena-nana/remote/releases/download/v1.1.0/Lilia_1.1.0_x64.msi"
                .to_string(),
        created_at: "2026-06-18T08:00:00Z".to_string(),
        updated_at: "2026-06-18T08:00:00Z".to_string(),
        uploader: Some("sena".to_string()),
    });
    assert!(
        github_validate_release_for_artifact_asset(&release, "v1.1.0", "Lilia_1.1.0_x64.msi")
            .is_err()
    );
}

#[test]
fn github_pull_request_search_query_includes_pr_review_and_merge_qualifiers() {
    let labels = vec!["needs triage".to_string(), "bug".to_string()];
    let query = github_pull_request_search_query(&GitHubPullRequestSearchQuery {
        repo_full_name: "Sena-Nana/Remote",
        state: "merged",
        sort: "updated",
        text: "dashboard",
        creator: Some("sena"),
        assignee: Some("none"),
        labels: Some(&labels),
        milestone: Some("v1"),
        project: None,
        review: Some("approved"),
    });

    assert!(query.contains("repo:Sena-Nana/Remote"));
    assert!(query.contains("is:pr"));
    assert!(query.contains("is:merged"));
    assert!(query.contains("dashboard"));
    assert!(query.contains("author:sena"));
    assert!(query.contains("no:assignee"));
    assert!(query.contains("label:\"needs triage\""));
    assert!(query.contains("label:bug"));
    assert!(query.contains("milestone:v1"));
    assert!(query.contains("review:approved"));

    let closed_query = github_pull_request_search_query(&GitHubPullRequestSearchQuery {
        repo_full_name: "a/repo",
        state: "closed",
        ..GitHubPullRequestSearchQuery::default()
    });
    assert!(closed_query.contains("state:closed"));
    assert!(closed_query.contains("-is:merged"));
}

#[test]
fn github_pull_request_search_required_only_for_advanced_filters() {
    assert!(!github_pull_request_search_required(
        &GitHubPullRequestSearchQuery {
            state: "all",
            sort: "updated",
            ..GitHubPullRequestSearchQuery::default()
        }
    ));
    assert!(!github_pull_request_search_required(
        &GitHubPullRequestSearchQuery {
            state: "open",
            sort: "created",
            creator: Some("  "),
            labels: Some(&[" ".to_string()]),
            ..GitHubPullRequestSearchQuery::default()
        }
    ));
    for state in ["merged", "closed"] {
        assert!(github_pull_request_search_required(
            &GitHubPullRequestSearchQuery {
                state,
                sort: "updated",
                ..GitHubPullRequestSearchQuery::default()
            }
        ));
    }
    assert!(github_pull_request_search_required(
        &GitHubPullRequestSearchQuery {
            state: "open",
            sort: "comments",
            ..GitHubPullRequestSearchQuery::default()
        }
    ));
    assert!(github_pull_request_search_required(
        &GitHubPullRequestSearchQuery {
            state: "open",
            sort: "updated",
            labels: Some(&["bug".to_string()]),
            ..GitHubPullRequestSearchQuery::default()
        }
    ));
    assert!(github_pull_request_search_required(
        &GitHubPullRequestSearchQuery {
            state: "open",
            sort: "updated",
            review: Some("approved"),
            ..GitHubPullRequestSearchQuery::default()
        }
    ));
}

#[test]
fn github_project_cache_serializes_distinct_query_buckets() {
    let mut cache = GitHubProjectCache::default();
    let repo_cache = cache
        .repos
        .entry("sena-nana/remote".to_string())
        .or_default();
    repo_cache.issues.insert(
        github_issue_cache_key(GitHubIssueCacheQuery {
            state: Some("open"),
            ..GitHubIssueCacheQuery::default()
        }),
        vec![test_github_issue(1, "open")],
    );
    repo_cache.issues.insert(
        github_issue_cache_key(GitHubIssueCacheQuery {
            state: Some("closed"),
            ..GitHubIssueCacheQuery::default()
        }),
        vec![test_github_issue(2, "closed")],
    );
    repo_cache.pull_requests.insert(
        test_github_pull_request_cache_key(Some("open")),
        vec![test_github_pull_request(3, "open")],
    );
    repo_cache.pull_requests.insert(
        test_github_pull_request_cache_key(Some("all")),
        vec![test_github_pull_request(4, "closed")],
    );
    repo_cache.releases = Some(vec![test_github_release(5, "v1.0.0")]);

    let value = serde_json::to_value(&cache).unwrap();
    let restored: GitHubProjectCache = serde_json::from_value(value).unwrap();
    let restored_repo = restored.repos.get("sena-nana/remote").unwrap();

    assert_eq!(
        restored_repo.issues[&github_issue_cache_key(GitHubIssueCacheQuery {
            state: Some("open"),
            ..GitHubIssueCacheQuery::default()
        })][0]
            .number,
        1
    );
    assert_eq!(
        restored_repo.issues[&github_issue_cache_key(GitHubIssueCacheQuery {
            state: Some("closed"),
            ..GitHubIssueCacheQuery::default()
        })][0]
            .number,
        2
    );
    assert_eq!(
        restored_repo.pull_requests[&test_github_pull_request_cache_key(Some("open"))][0].number,
        3
    );
    assert_eq!(
        restored_repo.pull_requests[&test_github_pull_request_cache_key(Some("all"))][0].number,
        4
    );
    assert_eq!(
        restored_repo.releases.as_ref().unwrap()[0].tag_name,
        "v1.0.0"
    );
}

#[test]
fn detects_source_languages_by_path() {
    assert_eq!(
        language_for_path(Path::new("src/app.ts")),
        Some("TypeScript")
    );
    assert_eq!(language_for_path(Path::new("src/App.vue")), Some("Vue"));
    assert_eq!(language_for_path(Path::new("src/main.rs")), Some("Rust"));
    assert_eq!(
        language_for_path(Path::new("scripts/build.ps1")),
        Some("PowerShell")
    );
    assert_eq!(
        language_for_path(Path::new("Dockerfile")),
        Some("Dockerfile")
    );
    assert_eq!(language_for_path(Path::new("assets/icon.png")), None);
}

#[test]
fn skips_generated_lock_and_binary_language_paths() {
    assert!(should_skip_language_path(Path::new("dist/app.ts")));
    assert!(should_skip_language_path(Path::new(
        "node_modules/pkg/index.js"
    )));
    assert!(should_skip_language_path(Path::new("package-lock.json")));
    assert!(should_skip_language_path(Path::new("assets/icon.png")));
    assert!(!should_skip_language_path(Path::new("src/app.ts")));
}

#[test]
fn aggregates_language_stats_from_head_tree() {
    let path = temp_dir("language-stats");
    run_git(&path, &["init"]);
    run_git(&path, &["config", "user.email", "test@example.com"]);
    run_git(&path, &["config", "user.name", "Test User"]);
    fs::create_dir_all(path.join("src")).unwrap();
    fs::create_dir_all(path.join("dist")).unwrap();
    fs::write(
        path.join("src").join("app.ts"),
        "console.log('typescript');\n",
    )
    .unwrap();
    fs::write(
        path.join("src").join("view.vue"),
        "<template>Vue</template>\n",
    )
    .unwrap();
    fs::write(path.join("README.unknown"), "plain text\n").unwrap();
    fs::write(path.join("dist").join("generated.ts"), "ignored\n").unwrap();
    fs::write(path.join("binary.dat"), [0_u8, 159, 146, 150]).unwrap();
    run_git(
        &path,
        &[
            "add",
            "src/app.ts",
            "src/view.vue",
            "README.unknown",
            "dist/generated.ts",
            "binary.dat",
        ],
    );
    run_git(&path, &["commit", "-m", "initial"]);
    fs::write(path.join("src").join("app.ts"), "changed\n").unwrap();
    fs::remove_file(path.join("src").join("view.vue")).unwrap();

    let stats = repo_head_language_stats(&path);

    assert_eq!(
        stats,
        vec![
            LanguageStat {
                language: "TypeScript".to_string(),
                bytes: 27,
                lines: 1,
            },
            LanguageStat {
                language: "Vue".to_string(),
                bytes: 25,
                lines: 1,
            },
        ]
    );
    fs::remove_dir_all(path).unwrap();
}

fn commit_with_author(path: &Path, file: &str, body: &str, message: &str, name: &str, email: &str) {
    fs::write(path.join(file), body).unwrap();
    run_git(path, &["add", file]);
    run_git(
        path,
        &[
            "-c",
            &format!("user.name={name}"),
            "-c",
            &format!("user.email={email}"),
            "commit",
            "-m",
            message,
        ],
    );
}

#[test]
fn local_contribution_counts_use_configured_author_identities() {
    let path = temp_dir("local-contribution-identities");
    init_git_repo(&path);
    commit_with_author(
        &path,
        "mine.txt",
        "mine\n",
        "mine",
        "Lilia User",
        "lilia@example.com",
    );
    commit_with_author(
        &path,
        "other.txt",
        "other\n",
        "other",
        "Other User",
        "other@example.com",
    );

    let end_day_index = current_utc_day_index();
    let start_day_index = end_day_index - 2;
    let mut counts = HashMap::new();
    collect_local_contribution_counts(
        &path,
        start_day_index,
        end_day_index,
        &[
            ContributionIdentity {
                name: None,
                email: Some("lilia@example.com".to_string()),
            },
            ContributionIdentity {
                name: Some("Legacy Lilia".to_string()),
                email: None,
            },
        ],
        &mut counts,
    )
    .unwrap();

    assert_eq!(counts.values().sum::<usize>(), 1);
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn local_contribution_identities_fall_back_to_repo_git_config() {
    let path = temp_dir("local-contribution-git-config");
    init_git_repo(&path);
    commit_with_author(
        &path,
        "mine.txt",
        "mine\n",
        "mine",
        "Test User",
        "test@example.com",
    );
    commit_with_author(
        &path,
        "other.txt",
        "other\n",
        "other",
        "Other User",
        "other@example.com",
    );

    let identities = local_contribution_identities(&path, &WorkspaceSettings::default());
    let end_day_index = current_utc_day_index();
    let start_day_index = end_day_index - 2;
    let mut counts = HashMap::new();
    collect_local_contribution_counts(
        &path,
        start_day_index,
        end_day_index,
        &identities,
        &mut counts,
    )
    .unwrap();

    assert_eq!(identities.len(), 1);
    assert_eq!(counts.values().sum::<usize>(), 1);
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn local_contribution_identities_include_repo_git_config_with_configured_identities() {
    let path = temp_dir("local-contribution-git-config-and-settings");
    init_git_repo(&path);
    commit_with_author(
        &path,
        "mine.txt",
        "mine\n",
        "mine",
        "Test User",
        "test@example.com",
    );
    commit_with_author(
        &path,
        "legacy.txt",
        "legacy\n",
        "legacy",
        "Legacy Lilia",
        "legacy@example.com",
    );
    commit_with_author(
        &path,
        "other.txt",
        "other\n",
        "other",
        "Other User",
        "other@example.com",
    );
    let settings = WorkspaceSettings {
        contribution_identities: vec![ContributionIdentity {
            name: Some("Legacy Lilia".to_string()),
            email: None,
        }],
        ..WorkspaceSettings::default()
    };

    let identities = local_contribution_identities(&path, &settings);
    let end_day_index = current_utc_day_index();
    let start_day_index = end_day_index - 2;
    let mut counts = HashMap::new();
    collect_local_contribution_counts(
        &path,
        start_day_index,
        end_day_index,
        &identities,
        &mut counts,
    )
    .unwrap();

    assert_eq!(counts.values().sum::<usize>(), 2);
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn contribution_identity_matching_accepts_name_or_email() {
    assert!(contribution_identity_matches(
        &[ContributionIdentity {
            name: Some("Same Name".to_string()),
            email: Some("lilia@example.com".to_string()),
        },],
        "Different Name",
        "lilia@example.com",
    ));
    assert!(contribution_identity_matches(
        &[ContributionIdentity {
            name: Some("Same Name".to_string()),
            email: Some("lilia@example.com".to_string()),
        },],
        "Same Name",
        "other@example.com",
    ));
}

#[test]
fn contribution_identity_scan_recommends_repo_git_config_missing_from_global() {
    let root = temp_dir("contribution-identity-scan-config");
    let repo = root.join("app");
    init_git_repo(&repo);
    let settings = WorkspaceSettings {
        managed_repo_ids: vec!["app".to_string()],
        ..WorkspaceSettings::default()
    };

    let result = scan_contribution_identity_recommendations(&root, &settings);

    assert_eq!(result.scanned_repo_count, 1);
    assert!(result.recommendations.iter().any(|recommendation| {
        recommendation.confidence == ContributionIdentityRecommendationConfidence::GitConfig
            && recommendation.identity.name.as_deref() == Some("Test User")
            && recommendation.identity.email.as_deref() == Some("test@example.com")
    }));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn contribution_identity_scan_recommends_related_recent_authors_and_ignores_collaborators() {
    let root = temp_dir("contribution-identity-scan-related");
    let trusted = root.join("trusted");
    let missed = root.join("missed");
    init_git_repo(&trusted);
    run_git(&trusted, &["config", "user.name", "Trusted User"]);
    run_git(&trusted, &["config", "user.email", "trusted@example.com"]);
    init_git_repo(&missed);
    run_git(&missed, &["config", "user.name", "Different User"]);
    run_git(&missed, &["config", "user.email", "different@example.com"]);
    commit_with_author(
        &missed,
        "legacy.txt",
        "legacy\n",
        "legacy",
        "Trusted User",
        "legacy@example.com",
    );
    commit_with_author(
        &missed,
        "other.txt",
        "other\n",
        "other",
        "Other User",
        "other@example.com",
    );
    let settings = WorkspaceSettings {
        managed_repo_ids: vec!["trusted".to_string(), "missed".to_string()],
        ..WorkspaceSettings::default()
    };

    let result = scan_contribution_identity_recommendations(&root, &settings);

    let related = result
        .recommendations
        .iter()
        .find(|recommendation| {
            recommendation.identity.email.as_deref() == Some("legacy@example.com")
        })
        .expect("related author should be recommended");
    assert_eq!(
        related.confidence,
        ContributionIdentityRecommendationConfidence::RelatedAuthor
    );
    assert_eq!(related.missed_commit_count, 1);
    assert!(result
        .recommendations
        .iter()
        .all(
            |recommendation| recommendation.identity.email.as_deref() != Some("other@example.com")
        ));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn contribution_identity_scan_recommends_single_author_repo_without_git_config() {
    let root = temp_dir("contribution-identity-scan-single-author");
    let repo = root.join("solo");
    init_git_repo(&repo);
    run_git(&repo, &["config", "user.name", ""]);
    run_git(&repo, &["config", "user.email", ""]);
    commit_with_author(
        &repo,
        "solo.txt",
        "solo\n",
        "solo",
        "Solo User",
        "solo@example.com",
    );
    let settings = WorkspaceSettings {
        managed_repo_ids: vec!["solo".to_string()],
        ..WorkspaceSettings::default()
    };

    let result = scan_contribution_identity_recommendations(&root, &settings);

    assert!(result.recommendations.iter().any(|recommendation| {
        recommendation.confidence == ContributionIdentityRecommendationConfidence::SingleAuthor
            && recommendation.identity.email.as_deref() == Some("solo@example.com")
            && recommendation.missed_commit_count == 1
    }));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn contribution_identity_scan_dedupes_case_insensitive_and_ignores_blank_identities() {
    let root = temp_dir("contribution-identity-scan-dedupe");
    let repo = root.join("app");
    init_git_repo(&repo);
    let settings = WorkspaceSettings {
        managed_repo_ids: vec!["app".to_string()],
        contribution_identities: vec![
            ContributionIdentity {
                name: Some(" test user ".to_string()),
                email: Some("TEST@EXAMPLE.COM".to_string()),
            },
            ContributionIdentity {
                name: Some("".to_string()),
                email: Some(" ".to_string()),
            },
        ],
        ..WorkspaceSettings::default()
    };

    let result = scan_contribution_identity_recommendations(&root, &settings);

    assert!(result.recommendations.is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn contribution_identity_scan_respects_visible_home_repos_and_does_not_mutate_settings() {
    let root = temp_dir("contribution-identity-scan-readonly");
    let included = root.join("included");
    let hidden = root.join("hidden");
    let excluded = root.join("excluded");
    init_git_repo(&included);
    init_git_repo(&hidden);
    init_git_repo(&excluded);
    let settings = WorkspaceSettings {
        managed_repo_ids: vec![
            "included".to_string(),
            "hidden".to_string(),
            "excluded".to_string(),
        ],
        hidden_repo_ids: vec!["hidden".to_string()],
        repo_sync_preferences: HashMap::from([(
            "excluded".to_string(),
            lilia_github_contracts::workspace::RepoSyncPreference {
                include_in_home_contribution_stats: false,
                ..Default::default()
            },
        )]),
        ..WorkspaceSettings::default()
    };
    let before = serde_json::to_value(&settings).unwrap();

    let result = scan_contribution_identity_recommendations(&root, &settings);

    assert_eq!(result.scanned_repo_count, 1);
    assert_eq!(serde_json::to_value(&settings).unwrap(), before);
    assert!(result
        .recommendations
        .iter()
        .all(|recommendation| recommendation
            .repos
            .iter()
            .all(|repo| repo.repo_id == "included")));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn github_contribution_result_marks_repo_without_identity_as_skipped() {
    let end_day_index = parse_github_datetime("2026-06-11T12:00:00Z").unwrap() / 86_400;
    let result = github_contribution_result(&HashMap::new(), end_day_index, 0, 1, 1);

    assert_eq!(result.meta.repo_count, 0);
    assert_eq!(result.meta.requested_repo_count, 1);
    assert_eq!(result.meta.skipped_repo_count, 1);
    assert!(result.days.iter().all(|day| day.count == 0));
}

#[test]
fn local_contribution_cache_reads_writes_and_removes_repo_days() {
    let mut settings = WorkspaceSettings::default();

    write_local_contribution_cache(&mut settings, "repo-id", "2026-06-11", 3);

    assert_eq!(
        cached_local_contribution_count(&settings, "repo-id", "2026-06-11"),
        Some(3)
    );
    assert_eq!(
        cached_local_contribution_count(&settings, "repo-id", "2026-06-12"),
        None
    );

    remove_local_contribution_cache(&mut settings, "repo-id");

    assert_eq!(
        cached_local_contribution_count(&settings, "repo-id", "2026-06-11"),
        None
    );
}

#[test]
fn github_contribution_day_deserializes_without_repository_details() {
    let day: GitHubContributionDay =
        serde_json::from_str(r#"{"date":"2026-06-11","count":3}"#).unwrap();

    assert_eq!(day.date, "2026-06-11");
    assert_eq!(day.count, 3);
    assert!(day.repositories.is_empty());
}

#[test]
fn converts_civil_dates_for_github_contributions() {
    let day = days_from_civil(2026, 6, 11);
    assert_eq!(format_day_index(day), "2026-06-11");
}

#[test]
fn infers_clone_directory_from_remote_url() {
    assert_eq!(
        infer_clone_directory_name("https://github.com/sena-nana/LiliaGithub.git").unwrap(),
        "LiliaGithub"
    );
    assert_eq!(
        infer_clone_directory_name("git@github.com:sena-nana/Lilia.git").unwrap(),
        "Lilia"
    );
    assert_eq!(
        infer_clone_directory_name("ssh://git@example.com/tools/example-repo.git").unwrap(),
        "example-repo"
    );
}

#[test]
fn validates_clone_directory_name_as_single_segment() {
    assert!(validate_clone_directory_name("new-repo").is_ok());
    assert!(validate_clone_directory_name("nested/repo").is_err());
    assert!(validate_clone_directory_name("nested\\repo").is_err());
    assert!(validate_clone_directory_name("../repo").is_err());
    assert!(validate_clone_directory_name("..").is_err());
    assert!(validate_clone_directory_name(" repo ").is_err());
    assert!(validate_clone_directory_name("").is_err());
}

#[test]
fn normalizes_clone_directory_name_with_user_override() {
    assert_eq!(
        normalize_clone_directory_name(
            "https://github.com/sena-nana/source-name.git",
            Some("target-name".to_string())
        )
        .unwrap(),
        "target-name"
    );
    assert!(normalize_clone_directory_name(
        "https://github.com/sena-nana/source-name.git",
        Some("../target".to_string())
    )
    .is_err());
}

#[test]
fn sanitizes_clone_segments_for_portable_paths_with_stable_collision_suffixes() {
    assert_eq!(
        sanitize_clone_path_segment("safe-repo").unwrap(),
        "safe-repo"
    );

    let invalid = sanitize_clone_path_segment("bad:name. ").unwrap();
    assert!(invalid.starts_with("bad-name"));
    assert!(invalid.contains('~'));
    assert_eq!(invalid, sanitize_clone_path_segment("bad:name. ").unwrap());
    assert_ne!(invalid, sanitize_clone_path_segment("bad?name. ").unwrap());

    let reserved = sanitize_clone_path_segment("CON.txt").unwrap();
    assert!(reserved.starts_with("CON.txt-~"));
    assert!(sanitize_clone_path_segment("   ")
        .unwrap_err()
        .starts_with("workspace_path_segment_invalid:"));

    let long = sanitize_clone_path_segment(&"仓库".repeat(80)).unwrap();
    assert!(long.len() <= 100);
    assert!(long.contains('~'));
}

#[test]
fn plans_default_owner_group_and_preserves_custom_target_path() {
    let root = temp_dir("clone-plan-owner");
    let default = WorkspaceCloneRepoRequest {
        remote_url: "sena-nana/LiliaGithub".to_string(),
        repository: Some(WorkspaceCloneRepositoryRef {
            id: Some(42),
            full_name: "example-org/LiliaGithub".to_string(),
            clone_url: "https://github.com/example-org/LiliaGithub.git".to_string(),
            default_branch: None,
            owner: None,
        }),
        target: WorkspaceCloneTarget::Default,
        placement: WorkspaceRepoPlacement::Automatic,
    };
    let plan = plan_workspace_clone(&root, &default).unwrap();
    assert_eq!(plan.target, root.join("example-org").join("LiliaGithub"));
    assert_eq!(
        plan.remote,
        "https://github.com/example-org/LiliaGithub.git"
    );

    let custom = WorkspaceCloneRepoRequest {
        target: WorkspaceCloneTarget::Custom {
            path: "chosen/nested-target".to_string(),
        },
        ..default
    };
    let custom_plan = plan_workspace_clone(&root, &custom).unwrap();
    assert_eq!(
        custom_plan.target,
        root.join("chosen").join("nested-target")
    );
    assert!(!custom_plan.target.ends_with("example-org/LiliaGithub"));

    let outside = temp_dir("clone-plan-outside").join("repo");
    let outside_request = WorkspaceCloneRepoRequest {
        target: WorkspaceCloneTarget::Custom {
            path: outside.to_string_lossy().into_owned(),
        },
        ..custom
    };
    assert!(plan_workspace_clone(&root, &outside_request)
        .unwrap_err()
        .starts_with("workspace_path_segment_invalid:"));

    let mismatched_identity = WorkspaceCloneRepoRequest {
        repository: Some(WorkspaceCloneRepositoryRef {
            id: Some(42),
            full_name: "example-org/LiliaGithub".to_string(),
            clone_url: "https://github.com/other-org/LiliaGithub.git".to_string(),
            default_branch: None,
            owner: None,
        }),
        target: WorkspaceCloneTarget::Default,
        ..outside_request
    };
    assert!(plan_workspace_clone(&root, &mismatched_identity)
        .unwrap_err()
        .starts_with("workspace_existing_remote_mismatch:"));
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(outside.parent().unwrap()).unwrap();
}

#[test]
fn plans_github_ssh_default_target_without_repository_metadata() {
    let root = temp_dir("clone-plan-ssh");
    let request = WorkspaceCloneRepoRequest {
        remote_url: "git@github.com:Example-Org/Repo.git".to_string(),
        repository: None,
        target: WorkspaceCloneTarget::Default,
        placement: WorkspaceRepoPlacement::Automatic,
    };
    let plan = plan_workspace_clone(&root, &request).unwrap();
    assert_eq!(plan.target, root.join("Example-Org").join("Repo"));
    assert_eq!(plan.remote, request.remote_url);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn clone_contract_defaults_to_automatic_placement_and_uses_camel_case_group_id() {
    let request: WorkspaceCloneRepoRequest = serde_json::from_value(serde_json::json!({
        "remoteUrl": "example/repo",
        "repository": {
            "id": 42,
            "fullName": "example/repo",
            "cloneUrl": "https://github.com/example/repo.git",
            "defaultBranch": "main"
        },
        "target": { "kind": "default" }
    }))
    .unwrap();

    assert_eq!(request.placement, WorkspaceRepoPlacement::Automatic);
    let repository = request.repository.unwrap();
    assert_eq!(repository.owner, None);
    assert_eq!(repository.default_branch.as_deref(), Some("main"));
    assert_eq!(
        serde_json::to_value(WorkspaceRepoPlacement::Group {
            group_id: "group-id".to_string(),
        })
        .unwrap(),
        serde_json::json!({ "kind": "group", "groupId": "group-id" })
    );
}

#[test]
fn inspects_existing_clone_targets_by_canonical_github_remote() {
    let root = temp_dir("clone-existing-target");
    let missing = root.join("missing");
    assert_eq!(
        inspect_clone_target(&missing, "https://github.com/Owner/Repo.git").unwrap(),
        CloneTargetDisposition::Clone
    );

    let empty = root.join("empty");
    fs::create_dir(&empty).unwrap();
    assert_eq!(
        inspect_clone_target(&empty, "https://github.com/Owner/Repo.git").unwrap(),
        CloneTargetDisposition::Clone
    );
    fs::write(empty.join("keep.txt"), "keep").unwrap();
    assert!(
        inspect_clone_target(&empty, "https://github.com/Owner/Repo.git")
            .unwrap_err()
            .starts_with("workspace_target_not_empty:")
    );

    let repo = root.join("repo");
    init_git_repo(&repo);
    run_git(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/Owner/Repo.git",
        ],
    );
    assert_eq!(
        inspect_clone_target(&repo, "git@github.com:owner/repo.git").unwrap(),
        CloneTargetDisposition::Associate
    );
    assert!(
        inspect_clone_target(&repo, "https://github.com/Owner/Other.git")
            .unwrap_err()
            .starts_with("workspace_existing_remote_mismatch:")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn clone_checkout_recovers_remote_branch_when_remote_head_is_unusable() {
    let root = temp_dir("clone-checkout-default-branch");
    let source = root.join("source");
    let remote = root.join("remote.git");
    let target = root.join("target");
    init_git_repo(&source);
    fs::write(source.join("tracked.txt"), "remote content\n").unwrap();
    run_git(&source, &["add", "tracked.txt"]);
    run_git(&source, &["commit", "-m", "initial"]);
    run_git(&source, &["branch", "-M", "trunk"]);
    fs::create_dir_all(&remote).unwrap();
    run_git(&remote, &["init", "--bare"]);
    run_git(
        &source,
        &["remote", "add", "origin", remote.to_string_lossy().as_ref()],
    );
    run_git(&source, &["push", "origin", "trunk"]);

    run_git(
        &root,
        &[
            "clone",
            remote.to_string_lossy().as_ref(),
            target.to_string_lossy().as_ref(),
        ],
    );
    assert!(!repo_has_head(&target));

    ensure_clone_checkout(&target, Some("trunk")).unwrap();

    assert!(repo_has_head(&target));
    assert_eq!(git_stdout(&target, &["branch", "--show-current"]), "trunk");
    assert_eq!(
        git_stdout(
            &target,
            &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]
        ),
        "origin/trunk"
    );
    assert_eq!(
        fs::read_to_string(target.join("tracked.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "remote content\n"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn clone_checkout_uses_unique_branch_but_rejects_ambiguous_remote() {
    let root = temp_dir("clone-checkout-branch-selection");
    let source = root.join("source");
    let remote = root.join("remote.git");
    init_git_repo(&source);
    fs::write(source.join("tracked.txt"), "content\n").unwrap();
    run_git(&source, &["add", "tracked.txt"]);
    run_git(&source, &["commit", "-m", "initial"]);
    run_git(&source, &["branch", "-M", "trunk"]);
    fs::create_dir_all(&remote).unwrap();
    run_git(&remote, &["init", "--bare"]);
    run_git(
        &source,
        &["remote", "add", "origin", remote.to_string_lossy().as_ref()],
    );
    run_git(&source, &["push", "origin", "trunk"]);

    let unique = root.join("unique");
    run_git(
        &root,
        &[
            "clone",
            remote.to_string_lossy().as_ref(),
            unique.to_string_lossy().as_ref(),
        ],
    );
    ensure_clone_checkout(&unique, None).unwrap();
    assert_eq!(git_stdout(&unique, &["branch", "--show-current"]), "trunk");

    run_git(&source, &["branch", "review"]);
    run_git(&source, &["push", "origin", "review"]);
    let ambiguous = root.join("ambiguous");
    run_git(
        &root,
        &[
            "clone",
            remote.to_string_lossy().as_ref(),
            ambiguous.to_string_lossy().as_ref(),
        ],
    );
    assert!(ensure_clone_checkout(&ambiguous, None).is_err());
    assert!(!repo_has_head(&ambiguous));
    ensure_clone_checkout(&ambiguous, Some("trunk")).unwrap();
    assert_eq!(
        git_stdout(&ambiguous, &["branch", "--show-current"]),
        "trunk"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn clone_checkout_preserves_a_truly_empty_remote() {
    let root = temp_dir("clone-checkout-empty-remote");
    let remote = root.join("remote.git");
    let target = root.join("target");
    fs::create_dir_all(&remote).unwrap();
    run_git(&remote, &["init", "--bare"]);
    run_git(
        &root,
        &[
            "clone",
            remote.to_string_lossy().as_ref(),
            target.to_string_lossy().as_ref(),
        ],
    );

    ensure_clone_checkout(&target, Some("main")).unwrap();

    assert!(!repo_has_head(&target));
    assert_eq!(git_stdout(&target, &["branch", "--show-current"]), "main");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn clone_failure_cleanup_removes_only_directories_created_for_the_attempt() {
    let root = temp_dir("clone-cleanup-empty-only");
    let target = root.join("owner").join("repo");
    let mut created = create_clone_parent_directories(&root, &target).unwrap();
    fs::create_dir(&target).unwrap();
    created.push(target.clone());
    remove_created_empty_directories(&created);
    assert!(!target.exists());
    assert!(!root.join("owner").exists());

    let preserved_target = root.join("owner").join("repo");
    let mut created = create_clone_parent_directories(&root, &preserved_target).unwrap();
    fs::create_dir(&preserved_target).unwrap();
    fs::write(preserved_target.join("partial-clone-data"), "keep").unwrap();
    created.push(preserved_target.clone());
    remove_created_empty_directories(&created);
    assert!(preserved_target.join("partial-clone-data").exists());
    assert!(root.join("owner").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn backfills_legacy_workspace_binding_without_moving_the_repo() {
    let root = temp_dir("clone-binding-legacy-path");
    let repo = root.join("legacy-repo");
    init_git_repo(&repo);
    run_git(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "git@github.com:Example-Org/Legacy.git",
        ],
    );
    let mut settings = WorkspaceSettings {
        workspace_root: Some(compatible_path_text(&root)),
        managed_repo_ids: vec!["legacy-repo".to_string()],
        ..WorkspaceSettings::default()
    };

    assert!(upsert_workspace_repo_binding(
        &mut settings,
        &root,
        &repo,
        None
    ));
    assert!(repo.exists());
    assert!(!root.join("Example-Org").exists());
    let binding = settings.repo_bindings.get("legacy-repo").unwrap();
    assert_eq!(binding.repository_id, None);
    assert_eq!(binding.remote_full_name, "Example-Org/Legacy");
    assert_eq!(
        binding.canonical_remote_url,
        "https://github.com/Example-Org/Legacy.git"
    );
    assert_eq!(binding.local_path, compatible_path_text(&repo));

    let summary = summarize_workspace_repo(&root, &repo, &settings);
    assert_eq!(summary.github_repository_id, None);
    assert_eq!(
        summary.github_full_name.as_deref(),
        Some("Example-Org/Legacy")
    );
    assert_eq!(
        summary.canonical_remote_url.as_deref(),
        Some("https://github.com/Example-Org/Legacy.git")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn clone_repository_metadata_upgrades_binding_and_prune_removes_it() {
    let root = temp_dir("clone-binding-repository-id");
    let repo = root.join("example-org").join("repo");
    init_git_repo(&repo);
    run_git(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/example-org/repo.git",
        ],
    );
    let mut settings = WorkspaceSettings::default();
    settings.repo_bindings.insert(
        "example-org/repo".to_string(),
        WorkspaceRepositoryBinding {
            repository_id: None,
            remote_full_name: "example-org/repo".to_string(),
            canonical_remote_url: "https://github.com/example-org/repo.git".to_string(),
            local_path: compatible_path_text(&repo),
        },
    );
    let repository = WorkspaceCloneRepositoryRef {
        id: Some(90210),
        full_name: "example-org/repo".to_string(),
        clone_url: "https://github.com/example-org/repo.git".to_string(),
        default_branch: None,
        owner: None,
    };
    assert!(upsert_workspace_repo_binding(
        &mut settings,
        &root,
        &repo,
        Some(&repository)
    ));
    let summary = summarize_workspace_repo(&root, &repo, &settings);
    assert_eq!(summary.github_repository_id, Some(90210));

    prune_deleted_repo_settings(&mut settings, "example-org/repo");
    assert!(!settings.repo_bindings.contains_key("example-org/repo"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn workspace_settings_deserializes_without_legacy_repo_bindings_field() {
    let settings: WorkspaceSettings = serde_json::from_value(serde_json::json!({
        "workspaceRoot": "/tmp/workspace",
        "managedRepoIds": ["legacy-repo"]
    }))
    .unwrap();
    assert_eq!(settings.managed_repo_ids, vec!["legacy-repo"]);
    assert!(settings.repo_bindings.is_empty());
    assert!(settings.organization_grouping_resolved_repo_ids.is_empty());
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn rejects_case_folded_owner_directory_conflicts() {
    let root = temp_dir("clone-owner-case-conflict");
    fs::create_dir(root.join("Example-Org")).unwrap();
    let request = WorkspaceCloneRepoRequest {
        remote_url: "example-org/repo".to_string(),
        repository: None,
        target: WorkspaceCloneTarget::Default,
        placement: WorkspaceRepoPlacement::Automatic,
    };
    assert!(plan_workspace_clone(&root, &request)
        .unwrap_err()
        .starts_with("workspace_owner_path_conflict:"));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn linux_allows_distinct_case_sensitive_owner_directories() {
    let root = temp_dir("clone-owner-case-sensitive");
    fs::create_dir(root.join("Example-Org")).unwrap();
    let request = WorkspaceCloneRepoRequest {
        remote_url: "example-org/repo".to_string(),
        repository: None,
        target: WorkspaceCloneTarget::Default,
        placement: WorkspaceRepoPlacement::Automatic,
    };

    let plan = plan_workspace_clone(&root, &request).expect("Linux paths are case-sensitive");
    assert_eq!(plan.target, root.join("example-org").join("repo"));
    fs::remove_dir_all(root).unwrap();
}

#[cfg(target_os = "windows")]
#[test]
fn windows_rejects_clone_targets_beyond_utf16_budget() {
    let long_target =
        PathBuf::from("C:\\workspace").join("a".repeat(MAX_PORTABLE_CLONE_TARGET_UTF16));
    let error = validate_clone_target_length(&long_target).unwrap_err();
    assert!(error.starts_with("workspace_path_segment_invalid:"));
}

#[test]
fn normalizes_github_clone_not_found_error() {
    let error = normalize_git_remote_error(
        "https://github.com/meijustory123/TapdClient.git",
        "remote: Repository not found.\nfatal: repository 'https://github.com/meijustory123/TapdClient.git/' not found"
            .to_string(),
    );

    assert_eq!(
        error,
        "无法访问 GitHub 仓库 meijustory123/TapdClient：仓库不存在、是私有仓库且当前 GitHub 绑定无权限，或仓库名输入有误。"
    );
}

#[test]
fn normalizes_github_clone_authentication_error() {
    let error = normalize_git_remote_error(
        "https://github.com/sena-nana/private.git",
        "fatal: Authentication failed for 'https://github.com/sena-nana/private.git/'".to_string(),
    );

    assert_eq!(
        error,
        "无法认证 GitHub 仓库 sena-nana/private，请重新绑定 GitHub 后再试。"
    );
}

#[test]
fn parses_status_pair_and_path() {
    assert_eq!(
        status_pair(" M src/main.ts"),
        (" ".to_string(), "M".to_string())
    );
    assert_eq!(
        parse_status_snapshot(" M src/main.ts\0R  new.ts\0old.ts\0").entries,
        vec![
            RepoStatusEntry {
                index: " ".to_string(),
                worktree: "M".to_string(),
                path: "src/main.ts".to_string(),
                old_path: None,
            },
            RepoStatusEntry {
                index: "R".to_string(),
                worktree: " ".to_string(),
                path: "new.ts".to_string(),
                old_path: Some("old.ts".to_string()),
            },
        ]
    );
}

#[test]
fn parses_status_snapshot_header_and_entries() {
    let snapshot = parse_status_snapshot(
        "## main...origin/main [ahead 2, behind 1]\0 M src/main.ts\0R  new.ts\0old.ts\0C  copy.ts\0source.ts\0UU conflict.ts\0?? nested/new.ts\0",
    );

    assert_eq!(snapshot.current_branch.as_deref(), Some("main"));
    assert_eq!(snapshot.ahead, 2);
    assert_eq!(snapshot.behind, 1);
    assert_eq!(snapshot.entries.len(), 5);
    assert_eq!(snapshot.entries[1].path, "new.ts");
    assert_eq!(snapshot.entries[1].old_path.as_deref(), Some("old.ts"));
    assert_eq!(snapshot.entries[2].path, "copy.ts");
    assert_eq!(snapshot.entries[2].old_path.as_deref(), Some("source.ts"));
    assert!(snapshot
        .entries
        .iter()
        .any(|entry| is_conflict_status(&entry.index, &entry.worktree)));
    assert!(!snapshot
        .entries
        .iter()
        .any(|entry| entry.path.starts_with("## ")));

    let detached = parse_status_snapshot("## HEAD (no branch)\0");
    assert_eq!(detached.current_branch, None);

    let unborn = parse_status_snapshot("## No commits yet on main\0");
    assert_eq!(unborn.current_branch.as_deref(), Some("main"));
    let unborn_tracking =
        parse_status_snapshot("## No commits yet on trunk...origin/trunk [gone]\0");
    assert_eq!(unborn_tracking.current_branch.as_deref(), Some("trunk"));
}

#[test]
fn selects_repo_files_from_porcelain_z_status() {
    let path = temp_dir("selected-repo-files");
    run_git(&path, &["init"]);
    run_git(&path, &["config", "user.email", "test@example.com"]);
    run_git(&path, &["config", "user.name", "Test User"]);
    fs::create_dir_all(path.join("src").join("components").join("repo")).unwrap();
    fs::write(
        path.join("src")
            .join("components")
            .join("repo")
            .join("Repo Changes Panel.vue"),
        "<template />\n",
    )
    .unwrap();

    let selected = selected_repo_files(
        &path,
        vec![
            "src/components/repo/Repo Changes Panel.vue".to_string(),
            "src/components/repo/Repo Changes Panel.vue".to_string(),
        ],
    )
    .unwrap();

    assert_eq!(
        selected,
        vec!["src/components/repo/Repo Changes Panel.vue".to_string()]
    );
    assert!(selected_repo_files(
        &path,
        vec!["rc/components/repo/Repo Changes Panel.vue".to_string()]
    )
    .is_err());
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn detects_unmerged_status_pairs() {
    for (index, worktree) in [
        ("U", "U"),
        ("A", "A"),
        ("D", "D"),
        ("A", "U"),
        ("U", "A"),
        ("D", "U"),
        ("U", "D"),
    ] {
        assert!(is_conflict_status(index, worktree));
    }
    assert!(!is_conflict_status("M", " "));
    assert!(!is_conflict_status("?", "?"));
}

#[test]
fn parses_conflict_marker_hunks() {
    let content = [
        "before",
        &format!("{} HEAD", "<<<<<<<"),
        "ours one",
        "=======",
        "theirs one",
        &format!("{} origin/main", ">>>>>>>"),
        "middle",
        &format!("{} feature", "<<<<<<<"),
        "ours two",
        "=======",
        "theirs two",
        &format!("{} main", ">>>>>>>"),
        "after",
        "",
    ]
    .join("\n");

    let hunks = parse_conflict_hunks(&content);

    assert_eq!(hunks.len(), 2);
    assert_eq!(hunks[0].id, "hunk-1");
    assert_eq!(hunks[0].start_line, 2);
    assert_eq!(hunks[0].end_line, 6);
    assert_eq!(hunks[0].ours_label, "HEAD");
    assert_eq!(hunks[0].theirs_label, "origin/main");
    assert_eq!(hunks[0].ours_lines, vec!["ours one".to_string()]);
    assert_eq!(hunks[0].theirs_lines, vec!["theirs one".to_string()]);
    assert_eq!(hunks[1].id, "hunk-2");
}

#[test]
fn resolves_conflict_content_from_hunk_choices() {
    let content = [
        "keep",
        &format!("{} HEAD", "<<<<<<<"),
        "ours one",
        "=======",
        "theirs one",
        &format!("{} origin/main", ">>>>>>>"),
        &format!("{} HEAD", "<<<<<<<"),
        "ours two",
        "=======",
        "theirs two",
        &format!("{} origin/main", ">>>>>>>"),
        "",
    ]
    .join("\n");
    let resolved = resolve_conflict_content(
        &content,
        &[
            RepoConflictChoice {
                hunk_id: "hunk-1".to_string(),
                side: RepoConflictChoiceSide::Ours,
            },
            RepoConflictChoice {
                hunk_id: "hunk-2".to_string(),
                side: RepoConflictChoiceSide::Theirs,
            },
        ],
    )
    .unwrap();

    assert_eq!(resolved, "keep\nours one\ntheirs two\n");
    assert!(!resolved.contains("<<<<<<<"));
    assert!(!resolved.contains("======="));
    assert!(!resolved.contains(">>>>>>>"));
}

#[test]
fn saves_and_stages_conflict_files_before_completing_merge() {
    let repo = init_merge_conflict_repo("save-conflict-merge");
    let one_original = fs::read_to_string(repo.join("one.txt")).unwrap();
    let two_original = fs::read_to_string(repo.join("two.txt")).unwrap();

    save_conflict_file(&repo, "one.txt", "custom one\n", &one_original).unwrap();

    assert_eq!(
        fs::read_to_string(repo.join("one.txt")).unwrap(),
        "custom one\n"
    );
    assert!(git_stdout(&repo, &["ls-files", "-u", "--", "one.txt"]).is_empty());
    assert!(!git_stdout(&repo, &["ls-files", "-u", "--", "two.txt"]).is_empty());
    assert_eq!(repo_conflicts(&repo).files.len(), 1);

    save_conflict_file(&repo, "two.txt", "custom two\n", &two_original).unwrap();
    assert!(repo_conflicts(&repo).files.is_empty());
    run_git(&repo, &["commit", "--no-edit"]);

    assert_eq!(
        git_stdout(&repo, &["rev-list", "--parents", "-n", "1", "HEAD"])
            .split_whitespace()
            .count(),
        3
    );
}

#[test]
fn rejects_stale_unsafe_non_text_and_unresolved_conflict_file_edits() {
    let repo = init_merge_conflict_repo("save-conflict-rejections");
    let original = fs::read_to_string(repo.join("one.txt")).unwrap();

    let stale = save_conflict_file(&repo, "one.txt", "resolved\n", "stale\n").unwrap_err();
    assert!(stale.contains("外部修改"));
    assert_eq!(fs::read_to_string(repo.join("one.txt")).unwrap(), original);

    assert!(
        save_conflict_file(&repo, "../one.txt", "resolved\n", &original)
            .unwrap_err()
            .contains("仓库内")
    );
    assert!(
        save_conflict_file(&repo, ".git/MERGE_HEAD", "resolved\n", "")
            .unwrap_err()
            .contains("Git 内部文件")
    );
    assert!(
        save_conflict_file(&repo, "safe.txt", "resolved\n", "unchanged\n")
            .unwrap_err()
            .contains("冲突列表")
    );

    for unresolved in [
        "<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> feature\n",
        "resolved\n=======\n",
    ] {
        assert!(save_conflict_file(&repo, "one.txt", unresolved, &original)
            .unwrap_err()
            .contains("冲突 marker"));
    }

    fs::write(repo.join("one.txt"), [0xff, 0xfe, 0xfd]).unwrap();
    assert!(save_conflict_file(&repo, "one.txt", "resolved\n", "")
        .unwrap_err()
        .contains("不是 UTF-8"));

    let large = vec![b'x'; MAX_FILE_PREVIEW_BYTES as usize + 1];
    fs::write(repo.join("one.txt"), large).unwrap();
    assert!(save_conflict_file(&repo, "one.txt", "resolved\n", "")
        .unwrap_err()
        .contains("超过 1 MiB"));
}

#[test]
fn restores_conflict_file_content_when_staging_fails() {
    let repo = init_merge_conflict_repo("save-conflict-stage-rollback");
    let original = fs::read_to_string(repo.join("one.txt")).unwrap();
    let index_lock = repo.join(".git").join("index.lock");
    fs::write(&index_lock, "locked").unwrap();

    let error = save_conflict_file(&repo, "one.txt", "resolved\n", &original).unwrap_err();

    assert!(error.contains("暂存冲突文件失败"));
    assert!(error.contains("已恢复原内容"));
    assert_eq!(fs::read_to_string(repo.join("one.txt")).unwrap(), original);
    fs::remove_file(index_lock).unwrap();
    assert!(!git_stdout(&repo, &["ls-files", "-u", "--", "one.txt"]).is_empty());
}

#[test]
fn rejects_symlink_conflict_file() {
    let repo = init_merge_conflict_repo("save-conflict-symlink");
    let outside = repo.parent().unwrap().join(format!(
        "lilia-github-save-conflict-symlink-target-{}",
        now_millis()
    ));
    fs::write(&outside, "outside\n").unwrap();
    fs::remove_file(repo.join("one.txt")).unwrap();

    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, repo.join("one.txt")).unwrap();
    #[cfg(windows)]
    if let Err(err) = std::os::windows::fs::symlink_file(&outside, repo.join("one.txt")) {
        if err.kind() == std::io::ErrorKind::PermissionDenied || err.raw_os_error() == Some(1314) {
            fs::remove_file(outside).unwrap();
            return;
        }
        panic!("create symlink failed: {err}");
    }

    assert!(
        save_conflict_file(&repo, "one.txt", "resolved\n", "outside\n")
            .unwrap_err()
            .contains("符号链接")
    );
    assert_eq!(fs::read_to_string(&outside).unwrap(), "outside\n");
    fs::remove_file(outside).unwrap();
}

#[test]
fn maps_conflict_abort_and_continue_args() {
    assert_eq!(
        conflict_operation_args(RepoConflictOperation::Merge, "终止").unwrap(),
        ["merge", "--abort"]
    );
    assert_eq!(
        conflict_operation_args(RepoConflictOperation::Rebase, "终止").unwrap(),
        ["rebase", "--abort"]
    );
    assert_eq!(
        conflict_operation_args(RepoConflictOperation::CherryPick, "终止").unwrap(),
        ["cherry-pick", "--abort"]
    );
    assert_eq!(
        conflict_operation_args(RepoConflictOperation::Merge, "继续").unwrap(),
        ["commit", "--no-edit"]
    );
    assert_eq!(
        conflict_operation_args(RepoConflictOperation::Rebase, "继续").unwrap(),
        ["rebase", "--continue"]
    );
    assert_eq!(
        conflict_operation_args(RepoConflictOperation::CherryPick, "继续").unwrap(),
        ["cherry-pick", "--continue"]
    );
}

#[test]
fn rejects_missing_conflict_operations() {
    assert_eq!(
        conflict_operation_args(RepoConflictOperation::None, "终止").unwrap_err(),
        "当前没有进行中的冲突操作"
    );
    assert_eq!(
        conflict_operation_args(RepoConflictOperation::None, "继续").unwrap_err(),
        "当前没有进行中的冲突操作"
    );
}

#[test]
fn repo_summary_exposes_only_active_conflict_operations_without_conflict_files() {
    let root = temp_dir("summary-conflict-operation");
    let repo = root.join("repo");
    init_git_repo(&repo);
    fs::write(repo.join("tracked.txt"), "initial\n").unwrap();
    run_git(&repo, &["add", "tracked.txt"]);
    run_git(&repo, &["commit", "-m", "initial"]);
    let head = git_stdout(&repo, &["rev-parse", "HEAD"]);

    for (marker, expected) in [
        ("MERGE_HEAD", RepoConflictOperation::Merge),
        ("CHERRY_PICK_HEAD", RepoConflictOperation::CherryPick),
    ] {
        fs::write(repo.join(".git").join(marker), format!("{head}\n")).unwrap();
        assert_eq!(conflict_operation(&repo), expected);
        assert_eq!(summarize_repo(&root, &repo).conflict_operation, expected);
        fs::remove_file(repo.join(".git").join(marker)).unwrap();
    }

    fs::write(repo.join(".git").join("REBASE_HEAD"), format!("{head}\n")).unwrap();
    assert_eq!(conflict_operation(&repo), RepoConflictOperation::None);
    assert_eq!(
        summarize_repo(&root, &repo).conflict_operation,
        RepoConflictOperation::None
    );
    fs::remove_file(repo.join(".git").join("REBASE_HEAD")).unwrap();

    for marker in ["rebase-merge", "rebase-apply"] {
        let state_dir = repo.join(".git").join(marker);
        fs::create_dir_all(&state_dir).unwrap();
        assert_eq!(conflict_operation(&repo), RepoConflictOperation::Rebase);
        assert_eq!(
            summarize_repo(&root, &repo).conflict_operation,
            RepoConflictOperation::Rebase
        );
        fs::remove_dir(state_dir).unwrap();
    }
}

#[test]
fn sync_result_promotes_all_remote_failures_and_preserves_success_message() {
    let root = temp_dir("sync-result-message");
    let repo = root.join("repo");
    init_git_repo(&repo);
    let failure = |remote: &str, message: &str| RepoRemoteOperationStep {
        remote: remote.to_string(),
        operation: "push".to_string(),
        status: "error".to_string(),
        message: message.to_string(),
        target_branch: Some("main".to_string()),
        ..Default::default()
    };
    let success = RepoRemoteOperationStep {
        remote: "origin".to_string(),
        operation: "push".to_string(),
        status: "success".to_string(),
        message: "推送完成".to_string(),
        target_branch: Some("main".to_string()),
        ..Default::default()
    };

    let failed = sync_result(
        &root,
        &repo,
        vec![
            failure("origin", "failed to push some refs"),
            failure("mirror", "permission denied"),
        ],
        "推送已执行",
    );
    assert_eq!(failed.status, "error");
    assert_eq!(
        failed.message,
        "origin：failed to push some refs（另有 1 项失败）"
    );

    let succeeded = sync_result(&root, &repo, vec![success], "推送已执行");
    assert_eq!(succeeded.status, "success");
    assert_eq!(succeeded.message, "推送已执行");
}

#[test]
fn repo_history_reads_all_branch_topology() {
    let path = temp_dir("history-all-branches");
    init_git_repo(&path);

    fs::write(path.join("file.txt"), "root").unwrap();
    run_git(&path, &["add", "file.txt"]);
    run_git(&path, &["commit", "-m", "root"]);
    run_git(&path, &["checkout", "-b", "feature"]);
    fs::write(path.join("feature.txt"), "feature").unwrap();
    run_git(&path, &["add", "feature.txt"]);
    run_git(&path, &["commit", "-m", "feature"]);
    run_git(&path, &["checkout", "-b", "history-main", "HEAD~1"]);
    fs::write(path.join("main.txt"), "main").unwrap();
    run_git(&path, &["add", "main.txt"]);
    run_git(&path, &["commit", "-m", "main"]);
    run_git(
        &path,
        &["merge", "--no-ff", "feature", "-m", "merge feature"],
    );

    let history = repo_history(&path);
    let subjects: Vec<_> = history
        .iter()
        .map(|commit| commit.subject.as_str())
        .collect();
    let merge = history
        .iter()
        .find(|commit| commit.subject == "merge feature")
        .expect("merge commit should be present");

    assert!(subjects.contains(&"main"));
    assert!(subjects.contains(&"feature"));
    assert_eq!(merge.parents.len(), 2);
    assert!(merge.refs.iter().any(|item| item.contains("main")));
}

#[test]
fn repo_branches_marks_local_branches_unprotected() {
    let path = temp_dir("branches-unprotected");
    init_git_repo(&path);

    fs::write(path.join("file.txt"), "root").unwrap();
    run_git(&path, &["add", "file.txt"]);
    run_git(&path, &["commit", "-m", "root"]);

    let branches = repo_branches(&path);

    assert!(!branches.is_empty());
    assert!(branches
        .iter()
        .all(|branch| !branch.remote && !branch.protected));
    assert!(branches.iter().all(|branch| branch.tip_timestamp.is_some()));
}

#[test]
fn repo_branches_hides_remote_namespace_refs() {
    let path = temp_dir("branches-hide-origin");
    init_git_repo(&path);

    fs::write(path.join("file.txt"), "root").unwrap();
    run_git(&path, &["add", "file.txt"]);
    run_git(&path, &["commit", "-m", "root"]);
    run_git(&path, &["update-ref", "refs/remotes/origin", "HEAD"]);

    let branches = repo_branches(&path);
    let names = branches
        .iter()
        .map(|branch| branch.name.as_str())
        .collect::<Vec<_>>();

    assert!(!names.contains(&"origin"));
}

#[test]
fn repo_branches_marks_origin_short_refs_as_remote() {
    let remote = temp_dir("branches-origin-short-remote");
    init_git_repo(&remote);
    fs::write(remote.join("file.txt"), "root").unwrap();
    run_git(&remote, &["add", "file.txt"]);
    run_git(&remote, &["commit", "-m", "root"]);
    run_git(&remote, &["branch", "-M", "main"]);
    run_git(&remote, &["checkout", "-b", "feature/notice-update"]);
    fs::write(remote.join("feature.txt"), "feature").unwrap();
    run_git(&remote, &["add", "feature.txt"]);
    run_git(&remote, &["commit", "-m", "feature"]);
    run_git(&remote, &["checkout", "main"]);

    let path = temp_dir("branches-origin-short-clone");
    run_git(
        &std::env::temp_dir(),
        &[
            "clone",
            remote.to_string_lossy().as_ref(),
            path.to_string_lossy().as_ref(),
        ],
    );
    run_git(&path, &["config", "user.email", "test@example.com"]);
    run_git(&path, &["config", "user.name", "Test User"]);

    let branches = repo_branches(&path);

    assert!(branches
        .iter()
        .any(|branch| branch.remote && branch.name == "origin/main"));
    assert!(branches
        .iter()
        .any(|branch| branch.remote && branch.name == "origin/feature/notice-update"));
    assert!(!branches
        .iter()
        .any(|branch| !branch.remote && branch.name == "origin/feature/notice-update"));
}

#[test]
fn repo_branches_reports_checked_out_worktrees() {
    let path = temp_dir("branches-worktrees");
    init_git_repo(&path);

    fs::write(path.join("file.txt"), "root").unwrap();
    run_git(&path, &["add", "file.txt"]);
    run_git(&path, &["commit", "-m", "root"]);
    run_git(&path, &["branch", "-M", "main"]);
    run_git(&path, &["checkout", "-b", "feature/worktree"]);
    fs::write(path.join("feature.txt"), "feature").unwrap();
    run_git(&path, &["add", "feature.txt"]);
    run_git(&path, &["commit", "-m", "feature"]);
    run_git(&path, &["checkout", "main"]);
    let linked = temp_dir("linked-worktree");
    run_git(
        &path,
        &[
            "worktree",
            "add",
            linked.to_string_lossy().as_ref(),
            "feature/worktree",
        ],
    );

    let branches = repo_branches(&path);
    let main = branches
        .iter()
        .find(|branch| branch.name == "main")
        .unwrap();
    let feature = branches
        .iter()
        .find(|branch| branch.name == "feature/worktree")
        .unwrap();
    assert_eq!(
        main.checked_out_worktree_paths,
        vec![compatible_path_text(&canonical_repo_path(&path))]
    );
    assert_eq!(
        feature.checked_out_worktree_paths,
        vec![compatible_path_text(&canonical_repo_path(&linked))]
    );
    let main_common_dir = git_common_dir(&path).unwrap();
    let linked_common_dir = git_common_dir(&linked).unwrap();
    assert_eq!(main_common_dir, linked_common_dir);
}

#[test]
fn resolve_repo_worktree_reports_standalone_main_and_linked_roles() {
    let root = temp_dir("resolve-worktree-roles");
    let standalone = root.join("standalone");
    init_git_repo(&standalone);
    fs::write(standalone.join("file.txt"), "standalone").unwrap();
    run_git(&standalone, &["add", "file.txt"]);
    run_git(&standalone, &["commit", "-m", "standalone"]);

    let main = root.join("main-repo");
    init_git_repo(&main);
    fs::write(main.join("file.txt"), "main").unwrap();
    run_git(&main, &["add", "file.txt"]);
    run_git(&main, &["commit", "-m", "main"]);
    run_git(&main, &["branch", "-M", "main"]);
    run_git(&main, &["checkout", "-b", "feature/worktree"]);
    fs::write(main.join("feature.txt"), "feature").unwrap();
    run_git(&main, &["add", "feature.txt"]);
    run_git(&main, &["commit", "-m", "feature"]);
    run_git(&main, &["checkout", "main"]);

    let linked = root.join("linked-worktree");
    run_git(
        &main,
        &[
            "worktree",
            "add",
            linked.to_string_lossy().as_ref(),
            "feature/worktree",
        ],
    );

    let standalone_worktree = resolve_repo_worktree(&root, &standalone);
    let main_worktree = resolve_repo_worktree(&root, &main);
    let linked_worktree = resolve_repo_worktree(&root, &linked);

    assert_eq!(standalone_worktree.summary.role, "standalone");
    assert_eq!(standalone_worktree.summary.main_repo_id, None);
    assert!(!standalone_worktree.summary.shared_repo_key.is_empty());

    assert_eq!(main_worktree.summary.role, "main");
    assert!(main_worktree
        .summary
        .main_repo_id
        .as_deref()
        .is_some_and(|id| id.ends_with("/main-repo")));

    assert_eq!(linked_worktree.summary.role, "linked");
    assert!(linked_worktree
        .summary
        .main_repo_id
        .as_deref()
        .is_some_and(|id| id.ends_with("/main-repo")));
    assert_eq!(
        linked_worktree.summary.shared_repo_key,
        main_worktree.summary.shared_repo_key
    );
}

#[test]
fn repo_id_uses_canonical_root_and_repo_paths() {
    let root = temp_dir("repo-id-canonical");
    let repo = root.join("nested").join("repo");
    fs::create_dir_all(&repo).unwrap();

    let id = repo_id(
        &root.join("."),
        &root.join("nested").join("..").join("nested").join("repo"),
    );

    assert!(id.starts_with("local:root-"));
    assert!(id.ends_with("/nested/repo"));
}

#[test]
fn repo_path_expansion_includes_root_worktrees_only_once() {
    let root = temp_dir("repo-root-worktree-expansion");
    let main = root.join("main-repo");
    init_git_repo(&main);
    fs::write(main.join("file.txt"), "main").unwrap();
    run_git(&main, &["add", "file.txt"]);
    run_git(&main, &["commit", "-m", "main"]);
    run_git(&main, &["branch", "-M", "main"]);
    run_git(&main, &["checkout", "-b", "feature/root-worktree"]);
    fs::write(main.join("root-worktree.txt"), "root worktree").unwrap();
    run_git(&main, &["add", "root-worktree.txt"]);
    run_git(&main, &["commit", "-m", "root worktree"]);
    run_git(&main, &["checkout", "main"]);
    run_git(&main, &["checkout", "-b", "feature/outside-worktree"]);
    fs::write(main.join("outside-worktree.txt"), "outside worktree").unwrap();
    run_git(&main, &["add", "outside-worktree.txt"]);
    run_git(&main, &["commit", "-m", "outside worktree"]);
    run_git(&main, &["checkout", "main"]);

    let linked = root.join("linked-worktree");
    run_git(
        &main,
        &[
            "worktree",
            "add",
            linked.to_string_lossy().as_ref(),
            "feature/root-worktree",
        ],
    );
    let outside = temp_dir("outside-linked-worktree");
    run_git(
        &main,
        &[
            "worktree",
            "add",
            outside.to_string_lossy().as_ref(),
            "feature/outside-worktree",
        ],
    );

    let app = WorkspaceContext::new(Arc::new(NoopWorkspaceRuntime));
    let paths =
        expand_repo_paths_with_root_worktrees(&app, &root, vec![main.clone(), linked.clone()]);
    let ids = paths
        .iter()
        .map(|path| repo_id(&root, path))
        .collect::<Vec<_>>();

    assert!(ids[0].ends_with("/main-repo"));
    assert!(ids[1].ends_with("/linked-worktree"));
    assert_eq!(
        paths,
        vec![canonical_repo_path(&main), canonical_repo_path(&linked)]
    );
}

#[test]
fn linked_worktree_detail_reads_own_history_and_changes() {
    let root = temp_dir("linked-worktree-detail");
    let main = root.join("main-repo");
    init_git_repo(&main);
    fs::write(main.join("file.txt"), "main\n").unwrap();
    run_git(&main, &["add", "file.txt"]);
    run_git(&main, &["commit", "-m", "main"]);
    run_git(&main, &["branch", "-M", "main"]);
    run_git(&main, &["checkout", "-b", "feature/worktree"]);
    fs::write(main.join("feature.txt"), "feature\n").unwrap();
    run_git(&main, &["add", "feature.txt"]);
    run_git(&main, &["commit", "-m", "feature worktree"]);
    run_git(&main, &["checkout", "main"]);

    let linked = root.join("linked-worktree");
    run_git(
        &main,
        &[
            "worktree",
            "add",
            linked.to_string_lossy().as_ref(),
            "feature/worktree",
        ],
    );
    fs::write(linked.join("feature.txt"), "feature changed\n").unwrap();

    let mut settings = WorkspaceSettings {
        managed_repo_ids: vec!["linked-worktree".to_string()],
        ..WorkspaceSettings::default()
    };
    let (paths, changed) = managed_repo_paths_and_prune_stale(&root, &mut settings);
    assert!(!changed);
    assert_eq!(paths, vec![canonical_repo_path(&linked)]);
    assert_eq!(settings.managed_repo_ids, vec!["linked-worktree"]);

    let linked_path = repo_path_from_id(&root, "linked-worktree").unwrap();
    let summary = summarize_repo(&root, &linked_path);
    assert!(summary.id.ends_with("/linked-worktree"));
    assert_eq!(summary.worktree.role, "linked");

    let history = repo_history(&linked_path);
    assert!(history
        .iter()
        .any(|commit| commit.subject == "feature worktree"));

    let changes = repo_changes(&linked_path);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, "feature.txt");
    assert!(changes[0].unstaged);
    assert!(changes[0].diff.contains("feature changed"));
}

#[test]
fn remove_managed_repo_path_removes_linked_worktree_directory() {
    let root = temp_dir("remove-linked-worktree");
    let main = root.join("main-repo");
    init_git_repo(&main);
    fs::write(main.join("file.txt"), "main").unwrap();
    run_git(&main, &["add", "file.txt"]);
    run_git(&main, &["commit", "-m", "main"]);
    run_git(&main, &["branch", "-M", "main"]);
    run_git(&main, &["checkout", "-b", "feature/worktree"]);
    fs::write(main.join("feature.txt"), "feature").unwrap();
    run_git(&main, &["add", "feature.txt"]);
    run_git(&main, &["commit", "-m", "feature"]);
    run_git(&main, &["checkout", "main"]);

    let linked = root.join("linked-worktree");
    run_git(
        &main,
        &[
            "worktree",
            "add",
            linked.to_string_lossy().as_ref(),
            "feature/worktree",
        ],
    );
    let worktree = resolve_repo_worktree(&root, &linked);

    remove_managed_repo_path(&root, &linked, &worktree).unwrap();

    assert!(!linked.exists());
    assert!(!git_worktree_entries(&main)
        .iter()
        .any(|entry| entry.path == canonical_repo_path(&linked)));
}

#[test]
fn delete_branch_blocks_current_branch_and_safely_deletes_merged_branch() {
    let path = temp_dir("delete-local-branch");
    init_git_repo(&path);

    fs::write(path.join("file.txt"), "root").unwrap();
    run_git(&path, &["add", "file.txt"]);
    run_git(&path, &["commit", "-m", "root"]);
    run_git(&path, &["branch", "-M", "main"]);
    run_git(&path, &["checkout", "-b", "feature"]);
    fs::write(path.join("feature.txt"), "feature").unwrap();
    run_git(&path, &["add", "feature.txt"]);
    run_git(&path, &["commit", "-m", "feature"]);
    run_git(&path, &["checkout", "main"]);
    run_git(
        &path,
        &["merge", "--no-ff", "feature", "-m", "merge feature"],
    );

    assert_eq!(
        delete_branch_at(&path, &path, "main").unwrap_err(),
        "不能删除当前分支"
    );

    delete_branch_at(&path, &path, "feature").unwrap();
    let branches = repo_branches(&path);
    assert!(!branches
        .iter()
        .any(|branch| !branch.remote && branch.name == "feature"));
}

#[test]
fn checkout_remote_branch_creates_tracking_local_branch() {
    let remote = temp_dir("remote-branch-origin");
    init_git_repo(&remote);
    fs::write(remote.join("file.txt"), "root").unwrap();
    run_git(&remote, &["add", "file.txt"]);
    run_git(&remote, &["commit", "-m", "root"]);
    run_git(&remote, &["branch", "-M", "main"]);
    run_git(&remote, &["checkout", "-b", "feature/notice-update"]);
    fs::write(remote.join("feature.txt"), "feature").unwrap();
    run_git(&remote, &["add", "feature.txt"]);
    run_git(&remote, &["commit", "-m", "feature"]);
    run_git(&remote, &["checkout", "main"]);

    let path = temp_dir("checkout-remote-branch");
    run_git(
        &std::env::temp_dir(),
        &[
            "clone",
            remote.to_string_lossy().as_ref(),
            path.to_string_lossy().as_ref(),
        ],
    );
    run_git(&path, &["config", "user.email", "test@example.com"]);
    run_git(&path, &["config", "user.name", "Test User"]);

    let summary = checkout_branch_at(&path, &path, "origin/feature/notice-update").unwrap();

    assert_eq!(
        summary.current_branch.as_deref(),
        Some("feature/notice-update")
    );
    assert!(local_branch_exists(&path, "feature/notice-update"));
    assert_eq!(
        current_branch_upstream(&path).as_deref(),
        Some("origin/feature/notice-update")
    );
}

#[test]
fn create_branch_supports_checkout_and_plain_branch_modes() {
    let path = temp_dir("create-branch");
    init_git_repo(&path);
    fs::write(path.join("file.txt"), "root").unwrap();
    run_git(&path, &["add", "file.txt"]);
    run_git(&path, &["commit", "-m", "root"]);
    run_git(&path, &["branch", "-M", "main"]);

    let created = create_branch_at(&path, &path, "feature/one", "main", false).unwrap();
    assert_eq!(created.current_branch.as_deref(), Some("main"));
    assert!(local_branch_exists(&path, "feature/one"));

    let checked_out = create_branch_at(&path, &path, "feature/two", "main", true).unwrap();
    assert_eq!(checked_out.current_branch.as_deref(), Some("feature/two"));
    assert!(local_branch_exists(&path, "feature/two"));
}

#[test]
fn rename_branch_supports_current_and_non_current_local_branch() {
    let path = temp_dir("rename-branch");
    init_git_repo(&path);
    fs::write(path.join("file.txt"), "root").unwrap();
    run_git(&path, &["add", "file.txt"]);
    run_git(&path, &["commit", "-m", "root"]);
    run_git(&path, &["branch", "-M", "main"]);
    run_git(&path, &["branch", "feature/old"]);

    let renamed_non_current = rename_branch_at(&path, &path, "feature/old", "feature/new").unwrap();
    assert_eq!(renamed_non_current.current_branch.as_deref(), Some("main"));
    assert!(local_branch_exists(&path, "feature/new"));

    let renamed_current = rename_branch_at(&path, &path, "main", "trunk").unwrap();
    assert_eq!(renamed_current.current_branch.as_deref(), Some("trunk"));
    assert!(local_branch_exists(&path, "trunk"));
}

#[test]
fn merge_branch_merges_target_into_current_branch() {
    let path = temp_dir("merge-local-branch");
    init_git_repo(&path);

    fs::write(path.join("file.txt"), "root").unwrap();
    run_git(&path, &["add", "file.txt"]);
    run_git(&path, &["commit", "-m", "root"]);
    run_git(&path, &["branch", "-M", "main"]);
    run_git(&path, &["checkout", "-b", "feature"]);
    fs::write(path.join("feature.txt"), "feature").unwrap();
    run_git(&path, &["add", "feature.txt"]);
    run_git(&path, &["commit", "-m", "feature"]);
    run_git(&path, &["checkout", "main"]);

    let result = merge_branch_at(&path, &path, "feature").unwrap();

    assert_eq!(result.status, "success");
    assert_eq!(result.summary.current_branch.as_deref(), Some("main"));
    assert!(path.join("feature.txt").exists());
}

#[test]
fn merge_branch_returns_conflict_result() {
    let path = temp_dir("merge-local-branch-conflict");
    init_git_repo(&path);

    fs::write(path.join("file.txt"), "root\n").unwrap();
    run_git(&path, &["add", "file.txt"]);
    run_git(&path, &["commit", "-m", "root"]);
    run_git(&path, &["branch", "-M", "main"]);
    run_git(&path, &["checkout", "-b", "feature"]);
    fs::write(path.join("file.txt"), "feature\n").unwrap();
    run_git(&path, &["commit", "-am", "feature"]);
    run_git(&path, &["checkout", "main"]);
    fs::write(path.join("file.txt"), "main\n").unwrap();
    run_git(&path, &["commit", "-am", "main"]);

    let result = merge_branch_at(&path, &path, "feature").unwrap();

    assert_eq!(result.status, "conflicts");
    assert_eq!(result.conflicts.operation, RepoConflictOperation::Merge);
    assert!(!result.conflicts.files.is_empty());
}

#[test]
fn parses_commit_patch_hunks_and_line_numbers() {
    let patch = "\
diff --git a/src/app.ts b/src/app.ts
index 1111111..2222222 100644
--- a/src/app.ts
+++ b/src/app.ts
@@ -1,3 +1,4 @@
 import app from './app'
-console.log('old')
+console.log('new')
+console.log('ready')
 export default app";

    let patches = commit_file_patches(patch);
    let parsed = patches.get("src/app.ts").expect("patch should be parsed");

    assert_eq!(parsed.hunks.len(), 1);
    let hunk = &parsed.hunks[0];
    assert_eq!(hunk.header, "@@ -1,3 +1,4 @@");
    assert_eq!((hunk.old_start, hunk.old_lines), (1, 3));
    assert_eq!((hunk.new_start, hunk.new_lines), (1, 4));
    assert_eq!(hunk.lines[0].kind, "context");
    assert_eq!(
        (hunk.lines[0].old_line, hunk.lines[0].new_line),
        (Some(1), Some(1))
    );
    assert_eq!(hunk.lines[1].kind, "deleted");
    assert_eq!(
        (hunk.lines[1].old_line, hunk.lines[1].new_line),
        (Some(2), None)
    );
    assert_eq!(hunk.lines[2].kind, "added");
    assert_eq!(
        (hunk.lines[2].old_line, hunk.lines[2].new_line),
        (None, Some(2))
    );
    assert_eq!(hunk.lines[3].kind, "added");
    assert_eq!(
        (hunk.lines[3].old_line, hunk.lines[3].new_line),
        (None, Some(3))
    );
    assert_eq!(
        (hunk.lines[4].old_line, hunk.lines[4].new_line),
        (Some(3), Some(4))
    );
}

#[test]
fn binds_renamed_commit_patch_to_new_path() {
    let status = commit_file_statuses("R072\tsrc/old.ts\tsrc/new.ts")
        .into_iter()
        .next()
        .expect("rename status should parse");
    let stats = commit_file_numstats("1\t1\tsrc/{old => new}.ts");
    let mut file = commit_file_change_from_status(status, &stats);
    let patches = commit_file_patches(
        "\
diff --git a/src/old.ts b/src/new.ts
similarity index 72%
rename from src/old.ts
rename to src/new.ts
--- a/src/old.ts
+++ b/src/new.ts
@@ -1 +1 @@
-oldName()
+newName()",
    );

    if let Some(parsed) = patches.get(&file.path) {
        file.patch = parsed.patch.clone();
        file.hunks = parsed.hunks.clone();
    }

    assert_eq!(file.status, "renamed");
    assert_eq!(file.old_path.as_deref(), Some("src/old.ts"));
    assert_eq!(file.path, "src/new.ts");
    assert_eq!((file.additions, file.deletions), (1, 1));
    assert!(file.patch.contains("rename to src/new.ts"));
    assert_eq!(file.hunks.len(), 1);
    assert_eq!(file.hunks[0].lines[0].content, "oldName()");
    assert_eq!(file.hunks[0].lines[1].content, "newName()");
}

#[test]
fn binds_pure_rename_patch_without_hunks() {
    let status = commit_file_statuses("R100\tdocs/old.md\tdocs/new.md")
        .into_iter()
        .next()
        .expect("pure rename status should parse");
    let patches = commit_file_patches(
        "\
diff --git a/docs/old.md b/docs/new.md
similarity index 100%
rename from docs/old.md
rename to docs/new.md",
    );

    let parsed = patches
        .get(&status.path)
        .expect("pure rename patch should bind to new path");

    assert_eq!(status.status, "renamed");
    assert_eq!(status.old_path.as_deref(), Some("docs/old.md"));
    assert_eq!(status.path, "docs/new.md");
    assert!(parsed.patch.contains("rename to docs/new.md"));
    assert!(parsed.hunks.is_empty());
}

#[test]
fn parses_stash_file_changes_from_diff_outputs() {
    let status = "\
M\tsrc/app.ts
A\tsrc/new.ts
D\tsrc/old.ts
R100\tsrc/name.ts\tsrc/renamed.ts";
    let numstat = "\
2\t1\tsrc/app.ts
3\t0\tsrc/new.ts
0\t2\tsrc/old.ts
1\t1\tsrc/{name => renamed}.ts";
    let patch = "\
diff --git a/src/app.ts b/src/app.ts
index 1111111..2222222 100644
--- a/src/app.ts
+++ b/src/app.ts
@@ -1 +1,2 @@
-old()
+new()
+ready()
diff --git a/src/new.ts b/src/new.ts
new file mode 100644
--- /dev/null
+++ b/src/new.ts
@@ -0,0 +1 @@
+created()
diff --git a/src/old.ts b/src/old.ts
deleted file mode 100644
--- a/src/old.ts
+++ /dev/null
@@ -1 +0,0 @@
-removed()
diff --git a/src/name.ts b/src/renamed.ts
similarity index 100%
rename from src/name.ts
rename to src/renamed.ts";

    let files = commit_file_changes_from_outputs(status, numstat, patch);

    assert_eq!(files.len(), 4);
    assert_eq!(files[0].status, "modified");
    assert_eq!((files[0].additions, files[0].deletions), (2, 1));
    assert_eq!(files[0].hunks[0].lines[0].kind, "deleted");
    assert_eq!(files[1].status, "added");
    assert_eq!((files[1].additions, files[1].deletions), (3, 0));
    assert!(files[1].patch.contains("--- /dev/null"));
    assert_eq!(files[1].hunks[0].lines[0].kind, "added");
    assert_eq!(files[1].hunks[0].lines[0].content, "created()");
    assert_eq!(files[2].status, "deleted");
    assert_eq!((files[2].additions, files[2].deletions), (0, 2));
    assert!(files[2].patch.contains("+++ /dev/null"));
    assert_eq!(files[2].hunks[0].lines[0].kind, "deleted");
    assert_eq!(files[2].hunks[0].lines[0].content, "removed()");
    assert_eq!(files[3].status, "renamed");
    assert_eq!(files[3].old_path.as_deref(), Some("src/name.ts"));
    assert_eq!(files[3].path, "src/renamed.ts");
    assert!(files[3].patch.contains("rename to src/renamed.ts"));
}

#[test]
fn github_commit_file_changes_wrap_added_and_removed_patch_headers() {
    let files = vec![
        GitHubCommitFileResponse {
            filename: "src/new.ts".to_string(),
            status: "added".to_string(),
            previous_filename: None,
            additions: 1,
            deletions: 0,
            patch: Some("@@ -0,0 +1 @@\n+created()".to_string()),
        },
        GitHubCommitFileResponse {
            filename: "src/old.ts".to_string(),
            status: "removed".to_string(),
            previous_filename: None,
            additions: 0,
            deletions: 1,
            patch: Some("@@ -1 +0,0 @@\n-removed()".to_string()),
        },
    ];

    let changes = github_commit_file_changes(files);

    assert_eq!(changes[0].status, "added");
    assert!(changes[0].patch.contains("--- /dev/null"));
    assert!(changes[0].patch.contains("+++ b/src/new.ts"));
    assert_eq!(changes[0].hunks[0].lines[0].kind, "added");
    assert_eq!(changes[0].hunks[0].lines[0].content, "created()");
    assert_eq!(changes[1].status, "deleted");
    assert!(changes[1].patch.contains("--- a/src/old.ts"));
    assert!(changes[1].patch.contains("+++ /dev/null"));
    assert_eq!(changes[1].hunks[0].lines[0].kind, "deleted");
    assert_eq!(changes[1].hunks[0].lines[0].content, "removed()");
}

#[test]
fn rejects_empty_stash_id() {
    assert_eq!(
        normalize_stash_id(" \t ").expect_err("empty stash id should fail"),
        "stash 标识不能为空",
    );
}

#[test]
fn clone_retry_predicate_only_matches_github_token_auth_failures() {
    assert!(should_retry_clone_with_system_git(
        "https://github.com/sena-nana/private.git",
        "无法访问 GitHub 仓库 sena-nana/private：仓库不存在、是私有仓库且当前 GitHub 绑定无权限，或仓库名输入有误。"
    ));
    assert!(should_retry_clone_with_system_git(
        "https://github.com/sena-nana/private.git",
        "无法认证 GitHub 仓库 sena-nana/private，请重新绑定 GitHub 后再试。"
    ));
    assert!(!should_retry_clone_with_system_git(
        "https://gitee.com/meijustory/private.git",
        "无法认证 GitHub 仓库 repo"
    ));
    assert!(!should_retry_clone_with_system_git(
        "https://github.com/sena-nana/private.git",
        "non-fast-forward"
    ));
}

#[test]
fn removing_system_git_repo_id_restores_default_token_auth() {
    let mut settings = WorkspaceSettings {
        system_git_repo_ids: vec![
            "Lilia".to_string(),
            "LiliaGithub".to_string(),
            "Tools/Nested".to_string(),
        ],
        ..WorkspaceSettings::default()
    };

    remove_system_git_repo_id(&mut settings, " LiliaGithub ").unwrap();

    assert_eq!(
        settings.system_git_repo_ids,
        vec!["Lilia".to_string(), "Tools/Nested".to_string()]
    );
    assert_eq!(
        remove_system_git_repo_id(&mut settings, "   ").unwrap_err(),
        "仓库 ID 不能为空"
    );
}

#[test]
fn sync_repo_returns_success_when_repo_has_no_sync_work() {
    let summary = test_repo_summary(|summary| {
        summary.id = "idle".to_string();
    });

    let app = WorkspaceContext::new(Arc::new(NoopWorkspaceRuntime));
    let result = sync_repo(
        &app,
        Path::new("."),
        summary.id.clone(),
        Path::new("."),
        &summary,
        RepoPullLocalChangesMode::Reject,
    );

    assert_eq!(result.status, "success");
    let result_summary = result.summary.expect("sync should return current summary");
    assert_eq!(result_summary.id, summary.id);
    assert_eq!(result_summary.ahead, 0);
    assert_eq!(result_summary.behind, 0);
}

#[test]
fn filters_hidden_repositories_by_id() {
    let visible = test_repo_summary(|summary| {
        summary.id = "visible".to_string();
        summary.remote_url = None;
        summary.github_full_name = None;
    });
    let hidden = test_repo_summary(|summary| {
        summary.id = "hidden".to_string();
        summary.remote_url = None;
        summary.github_full_name = None;
    });

    let repos = filter_hidden_repos(vec![visible.clone(), hidden], &["hidden".to_string()]);

    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].id, visible.id);
}

#[test]
fn github_delete_repo_requires_delete_repo_scope() {
    let mut binding = GitHubBindingMetadata {
        login: "lilia-user".to_string(),
        avatar_url: None,
        bound_at: 1,
        scopes: vec![
            "repo".to_string(),
            "workflow".to_string(),
            "read:user".to_string(),
        ],
        client_id_source: "bundled".to_string(),
    };

    assert!(github_require_scope(&binding, GITHUB_DELETE_REPO_SCOPE).is_err());

    binding.scopes.push(GITHUB_DELETE_REPO_SCOPE.to_string());

    assert!(github_require_scope(&binding, GITHUB_DELETE_REPO_SCOPE).is_ok());
}

#[test]
fn github_oauth_scope_requests_project_and_notifications_access() {
    let scopes = normalize_scope_list(Some(GITHUB_SCOPE));

    assert!(scopes
        .iter()
        .any(|scope| scope == GITHUB_READ_PROJECT_SCOPE));
    assert!(scopes.iter().any(|scope| scope == "notifications"));
}

#[test]
fn detects_github_read_project_scope_graphql_errors() {
    let project_scope_errors = vec![
        GitHubGraphQlError {
            message: "Your token has not been granted the required scopes to execute this query. The 'id' field requires one of the following scopes: ['read:project']".to_string(),
        },
        GitHubGraphQlError {
            message: "Your token has not been granted the required scopes to execute this query. The 'title' field requires one of the following scopes: ['read:project']".to_string(),
        },
    ];
    let mixed_errors = vec![
        GitHubGraphQlError {
            message: "Your token has not been granted the required scopes to execute this query. The 'id' field requires one of the following scopes: ['read:project']".to_string(),
        },
        GitHubGraphQlError {
            message: "Something else failed".to_string(),
        },
    ];

    assert!(github_graphql_errors_require_read_project(
        &project_scope_errors
    ));
    assert!(!github_graphql_errors_require_read_project(&mixed_errors));
    assert!(!github_graphql_errors_require_read_project(&[]));
}

#[test]
fn workspace_task_priority_orders_high_before_low() {
    assert!(task_priority_rank("high") < task_priority_rank("normal"));
    assert!(task_priority_rank("normal") < task_priority_rank("low"));
}

#[test]
fn normalize_github_repo_input_accepts_owner_repo() {
    let repo = normalize_github_repo_input("sena-nana/LiliaGithub").unwrap();

    assert_eq!(repo.owner, "sena-nana");
    assert_eq!(repo.name, "LiliaGithub");
    assert_eq!(repo.full_name, "sena-nana/LiliaGithub");
    assert_eq!(
        repo.clone_url,
        "https://github.com/sena-nana/LiliaGithub.git"
    );
}

#[test]
fn normalize_github_repo_input_accepts_https_url() {
    let repo = normalize_github_repo_input("https://github.com/sena-nana/LiliaGithub.git").unwrap();

    assert_eq!(repo.full_name, "sena-nana/LiliaGithub");
    assert_eq!(
        repo.clone_url,
        "https://github.com/sena-nana/LiliaGithub.git"
    );
}

#[test]
fn normalize_github_repo_input_accepts_https_url_without_git_suffix() {
    let repo = normalize_github_repo_input("https://github.com/sena-nana/LiliaGithub").unwrap();

    assert_eq!(repo.full_name, "sena-nana/LiliaGithub");
    assert_eq!(
        repo.clone_url,
        "https://github.com/sena-nana/LiliaGithub.git"
    );
}

#[test]
fn normalize_github_repo_input_rejects_invalid_values() {
    assert!(normalize_github_repo_input("sena-nana").is_err());
    assert!(normalize_github_repo_input("https://example.com/foo/bar").is_err());
}

#[test]
fn parses_github_next_page_from_link_header() {
    let link = r#"<https://api.github.com/user/repos?page=2>; rel="next", <https://api.github.com/user/repos?page=4>; rel="last""#;

    assert_eq!(parse_next_page(Some(link)), Some(2));
    assert_eq!(
        parse_next_page(Some(
            r#"<https://api.github.com/user/repos?page=4>; rel="last""#
        )),
        None
    );
    assert_eq!(parse_next_page(None), None);
}

fn github_repo_template_response(
    id: u64,
    full_name: &str,
    is_template: bool,
) -> super::github::GitHubRepoTemplateResponse {
    let (owner, name) = full_name.split_once('/').unwrap();
    super::github::GitHubRepoTemplateResponse {
        id,
        name: name.to_string(),
        full_name: full_name.to_string(),
        private: id.is_multiple_of(2),
        description: Some(format!("{name} description")),
        is_template,
        owner: GitHubRepoOwnerResponse {
            login: owner.to_string(),
            account_type: None,
            avatar_url: None,
        },
    }
}

#[test]
fn filters_maps_and_deduplicates_github_repo_templates() {
    let mut seen = HashSet::new();
    let mut templates = super::github::github_repo_templates_from_page(
        vec![
            github_repo_template_response(1, "lilia/shared-template", true),
            github_repo_template_response(3, "lilia/ordinary-repo", false),
        ],
        &mut seen,
    );
    templates.extend(super::github::github_repo_templates_from_page(
        vec![
            github_repo_template_response(1, "lilia/shared-template", true),
            github_repo_template_response(2, "lilia/private-template", true),
        ],
        &mut seen,
    ));

    assert_eq!(templates.len(), 2);
    assert_eq!(templates[0].id, 1);
    assert_eq!(templates[0].name, "shared-template");
    assert_eq!(templates[0].full_name, "lilia/shared-template");
    assert_eq!(templates[0].owner_login, "lilia");
    assert!(!templates[0].private);
    assert_eq!(
        templates[0].description.as_deref(),
        Some("shared-template description")
    );
    assert_eq!(templates[1].full_name, "lilia/private-template");
    assert!(templates[1].private);
}

#[test]
fn builds_github_repo_settings_patch_with_changed_fields_only() {
    let request = GitHubUpdateRepoSettingsRequest {
        name: Some(" renamed-repo ".to_string()),
        description: Some("new desc".to_string()),
        homepage: None,
        topics: Some(vec![
            "Vue".to_string(),
            "vue".to_string(),
            "#Tauri".to_string(),
        ]),
        private: Some(true),
        default_branch: Some(" main ".to_string()),
        has_issues: None,
        has_wiki: Some(false),
        has_projects: None,
        has_discussions: None,
        allow_merge_commit: None,
        allow_squash_merge: None,
        allow_rebase_merge: None,
        allow_auto_merge: None,
        delete_branch_on_merge: Some(true),
        allow_forking: None,
        web_commit_signoff_required: None,
        ..Default::default()
    };
    let payload = github_update_repo_settings_payload(&request);

    assert_eq!(payload.len(), 6);
    assert_eq!(payload.get("name").unwrap(), "renamed-repo");
    assert_eq!(payload.get("description").unwrap(), "new desc");
    assert_eq!(payload.get("private").unwrap(), true);
    assert_eq!(payload.get("default_branch").unwrap(), "main");
    assert_eq!(payload.get("has_wiki").unwrap(), false);
    assert_eq!(payload.get("delete_branch_on_merge").unwrap(), true);
    assert!(payload.get("homepage").is_none());
    assert!(payload.get("topics").is_none());
    assert_eq!(
        normalize_github_topics(request.topics.unwrap()),
        vec!["vue".to_string(), "tauri".to_string()]
    );

    let blank_name_payload =
        github_update_repo_settings_payload(&GitHubUpdateRepoSettingsRequest {
            name: Some("   ".to_string()),
            ..Default::default()
        });
    assert!(blank_name_payload.get("name").is_none());
}

#[test]
fn builds_github_actions_permission_payloads() {
    let actions = github_actions_permissions_payload(&GitHubRepoActionsPermissionsRequest {
        enabled: false,
        allowed_actions: Some("selected".to_string()),
        sha_pinning_required: Some(true),
    });
    assert_eq!(actions.get("enabled").unwrap(), false);
    assert_eq!(actions.get("allowed_actions").unwrap(), "selected");
    assert_eq!(actions.get("sha_pinning_required").unwrap(), true);

    let workflow = github_workflow_permissions_payload(&GitHubRepoWorkflowPermissionsRequest {
        default_workflow_permissions: "write".to_string(),
        can_approve_pull_request_reviews: Some(true),
    });
    assert_eq!(
        workflow.get("default_workflow_permissions").unwrap(),
        "write"
    );
    assert_eq!(
        workflow.get("can_approve_pull_request_reviews").unwrap(),
        true
    );
}

#[test]
fn filters_pull_requests_from_github_issues() {
    let issue = GitHubIssueResponse {
        number: 1,
        title: "Issue".to_string(),
        state: "open".to_string(),
        body: None,
        html_url: "https://github.com/a/repo/issues/1".to_string(),
        updated_at: "2026-06-11T00:00:00Z".to_string(),
        created_at: "2026-06-11T00:00:00Z".to_string(),
        user: Some(GitHubAssigneeResponse {
            login: "sena".to_string(),
        }),
        milestone: Some(GitHubIssueMilestoneResponse {
            number: 7,
            title: "v1".to_string(),
            state: Some("open".to_string()),
        }),
        comments: 4,
        labels: vec![GitHubLabelResponse {
            name: "bug".to_string(),
        }],
        assignees: vec![GitHubAssigneeResponse {
            login: "octo".to_string(),
        }],
        pull_request: None,
        repository: None,
    };
    let pr = GitHubIssueResponse {
        pull_request: Some(
            serde_json::json!({ "url": "https://api.github.com/repos/a/repo/pulls/2" }),
        ),
        number: 2,
        title: "PR".to_string(),
        state: "open".to_string(),
        body: None,
        html_url: "https://github.com/a/repo/pull/2".to_string(),
        updated_at: "2026-06-11T00:00:00Z".to_string(),
        created_at: "2026-06-11T00:00:00Z".to_string(),
        user: None,
        milestone: None,
        comments: 0,
        labels: Vec::new(),
        assignees: Vec::new(),
        repository: None,
    };

    let mapped = github_issue_from_response(issue).unwrap();
    assert_eq!(mapped.labels, vec!["bug"]);
    assert_eq!(mapped.assignees, vec!["octo"]);
    assert_eq!(mapped.author.as_deref(), Some("sena"));
    assert_eq!(
        mapped
            .milestone
            .as_ref()
            .map(|milestone| milestone.title.as_str()),
        Some("v1")
    );
    assert_eq!(mapped.comments, 4);
    assert!(github_issue_from_response(pr).is_none());
}

#[test]
fn maps_github_issue_project_items_from_graphql() {
    let data: GitHubIssueProjectsGraphQlData = serde_json::from_value(serde_json::json!({
        "repository": {
            "issues": {
                "nodes": [
                    {
                        "number": 12,
                        "projectItems": {
                            "nodes": [
                                {
                                    "id": "PVTI_item",
                                    "project": {
                                        "id": "PVT_roadmap",
                                        "title": "Roadmap"
                                    }
                                }
                            ]
                        }
                    }
                ]
            }
        }
    }))
    .unwrap();

    let mapped = github_issue_project_items_from_graphql(data);

    assert_eq!(mapped[&12][0].id, "PVT_roadmap");
    assert_eq!(mapped[&12][0].title, "Roadmap");
}

#[test]
fn maps_github_workflow_runs_with_defaults() {
    let mapped = github_workflow_run_from_response(GitHubWorkflowRunResponse {
        id: 42,
        name: Some("CI".to_string()),
        display_title: None,
        status: Some("completed".to_string()),
        conclusion: Some("success".to_string()),
        head_branch: Some("main".to_string()),
        event: Some("push".to_string()),
        html_url: "https://github.com/a/repo/actions/runs/42".to_string(),
        created_at: "2026-06-12T10:00:00Z".to_string(),
        updated_at: "2026-06-12T10:05:00Z".to_string(),
        actor: Some(GitHubWorkflowActorResponse {
            login: "sena".to_string(),
        }),
        head_sha: Some("abc123".to_string()),
        run_number: Some(7),
        run_attempt: Some(1),
        workflow_id: Some(99),
        run_started_at: Some("2026-06-12T10:01:00Z".to_string()),
    });

    assert_eq!(mapped.id, 42);
    assert_eq!(mapped.name, "CI");
    assert_eq!(mapped.display_title, "CI");
    assert_eq!(mapped.status, "completed");
    assert_eq!(mapped.conclusion.as_deref(), Some("success"));
    assert_eq!(mapped.branch, "main");
    assert_eq!(mapped.event, "push");
    assert_eq!(mapped.actor.as_deref(), Some("sena"));
    assert_eq!(mapped.head_sha.as_deref(), Some("abc123"));
    assert_eq!(mapped.run_number, Some(7));
    assert_eq!(mapped.run_attempt, Some(1));
    assert_eq!(mapped.workflow_id, Some(99));
    assert_eq!(
        mapped.run_started_at.as_deref(),
        Some("2026-06-12T10:01:00Z")
    );
}

#[test]
fn github_workflow_rerun_requires_repo_scope() {
    let mut binding = GitHubBindingMetadata {
        login: "lilia-user".to_string(),
        avatar_url: None,
        bound_at: 1,
        scopes: vec!["workflow".to_string()],
        client_id_source: "bundled".to_string(),
    };

    assert!(github_require_scope(&binding, GITHUB_REPO_SCOPE).is_err());
    binding.scopes.push(GITHUB_REPO_SCOPE.to_string());
    assert!(github_require_scope(&binding, GITHUB_REPO_SCOPE).is_ok());
}

#[test]
fn maps_github_workflow_jobs_and_artifacts_with_defaults() {
    let job = github_workflow_job_from_response(GitHubWorkflowJobResponse {
        id: 77,
        name: Some("build".to_string()),
        status: Some("completed".to_string()),
        conclusion: Some("success".to_string()),
        started_at: Some("2026-06-12T10:00:00Z".to_string()),
        completed_at: Some("2026-06-12T10:02:00Z".to_string()),
        html_url: Some("https://github.com/a/repo/actions/runs/42/job/77".to_string()),
        runner_name: Some("GitHub Actions".to_string()),
        steps: vec![
            GitHubWorkflowJobStepResponse {
                name: Some("Set up job".to_string()),
                status: Some("completed".to_string()),
                conclusion: Some("success".to_string()),
                number: Some(1),
                started_at: None,
                completed_at: None,
            },
            GitHubWorkflowJobStepResponse {
                name: None,
                status: None,
                conclusion: None,
                number: None,
                started_at: None,
                completed_at: None,
            },
        ],
    });
    let artifact = github_workflow_artifact_from_response(GitHubWorkflowArtifactResponse {
        id: 88,
        name: Some("dist".to_string()),
        size_in_bytes: Some(2048),
        expired: false,
        created_at: "2026-06-12T10:03:00Z".to_string(),
        expires_at: Some("2026-07-12T10:03:00Z".to_string()),
    });

    assert_eq!(job.name, "build");
    assert_eq!(job.steps[0].name, "Set up job");
    assert_eq!(job.steps[1].name, "Step 2");
    assert_eq!(job.steps[1].status, "unknown");
    assert_eq!(artifact.name, "dist");
    assert_eq!(artifact.size_in_bytes, 2048);
}

#[test]
fn maps_github_workflow_definition_from_content_file() {
    let definition = github_workflow_definition_from_file(
        GitHubWorkflowResponse {
            id: 99,
            path: Some(".github/workflows/ci.yml".to_string()),
        },
        "abc123".to_string(),
        GitHubContentFileResponse {
            name: "ci.yml".to_string(),
            path: ".github/workflows/ci.yml".to_string(),
            encoding: Some("base64".to_string()),
            content: Some("bmFtZTogQ0kK".to_string()),
            size: Some(9),
            html_url: None,
        },
    )
    .unwrap()
    .unwrap();

    assert_eq!(definition.id, 99);
    assert_eq!(definition.path, ".github/workflows/ci.yml");
    assert_eq!(definition.ref_name, "abc123");
    assert_eq!(definition.content, "name: CI\n");
}

#[test]
fn ignores_github_workflow_definition_without_path() {
    let definition = github_workflow_definition_from_file(
        GitHubWorkflowResponse { id: 99, path: None },
        "abc123".to_string(),
        GitHubContentFileResponse {
            name: "ci.yml".to_string(),
            path: ".github/workflows/ci.yml".to_string(),
            encoding: Some("base64".to_string()),
            content: Some("bmFtZTogQ0kK".to_string()),
            size: Some(9),
            html_url: None,
        },
    )
    .unwrap();

    assert!(definition.is_none());
}

#[test]
fn previews_github_artifact_files_by_kind() {
    let text =
        github_artifact_preview_from_bytes("logs/build.log".to_string(), 5, b"hello".to_vec());
    let markdown =
        github_artifact_preview_from_bytes("README.md".to_string(), 7, b"# title".to_vec());
    let image = github_artifact_preview_from_bytes("image.png".to_string(), 4, vec![1, 2, 3, 4]);
    let large = github_artifact_preview_from_bytes(
        "large.log".to_string(),
        MAX_FILE_PREVIEW_BYTES + 1,
        Vec::new(),
    );

    assert_eq!(text.preview_kind, "text");
    assert_eq!(text.content.as_deref(), Some("hello"));
    assert_eq!(markdown.preview_kind, "markdown");
    assert_eq!(image.preview_kind, "image");
    assert_eq!(
        image.data_url.as_deref(),
        Some("data:image/png;base64,AQIDBA==")
    );
    assert_eq!(large.preview_kind, "tooLarge");
}

#[test]
fn rejects_empty_github_artifact_entry_paths() {
    assert!(github_artifact_entry_path(Path::new("")).is_err());
    assert_eq!(
        github_artifact_entry_path(Path::new("logs/build.log")).unwrap(),
        "logs/build.log"
    );
}

#[test]
fn maps_github_branches_with_default_and_protection() {
    let main = github_branch_from_response(GitHubBranchResponse {
        name: "main".to_string(),
        protected: true,
    });
    let feature = github_branch_from_response(GitHubBranchResponse {
        name: "feature".to_string(),
        protected: false,
    });

    assert_eq!(main.name, "main");
    assert!(main.remote);
    assert!(!main.current);
    assert!(main.protected);
    assert_eq!(main.ahead, 0);
    assert_eq!(main.tip_timestamp, None);
    assert!(main.checked_out_worktree_paths.is_empty());
    assert_eq!(main.behind, 0);
    assert_eq!(feature.name, "feature");
    assert!(feature.remote);
    assert!(!feature.current);
    assert!(!feature.protected);
}

#[test]
fn maps_github_ruleset_ownership_and_default_target() {
    let repository_ruleset = github_ruleset_summary_from_response(
        "sena-nana/remote-repo",
        GitHubRulesetSummaryResponse {
            id: 41,
            name: "Protect main".to_string(),
            target: String::new(),
            enforcement: "active".to_string(),
            source_type: "Repository".to_string(),
            source: "SENA-NANA/REMOTE-REPO".to_string(),
            created_at: Some("2026-07-11T08:00:00Z".to_string()),
            updated_at: None,
        },
    );
    let inherited_ruleset = github_ruleset_summary_from_response(
        "sena-nana/remote-repo",
        GitHubRulesetSummaryResponse {
            id: 42,
            name: "Organization baseline".to_string(),
            target: "branch".to_string(),
            enforcement: "evaluate".to_string(),
            source_type: "Organization".to_string(),
            source: "sena-nana".to_string(),
            created_at: None,
            updated_at: None,
        },
    );

    assert_eq!(repository_ruleset.target, "branch");
    assert!(repository_ruleset.repository_owned);
    assert_eq!(
        repository_ruleset.created_at.as_deref(),
        Some("2026-07-11T08:00:00Z")
    );
    assert!(!inherited_ruleset.repository_owned);
    assert_eq!(inherited_ruleset.source_type, "Organization");
    assert_eq!(inherited_ruleset.source, "sena-nana");
}

#[test]
fn reads_repo_readme_image_data_urls() {
    let repo = temp_dir("repo-readme-images");
    fs::create_dir_all(repo.join(".github").join("assets")).unwrap();
    fs::write(
        repo.join(".github").join("assets").join("main-window.png"),
        [1_u8, 2, 3],
    )
    .unwrap();
    let content =
        "![window](./.github/assets/main-window.png)\n<img src='./.github/assets/main-window.png'>\n";
    let images = readme_image_data_urls(content, &repo, &repo);

    assert_eq!(
        images
            .get("./.github/assets/main-window.png")
            .map(String::as_str),
        Some("data:image/png;base64,AQID"),
    );
}

#[test]
fn repo_file_entries_sort_dirs_first_and_skip_git() {
    let repo = temp_dir("repo-file-tree");
    fs::create_dir_all(repo.join(".git").join("objects")).unwrap();
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join(".env"), "A=1\n").unwrap();
    fs::write(repo.join("README.md"), "# Title\n").unwrap();
    fs::write(repo.join("src").join("main.ts"), "export {};\n").unwrap();

    let entries = repo_file_entries(&repo, None).unwrap();
    let paths = entries
        .iter()
        .map(|entry| (entry.path.as_str(), entry.kind.as_str(), entry.has_children))
        .collect::<Vec<_>>();

    assert_eq!(
        paths,
        vec![
            ("src", "dir", true),
            (".env", "file", false),
            ("README.md", "file", false),
        ]
    );
}

#[test]
fn repo_file_browser_rejects_paths_outside_repo() {
    let repo = temp_dir("repo-file-path-guard");
    fs::write(repo.join("README.md"), "# Main\n").unwrap();

    assert_eq!(
        repo_file_entries(&repo, Some("../outside")).unwrap_err(),
        "文件路径必须位于仓库内"
    );
    assert_eq!(
        repo_file_preview(&repo, "../outside.txt").unwrap_err(),
        "文件路径必须位于仓库内"
    );
}

#[test]
fn repo_file_browser_deletes_repo_file() {
    let repo = temp_dir("repo-file-delete");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join("src").join("main.ts"), "export {};\n").unwrap();

    delete_repo_file(&repo, "src/main.ts").unwrap();

    assert!(!repo.join("src").join("main.ts").exists());
}

#[test]
fn repo_file_browser_delete_rejects_unsafe_or_non_file_paths() {
    let repo = temp_dir("repo-file-delete-guard");
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join(".git").join("config"), "[core]\n").unwrap();
    fs::write(repo.join("README.md"), "# Main\n").unwrap();

    assert_eq!(
        delete_repo_file(&repo, "../outside.txt").unwrap_err(),
        "文件路径必须位于仓库内"
    );
    assert_eq!(
        delete_repo_file(&repo, ".git/config").unwrap_err(),
        "不能删除 Git 内部文件"
    );
    assert!(delete_repo_file(&repo, "src")
        .unwrap_err()
        .starts_with("只能删除文件："));
    assert!(delete_repo_file(&repo, "missing.txt")
        .unwrap_err()
        .starts_with("文件不存在："));
    assert!(repo.join(".git").join("config").exists());
    assert!(repo.join("README.md").exists());
}

#[test]
fn repo_file_preview_returns_text_markdown_image_binary_and_too_large() {
    let repo = temp_dir("repo-file-preview-kinds");
    fs::create_dir_all(repo.join("docs")).unwrap();
    fs::create_dir_all(repo.join("assets")).unwrap();
    fs::write(repo.join("plain.txt"), "hello\nworld\n").unwrap();
    fs::write(repo.join("binary.bin"), [0_u8, 159, 146, 150]).unwrap();
    fs::write(repo.join("assets").join("icon.png"), [1_u8, 2, 3]).unwrap();
    fs::write(
        repo.join("docs").join("guide.md"),
        "![icon](../assets/icon.png)\n\n# Guide\n",
    )
    .unwrap();
    fs::write(repo.join("large.log"), vec![b'a'; (1024 * 1024) + 1]).unwrap();

    let text = repo_file_preview(&repo, "plain.txt").unwrap();
    assert_eq!(text.preview_kind, "text");
    assert_eq!(text.content.as_deref(), Some("hello\nworld\n"));
    assert_eq!(text.mime_type.as_deref(), Some("text/plain"));

    let markdown = repo_file_preview(&repo, "docs/guide.md").unwrap();
    assert_eq!(markdown.preview_kind, "markdown");
    assert_eq!(markdown.mime_type.as_deref(), Some("text/markdown"));
    assert_eq!(
        markdown
            .images
            .get("../assets/icon.png")
            .map(String::as_str),
        Some("data:image/png;base64,AQID")
    );

    let image = repo_file_preview(&repo, "assets/icon.png").unwrap();
    assert_eq!(image.preview_kind, "image");
    assert_eq!(image.mime_type.as_deref(), Some("image/png"));
    assert_eq!(
        image.data_url.as_deref(),
        Some("data:image/png;base64,AQID")
    );

    let binary = repo_file_preview(&repo, "binary.bin").unwrap();
    assert_eq!(binary.preview_kind, "binary");
    assert!(binary.content.is_none());

    let too_large = repo_file_preview(&repo, "large.log").unwrap();
    assert_eq!(too_large.preview_kind, "tooLarge");
    assert_eq!(too_large.size, (1024 * 1024) + 1);
}

#[test]
fn github_content_files_map_to_repo_tree_and_preview_kinds() {
    let entries = github_content_items_to_file_entries(vec![
        GitHubContentListItem {
            name: "README.md".to_string(),
            path: "README.md".to_string(),
            kind: "file".to_string(),
        },
        GitHubContentListItem {
            name: "src".to_string(),
            path: "src".to_string(),
            kind: "dir".to_string(),
        },
        GitHubContentListItem {
            name: "ignored".to_string(),
            path: "ignored".to_string(),
            kind: "submodule".to_string(),
        },
    ]);

    assert_eq!(
        entries
            .iter()
            .map(|entry| (entry.path.as_str(), entry.kind.as_str(), entry.has_children))
            .collect::<Vec<_>>(),
        vec![("src", "dir", true), ("README.md", "file", false)]
    );
    assert_eq!(
        normalize_github_content_path(Some("../README.md")).unwrap_err(),
        "GitHub 文件路径不能包含 . 或 .."
    );

    let markdown = github_file_preview_from_content(
        "读取 GitHub 文件预览失败",
        GitHubContentFileResponse {
            name: "README.md".to_string(),
            path: "README.md".to_string(),
            encoding: Some("base64".to_string()),
            content: Some(STANDARD.encode("# Title\n")),
            size: Some(8),
            html_url: None,
        },
    )
    .unwrap();
    assert_eq!(markdown.preview_kind, "markdown");
    assert_eq!(markdown.content.as_deref(), Some("# Title\n"));

    let image = github_file_preview_from_content(
        "读取 GitHub 文件预览失败",
        GitHubContentFileResponse {
            name: "icon.png".to_string(),
            path: "assets/icon.png".to_string(),
            encoding: Some("base64".to_string()),
            content: Some(STANDARD.encode([1_u8, 2, 3])),
            size: Some(3),
            html_url: None,
        },
    )
    .unwrap();
    assert_eq!(image.preview_kind, "image");
    assert_eq!(
        image.data_url.as_deref(),
        Some("data:image/png;base64,AQID")
    );

    let too_large = github_file_preview_from_content(
        "读取 GitHub 文件预览失败",
        GitHubContentFileResponse {
            name: "large.log".to_string(),
            path: "large.log".to_string(),
            encoding: Some("none".to_string()),
            content: None,
            size: Some((1024 * 1024) + 1),
            html_url: None,
        },
    )
    .unwrap();
    assert_eq!(too_large.preview_kind, "tooLarge");
}

#[test]
fn managed_repo_ids_are_deduplicated_and_sorted() {
    let mut settings = WorkspaceSettings::default();

    add_managed_repo_id(&mut settings, "z-repo".to_string());
    add_managed_repo_id(&mut settings, "a-repo".to_string());
    add_managed_repo_id(&mut settings, "z-repo".to_string());

    assert_eq!(settings.managed_repo_ids, vec!["a-repo", "z-repo"]);
}

#[test]
fn repo_group_creation_trims_and_rejects_empty_or_duplicate_names() {
    let mut settings = WorkspaceSettings::default();

    let group = create_repo_group(&mut settings, " 前端 ").unwrap();

    assert_eq!(group.name, "前端");
    assert_eq!(settings.repo_groups.len(), 1);
    assert_eq!(settings.repo_groups[0].name, "前端");
    assert_eq!(
        create_repo_group(&mut settings, "   ").unwrap_err(),
        "分组名称不能为空"
    );
    assert_eq!(
        create_repo_group(&mut settings, "前端").unwrap_err(),
        "已存在同名仓库分组"
    );
}

#[test]
fn repo_group_rename_trims_and_rejects_empty_or_duplicate_names() {
    let mut settings = WorkspaceSettings::default();
    let frontend = create_repo_group(&mut settings, "前端").unwrap();
    create_repo_group(&mut settings, "后端").unwrap();

    rename_repo_group(&mut settings, &frontend.id, " 客户端 ").unwrap();

    assert_eq!(settings.repo_groups[0].name, "客户端");
    assert_eq!(
        rename_repo_group(&mut settings, &frontend.id, "   ").unwrap_err(),
        "分组名称不能为空"
    );
    assert_eq!(
        rename_repo_group(&mut settings, &frontend.id, "后端").unwrap_err(),
        "已存在同名仓库分组"
    );
}

#[test]
fn moving_repo_to_group_removes_it_from_previous_group() {
    let mut settings = WorkspaceSettings::default();
    let frontend = create_repo_group(&mut settings, "前端").unwrap();
    let backend = create_repo_group(&mut settings, "后端").unwrap();

    move_repo_to_group(&mut settings, "repo", Some(&frontend.id)).unwrap();
    move_repo_to_group(&mut settings, "repo", Some(&backend.id)).unwrap();

    assert!(settings.repo_groups[0].repo_ids.is_empty());
    assert_eq!(settings.repo_groups[1].repo_ids, vec!["repo".to_string()]);
    move_repo_to_group(&mut settings, "repo", None).unwrap();
    assert!(settings
        .repo_groups
        .iter()
        .all(|group| group.repo_ids.is_empty()));
}

#[test]
fn deleting_repo_group_keeps_repo_members_as_ungrouped() {
    let mut settings = WorkspaceSettings::default();
    let frontend = create_repo_group(&mut settings, "前端").unwrap();
    move_repo_to_group(&mut settings, "repo", Some(&frontend.id)).unwrap();

    delete_repo_group(&mut settings, &frontend.id).unwrap();

    assert!(settings.repo_groups.is_empty());
    assert_eq!(
        settings.organization_grouping_resolved_repo_ids,
        vec!["repo".to_string()]
    );
}

#[test]
fn organization_reconciliation_groups_known_organizations_without_resolving_unknown_owners() {
    let mut settings = WorkspaceSettings {
        managed_repo_ids: vec![
            "octo/one".to_string(),
            "acme/two".to_string(),
            "person/repo".to_string(),
            "local/repo".to_string(),
        ],
        repo_bindings: HashMap::from([
            (
                "octo/one".to_string(),
                WorkspaceRepositoryBinding {
                    repository_id: Some(1),
                    remote_full_name: "OCTO/one".to_string(),
                    canonical_remote_url: "https://github.com/OCTO/one.git".to_string(),
                    local_path: "/workspace/octo/one".to_string(),
                },
            ),
            (
                "acme/two".to_string(),
                WorkspaceRepositoryBinding {
                    repository_id: Some(2),
                    remote_full_name: "Acme/two".to_string(),
                    canonical_remote_url: "https://github.com/Acme/two.git".to_string(),
                    local_path: "/workspace/acme/two".to_string(),
                },
            ),
            (
                "person/repo".to_string(),
                WorkspaceRepositoryBinding {
                    repository_id: Some(3),
                    remote_full_name: "person/repo".to_string(),
                    canonical_remote_url: "https://github.com/person/repo.git".to_string(),
                    local_path: "/workspace/person/repo".to_string(),
                },
            ),
        ]),
        ..WorkspaceSettings::default()
    };

    reconcile_organization_repo_groups(&mut settings, &["Octo".to_string(), "ACME".to_string()])
        .unwrap();

    assert_eq!(settings.repo_groups.len(), 2);
    assert!(settings.repo_groups.iter().any(|group| {
        group.organization_login.as_deref() == Some("Octo")
            && group.repo_ids == vec!["octo/one".to_string()]
    }));
    assert!(settings.repo_groups.iter().any(|group| {
        group.organization_login.as_deref() == Some("ACME")
            && group.repo_ids == vec!["acme/two".to_string()]
    }));
    assert_eq!(
        settings.organization_grouping_resolved_repo_ids,
        vec!["acme/two".to_string(), "octo/one".to_string()]
    );
    let group_ids = settings
        .repo_groups
        .iter()
        .map(|group| group.id.clone())
        .collect::<Vec<_>>();
    reconcile_organization_repo_groups(&mut settings, &["octo".to_string(), "acme".to_string()])
        .unwrap();
    assert_eq!(
        settings
            .repo_groups
            .iter()
            .map(|group| group.id.clone())
            .collect::<Vec<_>>(),
        group_ids
    );
}

#[test]
fn organization_reconciliation_binds_same_name_group_and_reuses_it_after_rename() {
    let mut settings = WorkspaceSettings {
        managed_repo_ids: vec!["acme/one".to_string()],
        repo_bindings: HashMap::from([(
            "acme/one".to_string(),
            WorkspaceRepositoryBinding {
                repository_id: Some(1),
                remote_full_name: "Acme/one".to_string(),
                canonical_remote_url: "https://github.com/Acme/one.git".to_string(),
                local_path: "/workspace/acme/one".to_string(),
            },
        )]),
        ..WorkspaceSettings::default()
    };
    let group = create_repo_group(&mut settings, "acme").unwrap();

    reconcile_organization_repo_groups(&mut settings, &["Acme".to_string()]).unwrap();
    assert_eq!(settings.repo_groups[0].id, group.id);
    assert_eq!(
        settings.repo_groups[0].organization_login.as_deref(),
        Some("Acme")
    );
    rename_repo_group(&mut settings, &group.id, "核心仓库").unwrap();
    settings.managed_repo_ids.push("acme/two".to_string());
    settings.repo_bindings.insert(
        "acme/two".to_string(),
        WorkspaceRepositoryBinding {
            repository_id: Some(2),
            remote_full_name: "ACME/two".to_string(),
            canonical_remote_url: "https://github.com/ACME/two.git".to_string(),
            local_path: "/workspace/acme/two".to_string(),
        },
    );

    reconcile_organization_repo_groups(&mut settings, &["acme".to_string()]).unwrap();

    assert_eq!(settings.repo_groups.len(), 1);
    assert_eq!(settings.repo_groups[0].name, "核心仓库");
    assert_eq!(
        settings.repo_groups[0].repo_ids,
        vec!["acme/one".to_string(), "acme/two".to_string()]
    );
}

#[test]
fn organization_reconciliation_preserves_legacy_custom_group_membership() {
    let mut settings = WorkspaceSettings {
        managed_repo_ids: vec!["acme/repo".to_string()],
        repo_bindings: HashMap::from([(
            "acme/repo".to_string(),
            WorkspaceRepositoryBinding {
                repository_id: Some(1),
                remote_full_name: "acme/repo".to_string(),
                canonical_remote_url: "https://github.com/acme/repo.git".to_string(),
                local_path: "/workspace/acme/repo".to_string(),
            },
        )]),
        repo_groups: vec![WorkspaceRepoGroup {
            id: "custom".to_string(),
            name: "自定义".to_string(),
            organization_login: None,
            repo_ids: vec!["acme/repo".to_string()],
        }],
        ..WorkspaceSettings::default()
    };

    reconcile_organization_repo_groups(&mut settings, &["acme".to_string()]).unwrap();

    assert_eq!(settings.repo_groups.len(), 1);
    assert_eq!(settings.repo_groups[0].id, "custom");
    assert_eq!(
        settings.organization_grouping_resolved_repo_ids,
        vec!["acme/repo"]
    );
}

#[test]
fn explicit_grouping_and_ungrouping_are_not_overridden_by_automatic_placement() {
    let organization = WorkspaceCloneRepositoryRef {
        id: Some(1),
        full_name: "acme/repo".to_string(),
        clone_url: "https://github.com/acme/repo.git".to_string(),
        default_branch: None,
        owner: Some(GitHubRepositoryOwner {
            login: "Acme".to_string(),
            kind: GitHubOwnerKind::Organization,
            avatar_url: None,
        }),
    };
    let mut settings = WorkspaceSettings::default();
    let custom = create_repo_group(&mut settings, "自定义").unwrap();

    apply_repo_placement(
        &mut settings,
        "acme/custom",
        Some(&organization),
        &WorkspaceRepoPlacement::Group {
            group_id: custom.id.clone(),
        },
    )
    .unwrap();
    apply_repo_placement(
        &mut settings,
        "acme/custom",
        Some(&organization),
        &WorkspaceRepoPlacement::Automatic,
    )
    .unwrap();
    apply_repo_placement(
        &mut settings,
        "acme/ungrouped",
        Some(&organization),
        &WorkspaceRepoPlacement::Ungrouped,
    )
    .unwrap();
    apply_repo_placement(
        &mut settings,
        "acme/ungrouped",
        Some(&organization),
        &WorkspaceRepoPlacement::Automatic,
    )
    .unwrap();

    assert_eq!(settings.repo_groups.len(), 1);
    assert_eq!(settings.repo_groups[0].repo_ids, vec!["acme/custom"]);
    assert!(settings
        .repo_groups
        .iter()
        .all(|group| !group.repo_ids.iter().any(|id| id == "acme/ungrouped")));
}

#[test]
fn automatic_placement_waits_for_owner_metadata_and_groups_known_organizations() {
    let mut settings = WorkspaceSettings::default();
    let unknown = WorkspaceCloneRepositoryRef {
        id: Some(1),
        full_name: "acme/unknown".to_string(),
        clone_url: "https://github.com/acme/unknown.git".to_string(),
        default_branch: None,
        owner: None,
    };
    apply_repo_placement(
        &mut settings,
        "acme/unknown",
        Some(&unknown),
        &WorkspaceRepoPlacement::Automatic,
    )
    .unwrap();
    assert!(settings.organization_grouping_resolved_repo_ids.is_empty());

    let organization = WorkspaceCloneRepositoryRef {
        owner: Some(GitHubRepositoryOwner {
            login: "Acme".to_string(),
            kind: GitHubOwnerKind::Organization,
            avatar_url: None,
        }),
        ..unknown
    };
    apply_repo_placement(
        &mut settings,
        "acme/unknown",
        Some(&organization),
        &WorkspaceRepoPlacement::Automatic,
    )
    .unwrap();

    assert_eq!(settings.repo_groups.len(), 1);
    assert_eq!(
        settings.repo_groups[0].organization_login.as_deref(),
        Some("Acme")
    );
    assert_eq!(settings.repo_groups[0].repo_ids, vec!["acme/unknown"]);

    let user = WorkspaceCloneRepositoryRef {
        id: Some(2),
        full_name: "person/repo".to_string(),
        clone_url: "https://github.com/person/repo.git".to_string(),
        default_branch: None,
        owner: Some(GitHubRepositoryOwner {
            login: "person".to_string(),
            kind: GitHubOwnerKind::User,
            avatar_url: None,
        }),
    };
    apply_repo_placement(
        &mut settings,
        "person/repo",
        Some(&user),
        &WorkspaceRepoPlacement::Automatic,
    )
    .unwrap();
    assert!(settings
        .organization_grouping_resolved_repo_ids
        .iter()
        .any(|id| id == "person/repo"));
    assert!(settings
        .repo_groups
        .iter()
        .all(|group| !group.repo_ids.iter().any(|id| id == "person/repo")));
}

#[test]
fn deleting_organization_group_does_not_regroup_members_but_allows_new_repos_to_recreate_it() {
    let mut settings = WorkspaceSettings {
        managed_repo_ids: vec!["acme/old".to_string()],
        repo_bindings: HashMap::from([(
            "acme/old".to_string(),
            WorkspaceRepositoryBinding {
                repository_id: Some(1),
                remote_full_name: "acme/old".to_string(),
                canonical_remote_url: "https://github.com/acme/old.git".to_string(),
                local_path: "/workspace/acme/old".to_string(),
            },
        )]),
        ..WorkspaceSettings::default()
    };
    reconcile_organization_repo_groups(&mut settings, &["acme".to_string()]).unwrap();
    let group_id = settings.repo_groups[0].id.clone();
    delete_repo_group(&mut settings, &group_id).unwrap();
    reconcile_organization_repo_groups(&mut settings, &["acme".to_string()]).unwrap();
    assert!(settings.repo_groups.is_empty());

    settings.managed_repo_ids.push("acme/new".to_string());
    settings.repo_bindings.insert(
        "acme/new".to_string(),
        WorkspaceRepositoryBinding {
            repository_id: Some(2),
            remote_full_name: "acme/new".to_string(),
            canonical_remote_url: "https://github.com/acme/new.git".to_string(),
            local_path: "/workspace/acme/new".to_string(),
        },
    );
    reconcile_organization_repo_groups(&mut settings, &["ACME".to_string()]).unwrap();

    assert_eq!(settings.repo_groups.len(), 1);
    assert_eq!(settings.repo_groups[0].repo_ids, vec!["acme/new"]);
}

#[test]
fn deleting_repo_clears_organization_grouping_resolution() {
    let mut settings = WorkspaceSettings {
        managed_repo_ids: vec!["repo".to_string()],
        organization_grouping_resolved_repo_ids: vec!["repo".to_string()],
        ..WorkspaceSettings::default()
    };

    prune_deleted_repo_settings(&mut settings, "repo");

    assert!(settings.organization_grouping_resolved_repo_ids.is_empty());
}

#[test]
fn managed_repo_paths_only_returns_visible_git_repos() {
    let root = temp_dir("managed-repos");
    let visible = root.join("visible");
    let hidden = root.join("hidden");
    let missing = root.join("missing");
    fs::create_dir_all(visible.join(".git")).unwrap();
    fs::create_dir_all(hidden.join(".git")).unwrap();
    let settings = WorkspaceSettings {
        workspace_root: Some(root.to_string_lossy().to_string()),
        hidden_repo_ids: vec!["hidden".to_string()],
        managed_repo_ids: vec![
            "visible".to_string(),
            "hidden".to_string(),
            "missing".to_string(),
        ],
        ..WorkspaceSettings::default()
    };

    let paths = managed_repo_paths(&root, &settings);

    assert_eq!(paths, vec![canonical_repo_path(&visible)]);
    assert!(!missing.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn managed_repo_paths_prunes_stale_repo_ids_from_settings() {
    let root = temp_dir("managed-repo-prune-stale");
    let visible = root.join("visible");
    init_git_repo(&visible);
    let mut settings = WorkspaceSettings {
        managed_repo_ids: vec![
            "visible".to_string(),
            "missing".to_string(),
            "nested/missing".to_string(),
        ],
        hidden_repo_ids: vec!["missing".to_string()],
        system_git_repo_ids: vec!["nested/missing".to_string()],
        repo_groups: vec![WorkspaceRepoGroup {
            id: "repo-group".to_string(),
            name: "Group".to_string(),
            organization_login: None,
            repo_ids: vec![
                "visible".to_string(),
                "missing".to_string(),
                "nested/missing".to_string(),
            ],
        }],
        ..WorkspaceSettings::default()
    };

    let (paths, changed) = managed_repo_paths_and_prune_stale(&root, &mut settings);

    assert!(changed);
    assert_eq!(paths, vec![canonical_repo_path(&visible)]);
    assert_eq!(settings.managed_repo_ids, vec!["visible"]);
    assert!(settings.hidden_repo_ids.is_empty());
    assert!(settings.system_git_repo_ids.is_empty());
    assert_eq!(settings.repo_groups[0].repo_ids, vec!["visible"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn lightweight_managed_repos_returns_visible_repo_list_without_git_metadata() {
    let root = temp_dir("lightweight-managed-repos");
    let visible = root.join("visible");
    let hidden = root.join("hidden");
    fs::create_dir_all(visible.join(".git")).unwrap();
    fs::create_dir_all(hidden.join(".git")).unwrap();
    let settings = WorkspaceSettings {
        workspace_root: Some(root.to_string_lossy().to_string()),
        hidden_repo_ids: vec!["hidden".to_string()],
        managed_repo_ids: vec!["visible".to_string(), "hidden".to_string()],
        ..WorkspaceSettings::default()
    };

    let repos = lightweight_managed_repos(&root, &settings);

    assert_eq!(repos.len(), 1);
    assert!(repos[0].id.ends_with("/visible"));
    assert_eq!(repos[0].name, "visible");
    assert_eq!(repos[0].current_branch, None);
    assert_eq!(repos[0].remote_url, None);
    assert_eq!(repos[0].github_full_name, None);
    assert_eq!(repos[0].ahead, 0);
    assert_eq!(repos[0].behind, 0);
    assert_eq!(repos[0].staged_count, 0);
    assert_eq!(repos[0].unstaged_count, 0);
    assert_eq!(repos[0].untracked_count, 0);
    assert_eq!(repos[0].conflict_count, 0);
    assert_eq!(repos[0].last_commit_at, None);
    assert_eq!(repos[0].last_commit_message, None);
    assert_eq!(repos[0].worktree.role, "standalone");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cached_managed_repos_merges_cached_metadata_with_current_repo_identity() {
    let root = temp_dir("cached-managed-repos");
    let visible = root.join("visible");
    fs::create_dir_all(visible.join(".git")).unwrap();
    let settings = WorkspaceSettings {
        workspace_root: Some(root.to_string_lossy().to_string()),
        managed_repo_ids: vec!["visible".to_string()],
        ..WorkspaceSettings::default()
    };
    let mut cached = test_repo_summary(|summary| {
        summary.id = "visible".to_string();
        summary.name = "old-name".to_string();
        summary.path = "C:/old/path".to_string();
        summary.relative_path = "old/relative".to_string();
        summary.current_branch = Some("cached-main".to_string());
        summary.github_full_name = Some("cached/repo".to_string());
        summary.ahead = 2;
        summary.language_stats = vec![LanguageStat {
            language: "Rust".to_string(),
            bytes: 100,
            lines: 10,
        }];
    });
    cached.worktree = RepoWorktree {
        role: "old".to_string(),
        shared_repo_key: "old".to_string(),
        main_repo_id: Some("old-main".to_string()),
    };
    let visible_id = repo_id(&root, &visible);
    let cache = WorkspaceStartupCache {
        workspace_root: settings.workspace_root.clone(),
        repos_by_id: HashMap::from([(
            visible_id.clone(),
            CachedRepoSummary {
                summary: cached,
                cached_at: 1,
                remote_checked_at: None,
            },
        )]),
        ..WorkspaceStartupCache::default()
    };

    let repos = cached_managed_repos(&root, &settings, &cache);

    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].id, visible_id);
    assert_eq!(repos[0].name, "visible");
    assert_eq!(
        repos[0].path,
        compatible_path_text(&canonical_repo_path(&visible))
    );
    #[cfg(windows)]
    assert!(!repos[0].path.starts_with(r"\\?\"));
    assert_eq!(repos[0].relative_path, "visible");
    assert_eq!(repos[0].worktree.role, "standalone");
    assert_eq!(repos[0].current_branch.as_deref(), Some("cached-main"));
    assert_eq!(repos[0].github_full_name.as_deref(), Some("cached/repo"));
    assert_eq!(repos[0].ahead, 2);
    assert_eq!(repos[0].language_stats[0].language, "Rust");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn prune_deleted_repo_settings_clears_all_repo_scoped_state() {
    let mut settings = WorkspaceSettings {
        managed_repo_ids: vec!["repo".to_string(), "other".to_string()],
        hidden_repo_ids: vec!["repo".to_string()],
        system_git_repo_ids: vec!["repo".to_string()],
        favorite_repo_ids: vec!["repo".to_string(), "other".to_string()],
        repo_groups: vec![WorkspaceRepoGroup {
            id: "group".to_string(),
            name: "分组".to_string(),
            organization_login: None,
            repo_ids: vec!["repo".to_string(), "other".to_string()],
        }],
        project_launch_configs: HashMap::from([(
            "repo".to_string(),
            ProjectLaunchConfig {
                command: "yarn dev".to_string(),
                cwd: None,
                source: "manual".to_string(),
                updated_at: None,
            },
        )]),
        local_contribution_cache: HashMap::from([(
            "repo".to_string(),
            HashMap::from([(
                "2026-06-18".to_string(),
                LocalContributionDayCache {
                    count: 1,
                    updated_at: 1,
                },
            )]),
        )]),
        ..WorkspaceSettings::default()
    };

    prune_deleted_repo_settings(&mut settings, "repo");

    assert_eq!(settings.managed_repo_ids, vec!["other"]);
    assert!(settings.hidden_repo_ids.is_empty());
    assert!(settings.system_git_repo_ids.is_empty());
    assert_eq!(settings.favorite_repo_ids, vec!["other"]);
    assert_eq!(settings.repo_groups[0].repo_ids, vec!["other".to_string()]);
    assert!(settings.project_launch_configs.is_empty());
    assert!(settings.local_contribution_cache.is_empty());
}

#[test]
fn infers_tauri_dev_script_first() {
    let path = temp_dir("tauri-dev");
    fs::create_dir_all(path.join("src-tauri")).unwrap();
    write_package(
        &path,
        r#"{
              "packageManager": "yarn@4.14.1",
              "scripts": {
                "dev": "vite",
                "tauri:dev": "tauri dev"
              }
            }"#,
    );

    let config = infer_launch_config(&path).unwrap();
    assert_eq!(config.command, "yarn tauri:dev");
    assert_eq!(config.source, "inferred");
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn infers_js_script_by_lockfile_and_priority() {
    let path = temp_dir("js-dev");
    fs::write(path.join("pnpm-lock.yaml"), "").unwrap();
    write_package(
        &path,
        r#"{
              "scripts": {
                "start": "vite --host",
                "serve": "vite preview"
              }
            }"#,
    );

    let config = infer_launch_config(&path).unwrap();
    assert_eq!(config.command, "pnpm start");
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn infers_all_root_package_scripts_in_priority_order() {
    let path = temp_dir("all-root-scripts");
    write_package(
        &path,
        r#"{
              "packageManager": "yarn@4.14.1",
              "scripts": {
                "verify": "yarn test && yarn build",
                "build": "vite build",
                "preview": "vite preview",
                "docs:dev": "vitepress dev docs",
                "tauri:dev": "node scripts/tauri-dev.mjs",
                "dev": "vite",
                "predev": "node scripts/check-package-manager.mjs"
              }
            }"#,
    );

    let candidates = infer_launch_candidates(&path);
    let commands = candidates
        .iter()
        .map(|candidate| candidate.command.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        commands,
        vec![
            "yarn tauri:dev",
            "yarn dev",
            "yarn preview",
            "yarn docs:dev",
            "yarn build",
            "yarn predev",
            "yarn verify"
        ]
    );
    assert!(candidates
        .iter()
        .any(|candidate| candidate.label == "verify"));
    assert!(candidates
        .iter()
        .all(|candidate| candidate.kind == "package"));
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn infers_root_powershell_script_launch_candidate() {
    let path = temp_dir("root-powershell-script");
    fs::write(path.join("build.ps1"), "Write-Host build\n").unwrap();
    fs::create_dir_all(path.join("scripts")).unwrap();
    fs::write(path.join("scripts").join("dev.ps1"), "Write-Host dev\n").unwrap();

    let candidates = infer_launch_candidates(&path);
    let root_candidate = candidates
        .iter()
        .find(|candidate| candidate.label == "build.ps1")
        .unwrap();
    assert_eq!(
        root_candidate.command,
        "powershell -ExecutionPolicy Bypass -File build.ps1"
    );
    assert_eq!(root_candidate.kind, "script");
    assert_eq!(root_candidate.hint, None);
    assert_eq!(root_candidate.cwd, None);
    assert!(candidates.iter().any(|candidate| {
        candidate.command == "powershell -ExecutionPolicy Bypass -File scripts/dev.ps1"
            && candidate.label == "scripts/dev.ps1"
            && candidate.hint.as_deref() == Some("scripts")
            && candidate.kind == "script"
    }));
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn infers_npm_dev_and_cargo_fallback() {
    let js_path = temp_dir("npm-dev");
    write_package(
        &js_path,
        r#"{
              "scripts": {
                "dev": "vite"
              }
            }"#,
    );
    assert_eq!(
        infer_launch_config(&js_path).unwrap().command,
        "npm run dev"
    );
    fs::remove_dir_all(js_path).unwrap();

    let cargo_path = temp_dir("cargo");
    fs::write(
        cargo_path.join("Cargo.toml"),
        "[package]\nname = \"demo\"\n",
    )
    .unwrap();
    assert_eq!(
        infer_launch_config(&cargo_path).unwrap().command,
        "cargo run"
    );
    fs::remove_dir_all(cargo_path).unwrap();
}

#[test]
fn returns_none_without_known_launch_entrypoint() {
    let path = temp_dir("no-entrypoint");
    assert!(infer_launch_config(&path).is_none());
    fs::remove_dir_all(path).unwrap();
}

fn parse_launch_output_entries(bytes: &[u8]) -> Vec<(&'static str, String)> {
    let mut parser = LaunchOutputParser::default();
    parser
        .push(bytes)
        .into_iter()
        .chain(parser.finish())
        .map(|event| (event.write_mode, event.line))
        .collect()
}

#[test]
fn parses_carriage_return_launch_output_as_replace_events() {
    assert_eq!(
        parse_launch_output_entries(b"progress 1\rprogress 2\rfinal\n"),
        vec![
            ("replace", "progress 1".to_string()),
            ("replace", "progress 2".to_string()),
            ("append", "final".to_string())
        ]
    );
}

#[test]
fn parses_newline_launch_output_as_append_events() {
    assert_eq!(
        parse_launch_output_entries(b"line 1\nline 2\n"),
        vec![
            ("append", "line 1".to_string()),
            ("append", "line 2".to_string())
        ]
    );
}

#[test]
fn parses_crlf_launch_output_as_append_events() {
    assert_eq!(
        parse_launch_output_entries(b"line 1\r\nline 2\r\n"),
        vec![
            ("append", "line 1".to_string()),
            ("append", "line 2".to_string())
        ]
    );
}

#[test]
fn clears_launch_logs_for_one_repo() {
    let app = WorkspaceContext::new(Arc::new(NoopWorkspaceRuntime));
    let other_app = WorkspaceContext::new(Arc::new(NoopWorkspaceRuntime));
    let repo_id = format!("repo-{}", now_millis());
    let other_repo_id = format!("other-repo-{}", now_millis());
    push_launch_log(&app, &repo_id, "stdout", "old output");
    push_launch_log(&app, &other_repo_id, "stdout", "kept output");
    assert!(repo_get_launch_logs(other_app, other_repo_id.clone(), None)
        .unwrap()
        .is_empty());

    clear_launch_logs(&app, &repo_id);

    assert!(repo_get_launch_logs(app.clone(), repo_id, None)
        .unwrap()
        .is_empty());
    assert_eq!(
        repo_get_launch_logs(app.clone(), other_repo_id.clone(), None)
            .unwrap()
            .len(),
        1
    );
    clear_launch_logs(&app, &other_repo_id);
}
