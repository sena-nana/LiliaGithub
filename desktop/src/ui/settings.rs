//! 设置:账号、通知、外观、工作区目录、隐藏的仓库。

use lilia_github_contracts::workspace::WorkspaceRoot;
use lilia_github_workspace::workspace::settings as backend;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    IntoView, SettingsRowElExt, column, computed, dynamic, each, resource, row, segmented,
    segmented_option, settings_row, signal, spawn_local, switch, text_input, when, widget,
};
use nana_ui::runtime::{Stack, StatusTone, ToggleChanged};
use nana_ui::theme::ThemeAppearance;

use super::kit::{self, Record};
use crate::state::{App, Overlay};

pub fn view(app: App) -> impl IntoView {
    kit::fill().children((
        kit::bar().children(kit::title("设置")),
        kit::scroll(
            widget(Stack::column(28.0))
                .max_width(kit::px(720.0))
                .children((
                    account(app),
                    notifications(app),
                    appearance(app),
                    workspace(app),
                    hidden(app),
                )),
        ),
    ))
}

fn section(title: &'static str, content: impl IntoView) -> impl IntoView {
    column().gap(10).children((kit::heading(title), content))
}

fn account(app: App) -> impl IntoView {
    let login = computed(move || {
        (
            app.signed_in.get(),
            app.settings.with(|settings| {
                settings
                    .github_binding
                    .as_ref()
                    .map(|binding| binding.login.clone())
            }),
        )
    });
    section(
        "GitHub 账号",
        dynamic(login, move |(signed_in, login): &(bool, Option<String>)| {
            if *signed_in {
                kit::line().children((
                    nana_ui::runtime::view::text(
                        login.clone().unwrap_or_else(|| "已登录".to_owned()),
                    ),
                    kit::spacer(),
                    kit::action("退出登录", icons::LOGOUT).on_activate(move || app.sign_out()),
                ))
            } else {
                kit::line().children((
                    kit::paragraph("登录后可以处理 Issue、PR、Actions 和 Release"),
                    kit::spacer(),
                    kit::primary("登录 GitHub", icons::LOGIN)
                        .on_activate(move || app.overlay.set(Some(Overlay::SignIn))),
                ))
            }
        }),
    )
}

fn notifications(app: App) -> impl IntoView {
    let available = move || app.notifier.with(Option::is_some);
    let muted = computed(move || app.notifications.with(|settings| settings.muted.clone()));
    section(
        "通知",
        column().gap(8).children((
            settings_row("有新事项需要处理时通知我").control(
                switch("")
                    .checked(move || available() && app.notifications.with(|it| it.enabled))
                    .disabled(move || !available())
                    .on_change(move |event: &ToggleChanged| app.set_notifications(event.checked)),
            ),
            when(
                move || !available(),
                || kit::paragraph("这台电脑没有可用的通知服务"),
            ),
            when(
                move || muted.with(|muted| !muted.is_empty()),
                move || {
                    column().gap(2).children((
                        kit::paragraph("不通知的仓库"),
                        each(
                            muted,
                            |name: &String| name.clone(),
                            move |name: String| {
                                kit::record(&Record {
                                    key: name.clone(),
                                    title: name.clone(),
                                    detail: String::new(),
                                    trailing: String::new(),
                                    icon: icons::BELL_OFF,
                                    tone: StatusTone::Neutral,
                                })
                                .height(kit::px(36.0))
                                .read_only(true)
                                .trailing(
                                    kit::action("恢复通知", icons::BELL).on_activate(move || {
                                        app.mute_notifications(name.clone(), false)
                                    }),
                                )
                            },
                        )
                        .gap(2),
                    ))
                },
            ),
        )),
    )
}

fn appearance(app: App) -> impl IntoView {
    let choice = move |value: ThemeAppearance, label: &'static str| {
        segmented_option(label)
            .selected(move || app.appearance.get() == value)
            .on_select(move || app.set_appearance(value))
    };
    section(
        "外观",
        row().children(segmented().children((
            choice(ThemeAppearance::Dark, "深色"),
            choice(ThemeAppearance::Light, "浅色"),
        ))),
    )
}

fn workspace(app: App) -> impl IntoView {
    let active = computed(move || {
        app.settings.with(|settings| {
            settings
                .active_workspace
                .as_ref()
                .map(|workspace| (workspace.id.clone(), workspace.name.clone()))
        })
    });
    dynamic(active, move |active: &Option<(String, String)>| {
        let Some((id, current)) = active.clone() else {
            return ().into_any();
        };
        let name = signal(current.clone());
        let (rename_id, add_id, remove_id, root_id) = (id.clone(), id.clone(), id.clone(), id);
        let removable = computed(move || {
            app.settings
                .with(|settings| settings.workspace_catalog.len() > 1)
        });
        let roots = computed(move || {
            app.settings.with(|settings| {
                settings
                    .active_workspace
                    .as_ref()
                    .map(|workspace| workspace.roots.clone())
                    .unwrap_or_default()
            })
        });
        let title = current.clone();
        section(
            "当前工作区",
            column().gap(14).children((
                row().gap(8).children((
                    text_input()
                        .label(Some(std::sync::Arc::from("名称")))
                        .placeholder("名称")
                        .width(kit::px(280.0))
                        .model(name),
                    kit::action("重命名", icons::PENCIL)
                        .disabled(move || {
                            name.with(|name| name.trim().is_empty() || name.trim() == current)
                        })
                        .on_activate(move || {
                            let (id, name) =
                                (rename_id.clone(), name.get_untracked().trim().to_owned());
                            app.change_settings("工作区未重命名", move |context| {
                                backend::workspace_rename(context, id, name)
                            });
                        }),
                )),
                column().gap(2).children((each(
                    roots,
                    |root: &WorkspaceRoot| root.id.clone(),
                    move |root: WorkspaceRoot| {
                        let (workspace_id, target) = (root_id.clone(), root.id.clone());
                        let path = root.path.clone();
                        kit::record(&Record {
                            key: root.id.clone(),
                            title: root.path.clone(),
                            detail: String::new(),
                            trailing: String::new(),
                            icon: icons::FOLDER,
                            tone: StatusTone::Neutral,
                        })
                        .height(kit::px(36.0))
                        .read_only(true)
                        .trailing(
                            kit::action("移除", icons::X)
                                // 工作区至少保留一个目录。
                                .disabled(move || roots.with(|roots| roots.len() < 2))
                                .on_activate(move || {
                                    let (workspace_id, target) =
                                        (workspace_id.clone(), target.clone());
                                    app.confirm(
                                        "移除目录",
                                        format!("{path} 不再属于这个工作区,磁盘上的文件不受影响。"),
                                        "移除",
                                        false,
                                        move || {
                                            let (workspace_id, target) =
                                                (workspace_id.clone(), target.clone());
                                            app.change_workspace(move |context| {
                                                backend::workspace_remove_root(
                                                    context,
                                                    workspace_id,
                                                    target,
                                                )
                                            });
                                        },
                                    );
                                }),
                        )
                    },
                )
                .gap(2),)),
                kit::line().children((
                    kit::action("添加目录", icons::FOLDER_PLUS).on_activate(move || {
                        let id = add_id.clone();
                        spawn_local(async move {
                            if let Some(path) = app.pick_folder("选择目录").await {
                                app.change_workspace(move |context| {
                                    backend::workspace_add_root(context, id, path)
                                });
                            }
                        });
                    }),
                    kit::spacer(),
                    kit::action("删除工作区", icons::TRASH)
                        .disabled(move || !removable.get())
                        .on_activate(move || {
                            let id = remove_id.clone();
                            app.confirm(
                                format!("删除工作区 {title}"),
                                "只删除工作区设置,磁盘上的仓库不受影响。",
                                "删除",
                                true,
                                move || {
                                    let id = id.clone();
                                    app.change_workspace(move |context| {
                                        backend::workspace_delete(context, id)
                                    });
                                },
                            );
                        }),
                )),
            )),
        )
        .into_any()
    })
}

fn hidden(app: App) -> impl IntoView {
    let repos = resource(
        move || {
            app.settings
                .with(|settings| settings.hidden_repo_ids.clone())
        },
        move |ids| async move {
            if ids.is_empty() {
                return Vec::new();
            }
            app.call_sync(backend::workspace_list_hidden_repos)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|repo| (repo.id, repo.name))
                .collect::<Vec<_>>()
        },
    );
    let repos = computed(move || repos.get().unwrap_or_default());
    when(
        move || repos.with(|repos| !repos.is_empty()),
        move || {
            section(
                "隐藏的仓库",
                each(
                    repos,
                    |repo: &(String, String)| repo.0.clone(),
                    move |(id, name): (String, String)| {
                        kit::record(&Record {
                            key: id.clone(),
                            title: name,
                            detail: String::new(),
                            trailing: String::new(),
                            icon: icons::EYE_OFF,
                            tone: StatusTone::Neutral,
                        })
                        .height(kit::px(36.0))
                        .read_only(true)
                        .trailing(
                            kit::action("重新显示", icons::EYE).on_activate(move || {
                                let id = id.clone();
                                app.change_settings("仓库未恢复显示", move |context| {
                                    backend::workspace_unhide_repo(context, id)
                                });
                                app.load_repos();
                            }),
                        )
                    },
                )
                .gap(2),
            )
        },
    )
}
