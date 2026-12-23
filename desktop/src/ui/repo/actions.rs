//! Actions:运行、任务与日志,失败的可以重跑,进行中的可以取消。

use lilia_github_contracts::workspace::{
    GitHubWorkflowJob, GitHubWorkflowJobLog, GitHubWorkflowRun, GitHubWorkflowRunDetail,
};
use lilia_github_workspace::workspace::github;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{IntoView, Signal, computed, dynamic, each_virtual, resource, signal};

use super::super::kit::{self, Loaded, Record, Records, loaded};
use super::pulls::conclusion;
use crate::format::{now_seconds, parse_github_time, relative_github_time};
use crate::state::App;

const RERUN_WINDOW_SECONDS: i64 = 30 * 86_400;
const MAX_ATTEMPTS: u64 = 50;

pub fn view(app: App, full_name: String) -> impl IntoView {
    let list = {
        let full_name = full_name.clone();
        resource(
            move || app.refresh_tick.get(),
            move |tick| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    github::github_list_workflow_runs(context, full_name, Some(50), Some(tick > 0))
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    let items = computed(move || {
        list.with(|list| {
            list.and_then(Loaded::ok)
                .map(|runs| runs.iter().map(record).collect::<Vec<_>>())
                .unwrap_or_default()
        })
    });
    let query = signal(String::new());
    kit::master_detail(kit::MasterDetail {
        app,
        items,
        query,
        status: kit::list_status(list),
        retry: Box::new(move || list.refetch()),
        filter: ().into_any(),
        create: None,
        empty: (icons::PLAYER_PLAY, "没有运行记录"),
        detail: Box::new(move |key| {
            key.parse().map_or_else(
                |_| ().into_any(),
                |id| detail(app, full_name.clone(), id).into_any(),
            )
        }),
    })
}

fn record(run: &GitHubWorkflowRun) -> Record {
    let (label, tone, icon) = conclusion(&run.status, run.conclusion.as_deref());
    Record {
        key: run.id.to_string(),
        title: if run.display_title.is_empty() {
            run.name.clone()
        } else {
            run.display_title.clone()
        },
        detail: format!("{label} · {} · {}", run.name, run.branch),
        trailing: relative_github_time(&run.created_at),
        icon,
        tone,
    }
}

/// GitHub 只允许重跑 30 天内、未超过次数上限的失败运行。
fn can_rerun(run: &GitHubWorkflowRun, now: i64) -> bool {
    run.status == "completed"
        && matches!(
            run.conclusion.as_deref(),
            Some("failure" | "timed_out" | "action_required" | "startup_failure")
        )
        && run.run_attempt.unwrap_or(1) < MAX_ATTEMPTS
        && parse_github_time(&run.created_at)
            .is_some_and(|created| now - created <= RERUN_WINDOW_SECONDS)
}

fn can_cancel(run: &GitHubWorkflowRun) -> bool {
    matches!(run.status.as_str(), "queued" | "in_progress")
}

fn detail(app: App, full_name: String, run_id: u64) -> impl IntoView {
    let job = signal(None::<String>);
    let data = {
        let full_name = full_name.clone();
        resource(
            move || app.refresh_tick.get(),
            move |_| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    github::github_get_workflow_run_detail(context, full_name, run_id, Some(true))
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    loaded(data, move |detail: &GitHubWorkflowRunDetail| {
        let run = &detail.run;
        let url = run.html_url.clone();
        let (rerun, cancel) = (full_name.clone(), full_name.clone());
        let jobs: Vec<Record> = detail.jobs.iter().map(job_record).collect();
        // 先打开失败的任务,这是来看日志的主要原因。
        let first = detail
            .jobs
            .iter()
            .find(|job| job.conclusion.as_deref() == Some("failure"))
            .or(detail.jobs.first())
            .map(|job| job.id.to_string());
        let items = computed(move || jobs.clone());
        let current = computed(move || job.get().or_else(|| first.clone()));
        kit::fill().children((
            kit::bar().children((
                kit::heading(if run.display_title.is_empty() {
                    run.name.clone()
                } else {
                    run.display_title.clone()
                }),
                kit::spacer(),
                kit::action("在 GitHub 查看", icons::EXTERNAL_LINK)
                    .on_activate(move || app.open_url(url.clone())),
                can_cancel(run).then(|| {
                    kit::action("取消运行", icons::PLAYER_STOP)
                        .disabled(move || app.busy.with(Option::is_some))
                        .on_activate(move || {
                            let full_name = cancel.clone();
                            app.operate_github(
                                "取消运行",
                                move |context| {
                                    github::github_cancel_workflow_run(context, full_name, run_id)
                                },
                                |()| {},
                            );
                        })
                }),
                can_rerun(run, now_seconds()).then(|| {
                    kit::primary("重跑失败任务", icons::REFRESH)
                        .disabled(move || app.busy.with(Option::is_some))
                        .on_activate(move || {
                            let full_name = rerun.clone();
                            app.operate_github(
                                "重跑",
                                move |context| {
                                    github::github_rerun_failed_workflow_run(
                                        context, full_name, run_id,
                                    )
                                },
                                |()| {},
                            );
                        })
                }),
            )),
            kit::split(
                260.0,
                kit::records(Records {
                    items,
                    selected: job,
                    current,
                    empty: (icons::CLOCK, "任务还没有开始"),
                }),
                log_panel(app, full_name.clone(), current),
            ),
        ))
    })
}

fn job_record(job: &GitHubWorkflowJob) -> Record {
    let (label, tone, icon) = conclusion(&job.status, job.conclusion.as_deref());
    let step = job
        .steps
        .iter()
        .find(|step| step.conclusion.as_deref() == Some("failure"))
        .map(|step| format!("{label} · {}", step.name));
    Record {
        key: job.id.to_string(),
        title: job.name.clone(),
        detail: step.unwrap_or_else(|| label.to_owned()),
        trailing: String::new(),
        icon,
        tone,
    }
}

fn log_panel(
    app: App,
    full_name: String,
    current: nana_ui::runtime::view::Computed<Option<String>>,
) -> impl IntoView {
    dynamic(current, move |job: &Option<String>| {
        let Some(job_id) = job.as_deref().and_then(|job| job.parse::<u64>().ok()) else {
            return ().into_any();
        };
        let full_name = full_name.clone();
        let data = resource(
            || (),
            move |()| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    github::github_get_workflow_job_log(context, full_name, job_id, None)
                });
                async move { Loaded::new(request.await) }
            },
        );
        loaded(data, |log: &GitHubWorkflowJobLog| {
            let lines: Vec<(usize, String)> =
                log.content.lines().map(clean_line).enumerate().collect();
            if lines.is_empty() {
                return kit::empty(icons::TERMINAL_2, "没有日志", "");
            }
            let lines: Signal<Vec<(usize, String)>> = signal(lines);
            kit::inset(
                each_virtual(
                    lines,
                    |line: &(usize, String)| line.0,
                    20.0,
                    |(_, line)| {
                        let failed = line.starts_with("##[error]") || line.starts_with("Error:");
                        kit::code_line(line, failed)
                    },
                )
                .grow(),
            )
            .into_any()
        })
        .into_any()
    })
    .grow()
}

/// 去掉每行开头的 UTC 时间戳与终端颜色控制符,它们只会挤占内容。
fn clean_line(line: &str) -> String {
    let line = line.trim_start_matches('\u{feff}');
    let line = match line.split_once(' ') {
        Some((stamp, rest)) if stamp.len() > 20 && stamp.contains('T') && stamp.ends_with('Z') => {
            rest
        }
        _ => line,
    };
    let mut clean = String::with_capacity(line.len());
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' {
            for control in characters.by_ref() {
                if control.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            clean.push(character);
        }
    }
    clean
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_lines_lose_their_timestamp_and_color_codes_only() {
        assert_eq!(
            clean_line("2026-01-02T03:04:05.1234567Z \u{1b}[31merror\u{1b}[0m: 失败 at 12Z"),
            "error: 失败 at 12Z"
        );
        assert_eq!(clean_line("普通 一行"), "普通 一行");
    }

    #[test]
    fn only_recent_failures_below_the_attempt_limit_can_be_rerun() {
        let run = |conclusion: &str, attempt: u64| -> GitHubWorkflowRun {
            serde_json::from_value(serde_json::json!({
                "id": 1, "name": "CI", "displayTitle": "", "status": "completed",
                "conclusion": conclusion, "branch": "main", "event": "push", "htmlUrl": "",
                "createdAt": "2026-01-01T00:00:00Z", "updatedAt": "2026-01-01T00:00:00Z",
                "runAttempt": attempt
            }))
            .unwrap()
        };
        let created = parse_github_time("2026-01-01T00:00:00Z").unwrap();
        assert!(can_rerun(&run("failure", 1), created + 60));
        assert!(!can_rerun(&run("success", 1), created + 60));
        assert!(!can_rerun(&run("failure", 50), created + 60));
        assert!(!can_rerun(&run("failure", 1), created + 31 * 86_400));
    }
}
