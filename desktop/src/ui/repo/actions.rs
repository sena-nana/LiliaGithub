//! Actions:运行、任务与日志、依赖图、产物。失败的可以重跑,进行中的可以取消。

use std::sync::Arc;

use lilia_github_contracts::workspace::{
    GitHubAttachWorkflowArtifactAssetRequest, GitHubRelease, GitHubWorkflowArtifact,
    GitHubWorkflowArtifactEntry, GitHubWorkflowJob, GitHubWorkflowJobLog, GitHubWorkflowRun,
    GitHubWorkflowRunDetail, RepoFilePreview,
};
use lilia_github_workspace::workspace::github;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::diagram::Emphasis;
use nana_ui::runtime::diagram::typed::{Direction, StateDiagram, StateNode, StateTransition};
use nana_ui::runtime::view::{
    AnyView, Computed, IntoView, Signal, column, computed, dynamic, each, each_virtual, resource,
    segmented, segmented_option, signal, widget,
};
use nana_ui::runtime::{DiagramView, StatusTone};

use super::super::dialogs;
use super::super::kit::{self, Loaded, Record, Records, loaded};
use super::super::repositories::{menu_item, more_menu};
use super::files;
use super::pulls::conclusion;
use super::run_workflow;
use crate::format::{file_size, now_seconds, parse_github_time, relative_github_time};
use crate::state::App;
use crate::ui::inbox::{self, Context};
use crate::workflow_graph::{self, Node};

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
    let own_name = full_name.clone();
    kit::master_detail(kit::MasterDetail {
        app,
        review: None,
        items,
        query,
        status: kit::list_status(list),
        retry: Box::new(move || list.refetch()),
        filter: kit::action("运行工作流", icons::PLAYER_PLAY)
            .disabled(move || app.busy.with(Option::is_some))
            .on_activate(move || run_workflow::start(app, own_name.clone()))
            .into_any(),
        create: None,
        empty: (icons::PLAYER_PLAY, "没有运行记录"),
        detail: Box::new(move |key| {
            key.parse().map_or_else(
                |_| ().into_any(),
                |id| detail(app, full_name.clone(), id, None).into_any(),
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

fn has_failed(run: &GitHubWorkflowRun) -> bool {
    run.status == "completed"
        && matches!(
            run.conclusion.as_deref(),
            Some("failure" | "timed_out" | "startup_failure")
        )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Jobs,
    Graph,
    Artifacts,
}

pub fn detail(app: App, full_name: String, run_id: u64, context: Option<Context>) -> impl IntoView {
    let page = signal(Page::Jobs);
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
    inbox::loaded(context, data, move |detail: &GitHubWorkflowRunDetail| {
        let run = &detail.run;
        let url = run.html_url.clone();
        let (rerun, cancel) = (full_name.clone(), full_name.clone());
        let jobs: Vec<Record> = detail.jobs.iter().map(job_record).collect();
        let nodes = Arc::new(detail.workflow.as_ref().map_or_else(Vec::new, |workflow| {
            workflow_graph::graph(&workflow.content, &detail.jobs)
        }));
        let (has_graph, has_artifacts) = (!nodes.is_empty(), !detail.artifacts.is_empty());
        let handoff = has_failed(run).then(|| {
            let (full_name, detail) = (full_name.clone(), detail.clone());
            move || app.hand_off_failure(full_name.clone(), detail.clone())
        });
        // 收件箱里的失败以修好为目标,重跑退为次要操作。
        let (hand_off, hand_off_item) = if context.is_some() {
            (handoff, None)
        } else {
            (None, handoff)
        };
        let secondary = hand_off.is_some();
        let detail = Arc::new(detail.clone());
        let choice = move |value: Page, label: &'static str| {
            segmented_option(label)
                .selected(move || page.get() == value)
                .on_select(move || page.set(value))
        };
        let full_name = full_name.clone();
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
                context.map(Context::controls),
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
                    let button = if secondary {
                        kit::action("重跑失败任务", icons::REFRESH)
                    } else {
                        kit::primary("重跑失败任务", icons::REFRESH)
                    };
                    button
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
                hand_off.map(|hand_off| {
                    kit::primary("交给 LiliaCode", icons::SEND)
                        .disabled(move || app.busy.with(Option::is_some))
                        .on_activate(hand_off)
                }),
                more_menu().children((
                    hand_off_item.map(|hand_off| menu_item("交给 LiliaCode 修复", false, hand_off)),
                    menu_item("在 GitHub 查看", false, move || {
                        app.open_url(url.clone())
                    }),
                )),
            )),
            (has_graph || has_artifacts).then(|| {
                kit::bar().children(segmented().children((
                    choice(Page::Jobs, "任务"),
                    has_graph.then(|| choice(Page::Graph, "流程图")),
                    has_artifacts.then(|| choice(Page::Artifacts, "产物")),
                )))
            }),
            dynamic(page, move |page: &Page| -> AnyView {
                match page {
                    Page::Graph if has_graph => workflow_diagram(&nodes, &detail.jobs),
                    Page::Artifacts if has_artifacts => {
                        artifacts(app, full_name.clone(), run_id, &detail.artifacts).into_any()
                    }
                    _ => kit::split(
                        260.0,
                        kit::records(Records {
                            items,
                            selected: job,
                            current,
                            empty: (icons::CLOCK, "任务还没有开始"),
                        }),
                        log_panel(app, full_name.clone(), Arc::clone(&detail), current),
                    )
                    .into_any(),
                }
            })
            .grow(),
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
    detail: Arc<GitHubWorkflowRunDetail>,
    current: Computed<Option<String>>,
) -> impl IntoView {
    dynamic(current, move |job: &Option<String>| {
        let Some(job_id) = job.as_deref().and_then(|job| job.parse::<u64>().ok()) else {
            return ().into_any();
        };
        // 已完成的运行里,单个任务可以重跑,依赖它的任务会一起重跑。
        let rerun = detail
            .jobs
            .iter()
            .find(|job| job.id == job_id)
            .filter(|_| detail.run.status == "completed")
            .map(|job| {
                let (name, full_name) = (job.name.clone(), full_name.clone());
                kit::bar().children((
                    kit::meta(name),
                    kit::spacer(),
                    kit::action("重跑这个任务", icons::REFRESH)
                        .disabled(move || app.busy.with(Option::is_some))
                        .on_activate(move || {
                            let full_name = full_name.clone();
                            app.operate_github(
                                "重跑",
                                move |context| {
                                    github::github_rerun_workflow_job(context, full_name, job_id)
                                },
                                |()| {},
                            );
                        }),
                ))
            });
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
        let log = loaded(data, |log: &GitHubWorkflowJobLog| {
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
        });
        kit::fill().children((rerun, log)).into_any()
    })
    .grow()
}

// ---- 流程图 ----

fn workflow_diagram(nodes: &[Node], jobs: &[GitHubWorkflowJob]) -> AnyView {
    let mut diagram = StateDiagram::new(Direction::LR);
    let mut emphasis = Emphasis::new();
    for node in nodes {
        let results: Vec<_> = jobs
            .iter()
            .filter(|job| node.jobs.contains(&job.id))
            .map(|job| conclusion(&job.status, job.conclusion.as_deref()))
            .collect();
        // 多个任务时先说最需要注意的那个。
        let result = results
            .iter()
            .find(|(_, tone, _)| *tone == StatusTone::Danger)
            .or_else(|| {
                results
                    .iter()
                    .find(|(_, tone, _)| *tone == StatusTone::Info)
            })
            .or(results.first());
        if result.is_some_and(|(_, tone, _)| *tone == StatusTone::Danger) {
            emphasis = emphasis.node(node.key.clone());
        }
        let label = match (result, results.len()) {
            (Some((label, ..)), 1) => format!("{} · {label}", node.name),
            (Some((label, ..)), count) => format!("{} · {label} · {count} 个任务", node.name),
            (None, _) => node.name.clone(),
        };
        diagram = diagram.state(StateNode::new(node.key.clone()).label(label));
    }
    for node in nodes {
        for need in &node.needs {
            if nodes.iter().any(|other| other.key == *need) {
                diagram = diagram.transition(StateTransition::new(need.clone(), node.key.clone()));
            }
        }
    }
    match DiagramView::state(diagram) {
        Ok(view) => kit::scroll(widget(view.emphasis(emphasis).label("流程图"))).into_any(),
        Err(_) => kit::empty(icons::SITEMAP, "流程太复杂,无法画成图", ""),
    }
}

// ---- 产物 ----

fn artifacts(
    app: App,
    full_name: String,
    run_id: u64,
    artifacts: &[GitHubWorkflowArtifact],
) -> impl IntoView + use<> {
    let selected = signal(None::<String>);
    let records: Vec<Record> = artifacts
        .iter()
        .map(|artifact| Record {
            key: artifact.id.to_string(),
            title: artifact.name.clone(),
            detail: file_size(artifact.size_in_bytes),
            trailing: if artifact.expired { "已过期" } else { "" }.to_owned(),
            icon: icons::PACKAGE,
            tone: StatusTone::Neutral,
        })
        .collect();
    let all = artifacts.to_vec();
    let first = all
        .iter()
        .find(|artifact| !artifact.expired)
        .or(all.first())
        .map(|artifact| artifact.id.to_string());
    let items = computed(move || records.clone());
    let current = computed(move || selected.get().or_else(|| first.clone()));
    kit::split(
        260.0,
        kit::records(Records {
            items,
            selected,
            current,
            empty: (icons::PACKAGE, "没有产物"),
        }),
        dynamic(current, move |id: &Option<String>| {
            let artifact = all
                .iter()
                .find(|artifact| Some(artifact.id.to_string()) == *id);
            match artifact {
                None => ().into_any(),
                Some(artifact) if artifact.expired => {
                    kit::empty(icons::PACKAGE, "产物已过期,GitHub 不再保留", "")
                }
                Some(artifact) => {
                    artifact_files(app, full_name.clone(), run_id, artifact.clone()).into_any()
                }
            }
        })
        .grow(),
    )
}

fn artifact_files(
    app: App,
    full_name: String,
    run_id: u64,
    artifact: GitHubWorkflowArtifact,
) -> impl IntoView {
    let artifact_id = artifact.id;
    let data = {
        let full_name = full_name.clone();
        resource(
            || (),
            move |()| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    github::github_list_workflow_artifact_files(context, full_name, artifact_id)
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    loaded(data, move |entries: &Vec<GitHubWorkflowArtifactEntry>| {
        let files: Vec<_> = entries
            .iter()
            .filter(|entry| entry.kind == "file")
            .cloned()
            .collect();
        if files.is_empty() {
            return kit::empty(icons::PACKAGE, "产物里没有文件", "");
        }
        let files = computed(move || files.clone());
        let (full_name, artifact) = (full_name.clone(), artifact.clone());
        kit::scroll(
            each(
                files,
                |file: &GitHubWorkflowArtifactEntry| file.path.clone(),
                move |file: GitHubWorkflowArtifactEntry| {
                    let (full_name, artifact) = (full_name.clone(), artifact.clone());
                    let path = file.path.clone();
                    kit::record(&Record {
                        key: file.path,
                        title: path.clone(),
                        detail: file_size(file.size),
                        trailing: String::new(),
                        icon: icons::FILE,
                        tone: StatusTone::Neutral,
                    })
                    .on_activate(move || {
                        let (full_name, artifact, path) =
                            (full_name.clone(), artifact.clone(), path.clone());
                        app.present(move |app| {
                            artifact_file(app, full_name.clone(), run_id, &artifact, path.clone())
                        });
                    })
                },
            )
            .gap(2),
        )
        .into_any()
    })
}

fn artifact_file(
    app: App,
    full_name: String,
    run_id: u64,
    artifact: &GitHubWorkflowArtifact,
    path: String,
) -> impl IntoView + use<> {
    let artifact_id = artifact.id;
    let data = {
        let (full_name, path) = (full_name.clone(), path.clone());
        resource(
            || (),
            move |()| {
                let (full_name, path) = (full_name.clone(), path.clone());
                let request = app.call(move |context| {
                    github::github_get_workflow_artifact_file_preview(
                        context,
                        full_name,
                        artifact_id,
                        path,
                    )
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    let attach = GitHubAttachWorkflowArtifactAssetRequest {
        run_id,
        artifact_id,
        artifact_name: Some(artifact.name.clone()),
        artifact_path: path.clone(),
        release_id: 0,
        expected_tag_name: String::new(),
        label: None,
    };
    dialogs::panel(
        app,
        path,
        loaded(data, move |file: &RepoFilePreview| {
            column()
                .height(kit::px(420.0))
                .children(files::content(app, file))
        }),
        kit::action("附加到草稿 Release…", icons::TAG)
            .disabled(move || app.busy.with(Option::is_some))
            .on_activate(move || app.attach_artifact(full_name.clone(), attach.clone())),
    )
}

impl App {
    /// 选一个草稿 Release,把产物里的文件传成它的附件。
    fn attach_artifact(self, full_name: String, request: GitHubAttachWorkflowArtifactAssetRequest) {
        let name = full_name.clone();
        self.operate_github(
            "读取 Release",
            move |context| async move {
                let releases = github::github_list_releases(context, name, None).await?;
                let open: Vec<_> = releases
                    .into_iter()
                    .filter(|release| release.draft && !release.immutable)
                    .collect();
                if open.is_empty() {
                    return Err("先新建一个草稿 Release,再附加产物".to_owned());
                }
                Ok(open)
            },
            move |releases: Vec<GitHubRelease>| {
                self.present(move |app| {
                    choose_release(app, full_name.clone(), request.clone(), releases.clone())
                });
            },
        );
    }
}

fn choose_release(
    app: App,
    full_name: String,
    request: GitHubAttachWorkflowArtifactAssetRequest,
    releases: Vec<GitHubRelease>,
) -> impl IntoView {
    let chosen = signal(
        releases
            .first()
            .map(|release| Arc::<str>::from(release.id.to_string())),
    );
    let options = releases
        .iter()
        .map(|release| (release.id.to_string(), release.tag_name.clone()))
        .collect();
    dialogs::form(
        app,
        "附加到草稿 Release",
        (
            kit::facts([request.artifact_path.clone()]),
            dialogs::choice("Release", options, chosen),
        ),
        "上传",
        move || chosen.with(Option::is_some),
        move || {
            let id = dialogs::chosen(chosen);
            let Some(release) = releases
                .iter()
                .find(|release| Some(release.id.to_string()) == id)
            else {
                return;
            };
            let full_name = full_name.clone();
            let request = GitHubAttachWorkflowArtifactAssetRequest {
                release_id: release.id,
                expected_tag_name: release.tag_name.clone(),
                ..request.clone()
            };
            app.operate_github(
                "上传附件",
                move |context| {
                    github::github_attach_workflow_artifact_asset(context, full_name, request)
                },
                move |asset| {
                    app.overlay.set(None);
                    app.notify(StatusTone::Success, "附件已上传", asset.name);
                },
            );
        },
    )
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
