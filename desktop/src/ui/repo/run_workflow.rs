//! 手动运行 workflow。

use std::collections::BTreeMap;
use std::sync::Arc;

use lilia_github_contracts::workspace::{GitHubBranchWorkflows, GitHubWorkflowDefinition};
use lilia_github_workspace::workspace::{github, workflow_dispatch};
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{
    AnyView, IntoView, Signal, checkbox, column, computed, dynamic, signal, spawn_local,
    text_input, untrack, watch_effect, widget,
};
use nana_ui::runtime::{FormField, ToggleChanged};

use super::super::{dialogs, kit};
use crate::state::App;
use crate::workflow_inputs::{Dispatch, Input, Kind, dispatch};

type Runnable = Vec<(u64, Dispatch)>;

fn runnable(workflows: &[GitHubWorkflowDefinition]) -> Runnable {
    workflows
        .iter()
        .filter_map(|workflow| Some((workflow.id, dispatch(&workflow.content, &workflow.path)?)))
        .collect()
}

/// 读取默认分支上能手动运行的 workflow,再打开表单。
pub fn start(app: App, full_name: String) {
    if app.busy.with_untracked(Option::is_some) {
        return;
    }
    app.busy.set(Some("读取工作流".to_owned()));
    let route = app.route.get_untracked();
    let (own, listed) = (full_name.clone(), full_name.clone());
    let workflows = app
        .call(move |context| workflow_dispatch::github_list_branch_workflows(context, own, None));
    let branches = app.call(move |context| github::github_list_branches(context, listed));
    spawn_local(async move {
        let (workflows, branches) = (workflows.await, branches.await);
        app.busy.set(None);
        // 等待期间去了别处,或者打开了别的表单。
        if app.route.get_untracked() != route || app.overlay.with_untracked(Option::is_some) {
            return;
        }
        match workflows {
            Ok(found) => {
                let mut names: Vec<String> = branches
                    .unwrap_or_default()
                    .into_iter()
                    .map(|branch| branch.name)
                    .collect();
                if !names.contains(&found.branch) {
                    names.insert(0, found.branch.clone());
                }
                app.present(move |app| form(app, full_name.clone(), &found, names.clone()));
            }
            Err(message) => app.notify(StatusTone::Danger, "读取工作流失败", message),
        }
    });
}

#[derive(Clone, PartialEq)]
enum Definitions {
    Loading,
    Failed(String),
    Ready(Arc<Runnable>),
}

fn form(
    app: App,
    full_name: String,
    first: &GitHubBranchWorkflows,
    branches: Vec<String>,
) -> impl IntoView + use<> {
    let initial = Some(Arc::<str>::from(first.branch.as_str()));
    let branch = signal(initial.clone());
    let attempt = signal(0_u32);
    let definitions = signal(Definitions::Ready(Arc::new(runnable(&first.workflows))));

    // 参数以所选分支上的定义为准。
    let own = full_name.clone();
    let read = signal((initial, 0));
    watch_effect(move || {
        let wanted = (branch.get(), attempt.get());
        if wanted == read.get_untracked() {
            return;
        }
        read.set(wanted.clone());
        definitions.set(Definitions::Loading);
        let (name, source) = (own.clone(), wanted.0.as_deref().map(str::to_owned));
        let found = app.call(move |context| {
            workflow_dispatch::github_list_branch_workflows(context, name, source)
        });
        spawn_local(async move {
            let found = found.await;
            if read.get_untracked() == wanted {
                definitions.set(match found {
                    Ok(found) => Definitions::Ready(Arc::new(runnable(&found.workflows))),
                    Err(message) => Definitions::Failed(message),
                });
            }
        });
    });

    let workflow = signal(None::<Arc<str>>);
    let chosen = computed(move || {
        let Definitions::Ready(all) = definitions.get() else {
            return None;
        };
        let wanted = workflow.get();
        all.iter()
            .find(|(id, _)| wanted.as_deref() == Some(&id.to_string()))
            .or(all.first())
            .cloned()
    });
    let values = signal(BTreeMap::<String, String>::new());
    let filled = signal(None::<u64>);
    let options = branches
        .into_iter()
        .map(|name| (name.clone(), name))
        .collect();
    let body = column().gap(12).children((
        kit::meta(full_name.clone()),
        dynamic(definitions, move |state: &Definitions| -> AnyView {
            match state {
                Definitions::Loading => kit::meta("读取中").into_any(),
                Definitions::Failed(message) => kit::line()
                    .children((
                        kit::paragraph(message.clone()),
                        kit::spacer(),
                        kit::action("重试", icons::REFRESH)
                            .on_activate(move || attempt.update(|attempt| *attempt += 1)),
                    ))
                    .into_any(),
                Definitions::Ready(all) if all.is_empty() => {
                    kit::paragraph("这个分支上没有可以手动运行的工作流").into_any()
                }
                Definitions::Ready(all) => {
                    let options = all
                        .iter()
                        .map(|(id, dispatch)| (id.to_string(), dispatch.name.clone()))
                        .collect();
                    let current = untrack(|| chosen.get()).map(|(id, _)| id.to_string());
                    workflow.set_if_changed(current.map(Arc::from));
                    dialogs::choice("工作流", options, workflow).into_any()
                }
            }
        }),
        dialogs::choice("分支", options, branch),
        dynamic(chosen, move |chosen: &Option<(u64, Dispatch)>| {
            let Some((id, dispatch)) = chosen else {
                return ().into_any();
            };
            // 同一个工作流换了分支时,仍然适用的内容不用重填。
            let kept = if filled.get_untracked() == Some(*id) {
                values.get_untracked()
            } else {
                BTreeMap::new()
            };
            filled.set(Some(*id));
            values.set(
                dispatch
                    .inputs
                    .iter()
                    .map(|input| {
                        let value = kept
                            .get(&input.key)
                            .filter(|value| input.accepts(value))
                            .unwrap_or(&input.initial);
                        (input.key.clone(), value.clone())
                    })
                    .collect(),
            );
            column()
                .gap(12)
                .children(
                    dispatch
                        .inputs
                        .iter()
                        .map(|input| control(input, values))
                        .collect::<Vec<_>>(),
                )
                .into_any()
        }),
    ));
    let complete = move || {
        chosen.with(|chosen| {
            chosen.as_ref().is_some_and(|(_, dispatch)| {
                values.with(|values| {
                    dispatch.inputs.iter().all(|input| {
                        values
                            .get(&input.key)
                            .is_some_and(|value| input.accepts(value))
                    })
                })
            })
        })
    };
    dialogs::form(
        app,
        "运行工作流",
        body,
        "运行",
        complete,
        move || {
            let Some((id, dispatch)) = untrack(|| chosen.get()) else {
                return;
            };
            let Some(branch) = dialogs::chosen(branch) else {
                return;
            };
            let mut inputs = values.get_untracked();
            // 没有填的数字不能当作空文字提交。
            inputs.retain(|key, value| {
                !value.trim().is_empty()
                    || !dispatch
                        .inputs
                        .iter()
                        .any(|input| input.key == *key && input.kind == Kind::Number)
            });
            let (name, full_name) = (full_name.clone(), full_name.clone());
            let own = app.sheet();
            app.operate_github(
                "运行工作流",
                move |context| {
                    workflow_dispatch::github_run_workflow(context, name, id, branch, inputs)
                },
                move |run: u64| {
                    // 已经关掉表单的人在做别的事。
                    if app.sheet() == own {
                        app.overlay.set(None);
                        app.open_run(&full_name, run);
                    } else {
                        app.notify(StatusTone::Success, "工作流已开始运行", full_name);
                    }
                },
            );
        },
    )
}

fn control(input: &Input, values: Signal<BTreeMap<String, String>>) -> AnyView {
    let key = input.key.clone();
    let write = move |value: String| {
        values.update(|values| {
            values.insert(key.clone(), value);
        });
    };
    let label: Arc<str> = Arc::from(input.label.as_str());
    let initial = values
        .with_untracked(|values| values.get(&input.key).cloned())
        .unwrap_or_default();
    match &input.kind {
        Kind::Text | Kind::Number => {
            let text = signal(initial);
            watch_effect(move || write(text.get()));
            let hints: Vec<_> = [
                (input.required, "必填"),
                (input.kind == Kind::Number, "数字"),
            ]
            .into_iter()
            .filter_map(|(shown, hint)| shown.then_some(hint))
            .collect();
            let mut field = FormField::new(Arc::clone(&label));
            if !hints.is_empty() {
                field = field.hint(hints.join(","));
            }
            widget(field)
                .control(text_input().label(Some(label)).model(text))
                .into_any()
        }
        Kind::Choice(options) => {
            let value = signal(Some(Arc::<str>::from(initial)));
            watch_effect(move || write(value.get().unwrap_or_default().to_string()));
            let options = options
                .iter()
                .map(|option| (option.clone(), option.clone()))
                .collect();
            dialogs::choice(label, options, value).into_any()
        }
        Kind::Flag => {
            let on = signal(initial == "true");
            checkbox(input.label.clone())
                .checked(on)
                .on_change(move |event: &ToggleChanged| {
                    on.set(event.checked);
                    write(event.checked.to_string());
                })
                .into_any()
        }
    }
}
