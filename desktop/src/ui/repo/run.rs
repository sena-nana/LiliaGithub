//! 运行:项目的启动命令、输出与历史。

use std::time::Duration;

use lilia_github_contracts::workspace::{
    ProjectLaunchCandidate, ProjectLaunchConfig, ProjectLaunchHistoryEntry, ProjectLaunchLog,
    ProjectLaunchState,
};
use lilia_github_workspace::workspace::launch;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{
    IntoView, Signal, column, computed, dynamic, each_virtual, icon_button, resource, signal,
    spawn_local, text_input, when, widget,
};

use super::super::dialogs;
use super::super::kit::{self, Loaded, Record, loaded};
use crate::format::{duration, relative_time};
use crate::state::App;

const LOG_LIMIT: usize = 4_000;

struct Setup {
    config: Option<ProjectLaunchConfig>,
    candidates: Vec<ProjectLaunchCandidate>,
}

pub fn view(app: App) -> impl IntoView {
    let Some(id) = app.local_id() else {
        return ().into_any();
    };
    let source = id.clone();
    let data = resource(
        move || source.clone(),
        move |id| async move {
            Loaded::new(
                app.call_sync(move |context| {
                    Ok(Setup {
                        config: launch::repo_get_launch_config(context.clone(), id.clone())?,
                        candidates: launch::repo_list_launch_candidates(context, id)?,
                    })
                })
                .await,
            )
        },
    );
    loaded(data, move |setup: &Setup| {
        let command = signal(
            setup
                .config
                .as_ref()
                .map(|config| config.command.clone())
                .or_else(|| {
                    setup
                        .candidates
                        .first()
                        .map(|candidate| candidate.command.clone())
                })
                .unwrap_or_default(),
        );
        let directory = signal(
            setup
                .config
                .as_ref()
                .and_then(|config| config.cwd.clone())
                .or_else(|| {
                    setup
                        .candidates
                        .first()
                        .and_then(|candidate| candidate.cwd.clone())
                })
                .unwrap_or_default(),
        );
        kit::fill().children((
            controls(app, id.clone(), command, directory),
            suggestions(setup.candidates.clone(), command, directory),
            output(app, id.clone()),
        ))
    })
    .into_any()
}

fn state_of(app: App, id: &str) -> ProjectLaunchState {
    app.launch_status.with(|all| {
        all.get(id)
            .map_or(ProjectLaunchState::Idle, |status| status.state)
    })
}

fn controls(
    app: App,
    id: String,
    command: Signal<String>,
    directory: Signal<String>,
) -> impl IntoView {
    let (status_id, history_id) = (id.clone(), id.clone());
    let running = computed({
        let id = id.clone();
        move || state_of(app, &id) == ProjectLaunchState::Running
    });
    let status = computed(move || {
        app.launch_status.with(|all| {
            let Some(status) = all.get(&status_id) else {
                return (String::new(), StatusTone::Neutral);
            };
            match status.state {
                ProjectLaunchState::Idle => (String::new(), StatusTone::Neutral),
                ProjectLaunchState::Running => ("运行中".to_owned(), StatusTone::Success),
                ProjectLaunchState::Exited => match status.exit_code {
                    Some(0) | None => ("已结束".to_owned(), StatusTone::Neutral),
                    Some(code) => (format!("异常退出({code})"), StatusTone::Danger),
                },
                ProjectLaunchState::Error => (
                    status
                        .error
                        .clone()
                        .unwrap_or_else(|| "无法启动".to_owned()),
                    StatusTone::Danger,
                ),
            }
        })
    });
    kit::bar().children((
        text_input()
            .label(Some(std::sync::Arc::from("启动命令")))
            .placeholder("启动命令,例如 npm run dev")
            .disabled(running)
            .flex_grow(Some(1.0))
            .model(command),
        text_input()
            .label(Some(std::sync::Arc::from("目录")))
            .placeholder("仓库根目录")
            .disabled(running)
            .width(kit::px(200.0))
            .model(directory),
        when(
            move || status.with(|status| !status.0.is_empty()),
            move || {
                nana_ui::runtime::view::status_badge(move || {
                    std::sync::Arc::<str>::from(status.get().0)
                })
                .tone(move || status.get().1)
            },
        ),
        icon_button(icons::HISTORY, "运行历史").on_activate(move || {
            let id = history_id.clone();
            app.present(move |app| {
                dialogs::panel(
                    app,
                    "运行历史",
                    history(app, id.clone(), command, directory),
                    (),
                )
            });
        }),
        dynamic(running, move |running: &bool| {
            let id = id.clone();
            if *running {
                kit::action("停止", icons::PLAYER_STOP)
                    .on_activate(move || app.stop_launch(id.clone()))
                    .into_any()
            } else {
                kit::primary("启动", icons::PLAYER_PLAY)
                    .disabled(move || {
                        command.with(|command| command.trim().is_empty())
                            || app.busy.with(Option::is_some)
                    })
                    .on_activate(move || {
                        app.start_launch(
                            id.clone(),
                            command.get_untracked().trim().to_owned(),
                            directory.get_untracked().trim().to_owned(),
                        );
                    })
                    .into_any()
            }
        }),
    ))
}

/// 过去的运行。选中一条会把它的命令填回输入框。
fn history(
    app: App,
    id: String,
    command: Signal<String>,
    directory: Signal<String>,
) -> impl IntoView {
    let data = resource(
        || (),
        move |()| {
            let id = id.clone();
            async move {
                Loaded::new(
                    app.call_sync(move |context| launch::repo_list_launch_history(context, id))
                        .await,
                )
            }
        },
    );
    column().height(kit::px(360.0)).children(loaded(
        data,
        move |entries: &Vec<ProjectLaunchHistoryEntry>| {
            if entries.is_empty() {
                return kit::empty(icons::HISTORY, "还没有运行过", "");
            }
            let rows: Vec<_> = entries
                .iter()
                .cloned()
                .map(|entry| {
                    kit::record(&history_record(&entry)).on_activate(move || {
                        if state_of(app, &entry.repo_id) != ProjectLaunchState::Running {
                            command.set(entry.command.clone());
                            directory.set(entry.cwd.clone().unwrap_or_default());
                        }
                        app.overlay.set(None);
                    })
                })
                .collect();
            kit::scroll(column().gap(2).children(rows)).into_any()
        },
    ))
}

fn history_record(entry: &ProjectLaunchHistoryEntry) -> Record {
    let (result, icon, tone) = match (entry.state, entry.exit_code) {
        (ProjectLaunchState::Running, _) => {
            ("运行中".to_owned(), icons::LOADER_2, StatusTone::Info)
        }
        (ProjectLaunchState::Error, _) => (
            entry.error.clone().unwrap_or_else(|| "无法启动".to_owned()),
            icons::CIRCLE_X,
            StatusTone::Danger,
        ),
        (_, Some(code)) if code != 0 => (
            format!("异常退出({code})"),
            icons::CIRCLE_X,
            StatusTone::Danger,
        ),
        _ => (
            "已结束".to_owned(),
            icons::CIRCLE_CHECK,
            StatusTone::Neutral,
        ),
    };
    let elapsed = entry
        .finished_at
        .map(|finished| duration(finished - entry.started_at));
    let detail: Vec<_> = [
        Some(result),
        elapsed,
        entry.cwd.clone(),
        entry.last_output.clone(),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.trim().is_empty())
    .collect();
    Record {
        key: entry.id.clone(),
        title: entry.command.clone(),
        detail: detail.join(" · "),
        // 运行历史以毫秒记录。
        trailing: relative_time(entry.started_at / 1_000),
        icon,
        tone,
    }
}

fn suggestions(
    candidates: Vec<ProjectLaunchCandidate>,
    command: Signal<String>,
    directory: Signal<String>,
) -> impl IntoView {
    let candidates: Vec<_> = candidates.into_iter().take(8).collect();
    if candidates.len() < 2 {
        return ().into_any();
    }
    widget(
        nana_ui::runtime::Stack::row(0.0)
            .gap_step(nana_ui::core::SpacingStep::Xs)
            .wrap(true)
            .padding_step(
                nana_ui::core::SpacingStep::Lg,
                nana_ui::core::SpacingStep::Xxs,
            ),
    )
    .with(|children| {
        for candidate in candidates {
            let (own, target) = (candidate.command.clone(), candidate.command);
            let cwd = candidate.cwd.unwrap_or_default();
            children.add(
                nana_ui::runtime::view::chip(candidate.label)
                    .bind(move |chip| chip.selected = command.with(|command| *command == own))
                    .on(move |_: &nana_ui::runtime::Activate| {
                        command.set(target.clone());
                        directory.set(cwd.clone());
                    }),
            );
        }
    })
    .into_any()
}

fn output(app: App, id: String) -> impl IntoView {
    let lines = signal(Vec::<ProjectLaunchLog>::new());
    // 进程运行时持续取新输出;结束后再取一次,补上最后几行。
    let reader = id.clone();
    spawn_local(async move {
        let mut since = None;
        let request = reader.clone();
        if let Ok(status) = app
            .call_sync(move |context| launch::repo_get_launch_status(context, request))
            .await
        {
            app.launch_status.update(|all| {
                all.insert(status.repo_id.clone(), status);
            });
        }
        loop {
            let request = reader.clone();
            let next = app
                .call_sync(move |context| launch::repo_get_launch_logs(context, request, since))
                .await
                .unwrap_or_default();
            if let Some(last) = next.last() {
                since = Some(last.index);
                lines.update(|lines| {
                    append(lines, next);
                    let overflow = lines.len().saturating_sub(LOG_LIMIT);
                    lines.drain(..overflow);
                });
            }
            app.sleep(Duration::from_millis(400)).await;
        }
    });
    let empty = computed(move || lines.with(Vec::is_empty));
    dynamic(empty, move |is_empty: &bool| {
        if *is_empty {
            return kit::empty(icons::TERMINAL_2, "还没有输出", "");
        }
        kit::fill()
            .children((
                kit::bar().children((
                    kit::spacer(),
                    kit::action("复制输出", icons::COPY).on_activate(move || {
                        let text = lines.with_untracked(|lines| {
                            lines
                                .iter()
                                .map(|line| line.line.as_str())
                                .collect::<Vec<_>>()
                                .join("\n")
                        });
                        app.copy(&text, "已复制输出");
                    }),
                )),
                kit::inset(
                    each_virtual(
                        lines,
                        |line: &ProjectLaunchLog| (line.index, line.line.clone()),
                        20.0,
                        |line: ProjectLaunchLog| kit::code_line(line.line, line.stream == "stderr"),
                    )
                    .scroll_view(
                        nana_ui::runtime::ScrollView::fill(nana_ui::runtime::ScrollAxes::Vertical)
                            .follow_end(true),
                    )
                    .grow(),
                ),
            ))
            .into_any()
    })
    .grow()
}

/// 进度条这类输出会改写最后一行,而不是追加。
fn append(lines: &mut Vec<ProjectLaunchLog>, next: Vec<ProjectLaunchLog>) {
    for line in next {
        if line.write_mode.as_deref() == Some("replace")
            && let Some(last) = lines.last_mut()
        {
            *last = line;
        } else {
            lines.push(line);
        }
    }
}

impl App {
    fn start_launch(self, id: String, command: String, directory: String) {
        self.busy.set(Some("启动".to_owned()));
        spawn_local(async move {
            let result = self
                .call(move |context| async move {
                    launch::repo_save_launch_config(
                        context.clone(),
                        id.clone(),
                        command,
                        Some(directory).filter(|directory| !directory.is_empty()),
                    )?;
                    launch::repo_start_launch(context, id).await
                })
                .await;
            self.finish_launch("启动失败", result);
        });
    }

    fn stop_launch(self, id: String) {
        spawn_local(async move {
            let result = self
                .call(move |context| launch::repo_stop_launch(context, id))
                .await;
            self.finish_launch("停止失败", result);
        });
    }

    /// 状态只听事件:很快结束的命令,退出事件会先于这里的「运行中」到达。
    fn finish_launch<T>(self, failure: &str, result: Result<T, String>) {
        self.busy.set(None);
        if let Err(message) = result {
            self.notify(StatusTone::Danger, failure, message);
        }
    }
}
