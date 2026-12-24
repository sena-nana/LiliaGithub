//! 收件箱:读取 GitHub、记住忽略与稍后、定时刷新。归类规则在 [`rules`]。

mod news;
mod query;
mod rules;

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use futures_util::stream::{self, StreamExt};
use lilia_github_contracts::inbox::{
    InboxElsewhere, InboxFailure, InboxItem, InboxMark, InboxMergeability, InboxNotifications,
    InboxRemote, InboxRepository, InboxRunState, InboxState,
};
use lilia_github_contracts::workspace::{
    CachedRepoSummary, RepoRefreshDetailScope, RepoRefreshMode, RepoRefreshPriority,
    RepoRefreshRequest, RepoRefreshTrigger,
};
use serde_json::Value;

pub use self::rules::{build, conflict_pending, dirty_count};
use crate::runtime::WorkspaceContext as AppHandle;
use crate::workspace::checkouts;
use crate::workspace::github::{
    build_client, github_headers, github_json, github_repo_api_url, github_require_token,
    github_send,
};
use crate::workspace::lilia_code_handoff::recent_handoffs;
use crate::workspace::operations::OperationKind;
use crate::workspace::refresh::workspace_enqueue_repo_refresh;
use crate::workspace::run_core_operation;
use crate::workspace::settings::{load_settings, matching_startup_cache};
use crate::workspace::shared::now_millis;

/// 载荷是新的 [`InboxRemote`]。
pub const INBOX_REFRESHED_EVENT: &str = "workspace://inbox-refreshed";
/// 载荷是刚进入「需要处理」、应当通知的 [`InboxItem`]。
pub const INBOX_NEWS_EVENT: &str = "workspace://inbox-news";
const STORE: &str = "lilia-github-inbox.json";
const GRAPHQL_URL: &str = "https://api.github.com/graphql";
const READ_FAILURE: &str = "读取收件箱失败";
const BATCH: usize = 10;
const BATCH_CONCURRENCY: usize = 3;
/// GitHub 收到第一次查询后才开始计算能否合并。
const MERGEABILITY_DELAY: Duration = Duration::from_secs(3);
const TICK: Duration = Duration::from_secs(60);
const TICKS_PER_REFRESH: u32 = 5;
const FETCHES_PER_TICK: usize = 5;
const FETCH_AGE_MS: i64 = 30 * 60 * 1_000;
const MARK_LIFETIME: i64 = 90 * 86_400;

#[derive(Default)]
pub(crate) struct InboxRuntimeState {
    /// 最近一次成功的刷新,以及它开始的时间。
    refreshing: tokio::sync::Mutex<Option<(Instant, String, InboxRemote)>>,
    /// 每个仓库最近一次后台检查的时间,不论成败(毫秒)。
    fetched: Mutex<HashMap<String, i64>>,
    /// 保护标记与通知设置的读改写。
    marks: Mutex<()>,
}

fn now() -> i64 {
    now_millis() / 1_000
}

fn workspace_id(app: &AppHandle) -> Result<String, String> {
    load_settings(app)?
        .active_workspace_id
        .ok_or_else(|| "当前没有工作区".to_owned())
}

/// 上次保存的读取结果与当前标记,用于启动后立即显示。
pub fn inbox_get_snapshot(app: AppHandle) -> Result<(Option<InboxRemote>, InboxState), String> {
    let settings = load_settings(&app)?;
    let login = settings.github_binding.map(|binding| binding.login);
    let Some(workspace) = settings.active_workspace_id else {
        return Ok(Default::default());
    };
    let remote =
        saved_remote(&app, &workspace)?.filter(|remote| Some(&remote.login) == login.as_ref());
    Ok((remote, state(&app, &workspace)?))
}

pub fn inbox_get_state(app: AppHandle) -> Result<InboxState, String> {
    let workspace = workspace_id(&app)?;
    state(&app, &workspace)
}

fn state(app: &AppHandle, workspace: &str) -> Result<InboxState, String> {
    Ok(InboxState {
        marks: marks(app, workspace)?,
        handoffs: recent_handoffs(app, now() - rules::HANDOFF_RESULT_WINDOW)?,
    })
}

/// 缓存读不懂时当作没有,下次刷新会重写。
fn saved_remote(app: &AppHandle, workspace: &str) -> Result<Option<InboxRemote>, String> {
    let value = app.store(STORE)?.get(&format!("remote:{workspace}"))?;
    Ok(value.and_then(|value| serde_json::from_value(value).ok()))
}

fn marks(app: &AppHandle, workspace: &str) -> Result<HashMap<String, InboxMark>, String> {
    app.store(STORE)?
        .get(&format!("marks:{workspace}"))?
        .map(serde_json::from_value)
        .transpose()
        .map(Option::unwrap_or_default)
        .map_err(|error| format!("读取收件箱标记失败：{error}"))
}

/// 忽略事项,或用 `until`(Unix 秒)稍后提醒。事项以编号和版本给出。
pub fn inbox_mark(
    app: AppHandle,
    items: Vec<(String, String)>,
    until: Option<i64>,
) -> Result<InboxState, String> {
    let marked_at = now();
    change_marks(&app, |marks| {
        marks.extend(items.into_iter().map(|(id, version)| {
            let mark = InboxMark {
                version,
                until,
                marked_at,
            };
            (id, mark)
        }));
    })
}

pub fn inbox_unmark(app: AppHandle, item_ids: Vec<String>) -> Result<InboxState, String> {
    change_marks(&app, |marks| marks.retain(|id, _| !item_ids.contains(id)))
}

fn change_marks(
    app: &AppHandle,
    change: impl FnOnce(&mut HashMap<String, InboxMark>),
) -> Result<InboxState, String> {
    let _guard = app
        .inbox_runtime()
        .marks
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let workspace = workspace_id(app)?;
    let mut marks = marks(app, &workspace)?;
    let now = now();
    // 到时间的标记也留着,系统通知靠它认出回来的事项。
    marks.retain(|_, mark| now - mark.marked_at < MARK_LIFETIME);
    change(&mut marks);
    let store = app.store(STORE)?;
    store.set(
        &format!("marks:{workspace}"),
        serde_json::to_value(&marks).map_err(|error| error.to_string())?,
    )?;
    store.save()?;
    state(app, &workspace)
}

// ---- 系统通知 ----

pub fn inbox_get_notifications(app: AppHandle) -> Result<InboxNotifications, String> {
    let value = app.store(STORE)?.get("notifications")?;
    Ok(value
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default())
}

pub fn inbox_set_notifications(
    app: AppHandle,
    enabled: bool,
) -> Result<InboxNotifications, String> {
    change_notifications(app, |settings| settings.enabled = enabled)
}

pub fn inbox_mute_notifications(
    app: AppHandle,
    full_name: String,
    muted: bool,
) -> Result<InboxNotifications, String> {
    change_notifications(app, |settings| {
        settings
            .muted
            .retain(|known| !known.eq_ignore_ascii_case(&full_name));
        if muted {
            settings.muted.push(full_name);
            settings.muted.sort();
        }
    })
}

fn change_notifications(
    app: AppHandle,
    change: impl FnOnce(&mut InboxNotifications),
) -> Result<InboxNotifications, String> {
    let _guard = app
        .inbox_runtime()
        .marks
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let mut settings = inbox_get_notifications(app.clone())?;
    change(&mut settings);
    let store = app.store(STORE)?;
    store.set(
        "notifications",
        serde_json::to_value(&settings).map_err(|error| error.to_string())?,
    )?;
    store.save()?;
    Ok(settings)
}

/// 记下这次刷新看到的事项,返回其中应当通知的。
fn take_news(
    app: &AppHandle,
    workspace: &str,
    remote: &InboxRemote,
) -> Result<Vec<InboxItem>, String> {
    let store = app.store(STORE)?;
    let key = format!("seen:{workspace}");
    let seen = store
        .get(&key)?
        .and_then(|value| serde_json::from_value(value).ok());
    let (seen, mut news) = news::update(seen, remote, &state(app, workspace)?, now());
    store.set(
        &key,
        serde_json::to_value(&seen).map_err(|error| error.to_string())?,
    )?;
    store.save()?;
    let settings = inbox_get_notifications(app.clone())?;
    news.retain(|item| settings.enabled && !settings.is_muted(&item.repository));
    Ok(news)
}

// ---- 读取 GitHub ----

/// 当前工作区管理的、没有隐藏的仓库。
pub(super) fn visible_repos(app: &AppHandle) -> Result<Vec<CachedRepoSummary>, String> {
    let settings = load_settings(app)?;
    Ok(matching_startup_cache(app, &settings)?
        .repos_by_id
        .into_values()
        .filter(|repo| {
            settings.managed_repo_ids.contains(&repo.summary.id)
                && !settings.hidden_repo_ids.contains(&repo.summary.id)
        })
        .collect())
}

/// 读取工作区仓库的待办,保存并发出 [`INBOX_REFRESHED_EVENT`]。
pub async fn inbox_refresh(app: AppHandle) -> Result<InboxRemote, String> {
    let requested = Instant::now();
    let mut last = app.inbox_runtime().refreshing.lock().await;
    let started = Instant::now();
    let settings = load_settings(&app)?;
    let workspace = workspace_id(&app)?;
    let login = settings
        .github_binding
        .map(|binding| binding.login)
        .ok_or_else(|| "请先绑定 GitHub".to_owned())?;
    // 排队期间已经有一次更晚开始的刷新完成,结果可以共用。
    if let Some((_, _, remote)) = last.as_ref().filter(|(started, id, remote)| {
        *started > requested && *id == workspace && remote.login == login
    }) {
        return Ok(remote.clone());
    }
    let names: Vec<String> = visible_repos(&app)?
        .into_iter()
        .filter_map(|repo| repo.summary.github_full_name)
        .map(|name| (name.to_ascii_lowercase(), name))
        .collect::<BTreeMap<_, _>>()
        .into_values()
        .collect();

    let (batch, personal) = tokio::join!(read(app.clone(), names), read_personal(app.clone()));
    let (mut review_requests, mut assigned_issues) = personal?;
    let mut batch = batch?;

    let undecided: Vec<String> = batch
        .repositories
        .iter()
        .filter(|repo| {
            repo.pull_requests
                .iter()
                .any(|pull| !pull.draft && pull.mergeability == InboxMergeability::Unknown)
        })
        .map(|repo| repo.full_name.clone())
        .collect();
    if !undecided.is_empty() {
        tokio::time::sleep(MERGEABILITY_DELAY).await;
        // 再读一次只为补全结果,读不到就沿用第一次的。
        if let Ok(again) = read(app.clone(), undecided).await {
            for repo in again.repositories {
                if let Some(known) = batch
                    .repositories
                    .iter_mut()
                    .find(|known| known.full_name == repo.full_name)
                {
                    *known = repo;
                }
            }
        }
    }

    // 暂时读不到的仓库沿用上次的结果,事项不会忽隐忽现。
    let previous = saved_remote(&app, &workspace)?
        .filter(|remote| remote.login == login)
        .map(|remote| remote.repositories)
        .unwrap_or_default();
    let unsettled = keep_known(&mut batch, previous, now());
    if !unsettled.is_empty() {
        for (id, state) in read_runs(app.clone(), unsettled).await {
            for run in batch
                .repositories
                .iter_mut()
                .flat_map(|repo| &mut repo.runs)
            {
                if run.id == id {
                    run.state = state;
                }
            }
        }
    }

    let settings = load_settings(&app)?;
    if settings.active_workspace_id.as_deref() != Some(workspace.as_str())
        || settings.github_binding.map(|binding| binding.login) != Some(login.clone())
    {
        return Err("工作区或账号已切换".to_owned());
    }
    use_workspace_names(&mut review_requests, &batch.repositories);
    use_workspace_names(&mut assigned_issues, &batch.repositories);
    let remote = InboxRemote {
        login,
        checked_at: now(),
        repositories: batch.repositories,
        review_requests,
        assigned_issues,
        failures: batch.failures,
    };
    let store = app.store(STORE)?;
    store.set(
        &format!("remote:{workspace}"),
        serde_json::to_value(&remote).map_err(|error| error.to_string())?,
    )?;
    store.save()?;
    app.emit(INBOX_REFRESHED_EVENT, &remote)?;
    // 通知只是附带的,记录出错不影响清单。
    if let Ok(news) = take_news(&app, &workspace, &remote) {
        if !news.is_empty() {
            app.emit(INBOX_NEWS_EVENT, &news)?;
        }
    }
    *last = Some((started, workspace, remote.clone()));
    Ok(remote)
}

/// 用上次的结果补上这次看不到的部分。
///
/// 每次只读最近的提交和检查,较早的运行会移出范围。没有更新的结果时沿用已知的那次,
/// 返回其中还没有通过的运行(仓库与编号):它们可能已被重跑,需要单独再读。
fn keep_known(batch: &mut Batch, previous: Vec<InboxRepository>, now: i64) -> Vec<(String, u64)> {
    let mut unsettled = Vec::new();
    for known in previous {
        if batch.unreachable.contains(&known.full_name) {
            batch.repositories.push(known);
            continue;
        }
        let Some(repo) = batch.repositories.iter_mut().find(|repo| {
            repo.full_name == known.full_name && repo.default_branch == known.default_branch
        }) else {
            continue;
        };
        for run in known.runs {
            if now - run.created_at >= query::RUN_WINDOW
                || repo.runs.iter().any(|seen| {
                    seen.workflow_id == run.workflow_id
                        && (seen.created_at, seen.id) >= (run.created_at, run.id)
                })
            {
                continue;
            }
            repo.runs.retain(|seen| seen.workflow_id != run.workflow_id);
            if run.state != InboxRunState::Passed {
                unsettled.push((repo.full_name.clone(), run.id));
            }
            repo.runs.push(run);
        }
    }
    unsettled
}

/// 读不到的运行不在结果里,沿用原来的状态。
async fn read_runs(app: AppHandle, runs: Vec<(String, u64)>) -> Vec<(u64, InboxRunState)> {
    #[derive(serde::Deserialize)]
    struct Run {
        status: String,
        conclusion: Option<String>,
    }
    run_core_operation(
        app.clone(),
        OperationKind::GitHubRead,
        "读取收件箱",
        move || {
            let (_binding, token) = github_require_token(&app)?;
            let client = build_client(&app)?;
            let read = |full_name: &str, id: u64| -> Result<Run, String> {
                let url = format!("{}/actions/runs/{id}", github_repo_api_url(full_name)?);
                let request = github_headers(client.get(url), Some(&token));
                github_json(READ_FAILURE, github_send(&app, READ_FAILURE, request)?)
            };
            Ok(runs
                .into_iter()
                .filter_map(|(full_name, id)| {
                    let run = read(&full_name, id).ok()?;
                    Some((
                        id,
                        query::run_state(&run.status, run.conclusion.as_deref())?,
                    ))
                })
                .collect())
        },
    )
    .await
    .unwrap_or_default()
}

/// 搜索结果用的是 GitHub 上的正式名字,换成工作区里的名字才能认出同一个条目。
fn use_workspace_names<T>(entries: &mut [InboxElsewhere<T>], repositories: &[InboxRepository]) {
    for entry in entries {
        if let Some(repo) = repositories.iter().find(|repo| {
            repo.canonical_name
                .eq_ignore_ascii_case(&entry.repo_full_name)
        }) {
            entry.repo_full_name.clone_from(&repo.full_name);
        }
    }
}

#[derive(Default)]
struct Batch {
    repositories: Vec<InboxRepository>,
    failures: Vec<InboxFailure>,
    /// 请求没有成功的仓库,与没有权限的仓库区分开。
    unreachable: Vec<String>,
}

impl Batch {
    fn merge(&mut self, other: Self) {
        self.repositories.extend(other.repositories);
        self.failures.extend(other.failures);
        self.unreachable.extend(other.unreachable);
    }
}

/// 所有仓库都没读到时返回错误,否则失败的仓库各自列出。
async fn read(app: AppHandle, names: Vec<String>) -> Result<Batch, String> {
    let batches: Vec<Vec<String>> = names.chunks(BATCH).map(<[String]>::to_vec).collect();
    let results: Vec<_> = stream::iter(batches.into_iter().map(|names| {
        let app = app.clone();
        async move {
            let request = app.clone();
            let own = names.clone();
            let result = run_core_operation(
                app,
                OperationKind::GitHubRead,
                "读取收件箱",
                move || Ok(read_batch(&own, &|body| send(&request, body))),
            )
            .await;
            (names, result)
        }
    }))
    .buffer_unordered(BATCH_CONCURRENCY)
    .collect()
    .await;
    let mut merged = Batch::default();
    for (names, result) in results {
        merged.merge(result.unwrap_or_else(|message| unreachable(&names, &message)));
    }
    if !names.is_empty() && merged.unreachable.len() == names.len() {
        return Err(merged.failures.swap_remove(0).message);
    }
    Ok(merged)
}

fn unreachable(names: &[String], message: &str) -> Batch {
    Batch {
        failures: names
            .iter()
            .map(|name| InboxFailure {
                repo_full_name: name.clone(),
                message: message.to_owned(),
            })
            .collect(),
        unreachable: names.to_vec(),
        ..Batch::default()
    }
}

type Send<'a> = &'a dyn Fn(Value) -> Result<query::Response, String>;

/// 查询过重时 GitHub 会整批失败,这时对半拆开重试。
fn read_batch(names: &[String], send: Send<'_>) -> Batch {
    let result = send(query::repositories_request(names))
        .and_then(|response| query::parse_repositories(names, response, now()));
    match result {
        Ok(parsed) => {
            let mut batch = Batch {
                repositories: parsed.repositories,
                failures: parsed.failures,
                unreachable: Vec::new(),
            };
            if names.len() > 1 {
                let retry: Vec<_> = parsed
                    .retry
                    .into_iter()
                    .map(|failure| failure.repo_full_name)
                    .collect();
                for part in retry.chunks(names.len().div_ceil(2)) {
                    batch.merge(read_batch(part, send));
                }
            } else {
                for failure in parsed.retry {
                    batch.unreachable.push(failure.repo_full_name.clone());
                    batch.failures.push(failure);
                }
            }
            batch
        }
        Err(message) if names.len() > 1 && may_be_too_heavy(&message) => {
            let (left, right) = names.split_at(names.len() / 2);
            let mut batch = read_batch(left, send);
            batch.merge(read_batch(right, send));
            batch
        }
        Err(message) => unreachable(names, &message),
    }
}

/// 网络、登录与限流问题拆开也不会好,只会多发请求。
fn may_be_too_heavy(message: &str) -> bool {
    !message.starts_with("github_") && !message.starts_with("GitHub 绑定已失效")
}

async fn read_personal(app: AppHandle) -> Result<query::Personal, String> {
    run_core_operation(
        app.clone(),
        OperationKind::GitHubRead,
        "读取收件箱",
        move || query::parse_personal(send(&app, query::personal_request())?),
    )
    .await
}

fn send(app: &AppHandle, body: Value) -> Result<query::Response, String> {
    let (_binding, token) = github_require_token(app)?;
    let client = build_client(app)?;
    let request = github_headers(client.post(GRAPHQL_URL).json(&body), Some(&token));
    github_json(READ_FAILURE, github_send(app, READ_FAILURE, request)?)
}

// ---- 定时刷新 ----

/// 持续刷新收件箱并分批检查远端,直到应用退出。窗口收进托盘时同样运行。
pub async fn inbox_watch(app: AppHandle) {
    let mut ticks = 0;
    loop {
        tokio::time::sleep(TICK).await;
        if app.is_shut_down() {
            return;
        }
        ticks += 1;
        // 后台失败不打扰:界面仍显示上次的结果和时间,下一轮再试。
        let _ = fetch_stale_repos(&app);
        if ticks % TICKS_PER_REFRESH == 0 {
            let _ = inbox_refresh(app.clone()).await;
            let _ = checkouts::sweep(app.clone()).await;
        }
    }
}

fn fetch_stale_repos(app: &AppHandle) -> Result<(), String> {
    let now = now_millis();
    let stale = {
        let mut fetched = app
            .inbox_runtime()
            .fetched
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let stale = stale_repos(visible_repos(app)?, &fetched, now);
        fetched.extend(stale.iter().map(|id| (id.clone(), now)));
        stale
    };
    for repo_id in stale {
        // 目录已删除等单个仓库的问题不影响其他仓库。
        let _ = workspace_enqueue_repo_refresh(
            app.clone(),
            RepoRefreshRequest {
                repo_id,
                mode: RepoRefreshMode::Remote,
                priority: RepoRefreshPriority::Low,
                force: false,
                detail_scope: RepoRefreshDetailScope::Auto,
                include_commits: true,
                include_branches: true,
                trigger: RepoRefreshTrigger::AutoSync,
            },
        );
    }
    Ok(())
}

/// 最久没有检查过的几个仓库。失败的也算检查过,否则会一直占住位置。
fn stale_repos(
    repos: Vec<CachedRepoSummary>,
    fetched: &HashMap<String, i64>,
    now: i64,
) -> Vec<String> {
    let mut stale: Vec<_> = repos
        .into_iter()
        .filter(|repo| repo.summary.remote_url.is_some())
        .map(|repo| {
            let attempted = fetched.get(&repo.summary.id).copied();
            let checked_at = repo.remote_checked_at.max(attempted).unwrap_or_default();
            (checked_at, repo.summary.id)
        })
        .filter(|(checked_at, _)| now - checked_at >= FETCH_AGE_MS)
        .collect();
    stale.sort();
    stale
        .into_iter()
        .take(FETCHES_PER_TICK)
        .map(|(_, id)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lilia_github_contracts::inbox::InboxRun;
    use serde_json::json;
    use std::cell::RefCell;

    fn repository(name: &str) -> Value {
        json!({
            "nameWithOwner": name, "viewerPermission": "ADMIN", "viewerCanAdminister": true,
            "defaultBranchRef": null,
            "pullRequests": { "totalCount": 0, "nodes": [] }, "issues": { "nodes": [] }
        })
    }

    /// 只要请求里有 `me/heavy` 就按 `fail` 回应的 GitHub。
    fn read_beside_heavy(fail: impl Fn(usize, Value) -> Result<Value, String>) -> Batch {
        let names = ["me/a", "me/b", "me/heavy", "me/c"].map(str::to_owned);
        let mut batch = read_batch(&names, &|body| {
            let variables = body["variables"].as_object().unwrap();
            let count = variables.len() / 2;
            let data = (0..count)
                .map(|index| {
                    let name = format!("me/{}", variables[&format!("n{index}")].as_str().unwrap());
                    (format!("r{index}"), repository(&name))
                })
                .collect::<serde_json::Map<_, _>>();
            let heavy = (0..count).find(|index| variables[&format!("n{index}")] == "heavy");
            let response = match heavy {
                Some(index) => fail(index, data.into())?,
                None => json!({ "data": data }),
            };
            Ok(serde_json::from_value(response).unwrap())
        });
        batch
            .repositories
            .sort_by(|a, b| a.full_name.cmp(&b.full_name));
        batch
    }

    #[test]
    fn a_batch_too_heavy_for_github_is_split_until_the_culprit_is_alone() {
        let refused =
            read_beside_heavy(|_, _| Err("读取收件箱失败：HTTP 502 Bad Gateway".to_owned()));
        let partial = read_beside_heavy(|index, data| {
            Ok(json!({ "data": data, "errors": [{
                "type": "RESOURCE_LIMITS_EXCEEDED", "message": "too heavy",
                "path": [format!("r{index}"), "pullRequests"]
            }] }))
        });
        let unattributed = read_beside_heavy(|_, data| {
            Ok(json!({ "data": data, "errors": [{ "message": "too heavy" }] }))
        });
        for batch in [refused, partial, unattributed] {
            assert_eq!(batch.unreachable, ["me/heavy"]);
            assert_eq!(batch.failures.len(), 1);
            assert_eq!(
                batch
                    .repositories
                    .iter()
                    .map(|repo| repo.full_name.as_str())
                    .collect::<Vec<_>>(),
                ["me/a", "me/b", "me/c"]
            );
        }
    }

    #[test]
    fn being_offline_costs_one_request() {
        let names: Vec<String> = (0..10).map(|index| format!("me/{index}")).collect();
        let requests = RefCell::new(0);
        let batch = read_batch(&names, &|_| {
            *requests.borrow_mut() += 1;
            Err("github_network_error：无法连接".to_owned())
        });
        assert_eq!(*requests.borrow(), 1);
        assert_eq!(batch.unreachable.len(), 10);
    }

    /// 每个运行:编号(同时是先后)、workflow、状态。
    fn with_runs(runs: &[(u64, u64, InboxRunState)]) -> InboxRepository {
        InboxRepository {
            full_name: "me/app".into(),
            canonical_name: "Me/App".into(),
            default_branch: "main".into(),
            viewer_can_write: true,
            viewer_can_administer: true,
            runs: runs
                .iter()
                .map(|(id, workflow_id, state)| InboxRun {
                    id: *id,
                    workflow_id: *workflow_id,
                    workflow_name: String::new(),
                    state: *state,
                    created_at: 1_000,
                    updated_at: 1_000,
                })
                .collect(),
            pull_requests: Vec::new(),
            issues: Vec::new(),
        }
    }

    #[test]
    fn the_newest_known_result_of_each_workflow_wins() {
        use InboxRunState::{Failed, Passed};
        let kept = |now: i64| {
            let mut batch = Batch {
                // 只看得到 1 号的新结果,以及 2、3 号较早的结果。
                repositories: vec![with_runs(&[(9, 1, Passed), (1, 2, Passed), (2, 3, Failed)])],
                ..Batch::default()
            };
            let previous = with_runs(&[
                (5, 1, Failed),
                (6, 2, Failed),
                (7, 3, Passed),
                (8, 4, Failed),
            ]);
            let unsettled = keep_known(&mut batch, vec![previous], now);
            let mut runs: Vec<_> = batch.repositories[0]
                .runs
                .iter()
                .map(|run| run.id)
                .collect();
            runs.sort_unstable();
            (
                runs,
                unsettled.into_iter().map(|(_, id)| id).collect::<Vec<_>>(),
            )
        };
        assert_eq!(kept(2_000), (vec![6, 7, 8, 9], vec![6, 8]));
        assert_eq!(kept(1_000 + query::RUN_WINDOW), (vec![1, 2, 9], vec![]));
    }

    #[test]
    fn search_results_are_matched_to_the_workspace_repository() {
        let mut found = ["me/APP", "team/lib"].map(|name| InboxElsewhere {
            repo_full_name: name.to_owned(),
            entry: (),
        });
        use_workspace_names(&mut found, &[with_runs(&[])]);
        assert_eq!(found[0].repo_full_name, "me/app");
        assert_eq!(found[1].repo_full_name, "team/lib");
    }

    #[test]
    fn a_repository_that_keeps_failing_does_not_hold_up_the_others() {
        let repos = || -> Vec<CachedRepoSummary> {
            (0..FETCHES_PER_TICK + 1)
                .map(|index| {
                    serde_json::from_value(json!({
                        "cachedAt": 0,
                        "remoteCheckedAt": index,
                        "summary": {
                            "id": index.to_string(), "name": "app", "path": "app",
                            "relativePath": "app", "remoteUrl": "https://example.com/app.git",
                            "ahead": 0, "behind": 0, "stagedCount": 0, "unstagedCount": 0,
                            "untrackedCount": 0, "conflictCount": 0,
                            "worktree": { "role": "main", "sharedRepoKey": "app" }
                        }
                    }))
                    .unwrap()
                })
                .collect()
        };
        let now = 2 * FETCH_AGE_MS;
        let first = stale_repos(repos(), &HashMap::new(), now);
        assert_eq!(first.len(), FETCHES_PER_TICK);
        let mut fetched: HashMap<_, _> = first.into_iter().map(|id| (id, now)).collect();
        assert_eq!(
            stale_repos(repos(), &fetched, now),
            [FETCHES_PER_TICK.to_string()]
        );
        fetched.insert(FETCHES_PER_TICK.to_string(), now);
        assert!(stale_repos(repos(), &fetched, now).is_empty());
    }
}
