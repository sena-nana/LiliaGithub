use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

mod github_discussions;

pub use github_discussions::*;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSettings {
    #[serde(default)]
    pub workspace_root: Option<String>,
    pub github_binding: Option<GitHubBindingMetadata>,
    #[serde(default)]
    pub account_preferences: AccountPreferences,
    #[serde(default)]
    pub project_launch_configs: HashMap<String, ProjectLaunchConfig>,
    #[serde(default)]
    pub repo_sync_preferences: HashMap<String, RepoSyncPreference>,
    #[serde(default)]
    pub repo_remote_sync_policies: HashMap<String, RepoRemoteSyncPolicy>,
    #[serde(default)]
    pub hidden_repo_ids: Vec<String>,
    #[serde(default)]
    pub managed_repo_ids: Vec<String>,
    #[serde(default)]
    pub system_git_repo_ids: Vec<String>,
    #[serde(default)]
    pub repo_bindings: HashMap<String, WorkspaceRepositoryBinding>,
    #[serde(default)]
    pub favorite_repo_ids: Vec<String>,
    #[serde(default)]
    pub repo_groups: Vec<WorkspaceRepoGroup>,
    #[serde(default)]
    pub organization_grouping_resolved_repo_ids: Vec<String>,
    #[serde(default)]
    pub remote_repo_shortcuts: Vec<RemoteRepoShortcut>,
    #[serde(default)]
    pub recent_local_repos: Vec<RecentLocalRepoVisit>,
    #[serde(default)]
    pub local_contribution_cache: HashMap<String, HashMap<String, LocalContributionDayCache>>,
    #[serde(default)]
    pub contribution_identities: Vec<ContributionIdentity>,
    #[serde(default)]
    pub workspace_catalog: Vec<WorkspaceCatalogEntry>,
    #[serde(default)]
    pub active_workspace_id: Option<String>,
    #[serde(default)]
    pub active_workspace: Option<NamedWorkspace>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRoot {
    pub id: String,
    pub path: String,
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceViewPreferences {
    #[serde(default)]
    pub sidebar_repository_sort: String,
    #[serde(default)]
    pub collapsed_group_ids: Vec<String>,
    #[serde(default)]
    pub home_repository_status_sort: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRecentContextV1 {
    pub version: u32,
    pub route: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NamedWorkspace {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub roots: Vec<WorkspaceRoot>,
    #[serde(default)]
    pub primary_root_id: Option<String>,
    #[serde(default)]
    pub project_launch_configs: HashMap<String, ProjectLaunchConfig>,
    #[serde(default)]
    pub repo_sync_preferences: HashMap<String, RepoSyncPreference>,
    #[serde(default)]
    pub repo_remote_sync_policies: HashMap<String, RepoRemoteSyncPolicy>,
    #[serde(default)]
    pub hidden_repo_ids: Vec<String>,
    #[serde(default)]
    pub managed_repo_ids: Vec<String>,
    #[serde(default)]
    pub system_git_repo_ids: Vec<String>,
    #[serde(default)]
    pub repo_bindings: HashMap<String, WorkspaceRepositoryBinding>,
    #[serde(default)]
    pub favorite_repo_ids: Vec<String>,
    #[serde(default)]
    pub repo_groups: Vec<WorkspaceRepoGroup>,
    #[serde(default)]
    pub organization_grouping_resolved_repo_ids: Vec<String>,
    #[serde(default)]
    pub remote_repo_shortcuts: Vec<RemoteRepoShortcut>,
    #[serde(default)]
    pub recent_local_repos: Vec<RecentLocalRepoVisit>,
    #[serde(default)]
    pub local_contribution_cache: HashMap<String, HashMap<String, LocalContributionDayCache>>,
    #[serde(default)]
    pub contribution_identities: Vec<ContributionIdentity>,
    #[serde(default)]
    pub view_preferences: WorkspaceViewPreferences,
    #[serde(default)]
    pub recent_context: Option<WorkspaceRecentContextV1>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCatalogEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub roots: Vec<WorkspaceRoot>,
    #[serde(default)]
    pub primary_root_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceProfile {
    #[serde(default)]
    pub account_preferences: AccountPreferences,
    #[serde(default)]
    pub active_workspace_id: Option<String>,
    #[serde(default)]
    pub workspaces: Vec<NamedWorkspace>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceBootstrap {
    pub settings: WorkspaceSettings,
    #[serde(default)]
    pub startup_cache: Option<WorkspaceStartupCache>,
    #[serde(default)]
    pub context_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AccountPreferences {
    #[serde(default)]
    pub repository_scope: GitHubRepositoryScope,
    #[serde(default)]
    pub repository_sort: RepositorySortPreferences,
    #[serde(default)]
    pub issues: IssueListPreferences,
    #[serde(default)]
    pub pull_requests: PullRequestListPreferences,
    #[serde(default)]
    pub actions: ActionsListPreferences,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SortDirection {
    Asc,
    #[default]
    Desc,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum RepositorySortKey {
    Name,
    Created,
    #[default]
    Updated,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepositorySortPreferences {
    pub key: RepositorySortKey,
    pub direction: SortDirection,
}

impl Default for RepositorySortPreferences {
    fn default() -> Self {
        Self {
            key: RepositorySortKey::Updated,
            direction: SortDirection::Desc,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum IssueListState {
    #[default]
    Open,
    Closed,
    All,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum IssueListSortKey {
    #[default]
    Number,
    Created,
    Updated,
    Comments,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IssueListPreferences {
    pub state: IssueListState,
    pub sort: IssueListSortKey,
    pub direction: SortDirection,
}

impl Default for IssueListPreferences {
    fn default() -> Self {
        Self {
            state: IssueListState::Open,
            sort: IssueListSortKey::Number,
            direction: SortDirection::Desc,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum PullRequestListState {
    #[default]
    Open,
    Closed,
    Merged,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum PullRequestListSortKey {
    #[default]
    Number,
    Created,
    Updated,
    Comments,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestListPreferences {
    pub state: PullRequestListState,
    pub sort: PullRequestListSortKey,
    pub direction: SortDirection,
}

impl Default for PullRequestListPreferences {
    fn default() -> Self {
        Self {
            state: PullRequestListState::Open,
            sort: PullRequestListSortKey::Number,
            direction: SortDirection::Desc,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ActionsListState {
    #[default]
    All,
    Active,
    Completed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ActionsListSortKey {
    #[default]
    Updated,
    Created,
    RunNumber,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActionsListPreferences {
    pub state: ActionsListState,
    pub sort: ActionsListSortKey,
    pub direction: SortDirection,
}

impl Default for ActionsListPreferences {
    fn default() -> Self {
        Self {
            state: ActionsListState::All,
            sort: ActionsListSortKey::Updated,
            direction: SortDirection::Desc,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRepositoryBinding {
    #[serde(default)]
    pub repository_id: Option<u64>,
    pub remote_full_name: String,
    pub canonical_remote_url: String,
    pub local_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStartupCache {
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub roots_fingerprint: String,
    #[serde(default)]
    pub workspace_root: Option<String>,
    #[serde(default)]
    pub binding_login: Option<String>,
    #[serde(default)]
    pub repos_by_id: HashMap<String, CachedRepoSummary>,
    #[serde(default)]
    pub contributions: Option<CachedContributionResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedRepoSummary {
    pub summary: RepoSummary,
    pub cached_at: i64,
    #[serde(default)]
    pub remote_checked_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedContributionResult {
    pub days: Vec<GitHubContributionDay>,
    pub meta: GitHubContributionMeta,
    pub cached_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStartupContributions {
    #[serde(default)]
    pub days: Vec<GitHubContributionDay>,
    pub meta: GitHubContributionMeta,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRepoGroup {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub organization_login: Option<String>,
    #[serde(default)]
    pub repo_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LocalContributionDayCache {
    pub count: usize,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContributionIdentity {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContributionIdentityRecommendationResult {
    pub scanned_repo_count: usize,
    pub skipped_repo_count: usize,
    pub recommendations: Vec<ContributionIdentityRecommendation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContributionIdentityRecommendation {
    pub identity: ContributionIdentity,
    pub confidence: ContributionIdentityRecommendationConfidence,
    pub missed_commit_count: usize,
    pub repo_count: usize,
    pub latest_commit_at: Option<i64>,
    pub repos: Vec<ContributionIdentityRecommendationRepo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum ContributionIdentityRecommendationConfidence {
    GitConfig,
    RelatedAuthor,
    SingleAuthor,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContributionIdentityRecommendationRepo {
    pub repo_id: String,
    pub repo_name: String,
    pub source: ContributionIdentityRecommendationSource,
    pub commit_count: usize,
    pub latest_commit_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ContributionIdentityRecommendationSource {
    GitConfig,
    RecentAuthor,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSyncPreference {
    #[serde(default)]
    pub auto_sync: bool,
    #[serde(default = "default_true")]
    pub include_in_home_code_stats: bool,
    #[serde(default = "default_true")]
    pub include_in_home_contribution_stats: bool,
    #[serde(default = "default_true")]
    pub calculate_home_timeline: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoRemoteSyncPolicy {
    pub primary_remote: String,
    #[serde(default)]
    pub pull_remotes: Vec<String>,
    #[serde(default)]
    pub push_remotes: Vec<String>,
}

fn default_true() -> bool {
    true
}

impl Default for RepoSyncPreference {
    fn default() -> Self {
        Self {
            auto_sync: false,
            include_in_home_code_stats: true,
            include_in_home_contribution_stats: true,
            calculate_home_timeline: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLaunchConfig {
    pub command: String,
    #[serde(default)]
    pub cwd: Option<String>,
    pub source: String,
    #[serde(default)]
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLaunchCandidate {
    pub command: String,
    pub label: String,
    #[serde(default)]
    pub hint: Option<String>,
    pub kind: String,
    #[serde(default)]
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLaunchStatus {
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub context_revision: u64,
    pub repo_id: String,
    pub state: ProjectLaunchState,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub started_at: Option<i64>,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoChangedEvent {
    pub repo_id: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLaunchLog {
    pub index: u64,
    pub repo_id: String,
    pub stream: String,
    pub line: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_mode: Option<String>,
    pub timestamp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLaunchHistoryEntry {
    pub id: String,
    pub repo_id: String,
    pub command: String,
    #[serde(default)]
    pub cwd: Option<String>,
    pub started_at: i64,
    #[serde(default)]
    pub finished_at: Option<i64>,
    pub state: ProjectLaunchState,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub last_output: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProjectLaunchState {
    Idle,
    Running,
    Exited,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubBindingMetadata {
    pub login: String,
    pub avatar_url: Option<String>,
    pub bound_at: i64,
    #[serde(default)]
    pub scopes: Vec<String>,
    pub client_id_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubAccountProfile {
    pub login: String,
    #[serde(default, alias = "avatar_url")]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub blog: Option<String>,
    #[serde(default, alias = "twitter_username")]
    pub twitter_username: Option<String>,
    #[serde(default)]
    pub hireable: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubUpdateAccountProfileRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub blog: Option<String>,
    #[serde(default)]
    pub twitter_username: Option<String>,
    #[serde(default)]
    pub hireable: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubBindingStatus {
    pub state: GitHubBindingState,
    pub client_id_configured: bool,
    pub client_id_source: String,
    pub binding: Option<GitHubBindingMetadata>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GitHubBindingState {
    Bound,
    Unbound,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubDeviceFlowStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_at: i64,
    pub interval_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubDeviceFlowPollResult {
    pub status: GitHubDeviceFlowPollStatus,
    pub interval_seconds: i64,
    pub binding_status: Option<GitHubBindingStatus>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GitHubDeviceFlowPollStatus {
    Authorized,
    Pending,
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubContributionDay {
    pub date: String,
    pub count: usize,
    #[serde(default)]
    pub repositories: Vec<GitHubContributionRepository>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubContributionRepository {
    pub repo_id: String,
    pub repo_name: String,
    pub repo_full_name: Option<String>,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubContributionMeta {
    pub repo_count: usize,
    pub requested_repo_count: usize,
    pub repo_limit: usize,
    pub truncated: bool,
    pub skipped_repo_count: usize,
    pub refreshed_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubContributionResult {
    pub days: Vec<GitHubContributionDay>,
    pub meta: GitHubContributionMeta,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoSummary {
    pub id: u64,
    pub name: String,
    pub full_name: String,
    pub owner_login: String,
    pub private: bool,
    #[serde(default)]
    pub visibility: Option<String>,
    pub disabled: bool,
    pub archived: bool,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub default_branch: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub clone_url: String,
    pub html_url: String,
    #[serde(default)]
    pub fork: bool,
    #[serde(default)]
    pub is_template: bool,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub stargazers_count: u64,
    #[serde(default)]
    pub forks_count: u64,
    #[serde(default)]
    pub license_spdx_id: Option<String>,
    #[serde(default)]
    pub owner: Option<GitHubRepositoryOwner>,
    #[serde(default)]
    pub permissions: Option<GitHubRepositoryPermissions>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "lowercase")]
pub enum GitHubOrganizationProfileView {
    #[default]
    Public,
    Member,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "lowercase")]
pub enum GitHubOrganizationSectionStatus {
    Ready,
    Empty,
    #[default]
    Unavailable,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "lowercase")]
pub enum GitHubReadmeSectionStatus {
    Ready,
    Empty,
    #[default]
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubOrganizationProfile {
    pub login: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub website_url: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub twitter_username: Option<String>,
    #[serde(default)]
    pub followers: u64,
    #[serde(default)]
    pub public_repo_count: u64,
    #[serde(default)]
    pub total_repo_count: Option<u64>,
    #[serde(default)]
    pub is_verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubOrganizationMember {
    pub login: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    pub html_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubProfileReadmeSection {
    pub status: GitHubReadmeSectionStatus,
    #[serde(default)]
    pub preview: Option<RepoFilePreview>,
    #[serde(default)]
    pub source_repo: Option<String>,
    #[serde(default)]
    pub html_url: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum GitHubOrganizationFeaturedSource {
    Pinned,
    Popular,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubOrganizationFeaturedSection {
    pub status: GitHubOrganizationSectionStatus,
    #[serde(default)]
    pub source: Option<GitHubOrganizationFeaturedSource>,
    #[serde(default)]
    pub items: Vec<GitHubRepoSummary>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubOrganizationRepositorySection {
    pub status: GitHubOrganizationSectionStatus,
    #[serde(default)]
    pub items: Vec<GitHubRepoSummary>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubOrganizationMembersSection {
    pub status: GitHubOrganizationSectionStatus,
    #[serde(default)]
    pub items: Vec<GitHubOrganizationMember>,
    #[serde(default)]
    pub total_count: u64,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubOrganizationOverview {
    pub effective_view: GitHubOrganizationProfileView,
    #[serde(default)]
    pub member_view_available: bool,
    pub readme: GitHubProfileReadmeSection,
    pub featured: GitHubOrganizationFeaturedSection,
    pub recent: GitHubOrganizationRepositorySection,
    pub members: GitHubOrganizationMembersSection,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "lowercase")]
pub enum GitHubOwnerKind {
    #[default]
    User,
    #[serde(alias = "org")]
    Organization,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepositoryOwner {
    pub login: String,
    #[serde(default)]
    pub kind: GitHubOwnerKind,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepositoryPermissions {
    #[serde(default)]
    pub pull: bool,
    #[serde(default)]
    pub push: bool,
    #[serde(default)]
    pub admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum GitHubRepositoryScope {
    #[default]
    All,
    Personal {
        login: String,
    },
    Organization {
        login: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GitHubOrganizationSource {
    Membership,
    RepositoryAccess,
    Both,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubOrganizationSummary {
    pub login: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub membership_visible: bool,
    #[serde(default)]
    pub membership_complete: bool,
    #[serde(default)]
    pub repository_access_visible: bool,
    pub source: GitHubOrganizationSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoTemplate {
    pub id: u64,
    pub name: String,
    pub full_name: String,
    pub owner_login: String,
    pub private: bool,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRepoShortcut {
    #[serde(default)]
    pub account_login: Option<String>,
    #[serde(default)]
    pub repository_id: Option<u64>,
    pub full_name: String,
    pub name: String,
    pub private: bool,
    pub archived: bool,
    #[serde(default)]
    pub default_branch: Option<String>,
    pub html_url: String,
    pub clone_url: String,
    #[serde(default)]
    pub canonical_remote_url: Option<String>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub opened_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecentLocalRepoVisit {
    pub repo_id: String,
    pub opened_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoPage {
    pub items: Vec<GitHubRepoSummary>,
    #[serde(default)]
    pub next_page: Option<u32>,
    #[serde(default)]
    pub scope: GitHubRepositoryScope,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum GitHubRepositorySubscriptionMode {
    Watching,
    Participating,
    Ignored,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepositorySubscription {
    pub mode: GitHubRepositorySubscriptionMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubWatchedRepoPage {
    pub items: Vec<GitHubRepoSummary>,
    #[serde(default)]
    pub next_page: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LanguageStat {
    pub language: String,
    pub bytes: u64,
    pub lines: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoWorktree {
    pub role: String,
    pub shared_repo_key: String,
    #[serde(default)]
    pub main_repo_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSummary {
    pub id: String,
    pub name: String,
    pub path: String,
    pub relative_path: String,
    pub current_branch: Option<String>,
    pub remote_url: Option<String>,
    pub github_full_name: Option<String>,
    #[serde(default)]
    pub github_repository_id: Option<u64>,
    #[serde(default)]
    pub canonical_remote_url: Option<String>,
    pub ahead: i32,
    pub behind: i32,
    #[serde(default)]
    pub remote_branch_states: Vec<RepoRemoteBranchState>,
    #[serde(default)]
    pub remotes_needing_pull: usize,
    #[serde(default)]
    pub remotes_needing_push: usize,
    pub staged_count: usize,
    pub unstaged_count: usize,
    pub untracked_count: usize,
    pub conflict_count: usize,
    #[serde(default)]
    pub conflict_operation: RepoConflictOperation,
    pub last_commit_at: Option<i64>,
    pub last_commit_message: Option<String>,
    #[serde(default)]
    pub language_stats: Vec<LanguageStat>,
    #[serde(default)]
    pub language_stats_updated_at: i64,
    pub worktree: RepoWorktree,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum RepoConflictOperation {
    #[default]
    None,
    Merge,
    Rebase,
    CherryPick,
}

impl RepoConflictOperation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::CherryPick => "cherry-pick",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoStorageStats {
    pub logical_bytes: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoRefreshSummaryOptions {
    #[serde(default)]
    pub fetch_remote: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RepoRefreshMode {
    Local,
    Remote,
}

impl std::fmt::Display for RepoRefreshMode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Local => "local",
            Self::Remote => "remote",
        })
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RepoRefreshPriority {
    High,
    Normal,
    Low,
}

impl RepoRefreshPriority {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Normal => "normal",
            Self::Low => "low",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RepoRefreshDetailScope {
    #[default]
    Auto,
    Summary,
    Detail,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RepoRefreshTrigger {
    #[serde(rename = "startup")]
    Startup,
    #[serde(rename = "manual")]
    Manual,
    #[serde(rename = "activeRepo")]
    ActiveRepo,
    #[serde(rename = "autoSync")]
    AutoSync,
    #[serde(rename = "watch")]
    Watch,
    #[serde(rename = "reconcile")]
    Reconcile,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoRefreshRequest {
    pub repo_id: String,
    pub mode: RepoRefreshMode,
    pub priority: RepoRefreshPriority,
    #[serde(default)]
    pub force: bool,
    #[serde(default)]
    pub detail_scope: RepoRefreshDetailScope,
    #[serde(default)]
    pub include_commits: bool,
    #[serde(default)]
    pub include_branches: bool,
    pub trigger: RepoRefreshTrigger,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoRefreshedEvent {
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub context_revision: u64,
    pub repo_id: String,
    pub mode: RepoRefreshMode,
    pub summary: RepoSummary,
    #[serde(default)]
    pub detail_patch: Option<RepoDetailPatch>,
    #[serde(default)]
    pub remote_checked_at: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RepoDetailPatchRequest {
    #[serde(default)]
    pub include_commits: bool,
    #[serde(default)]
    pub include_branches: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoChange {
    pub path: String,
    pub old_path: Option<String>,
    pub index_status: String,
    pub worktree_status: String,
    pub staged: bool,
    pub unstaged: bool,
    pub untracked: bool,
    pub conflicted: bool,
    pub diff: String,
    /// 文件既有已暂存又有未暂存的改动时,未暂存的那一份;`diff` 是已暂存的那一份。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unstaged_diff: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoConflictState {
    pub operation: RepoConflictOperation,
    pub files: Vec<RepoConflictFile>,
    pub all_resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoConflictFile {
    pub path: String,
    pub status: String,
    pub resolved: bool,
    pub binary: bool,
    pub hunks: Vec<RepoConflictHunk>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoConflictHunk {
    pub id: String,
    pub start_line: usize,
    pub end_line: usize,
    pub ours_label: String,
    pub theirs_label: String,
    pub ours_lines: Vec<String>,
    pub theirs_lines: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoConflictChoice {
    pub hunk_id: String,
    pub side: RepoConflictChoiceSide,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RepoConflictChoiceSide {
    Ours,
    Theirs,
}

impl RepoConflictChoiceSide {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ours => "ours",
            Self::Theirs => "theirs",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoMergePullResult {
    pub status: String,
    pub message: String,
    pub summary: RepoSummary,
    pub conflicts: RepoConflictState,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum RepoPullLocalChangesMode {
    #[default]
    Reject,
    Stash,
    Discard,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoOperationResult {
    pub status: String,
    pub message: String,
    pub summary: RepoSummary,
    pub conflicts: RepoConflictState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitSummary {
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    #[serde(default)]
    pub author_email: Option<String>,
    pub timestamp: i64,
    pub subject: String,
    #[serde(default)]
    pub parents: Vec<String>,
    #[serde(default)]
    pub refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDiffLine {
    pub kind: String,
    pub content: String,
    #[serde(default)]
    pub old_line: Option<i32>,
    #[serde(default)]
    pub new_line: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDiffHunk {
    pub header: String,
    pub old_start: i32,
    pub old_lines: i32,
    pub new_start: i32,
    pub new_lines: i32,
    pub lines: Vec<CommitDiffLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitFileChange {
    pub path: String,
    #[serde(default)]
    pub old_path: Option<String>,
    pub status: String,
    pub additions: i32,
    pub deletions: i32,
    pub patch: String,
    pub hunks: Vec<CommitDiffHunk>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetail {
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    #[serde(default)]
    pub author_email: Option<String>,
    pub committer: String,
    #[serde(default)]
    pub committer_email: Option<String>,
    pub timestamp: i64,
    pub subject: String,
    pub body: String,
    #[serde(default)]
    pub parents: Vec<String>,
    #[serde(default)]
    pub refs: Vec<String>,
    pub files: Vec<CommitFileChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoStashEntry {
    pub id: String,
    pub index: usize,
    #[serde(default)]
    pub branch: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoStashDetail {
    pub entry: RepoStashEntry,
    pub files: Vec<CommitFileChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoRemote {
    pub name: String,
    pub fetch_url: String,
    #[serde(default)]
    pub push_url: Option<String>,
    pub current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoRemoteBranchState {
    pub remote: String,
    pub remote_branch: String,
    pub exists: bool,
    pub ahead: i32,
    pub behind: i32,
    pub needs_pull: bool,
    pub needs_push: bool,
    pub upstream: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoRemoteSyncConfig {
    pub remotes: Vec<RepoRemote>,
    pub policy: Option<RepoRemoteSyncPolicy>,
    pub resolved_policy: RepoRemoteSyncPolicy,
    #[serde(default)]
    pub validation_errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoRemoteOperationStep {
    pub remote: String,
    pub operation: String,
    pub status: String,
    pub message: String,
    #[serde(default)]
    pub target_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSyncOperationResult {
    pub status: String,
    pub message: String,
    pub summary: RepoSummary,
    pub conflicts: RepoConflictState,
    #[serde(default)]
    pub steps: Vec<RepoRemoteOperationStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoCommitResult {
    pub summary: RepoSummary,
    #[serde(default)]
    pub push_result: Option<RepoSyncOperationResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchSummary {
    pub name: String,
    pub remote: bool,
    pub current: bool,
    pub upstream: Option<String>,
    pub ahead: i32,
    pub behind: i32,
    #[serde(default)]
    pub protected: bool,
    #[serde(default)]
    pub tip_timestamp: Option<i64>,
    #[serde(default)]
    pub checked_out_worktree_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoDetail {
    pub summary: RepoSummary,
    pub changes: Vec<RepoChange>,
    pub commits: Vec<CommitSummary>,
    pub branches: Vec<BranchSummary>,
    pub conflicts: RepoConflictState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoDetailPatch {
    pub summary: RepoSummary,
    pub changes: Vec<RepoChange>,
    pub conflicts: RepoConflictState,
    #[serde(default)]
    pub commits: Option<Vec<CommitSummary>>,
    #[serde(default)]
    pub branches: Option<Vec<BranchSummary>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoFileTreeEntry {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub has_children: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoFilePreview {
    pub path: String,
    pub name: String,
    pub preview_kind: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub data_url: Option<String>,
    #[serde(default)]
    pub images: HashMap<String, String>,
    pub size: u64,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkSyncPreview {
    pub operation: BulkSyncOperation,
    pub eligible: Vec<BulkSyncRepo>,
    pub blocked: Vec<BulkSyncRepo>,
    pub warnings: Vec<BulkSyncRepo>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BulkSyncOperation {
    Sync,
    Pull,
    Push,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum BulkSyncTrigger {
    #[default]
    #[serde(rename = "manual")]
    Manual,
    #[serde(rename = "syncAll")]
    SyncAll,
    #[serde(rename = "autoSync")]
    AutoSync,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkSyncRepo {
    pub repo: RepoSummary,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkSyncResult {
    pub repo_id: String,
    pub status: String,
    pub message: String,
    pub summary: Option<RepoSummary>,
    #[serde(default)]
    pub steps: Vec<RepoRemoteOperationStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HiddenRepo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceTask {
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub context_revision: u64,
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub title: String,
    pub priority: String,
    #[serde(default)]
    pub repo_id: Option<String>,
    pub status: String,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub cancellable: bool,
    #[serde(default)]
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoOwner {
    pub login: String,
    #[serde(default)]
    pub kind: GitHubOwnerKind,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub membership_visible: bool,
    #[serde(default)]
    pub membership_complete: bool,
    #[serde(default)]
    pub membership_restriction: Option<String>,
    #[serde(default)]
    pub membership_recovery_url: Option<String>,
    #[serde(default)]
    pub repository_access_visible: bool,
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCloneRepositoryRef {
    #[serde(default)]
    pub id: Option<u64>,
    pub full_name: String,
    pub clone_url: String,
    #[serde(default)]
    pub default_branch: Option<String>,
    #[serde(default)]
    pub owner: Option<GitHubRepositoryOwner>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum WorkspaceRepoPlacement {
    #[default]
    Automatic,
    Ungrouped,
    Group {
        #[serde(rename = "groupId")]
        group_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum WorkspaceCloneTarget {
    #[default]
    Default,
    Custom {
        path: String,
    },
    Root {
        #[serde(rename = "rootId")]
        root_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCloneRepoRequest {
    pub remote_url: String,
    #[serde(default)]
    pub repository: Option<WorkspaceCloneRepositoryRef>,
    #[serde(default)]
    pub target: WorkspaceCloneTarget,
    #[serde(default)]
    pub placement: WorkspaceRepoPlacement,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCloneResult {
    pub repo: RepoSummary,
    pub settings: WorkspaceSettings,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum WorkspaceRepoPathMode {
    #[default]
    Keep,
    Move,
    Link,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRepoRelocationResult {
    pub settings: WorkspaceSettings,
    pub previous_repo_id: String,
    pub repo: RepoSummary,
    pub path_changed: bool,
    pub path_mode: WorkspaceRepoPathMode,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCreateLocalRepoRequest {
    pub name: String,
    #[serde(default)]
    pub root_id: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub add_readme: bool,
    #[serde(default)]
    pub gitignore_template: Option<String>,
    #[serde(default)]
    pub license_template: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubCreateRepoRequest {
    pub owner: String,
    pub owner_kind: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub auto_init: bool,
    #[serde(default)]
    pub gitignore_template: Option<String>,
    #[serde(default)]
    pub license_template: Option<String>,
    #[serde(default = "default_true")]
    pub has_issues: bool,
    #[serde(default = "default_true")]
    pub has_wiki: bool,
    #[serde(default)]
    pub template_full_name: Option<String>,
    #[serde(default)]
    pub include_all_branches: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoLicense {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub spdx_id: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoManagement {
    pub full_name: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub topics: Vec<String>,
    pub private: bool,
    #[serde(default)]
    pub visibility: String,
    pub default_branch: String,
    #[serde(default)]
    pub viewer_can_administer: Option<bool>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub is_template: bool,
    pub has_issues: bool,
    pub has_wiki: bool,
    pub has_projects: bool,
    pub has_discussions: bool,
    #[serde(default)]
    pub has_pull_requests: bool,
    #[serde(default)]
    pub pull_request_creation_policy: Option<String>,
    pub allow_merge_commit: bool,
    pub allow_squash_merge: bool,
    pub allow_rebase_merge: bool,
    pub allow_auto_merge: bool,
    pub delete_branch_on_merge: bool,
    #[serde(default)]
    pub allow_update_branch: bool,
    pub allow_forking: bool,
    pub web_commit_signoff_required: bool,
    #[serde(default)]
    pub squash_merge_commit_title: Option<String>,
    #[serde(default)]
    pub squash_merge_commit_message: Option<String>,
    #[serde(default)]
    pub merge_commit_title: Option<String>,
    #[serde(default)]
    pub merge_commit_message: Option<String>,
    #[serde(default)]
    pub security_and_analysis: Option<JsonValue>,
    pub stargazers_count: u64,
    pub watchers_count: u64,
    pub forks_count: u64,
    pub html_url: String,
    #[serde(default)]
    pub license: Option<GitHubRepoLicense>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRulesetSummary {
    pub id: u64,
    pub name: String,
    pub target: String,
    pub enforcement: String,
    pub source_type: String,
    pub source: String,
    pub repository_owned: bool,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubUpdateRepoSettingsRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub topics: Option<Vec<String>>,
    #[serde(default)]
    pub private: Option<bool>,
    #[serde(default)]
    pub visibility: Option<String>,
    #[serde(default)]
    pub default_branch: Option<String>,
    #[serde(default)]
    pub archived: Option<bool>,
    #[serde(default)]
    pub is_template: Option<bool>,
    #[serde(default)]
    pub has_issues: Option<bool>,
    #[serde(default)]
    pub has_wiki: Option<bool>,
    #[serde(default)]
    pub has_projects: Option<bool>,
    #[serde(default)]
    pub has_discussions: Option<bool>,
    #[serde(default)]
    pub has_pull_requests: Option<bool>,
    #[serde(default)]
    pub pull_request_creation_policy: Option<String>,
    #[serde(default)]
    pub allow_merge_commit: Option<bool>,
    #[serde(default)]
    pub allow_squash_merge: Option<bool>,
    #[serde(default)]
    pub allow_rebase_merge: Option<bool>,
    #[serde(default)]
    pub allow_auto_merge: Option<bool>,
    #[serde(default)]
    pub delete_branch_on_merge: Option<bool>,
    #[serde(default)]
    pub allow_update_branch: Option<bool>,
    #[serde(default)]
    pub allow_forking: Option<bool>,
    #[serde(default)]
    pub web_commit_signoff_required: Option<bool>,
    #[serde(default)]
    pub squash_merge_commit_title: Option<String>,
    #[serde(default)]
    pub squash_merge_commit_message: Option<String>,
    #[serde(default)]
    pub merge_commit_title: Option<String>,
    #[serde(default)]
    pub merge_commit_message: Option<String>,
    #[serde(default)]
    pub security_and_analysis: Option<JsonValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoSettingsEndpointItem {
    pub key: String,
    pub label: String,
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub value: Option<JsonValue>,
    #[serde(default)]
    pub error: Option<String>,
    pub mutable: bool,
    pub dangerous: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoSettingsSection {
    pub key: String,
    pub title: String,
    pub fetched_at: i64,
    pub items: Vec<GitHubRepoSettingsEndpointItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoActionsPermissionsRequest {
    pub enabled: bool,
    #[serde(default)]
    pub allowed_actions: Option<String>,
    #[serde(default)]
    pub sha_pinning_required: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRepoWorkflowPermissionsRequest {
    pub default_workflow_permissions: String,
    #[serde(default)]
    pub can_approve_pull_request_reviews: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubIssue {
    pub number: u64,
    pub title: String,
    pub state: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub assignees: Vec<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub milestone: Option<GitHubIssueMilestone>,
    #[serde(default)]
    pub comments: u64,
    #[serde(default)]
    pub project_items: Vec<GitHubIssueProjectItem>,
    #[serde(default)]
    pub development_items: Vec<GitHubDevelopmentItem>,
    pub html_url: String,
    pub updated_at: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubAccountIssueItem {
    pub repo_full_name: String,
    pub issue: GitHubIssue,
    pub pull_request: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubIssueMilestone {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub state: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubIssueProjectItem {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubDevelopmentItem {
    pub id: String,
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub number: Option<u64>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub repository_full_name: Option<String>,
    #[serde(default)]
    pub ref_name: Option<String>,
    #[serde(default)]
    pub sha: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitHubIssueFilterMetadata {
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub assignees: Vec<String>,
    #[serde(default)]
    pub milestones: Vec<GitHubIssueMilestone>,
    #[serde(default)]
    pub projects: Vec<GitHubIssueProjectItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubDiscussionTimelineItem {
    pub id: String,
    #[serde(default)]
    pub database_id: Option<u64>,
    pub kind: String,
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub event: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub line: Option<u64>,
    #[serde(default)]
    pub original_line: Option<u64>,
    #[serde(default)]
    pub commit_id: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubIssueDiscussion {
    pub issue: GitHubIssue,
    pub timeline: Vec<GitHubDiscussionTimelineItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubPullRequest {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub draft: bool,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub assignees: Vec<String>,
    #[serde(default)]
    pub milestone: Option<GitHubIssueMilestone>,
    #[serde(default)]
    pub comments: u64,
    #[serde(default)]
    pub project_items: Vec<GitHubIssueProjectItem>,
    #[serde(default)]
    pub reviewers: Vec<GitHubPullRequestReviewer>,
    #[serde(default)]
    pub development_items: Vec<GitHubDevelopmentItem>,
    #[serde(default)]
    pub commit_count: Option<u64>,
    pub html_url: String,
    pub updated_at: String,
    pub created_at: String,
    pub author: String,
    pub base_branch: String,
    pub head_branch: String,
    pub merged: bool,
    #[serde(default)]
    pub mergeable: Option<bool>,
    #[serde(default)]
    pub mergeable_state: Option<String>,
    #[serde(default)]
    pub head_sha: Option<String>,
    /// 来源仓库;已经删除时为空。
    #[serde(default)]
    pub head_repo_full_name: Option<String>,
    /// 来自另一个仓库(fork)。
    #[serde(default)]
    pub cross_repository: bool,
    #[serde(default)]
    pub changed_files: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubPullRequestReviewer {
    pub login: String,
    pub kind: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubPullRequestCheck {
    pub id: u64,
    pub name: String,
    pub status: String,
    #[serde(default)]
    pub conclusion: Option<String>,
    #[serde(default)]
    pub details_url: Option<String>,
    #[serde(default)]
    pub html_url: Option<String>,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubPullRequestDiscussion {
    pub pull_request: GitHubPullRequest,
    pub timeline: Vec<GitHubDiscussionTimelineItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubWorkflowRun {
    pub id: u64,
    pub name: String,
    pub display_title: String,
    pub status: String,
    #[serde(default)]
    pub conclusion: Option<String>,
    pub branch: String,
    pub event: String,
    pub html_url: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub head_sha: Option<String>,
    #[serde(default)]
    pub run_number: Option<u64>,
    #[serde(default)]
    pub run_attempt: Option<u64>,
    #[serde(default)]
    pub workflow_id: Option<u64>,
    #[serde(default)]
    pub run_started_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubActionNotification {
    pub id: String,
    pub repo_full_name: String,
    pub title: String,
    pub reason: String,
    pub subject_type: String,
    #[serde(default)]
    pub subject_url: Option<String>,
    #[serde(default)]
    pub latest_comment_url: Option<String>,
    pub updated_at: String,
    pub unread: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubWorkflowJobStep {
    pub name: String,
    pub status: String,
    #[serde(default)]
    pub conclusion: Option<String>,
    pub number: u64,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubWorkflowJob {
    pub id: u64,
    pub name: String,
    pub status: String,
    #[serde(default)]
    pub conclusion: Option<String>,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub completed_at: Option<String>,
    #[serde(default)]
    pub html_url: Option<String>,
    #[serde(default)]
    pub runner_name: Option<String>,
    #[serde(default)]
    pub steps: Vec<GitHubWorkflowJobStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubWorkflowArtifact {
    pub id: u64,
    pub name: String,
    pub size_in_bytes: u64,
    pub expired: bool,
    pub created_at: String,
    #[serde(default)]
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubWorkflowDefinition {
    pub id: u64,
    pub path: String,
    pub ref_name: String,
    pub content: String,
}

/// 某个分支上的 workflow 定义,用来选择手动运行哪一个。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubBranchWorkflows {
    /// 没有指定分支时是仓库的默认分支。
    pub branch: String,
    pub workflows: Vec<GitHubWorkflowDefinition>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubWorkflowRunDetail {
    pub run: GitHubWorkflowRun,
    pub jobs: Vec<GitHubWorkflowJob>,
    pub artifacts: Vec<GitHubWorkflowArtifact>,
    #[serde(default)]
    pub workflow: Option<GitHubWorkflowDefinition>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubWorkflowJobLog {
    pub job_id: u64,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubWorkflowArtifactEntry {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubReleaseAsset {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub label: Option<String>,
    pub content_type: String,
    pub size: u64,
    pub download_count: u64,
    pub state: String,
    pub browser_download_url: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub uploader: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitHubRelease {
    pub id: u64,
    pub tag_name: String,
    pub target_commitish: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    pub draft: bool,
    pub prerelease: bool,
    pub immutable: bool,
    #[serde(default)]
    pub make_latest: Option<String>,
    pub html_url: String,
    pub upload_url: String,
    #[serde(default)]
    pub tarball_url: Option<String>,
    #[serde(default)]
    pub zipball_url: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub assets: Vec<GitHubReleaseAsset>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubCreateReleaseRequest {
    pub tag_name: String,
    #[serde(default)]
    pub target_commitish: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub draft: Option<bool>,
    #[serde(default)]
    pub prerelease: Option<bool>,
    #[serde(default)]
    pub generate_release_notes: Option<bool>,
    #[serde(default)]
    pub make_latest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubUpdateReleaseRequest {
    #[serde(default)]
    pub tag_name: Option<String>,
    #[serde(default)]
    pub target_commitish: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub draft: Option<bool>,
    #[serde(default)]
    pub prerelease: Option<bool>,
    #[serde(default)]
    pub make_latest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubAttachWorkflowArtifactAssetRequest {
    pub run_id: u64,
    pub artifact_id: u64,
    #[serde(default)]
    pub artifact_name: Option<String>,
    pub artifact_path: String,
    pub release_id: u64,
    pub expected_tag_name: String,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitHubProjectCache {
    #[serde(default)]
    pub repos: HashMap<String, GitHubProjectRepoCache>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitHubProjectRepoCache {
    #[serde(default)]
    pub management: Option<GitHubRepoManagement>,
    #[serde(default)]
    pub issues: HashMap<String, Vec<GitHubIssue>>,
    #[serde(default)]
    pub issue_discussions: HashMap<String, GitHubIssueDiscussion>,
    #[serde(default)]
    pub pull_requests: HashMap<String, Vec<GitHubPullRequest>>,
    #[serde(default)]
    pub pull_request_discussions: HashMap<String, GitHubPullRequestDiscussion>,
    #[serde(default)]
    pub pull_request_checks: HashMap<String, Vec<GitHubPullRequestCheck>>,
    #[serde(default)]
    pub workflow_runs: HashMap<String, Vec<GitHubWorkflowRun>>,
    #[serde(default)]
    pub releases: Option<Vec<GitHubRelease>>,
    #[serde(default)]
    pub commits: HashMap<String, Vec<CommitSummary>>,
    #[serde(default)]
    pub commit_details: HashMap<String, CommitDetail>,
    #[serde(default)]
    pub issue_labels: Option<Vec<String>>,
    #[serde(default)]
    pub issue_assignees: Option<Vec<String>>,
    #[serde(default)]
    pub issue_filter_metadata: Option<GitHubIssueFilterMetadata>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubCreateIssueRequest {
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub assignees: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubUpdateIssueRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub state_reason: Option<String>,
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    #[serde(default)]
    pub assignees: Option<Vec<String>>,
    #[serde(default, deserialize_with = "deserialize_optional_issue_milestone")]
    pub milestone: Option<Option<u64>>,
}

fn deserialize_optional_issue_milestone<'de, D>(
    deserializer: D,
) -> Result<Option<Option<u64>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<u64>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubIssueCommentRequest {
    pub body: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubIssueCommentReactionRequest {
    pub content: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitHubCreatePullRequestRequest {
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    pub head: String,
    pub base: String,
    #[serde(default)]
    pub draft: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitHubUpdatePullRequestRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub base: Option<String>,
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    #[serde(default)]
    pub assignees: Option<Vec<String>>,
    #[serde(default, deserialize_with = "deserialize_optional_issue_milestone")]
    pub milestone: Option<Option<u64>>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitHubMergePullRequestRequest {
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub commit_title: Option<String>,
    #[serde(default)]
    pub commit_message: Option<String>,
    #[serde(default)]
    pub sha: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiliaCodeTaskHandoffRepository {
    pub full_name: String,
    pub worktree_path: String,
    pub branch: String,
    #[serde(default)]
    pub remote_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiliaCodeTaskHandoffSource {
    pub application: String,
    pub route: String,
    #[serde(default)]
    pub object_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiliaCodePullRequestHandoffContext {
    pub number: u64,
    pub base_branch: String,
    pub head_branch: String,
    #[serde(default)]
    pub base_sha: Option<String>,
    #[serde(default)]
    pub head_sha: Option<String>,
    #[serde(default)]
    pub review_requirements: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiliaCodeWorkflowHandoffContext {
    pub run_id: u64,
    pub run_url: String,
    pub workflow_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiliaCodeTaskHandoff {
    pub protocol: String,
    pub version: u32,
    pub id: String,
    pub created_at: String,
    pub title: String,
    pub kind: String,
    pub repository: LiliaCodeTaskHandoffRepository,
    pub source: LiliaCodeTaskHandoffSource,
    pub problem: String,
    #[serde(default)]
    pub related_files: Vec<String>,
    #[serde(default)]
    pub log_summary: Option<String>,
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
    #[serde(default)]
    pub pull_request: Option<LiliaCodePullRequestHandoffContext>,
    #[serde(default)]
    pub workflow: Option<LiliaCodeWorkflowHandoffContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiliaCodeTaskHandoffStatus {
    pub protocol: String,
    pub version: u32,
    pub handoff_id: String,
    pub status: String,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub result_route: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    pub updated_at: String,
}

#[cfg(test)]
mod closed_set_wire_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn closed_set_enums_keep_the_existing_wire_values() {
        let values = [
            serde_json::to_value(GitHubBindingState::Bound).unwrap(),
            serde_json::to_value(GitHubDeviceFlowPollStatus::Authorized).unwrap(),
            serde_json::to_value(RepoRefreshMode::Remote).unwrap(),
            serde_json::to_value(RepoRefreshPriority::Normal).unwrap(),
            serde_json::to_value(RepoRefreshDetailScope::Summary).unwrap(),
            serde_json::to_value(RepoRefreshTrigger::ActiveRepo).unwrap(),
            serde_json::to_value(BulkSyncOperation::Sync).unwrap(),
            serde_json::to_value(BulkSyncTrigger::AutoSync).unwrap(),
            serde_json::to_value(RepoConflictOperation::CherryPick).unwrap(),
            serde_json::to_value(ProjectLaunchState::Running).unwrap(),
        ];
        assert_eq!(
            values,
            [
                json!("bound"),
                json!("authorized"),
                json!("remote"),
                json!("normal"),
                json!("summary"),
                json!("activeRepo"),
                json!("sync"),
                json!("autoSync"),
                json!("cherry-pick"),
                json!("running"),
            ]
        );
    }

    #[test]
    fn repo_refresh_request_preserves_keys_and_rejects_unknown_closed_values() {
        let request: RepoRefreshRequest = serde_json::from_value(json!({
            "repoId": "local:root/repo",
            "mode": "remote",
            "priority": "high",
            "force": true,
            "detailScope": "detail",
            "includeCommits": true,
            "includeBranches": false,
            "trigger": "manual"
        }))
        .unwrap();
        assert_eq!(request.mode, RepoRefreshMode::Remote);
        assert_eq!(request.priority, RepoRefreshPriority::High);
        assert_eq!(request.detail_scope, RepoRefreshDetailScope::Detail);
        assert_eq!(request.trigger, RepoRefreshTrigger::Manual);
        assert_eq!(
            serde_json::to_value(request).unwrap(),
            json!({
                "repoId": "local:root/repo",
                "mode": "remote",
                "priority": "high",
                "force": true,
                "detailScope": "detail",
                "includeCommits": true,
                "includeBranches": false,
                "trigger": "manual"
            })
        );

        for (field, value) in [
            ("mode", "background"),
            ("priority", "urgent"),
            ("detailScope", "everything"),
            ("trigger", "unknown"),
        ] {
            let mut invalid = json!({
                "repoId": "local:root/repo",
                "mode": "local",
                "priority": "normal",
                "detailScope": "auto",
                "trigger": "watch"
            });
            invalid[field] = json!(value);
            assert!(serde_json::from_value::<RepoRefreshRequest>(invalid).is_err());
        }
    }

    #[test]
    fn command_input_enums_accept_legacy_values_and_reject_unknown_values() {
        let choice: RepoConflictChoice = serde_json::from_value(json!({
            "hunkId": "hunk-1",
            "side": "ours"
        }))
        .unwrap();
        assert_eq!(choice.side, RepoConflictChoiceSide::Ours);
        assert_eq!(
            serde_json::from_value::<BulkSyncOperation>(json!("push")).unwrap(),
            BulkSyncOperation::Push
        );
        assert_eq!(
            serde_json::from_value::<BulkSyncTrigger>(json!("syncAll")).unwrap(),
            BulkSyncTrigger::SyncAll
        );
        assert!(serde_json::from_value::<RepoConflictChoice>(json!({
            "hunkId": "hunk-1",
            "side": "both"
        }))
        .is_err());
        assert!(serde_json::from_value::<BulkSyncOperation>(json!("publish")).is_err());
        assert!(serde_json::from_value::<BulkSyncTrigger>(json!("scheduled")).is_err());
    }
}
