//! 全部仓库:本地的在上一段,GitHub 上的在另一段,克隆后即归为本地。

use std::sync::Arc;

use lilia_github_contracts::workspace::{
    BulkSyncOperation, GitHubRepoSummary, RepoSummary, WorkspaceCloneRepoRequest,
    WorkspaceCloneRepositoryRef, WorkspaceCloneTarget, WorkspaceRepoPathMode,
    WorkspaceRepoPlacement, WorkspaceSettings,
};
use lilia_github_workspace::workspace as backend;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    IntoView, computed, dynamic, each_virtual, icon_button, resource, row, search_input, segmented,
    segmented_option, signal, spawn_local, when, widget,
};
use nana_ui::runtime::{ActionMenu, ActionMenuItem, StatusTone};

use super::dialogs;
use super::kit::{self, Loaded, Record, loaded};
use crate::format::relative_time;
use crate::state::{App, Overlay, RepoKey, Tab};
use crate::sync::marks;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Local,
    GitHub,
    Watched,
}

pub fn view(app: App) -> impl IntoView {
    let scope = signal(Scope::Local);
    let query = signal(String::new());
    let choice = move |value: Scope, label: &'static str| {
        segmented_option(label)
            .selected(move || scope.get() == value)
            .on_select(move || scope.set(value))
    };
    kit::fill().children((
        kit::bar().children((
            kit::title("仓库"),
            segmented().children((
                choice(Scope::Local, "本地"),
                choice(Scope::GitHub, "GitHub"),
                choice(Scope::Watched, "关注"),
            )),
            kit::spacer(),
            row().width(kit::px(220.0)).children(
                search_input(query)
                    .placeholder("筛选仓库")
                    .accessible_name("筛选仓库")
                    .clear_label("清空"),
            ),
            when(
                move || scope.get() == Scope::Local,
                move || {
                    kit::action("同步全部", icons::ARROWS_DOWN_UP)
                        .disabled(move || {
                            app.busy.with(Option::is_some) || app.repos.with(Vec::is_empty)
                        })
                        .on_activate(move || app.sync_all())
                },
            ),
            kit::primary("添加仓库", icons::PLUS)
                .on_activate(move || app.overlay.set(Some(Overlay::AddRepository))),
        )),
        dynamic(scope, move |scope: &Scope| match scope {
            Scope::Local => local(app, query).into_any(),
            Scope::GitHub => remote(app, query, false).into_any(),
            Scope::Watched => remote(app, query, true).into_any(),
        })
        .grow(),
    ))
}

fn matches(query: &str, fields: &[&str]) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || fields
            .iter()
            .any(|field| field.to_lowercase().contains(&query))
}

fn local(app: App, query: nana_ui::runtime::view::Signal<String>) -> impl IntoView {
    let rows = computed(move || {
        query.with(|query| {
            app.repos.with(|repos| {
                repos
                    .iter()
                    .filter(|repo| {
                        matches(
                            query,
                            &[
                                &repo.name,
                                &repo.path,
                                repo.github_full_name.as_deref().unwrap_or(""),
                            ],
                        )
                    })
                    .map(local_record)
                    .collect::<Vec<_>>()
            })
        })
    });
    let empty = computed(move || rows.with(Vec::is_empty));
    dynamic(empty, move |is_empty: &bool| {
        if *is_empty {
            return if app.scanning.get_untracked() {
                kit::loading()
            } else if query.with_untracked(|query| query.trim().is_empty()) {
                kit::empty(
                    icons::FOLDERS,
                    "还没有仓库",
                    "添加已有的目录,或从 GitHub 克隆",
                )
            } else {
                kit::empty(icons::SEARCH, "没有匹配的仓库", "")
            };
        }
        kit::inset(
            each_virtual(
                rows,
                |row: &Record| (row.key.clone(), row.detail.clone(), row.trailing.clone()),
                kit::RECORD_HEIGHT,
                move |repo: Record| {
                    let key = RepoKey::Local(repo.key.clone());
                    kit::record(&repo)
                        .on_activate(move || app.open_repo(key.clone(), Tab::Changes))
                        .tools(repo_tools(app, repo.key.clone()))
                },
            )
            .gap(2.0)
            .grow(),
        )
        .into_any()
    })
    .grow()
}

fn local_record(repo: &RepoSummary) -> Record {
    let (mark, tone) = marks(repo);
    let mut trailing = vec![mark];
    if let Some(time) = repo.last_commit_at.filter(|time| *time > 0) {
        trailing.push(relative_time(time));
    }
    trailing.retain(|part| !part.is_empty());
    Record {
        key: repo.id.clone(),
        title: repo.name.clone(),
        detail: format!(
            "{} · {}",
            repo.current_branch.as_deref().unwrap_or("游离 HEAD"),
            repo.last_commit_message.as_deref().unwrap_or("还没有提交")
        ),
        trailing: trailing.join("  "),
        icon: icons::GIT_BRANCH,
        tone,
    }
}

fn repo_tools(app: App, id: String) -> impl IntoView {
    let favorite = {
        let id = id.clone();
        computed(move || {
            app.settings
                .with(|settings| settings.favorite_repo_ids.contains(&id))
        })
    };
    let (hidden, moved) = (id.clone(), id.clone());
    row().gap(2).children((
        icon_button(icons::STAR, move || {
            Arc::<str>::from(if favorite.get() {
                "取消收藏"
            } else {
                "收藏"
            })
        })
        .compact(true)
        .selected(favorite)
        .on_activate(move || {
            let id = id.clone();
            let next = !app
                .settings
                .with_untracked(|settings| settings.favorite_repo_ids.contains(&id));
            app.change_settings("收藏未保存", move |context| {
                backend::settings::workspace_set_local_repo_favorite(context, id, next)
            });
        }),
        icon_button(icons::FOLDER, "移到分组")
            .compact(true)
            .on_activate(move || app.choose_group(moved.clone())),
        icon_button(icons::EYE_OFF, "从列表隐藏")
            .compact(true)
            .on_activate(move || {
                let id = hidden.clone();
                app.repos.update(|repos| repos.retain(|repo| repo.id != id));
                app.change_settings("仓库未隐藏", move |context| {
                    backend::settings::workspace_hide_repo(context, id)
                });
            }),
    ))
}

fn remote(app: App, query: nana_ui::runtime::view::Signal<String>, watched: bool) -> impl IntoView {
    when(
        move || app.signed_in.get(),
        move || remote_list(app, query, watched),
    )
    .otherwise(move || {
        kit::centered(
            nana_ui::runtime::view::empty_state("登录后查看 GitHub 仓库")
                .icon(Some(icons::BRAND_GITHUB))
                .action(
                    kit::primary("登录 GitHub", icons::LOGIN)
                        .on_activate(move || app.overlay.set(Some(Overlay::SignIn))),
                ),
        )
    })
    .grow()
}

fn remote_list(
    app: App,
    query: nana_ui::runtime::view::Signal<String>,
    watched: bool,
) -> impl IntoView {
    let page = signal(1_u32);
    let data = resource(
        move || page.get(),
        move |page| {
            let request = app.call(move |context| async move {
                if watched {
                    let page =
                        backend::github::github_list_watched_repos(context, Some(page)).await?;
                    return Ok((page.items, page.next_page));
                }
                let page = backend::github::github_list_repos(context, None, Some(page)).await?;
                Ok((page.items, page.next_page))
            });
            async move { Loaded::new(request.await) }
        },
    );
    loaded(
        data,
        move |result: &(Vec<GitHubRepoSummary>, Option<u32>)| {
            if result.0.is_empty() && page.get_untracked() == 1 {
                return kit::empty(
                    icons::BRAND_GITHUB,
                    if watched {
                        "没有关注的仓库"
                    } else {
                        "GitHub 上还没有仓库"
                    },
                    "",
                );
            }
            let items = Arc::new(result.0.clone());
            let next_page = result.1;
            let rows = computed(move || {
                query.with(|query| {
                    items
                        .iter()
                        .filter(|repo| {
                            matches(
                                query,
                                &[&repo.full_name, repo.description.as_deref().unwrap_or("")],
                            )
                        })
                        .cloned()
                        .collect::<Vec<_>>()
                })
            });
            kit::fill()
                .children((
                    kit::inset(
                        each_virtual(
                            rows,
                            |repo: &GitHubRepoSummary| repo.id,
                            kit::RECORD_HEIGHT,
                            move |repo: GitHubRepoSummary| remote_row(app, repo),
                        )
                        .gap(2.0)
                        .grow(),
                    ),
                    when(
                        move || page.get() > 1 || next_page.is_some(),
                        move || {
                            kit::bar().children((
                                kit::spacer(),
                                kit::action("上一页", icons::CHEVRON_LEFT)
                                    .disabled(move || page.get() <= 1)
                                    .on_activate(move || page.update(|page| *page -= 1)),
                                kit::action("下一页", icons::CHEVRON_RIGHT)
                                    .disabled(next_page.is_none())
                                    .on_activate(move || {
                                        if let Some(next) = next_page {
                                            page.set(next);
                                        }
                                    }),
                            ))
                        },
                    ),
                ))
                .into_any()
        },
    )
}

fn remote_row(app: App, repo: GitHubRepoSummary) -> impl IntoView {
    let full_name = repo.full_name.clone();
    let cloned = {
        let full_name = full_name.clone();
        computed(move || matches!(app.key_for_tracked(&full_name), RepoKey::Local(_)))
    };
    let mut facts = vec![if repo.private { "私有" } else { "公开" }.to_owned()];
    facts.extend(repo.language.clone());
    if repo.archived {
        facts.push("已归档".to_owned());
    }
    facts.extend(repo.description.clone().filter(|text| !text.is_empty()));
    let record = Record {
        key: full_name.clone(),
        title: full_name.clone(),
        detail: facts.join(" · "),
        trailing: String::new(),
        icon: if repo.private {
            icons::LOCK
        } else {
            icons::BOOK_2
        },
        tone: StatusTone::Neutral,
    };
    kit::record(&record)
        .on_activate(move || app.open_repo(app.key_for(&full_name), Tab::Issues))
        .trailing(
            kit::action(
                move || if cloned.get() { "已克隆" } else { "克隆" }.to_owned(),
                icons::DOWNLOAD,
            )
            .disabled(move || cloned.get() || app.busy.with(Option::is_some))
            .on_activate(move || app.clone_repo(repo.clone())),
        )
}

impl App {
    fn key_for_tracked(self, full_name: &str) -> RepoKey {
        self.repos.with(|_| ());
        self.key_for(full_name)
    }

    pub fn clone_repo(self, repo: GitHubRepoSummary) {
        self.clone_from(WorkspaceCloneRepoRequest {
            remote_url: repo.clone_url.clone(),
            repository: Some(WorkspaceCloneRepositoryRef {
                id: Some(repo.id),
                full_name: repo.full_name,
                clone_url: repo.clone_url,
                default_branch: repo.default_branch,
                owner: repo.owner,
            }),
            target: WorkspaceCloneTarget::Default,
            placement: WorkspaceRepoPlacement::Automatic,
        });
    }

    pub fn clone_from(self, request: WorkspaceCloneRepoRequest) {
        if !self.has_workspace_now() {
            self.overlay.set(Some(Overlay::NewWorkspace));
            return;
        }
        self.busy.set(Some("克隆".to_owned()));
        spawn_local(async move {
            let result = self
                .call(move |context| backend::repos::workspace_clone_repo(context, request))
                .await;
            self.busy.set(None);
            match result {
                Ok(result) => {
                    self.settings.set(result.settings);
                    self.open_new_repo(result.repo);
                }
                Err(message) => self.notify(StatusTone::Danger, "克隆失败", message),
            }
        });
    }

    /// 刚加入工作区的仓库:放进列表并直接打开。
    pub fn open_new_repo(self, repo: RepoSummary) {
        let key = RepoKey::Local(repo.id.clone());
        self.add_summary(repo);
        self.overlay.set(None);
        self.open_repo(key, Tab::Changes);
    }

    /// 先预检再同步:跳过的仓库逐个说明原因。
    pub fn sync_all(self) {
        let ids: Vec<String> = self
            .repos
            .with_untracked(|repos| repos.iter().map(|repo| repo.id.clone()).collect());
        self.busy.set(Some("同步全部".to_owned()));
        spawn_local(async move {
            let preview = self
                .call(move |context| {
                    backend::bulk::bulk_sync_preview(context, BulkSyncOperation::Sync, ids, None)
                })
                .await;
            self.busy.set(None);
            match preview {
                Ok(preview) if preview.eligible.is_empty() => {
                    self.notify(
                        StatusTone::Info,
                        "没有可以同步的仓库",
                        blocked_text(&preview.blocked),
                    );
                }
                Ok(preview) => {
                    let ids: Vec<_> = preview
                        .eligible
                        .iter()
                        .map(|entry| entry.repo.id.clone())
                        .collect();
                    let names: Vec<_> = preview
                        .eligible
                        .iter()
                        .map(|entry| entry.repo.name.clone())
                        .collect();
                    let mut message = format!("将同步:{}", names.join("、"));
                    if !preview.blocked.is_empty() {
                        message.push_str(&format!("\n\n跳过:{}", blocked_text(&preview.blocked)));
                    }
                    self.confirm(
                        format!("同步 {} 个仓库", ids.len()),
                        message,
                        "开始同步",
                        false,
                        move || self.sync_now(ids.clone()),
                    );
                }
                Err(message) => self.notify(StatusTone::Danger, "同步检查失败", message),
            }
        });
    }

    fn sync_now(self, ids: Vec<String>) {
        self.busy.set(Some("同步全部".to_owned()));
        spawn_local(async move {
            let results = self
                .call(move |context| {
                    backend::bulk::bulk_sync_execute(
                        context,
                        BulkSyncOperation::Sync,
                        ids,
                        None,
                        Some(lilia_github_contracts::workspace::BulkSyncTrigger::SyncAll),
                    )
                })
                .await;
            self.busy.set(None);
            match results {
                Ok(results) => {
                    let failed: Vec<_> = results
                        .iter()
                        .filter(|result| result.status != "success")
                        .collect();
                    if failed.is_empty() {
                        self.notify(
                            StatusTone::Success,
                            format!("{} 个仓库已同步", results.len()),
                            "",
                        );
                    } else {
                        let detail: Vec<_> =
                            failed.iter().map(|result| result.message.clone()).collect();
                        self.notify(
                            StatusTone::Danger,
                            format!("{} 个仓库未能同步", failed.len()),
                            detail.join("\n"),
                        );
                    }
                }
                Err(message) => self.notify(StatusTone::Danger, "同步失败", message),
            }
            self.load_repos();
        });
    }
}

fn blocked_text(blocked: &[lilia_github_contracts::workspace::BulkSyncRepo]) -> String {
    blocked
        .iter()
        .map(|entry| format!("{}({})", entry.repo.name, entry.reason))
        .collect::<Vec<_>>()
        .join("、")
}

// ---- 分组 ----

fn group_of(settings: &WorkspaceSettings, repo_id: &str) -> Option<String> {
    settings
        .repo_groups
        .iter()
        .find(|group| group.repo_ids.iter().any(|id| id == repo_id))
        .map(|group| group.id.clone())
}

fn group_form(app: App, repo_id: String) -> impl IntoView {
    let (options, current) = app.settings.with_untracked(|settings| {
        let groups = settings
            .repo_groups
            .iter()
            .map(|group| (group.id.clone(), group.name.clone()));
        let options: Vec<_> = [(String::new(), "不分组".to_owned())]
            .into_iter()
            .chain(groups)
            .collect();
        (options, group_of(settings, &repo_id).unwrap_or_default())
    });
    let group = signal(Some(Arc::<str>::from(current.as_str())));
    let name = signal(String::new());
    dialogs::form(
        app,
        "移到分组",
        (
            dialogs::choice("分组", options, group),
            dialogs::line("新建分组", name, "填写后移到新的分组"),
        ),
        "移动",
        move || {
            dialogs::filled(name) || group.with(|group| group.as_deref() != Some(current.as_str()))
        },
        move || {
            app.move_to_group(
                repo_id.clone(),
                dialogs::chosen(group),
                dialogs::optional(name),
            );
        },
    )
}

impl App {
    pub fn choose_group(self, repo_id: String) {
        self.present(move |app| group_form(app, repo_id.clone()));
    }

    /// 只调整分组,不移动磁盘上的目录。
    fn move_to_group(self, repo_id: String, group: Option<String>, new_group: Option<String>) {
        self.busy.set(Some("移动仓库".to_owned()));
        spawn_local(async move {
            let result = self
                .call(move |context| async move {
                    let group = match new_group {
                        Some(name) => {
                            let known: Vec<_> =
                                backend::settings::workspace_get_settings(context.clone())?
                                    .repo_groups
                                    .into_iter()
                                    .map(|group| group.id)
                                    .collect();
                            backend::settings::workspace_create_repo_group(context.clone(), name)?
                                .repo_groups
                                .into_iter()
                                .find(|group| !known.contains(&group.id))
                                .map(|group| group.id)
                        }
                        None => group,
                    };
                    backend::settings::workspace_move_repo_to_group(
                        context,
                        repo_id,
                        group,
                        Some(WorkspaceRepoPathMode::Keep),
                    )
                    .await
                })
                .await;
            self.busy.set(None);
            match result {
                Ok(result) => {
                    self.settings.set(result.settings);
                    self.overlay.set(None);
                }
                Err(message) => self.notify(StatusTone::Danger, "仓库未移动", message),
            }
        });
    }

    pub fn rename_group(self, id: String, name: String) {
        self.present(move |app| {
            let id = id.clone();
            dialogs::prompt(
                app,
                "重命名分组",
                "名称",
                name.clone(),
                "重命名",
                move |name| {
                    let id = id.clone();
                    app.change_settings("分组未重命名", move |context| {
                        backend::settings::workspace_rename_repo_group(context, id, name)
                    });
                },
            )
        });
    }

    pub fn delete_group(self, id: String, name: String) {
        self.confirm(
            format!("删除分组「{name}」"),
            "里面的仓库会保留,只是不再分组。",
            "删除",
            true,
            move || {
                let id = id.clone();
                self.change_settings("分组未删除", move |context| {
                    backend::settings::workspace_delete_repo_group(context, id)
                });
            },
        );
    }
}

/// 供其他页面复用的「更多」菜单。
pub fn more_menu() -> nana_ui::runtime::view::El<ActionMenu> {
    widget(ActionMenu::new().trigger_icon(icons::DOTS, "更多操作"))
}

pub fn menu_item(label: &str, danger: bool, action: impl Fn() + Send + 'static) -> impl IntoView {
    widget(ActionMenuItem::new(label.to_owned()).danger(danger)).on_activate(action)
}
