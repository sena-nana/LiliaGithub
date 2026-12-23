//! 把审查意见或失败的运行交给 LiliaCode:整理任务内容(纯函数),再投递并等待回执。

use std::time::Duration;

use lilia_github_contracts::code_review::GitHubPullRequestCodeReviewDetail;
use lilia_github_contracts::workspace::{
    GitHubPullRequest, GitHubWorkflowJob, GitHubWorkflowRun, GitHubWorkflowRunDetail,
    LiliaCodePullRequestHandoffContext, LiliaCodeTaskHandoff, LiliaCodeTaskHandoffRepository,
    LiliaCodeTaskHandoffSource, LiliaCodeTaskHandoffStatus, LiliaCodeWorkflowHandoffContext,
    RepoSummary,
};
use lilia_github_workspace::runtime::WorkspaceContext;
use lilia_github_workspace::workspace::{code_review, github, system};
use nana_ui::runtime::StatusTone;

use crate::format::{github_time, now_seconds};
use crate::state::App;

const EXCERPT_LINES: usize = 8;
const LINE_LIMIT: usize = 500;
const SUMMARY_LIMIT: usize = 12_000;
const RECEIPT_ATTEMPTS: usize = 4;
const RECEIPT_INTERVAL: Duration = Duration::from_millis(250);

// ---- 任务内容 ----

fn task(
    title: String,
    kind: &str,
    worktree: &RepoSummary,
    full_name: &str,
    source: (String, String),
    problem: String,
    criteria: [&str; 3],
) -> LiliaCodeTaskHandoff {
    let now = now_seconds();
    let (route, object_url) = source;
    LiliaCodeTaskHandoff {
        protocol: "lilia-code-task-handoff".to_owned(),
        version: 1,
        id: format!("github-{now:x}-{:x}", unique()),
        created_at: github_time(now),
        title,
        kind: kind.to_owned(),
        repository: LiliaCodeTaskHandoffRepository {
            full_name: full_name.to_owned(),
            worktree_path: worktree.path.clone(),
            branch: worktree.current_branch.clone().unwrap_or_default(),
            remote_url: worktree
                .canonical_remote_url
                .clone()
                .or_else(|| worktree.remote_url.clone()),
        },
        source: LiliaCodeTaskHandoffSource {
            application: "LiliaGithub".to_owned(),
            route,
            object_url: Some(object_url),
        },
        problem,
        related_files: Vec::new(),
        log_summary: None,
        acceptance_criteria: criteria.map(str::to_owned).to_vec(),
        pull_request: None,
        workflow: None,
    }
}

fn unique() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.subsec_nanos())
}

/// 还没处理的审查意见:要求修改的审查正文,以及每个未解决讨论的第一条评论。
pub fn review_requirements(review: &GitHubPullRequestCodeReviewDetail) -> Vec<String> {
    let requested = review
        .reviews
        .iter()
        .filter(|review| review.state.eq_ignore_ascii_case("changes_requested"))
        .filter_map(|review| Some((review.author.as_str(), review.body.as_deref()?.trim())))
        .filter(|(_, body)| !body.is_empty())
        .map(|(author, body)| format!("{author}: {body}"));
    let threads = review
        .threads
        .iter()
        .filter(|thread| !thread.is_resolved)
        .filter_map(|thread| {
            let comment = thread.comments.first()?;
            Some(format!("{}: {}", thread.path, comment.body.trim()))
        });
    requested.chain(threads).collect()
}

fn review_task(
    full_name: &str,
    pull: &GitHubPullRequest,
    review: &GitHubPullRequestCodeReviewDetail,
    worktree: &RepoSummary,
) -> Option<LiliaCodeTaskHandoff> {
    let requirements = review_requirements(review);
    if requirements.is_empty() {
        return None;
    }
    let mut handoff = task(
        format!("处理 PR #{} 审查意见", pull.number),
        "pullRequestReview",
        worktree,
        full_name,
        (
            format!("/repos/{full_name}/pulls/{}", pull.number),
            pull.html_url.clone(),
        ),
        requirements.join("\n"),
        [
            "逐项处理审查要求并保留可验证的修改",
            "运行与改动范围匹配的测试或检查",
            "确认分支可用于继续 Pull Request review",
        ],
    );
    handoff.related_files = review
        .files
        .iter()
        .map(|file| file.filename.clone())
        .collect();
    handoff.pull_request = Some(LiliaCodePullRequestHandoffContext {
        number: pull.number,
        base_branch: pull.base_branch.clone(),
        head_branch: pull.head_branch.clone(),
        base_sha: Some(review.base_sha.clone()),
        head_sha: Some(review.head_sha.clone()),
        review_requirements: requirements,
    });
    Some(handoff)
}

fn failure_task(
    full_name: &str,
    run: &GitHubWorkflowRun,
    summary: String,
    worktree: &RepoSummary,
) -> LiliaCodeTaskHandoff {
    let mut handoff = task(
        format!("修复 {} 失败", run.name),
        "workflowFailure",
        worktree,
        full_name,
        (
            format!("/repos/{full_name}/actions/runs/{}", run.id),
            run.html_url.clone(),
        ),
        format!(
            "Workflow {} 的 run #{} 失败，需要定位根因并修复。",
            run.name,
            run.run_number.unwrap_or(run.id)
        ),
        [
            "定位失败的根本原因而不是绕过检查",
            "修复后运行对应的本地验证",
            "保留能证明原失败已消失的结果",
        ],
    );
    handoff.log_summary = Some(summary);
    handoff.workflow = Some(LiliaCodeWorkflowHandoffContext {
        run_id: run.id,
        run_url: run.html_url.clone(),
        workflow_name: run.name.clone(),
    });
    handoff
}

fn failed(conclusion: Option<&str>) -> bool {
    matches!(
        conclusion,
        Some("failure" | "timed_out" | "startup_failure" | "action_required")
    )
}

/// 失败任务与日志摘录。所有日志都读不到时没有诊断价值,返回错误。
fn failure_summary(
    run: &GitHubWorkflowRun,
    logs: &[(&GitHubWorkflowJob, Result<String, String>)],
) -> Result<String, String> {
    let mut lines = vec![format!(
        "Run 结论：{}",
        run.conclusion.as_deref().unwrap_or(&run.status)
    )];
    if logs.is_empty() {
        lines.push("GitHub 未提供失败 job，Workflow 可能在 job 启动前失败。".to_owned());
    } else if let Some(error) = logs
        .iter()
        .all(|(_, log)| log.is_err())
        .then(|| logs[0].1.as_ref().err())
        .flatten()
    {
        return Err(format!("读取失败日志:{error}"));
    }
    for (job, log) in logs {
        lines.push(format!("\n失败 job：{}", job.name));
        let steps: Vec<_> = job
            .steps
            .iter()
            .filter(|step| failed(step.conclusion.as_deref()))
            .map(|step| step.name.as_str())
            .collect();
        if !steps.is_empty() {
            lines.push(format!("失败 step：{}", steps.join("；")));
        }
        match log {
            Ok(log) => {
                lines.push("日志摘录：".to_owned());
                lines.extend(excerpt(log));
            }
            Err(error) => lines.push(format!("日志未能读取：{error}")),
        }
    }
    Ok(clip(&lines.join("\n"), SUMMARY_LIMIT))
}

/// 优先取报错行,没有报错行时取结尾。
fn excerpt(log: &str) -> Vec<String> {
    let lines: Vec<&str> = log
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect();
    let errors: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| {
            let line = line.to_lowercase();
            ["error", "failed", "panicked", "exception"]
                .iter()
                .any(|marker| line.contains(marker))
        })
        .take(EXCERPT_LINES)
        .collect();
    let chosen = if errors.is_empty() {
        &lines[lines.len().saturating_sub(EXCERPT_LINES)..]
    } else {
        &errors[..]
    };
    chosen.iter().map(|line| clip(line, LINE_LIMIT)).collect()
}

fn clip(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

// ---- 投递 ----

async fn deliver(
    context: WorkspaceContext,
    handoff: LiliaCodeTaskHandoff,
) -> Result<LiliaCodeTaskHandoffStatus, String> {
    let mut status = system::lilia_code_create_task_handoff(context.clone(), handoff).await?;
    for _ in 0..RECEIPT_ATTEMPTS {
        if status.status != "pending" {
            break;
        }
        tokio::time::sleep(RECEIPT_INTERVAL).await;
        status = system::lilia_code_get_task_handoff_status(context.clone(), status.handoff_id)?;
    }
    let reason = |fallback: &str| {
        status
            .error
            .clone()
            .filter(|error| !error.trim().is_empty())
            .unwrap_or_else(|| fallback.to_owned())
    };
    match status.status.as_str() {
        "incompatible" => Err(reason("当前 LiliaCode 版本不支持这类任务")),
        "failed" => Err(reason("LiliaCode 未能接收任务")),
        _ => Ok(status),
    }
}

impl App {
    /// 检出了指定分支的本地工作树。LiliaCode 需要在真实目录里工作。
    fn worktree_on(self, full_name: &str, branch: &str) -> Option<RepoSummary> {
        let found = self.repos.with_untracked(|repos| {
            repos
                .iter()
                .find(|repo| {
                    repo.current_branch.as_deref() == Some(branch)
                        && repo
                            .github_full_name
                            .as_deref()
                            .is_some_and(|name| name.eq_ignore_ascii_case(full_name))
                })
                .cloned()
        });
        if found.is_none() {
            self.notify(
                StatusTone::Warning,
                "没有可用的本地目录",
                format!("先在本地仓库切换到 {branch},再交给 LiliaCode。"),
            );
        }
        found
    }

    pub fn hand_off_review(self, full_name: String, pull: GitHubPullRequest) {
        let Some(worktree) = self.worktree_on(&full_name, &pull.head_branch) else {
            return;
        };
        self.operate_github(
            "任务交接",
            move |context| async move {
                let review = code_review::github_get_pull_request_code_review(
                    context.clone(),
                    full_name.clone(),
                    pull.number,
                )
                .await?;
                let handoff = review_task(&full_name, &pull, &review, &worktree)
                    .ok_or("没有未处理的审查意见")?;
                deliver(context, handoff).await
            },
            move |status| self.handed_off(status),
        );
    }

    pub fn hand_off_failure(self, full_name: String, detail: GitHubWorkflowRunDetail) {
        let Some(worktree) = self.worktree_on(&full_name, &detail.run.branch) else {
            return;
        };
        self.operate_github(
            "任务交接",
            move |context| async move {
                let mut logs = Vec::new();
                for job in detail
                    .jobs
                    .iter()
                    .filter(|job| failed(job.conclusion.as_deref()))
                {
                    let log = github::github_get_workflow_job_log(
                        context.clone(),
                        full_name.clone(),
                        job.id,
                        None,
                    )
                    .await;
                    logs.push((job, log.map(|log| log.content)));
                }
                let summary = failure_summary(&detail.run, &logs)?;
                let handoff = failure_task(&full_name, &detail.run, summary, &worktree);
                deliver(context, handoff).await
            },
            move |status| self.handed_off(status),
        );
    }

    fn handed_off(self, status: LiliaCodeTaskHandoffStatus) {
        self.reload_inbox_state();
        if status.status != "accepted" {
            self.notify(StatusTone::Info, "已交给 LiliaCode", "正在等待它接收。");
            return;
        }
        let id = status.handoff_id;
        self.confirm(
            "LiliaCode 已接收任务",
            "可以在 LiliaCode 中查看进展。",
            "打开任务",
            false,
            move || {
                let id = id.clone();
                self.operate_github(
                    "打开任务",
                    move |context| system::lilia_code_open_task_handoff_result(context, id),
                    |_| {},
                );
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn requirements_cover_open_threads_and_requested_changes_only() {
        let comment = |body: &str| json!({ "id": "C", "author": "a", "body": body, "createdAt": "", "updatedAt": "", "htmlUrl": "" });
        let review: GitHubPullRequestCodeReviewDetail = serde_json::from_value(json!({
            "files": [],
            "reviews": [
                { "id": 1, "author": "lin", "state": "CHANGES_REQUESTED", "body": "补测试" },
                { "id": 2, "author": "lin", "state": "APPROVED", "body": "很好" },
                { "id": 3, "author": "lin", "state": "CHANGES_REQUESTED", "body": "" }
            ],
            "threads": [
                { "id": "T1", "isResolved": false, "path": "a.rs", "comments": [comment("改名"), comment("好")] },
                { "id": "T2", "isResolved": true, "path": "b.rs", "comments": [comment("已处理")] }
            ],
            "baseBranch": "main", "baseSha": "b", "headSha": "h",
            "branchProtection": { "available": true, "protected": false }
        }))
        .unwrap();
        assert_eq!(review_requirements(&review), ["lin: 补测试", "a.rs: 改名"]);
    }

    #[test]
    fn excerpts_prefer_error_lines_and_fall_back_to_the_tail() {
        let noisy = (0..50).map(|n| format!("step {n}")).collect::<Vec<_>>();
        assert_eq!(
            excerpt(&format!("{}\nerror: 坏了\n完成", noisy.join("\n"))),
            ["error: 坏了"]
        );
        let tail = excerpt(&noisy.join("\n"));
        assert_eq!(tail.len(), EXCERPT_LINES);
        assert_eq!(tail.last().map(String::as_str), Some("step 49"));
    }
}
