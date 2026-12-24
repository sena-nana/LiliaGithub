//! 窗口外壳:标题栏、侧栏、主区域、通知与浮层。

use std::sync::Arc;
use std::time::Duration;

use lilia_github_contracts::inbox::InboxGroup;
use lilia_github_contracts::workspace::{RepoSummary, WorkspaceCatalogEntry};
use lilia_github_workspace::workspace as backend;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    Computed, DesktopShellElExt, EntityRef, IntoView, SidebarFrameElExt, SidebarRowElExt,
    SidebarRowSlotsElExt, SidebarSectionElExt, column, computed, dynamic, each, icon, row,
    sidebar_row, spinner, when, widget,
};
use nana_ui::runtime::{
    ActionMenu, ActionMenuItem, Activate, DesktopShell, Icon, LengthSpec, MenuItemMark,
    OverlayHost, PositionSpec, SidebarFrame, SidebarRowState, SidebarRowTone, SidebarSection,
    Stack, StatusTone, Toast, ToastDismissed, ToastTone,
};

use super::repositories::{menu_item, more_menu};
use super::{dialogs, inbox, kit, repo, repositories, search, settings};
use crate::program::Message;
use crate::state::{App, Notice, Overlay, RepoKey, Route, Tab};
use crate::sync::marks;

const RECENT_LIMIT: usize = 12;

pub fn view(app: App, overlays: EntityRef<OverlayHost>) -> impl IntoView {
    let shell = widget(
        DesktopShell::new()
            .title("Lilia GitHub")
            .title_center_width(360.0)
            .workspace_corners(true),
    )
    .title_leading(workspace_menu(app))
    .title_center(search_button())
    .title_trailing(task_indicator(app))
    .navigation(sidebar(app))
    .primary(main(app));

    let mut host = OverlayHost::new();
    {
        let layout = Arc::make_mut(&mut host.style.layout);
        layout.position = PositionSpec::Fixed;
        layout.offset_left = Some(LengthSpec::Px(0.0));
        layout.offset_top = Some(LengthSpec::Px(0.0));
        layout.width = Some(LengthSpec::Percent(100.0));
        layout.height = Some(LengthSpec::Percent(100.0));
    }
    widget(Stack::fill_column(0.0)).children((
        shell,
        widget(host)
            .entity_ref(overlays)
            .children(dialogs::view(app)),
        notices(app),
    ))
}

fn main(app: App) -> impl IntoView {
    dynamic(
        move || (app.ready.get(), app.has_workspace(), app.route.get()),
        move |(ready, has_workspace, route): &(bool, bool, Route)| {
            if !ready {
                return kit::loading();
            }
            if let Some(message) = app.startup_error.get_untracked() {
                return kit::failure(message, move || app.start());
            }
            match route {
                Route::Settings => settings::view(app).into_any(),
                Route::Repo(key) => repo::view(app, key.clone()).into_any(),
                _ if !has_workspace => welcome(app).into_any(),
                Route::Inbox => inbox::view(app).into_any(),
                Route::Repositories => repositories::view(app).into_any(),
                Route::Search => search::view(app).into_any(),
            }
        },
    )
    .grow()
}

fn welcome(app: App) -> impl IntoView {
    kit::centered(
        nana_ui::runtime::view::empty_state("选择一个工作区目录")
            .icon(Some(icons::FOLDERS))
            .message(Some(Arc::from(
                "目录里的 Git 仓库会自动加入,新克隆的仓库也放在这里。",
            )))
            .action(
                kit::primary("选择目录", icons::FOLDER_OPEN)
                    .on_activate(move || app.create_workspace_from_folder()),
            ),
    )
}

// ---- 标题栏 ----

fn workspace_menu(app: App) -> impl IntoView {
    let name = computed(move || {
        app.settings.with(|settings| {
            settings
                .active_workspace
                .as_ref()
                .map_or_else(|| "工作区".to_owned(), |workspace| workspace.name.clone())
        })
    });
    let catalog = computed(move || {
        app.settings.with(|settings| {
            settings
                .workspace_catalog
                .iter()
                .map(|entry: &WorkspaceCatalogEntry| {
                    let active = settings.active_workspace_id.as_ref() == Some(&entry.id);
                    (entry.id.clone(), entry.name.clone(), active)
                })
                .collect::<Vec<_>>()
        })
    });
    widget(ActionMenu::new())
        .label(move || Arc::<str>::from(name.get()))
        .children((
            each(
                catalog,
                |entry: &(String, String, bool)| entry.clone(),
                move |(id, name, active)| {
                    widget(ActionMenuItem::new(name))
                        .mark(MenuItemMark::Radio(active))
                        .on_activate(move || {
                            if !active {
                                let id = id.clone();
                                app.change_workspace(move |context| {
                                    backend::settings::workspace_switch(context, id)
                                });
                            }
                        })
                },
            ),
            widget(ActionMenuItem::new("新建工作区…"))
                .on_activate(move || app.overlay.set(Some(Overlay::NewWorkspace))),
        ))
}

fn search_button() -> impl IntoView {
    kit::action("搜索仓库与命令    Ctrl K", icons::SEARCH).on_cx(|_, _: &Activate, cx| {
        cx.dispatch_program_all(Message::OpenPalette);
    })
}

fn task_indicator(app: App) -> impl IntoView {
    let label = computed(move || {
        app.busy.get().or_else(|| {
            app.tasks.with(|tasks| {
                tasks
                    .iter()
                    .find(|task| task.status == "running")
                    .or(tasks.first())
                    .map(|task| task.title.clone())
            })
        })
    });
    when(
        move || label.with(Option::is_some),
        move || {
            row().gap(8).children((
                spinner().label("进行中"),
                kit::meta(move || label.get().unwrap_or_default()),
            ))
        },
    )
}

// ---- 侧栏 ----

fn sidebar(app: App) -> impl IntoView {
    let inbox_count = computed(move || {
        app.inbox()
            .iter()
            .filter(|item| item.group == InboxGroup::Action && !item.hidden)
            .count()
    });
    let top = column().gap(2).children((
        page_row(app, "收件箱", icons::INBOX, Route::Inbox, move || {
            let count = inbox_count.get();
            if count == 0 {
                String::new()
            } else {
                count.to_string()
            }
        }),
        page_row(
            app,
            "全部仓库",
            icons::FOLDERS,
            Route::Repositories,
            move || app.repos.with(|repos| repos.len().to_string()),
        ),
    ));

    let favorites = section_rows(app, |settings| settings.favorite_repo_ids.clone());
    // 最近打开的在前,其余的补足到上限:第一次使用时侧栏也能直接进入仓库。
    let recent = section_rows(app, move |settings| {
        let mut visits = settings.recent_local_repos.clone();
        visits.sort_by_key(|visit| std::cmp::Reverse(visit.opened_at));
        let mut ids: Vec<String> = visits.into_iter().map(|visit| visit.repo_id).collect();
        app.repos.with(|repos| {
            ids.retain(|id| repos.iter().any(|repo| repo.id == *id));
            for repo in repos {
                if !ids.contains(&repo.id) {
                    ids.push(repo.id.clone());
                }
            }
        });
        ids.retain(|id| {
            !settings.favorite_repo_ids.contains(id)
                && !settings
                    .repo_groups
                    .iter()
                    .any(|group| group.repo_ids.contains(id))
        });
        ids.truncate(RECENT_LIMIT);
        ids
    });
    let groups = computed(move || {
        app.settings.with(|settings| {
            settings
                .repo_groups
                .iter()
                // 自己建的分组即使空着也显示,否则无从管理。
                .filter(|group| !group.repo_ids.is_empty() || group.organization_login.is_none())
                .map(|group| (group.id.clone(), group.name.clone()))
                .collect::<Vec<_>>()
        })
    });
    let body = column().gap(12).children((
        section(app, "收藏".to_owned(), favorites),
        each(
            groups,
            |group: &(String, String)| group.clone(),
            move |(id, name)| {
                let group = id.clone();
                let rows = section_rows(app, move |settings| {
                    settings
                        .repo_groups
                        .iter()
                        .find(|group| group.id == id)
                        .map(|group| group.repo_ids.clone())
                        .unwrap_or_default()
                });
                let (renamed, deleted) = ((group.clone(), name.clone()), (group, name.clone()));
                let tools = more_menu().children((
                    menu_item("重命名…", false, move || {
                        app.rename_group(renamed.0.clone(), renamed.1.clone());
                    }),
                    menu_item("删除分组", true, move || {
                        app.delete_group(deleted.0.clone(), deleted.1.clone());
                    }),
                ));
                section_view(app, name, rows, Some(tools))
            },
        )
        .gap(12),
        section(app, "仓库".to_owned(), recent),
    ));

    let account = computed(move || {
        app.settings.with(|settings| {
            settings
                .github_binding
                .as_ref()
                .map(|binding| binding.login.clone())
        })
    });
    let footer = page_row(app, "设置", icons::SETTINGS, Route::Settings, move || {
        account.get().unwrap_or_default()
    });
    widget(SidebarFrame::new())
        .top(top)
        .body(body)
        .footer(footer)
}

fn page_row(
    app: App,
    label: &'static str,
    glyph: Icon,
    route: Route,
    trailing: impl Fn() -> String + Send + 'static,
) -> impl IntoView {
    let current = route.clone();
    sidebar_row(label)
        .state(move || {
            if app.route.with(|value| *value == current) {
                SidebarRowState::Active
            } else {
                SidebarRowState::Idle
            }
        })
        .leading(icon(glyph))
        .trailing(kit::meta(trailing))
        .on(move |_: &Activate| app.route.set(route.clone()))
}

#[derive(Clone, PartialEq)]
struct RepoRow {
    id: String,
    name: String,
    mark: String,
    conflict: bool,
}

fn section_rows(
    app: App,
    ids: impl Fn(&lilia_github_contracts::workspace::WorkspaceSettings) -> Vec<String> + 'static,
) -> Computed<Vec<RepoRow>> {
    computed(move || {
        let ids = app.settings.with(&ids);
        app.repos.with(|repos| {
            ids.iter()
                .filter_map(|id| repos.iter().find(|repo: &&RepoSummary| repo.id == *id))
                .map(|repo| {
                    let (mark, tone) = marks(repo);
                    RepoRow {
                        id: repo.id.clone(),
                        name: repo.name.clone(),
                        mark,
                        conflict: tone == StatusTone::Danger,
                    }
                })
                .collect()
        })
    })
}

fn section(app: App, title: String, rows: Computed<Vec<RepoRow>>) -> impl IntoView {
    when(
        move || rows.with(|rows| !rows.is_empty()),
        move || section_view(app, title.clone(), rows, None::<()>),
    )
}

fn section_view(
    app: App,
    title: String,
    rows: Computed<Vec<RepoRow>>,
    tools: Option<impl IntoView>,
) -> impl IntoView {
    let section = widget(
        SidebarSection::new(title)
            .collapsible(true)
            .empty_text("没有仓库"),
    );
    let section = match tools {
        Some(tools) => section.tools(tools),
        None => section,
    };
    section.children(
        each(rows, RepoRow::clone_key, move |entry: RepoRow| {
            let key = RepoKey::Local(entry.id);
            let current = Route::Repo(key.clone());
            sidebar_row(entry.name)
                .tone(if entry.conflict {
                    SidebarRowTone::Error
                } else {
                    SidebarRowTone::Default
                })
                .state(move || {
                    if app.route.with(|route| *route == current) {
                        SidebarRowState::Active
                    } else {
                        SidebarRowState::Idle
                    }
                })
                .trailing(kit::meta(entry.mark))
                .on(move |_: &Activate| app.open_repo(key.clone(), Tab::Changes))
        })
        .gap(1),
    )
}

impl RepoRow {
    fn clone_key(&self) -> (String, String, String) {
        (self.id.clone(), self.name.clone(), self.mark.clone())
    }
}

// ---- 通知 ----

/// 成功提示自动消失;失败留在屏上,直到用户关掉。
fn notices(app: App) -> impl IntoView {
    let mut corner = Stack::column(8.0);
    {
        let layout = corner.layout_mut();
        layout.position = PositionSpec::Fixed;
        layout.offset_right = Some(LengthSpec::Px(16.0));
        layout.offset_bottom = Some(LengthSpec::Px(16.0));
        layout.width = Some(LengthSpec::Px(360.0));
        layout.z_index = Some(1100);
    }
    widget(corner).children(
        each(
            app.notices,
            |notice: &Notice| notice.id,
            move |notice: Notice| {
                let tone = match notice.tone {
                    StatusTone::Success => ToastTone::Success,
                    StatusTone::Warning => ToastTone::Warning,
                    StatusTone::Danger => ToastTone::Danger,
                    StatusTone::Neutral | StatusTone::Info => ToastTone::Info,
                };
                let mut toast = Toast::new(notice.title, tone).dismissible(true);
                if !notice.detail.is_empty() {
                    toast = toast.description(notice.detail);
                }
                if !matches!(tone, ToastTone::Danger) {
                    toast = toast.timeout(Duration::from_secs(6));
                }
                widget(toast).on(move |_: &ToastDismissed| app.dismiss_notice(notice.id))
            },
        )
        .gap(8),
    )
}
