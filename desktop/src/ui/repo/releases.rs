//! Releases:说明、附件、新建与编辑。

use lilia_github_contracts::workspace::{
    GitHubRelease, GitHubReleaseAsset, GitHubUpdateReleaseRequest,
};
use lilia_github_workspace::workspace::github;
use nana_ui::core::FileDialogKind;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{
    IntoView, checkbox, column, computed, dynamic, each, icon_button, resource, row, signal,
    spawn_local,
};

use super::super::dialogs;
use super::super::kit::{self, Loaded, Record};
use super::super::repositories::{menu_item, more_menu};
use crate::format::{file_size, relative_github_time};
use crate::state::{App, Overlay};

pub fn view(app: App, full_name: String) -> impl IntoView {
    let list = {
        let full_name = full_name.clone();
        resource(
            move || app.refresh_tick.get(),
            move |tick| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    github::github_list_releases(context, full_name, Some(tick > 0))
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    let items = computed(move || {
        list.with(|list| {
            list.and_then(Loaded::ok)
                .map(|releases| releases.iter().map(record).collect::<Vec<_>>())
                .unwrap_or_default()
        })
    });
    let query = signal(String::new());
    kit::master_detail(kit::MasterDetail {
        app,
        review: None,
        items,
        query,
        status: kit::list_status(list),
        retry: Box::new(move || list.refetch()),
        filter: ().into_any(),
        create: Some(kit::Create::overlay("新建 Release", Overlay::NewRelease)),
        empty: (icons::TAG, "还没有 Release"),
        // 清单重新读取后,打开着的说明和附件也要跟着更新。
        detail: Box::new(move |key| {
            let (full_name, key) = (full_name.clone(), key.to_string());
            dynamic(
                move || {
                    list.with(|list| {
                        list.and_then(Loaded::ok)?
                            .iter()
                            .find(|release| release.id.to_string() == key)
                            .cloned()
                    })
                },
                move |release: &Option<GitHubRelease>| match release {
                    Some(release) => detail(app, full_name.clone(), release).into_any(),
                    None => ().into_any(),
                },
            )
            .grow()
            .into_any()
        }),
    })
}

fn title(release: &GitHubRelease) -> String {
    release
        .name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| release.tag_name.clone())
}

fn kind(release: &GitHubRelease) -> Option<&'static str> {
    if release.draft {
        Some("草稿")
    } else if release.prerelease {
        Some("预发布")
    } else {
        None
    }
}

fn record(release: &GitHubRelease) -> Record {
    let mut detail = vec![release.tag_name.clone()];
    detail.extend(kind(release).map(str::to_owned));
    detail.extend(release.author.clone());
    Record {
        key: release.id.to_string(),
        title: title(release),
        detail: detail.join(" · "),
        trailing: relative_github_time(
            release
                .published_at
                .as_deref()
                .unwrap_or(&release.created_at),
        ),
        icon: icons::TAG,
        tone: if release.draft {
            StatusTone::Warning
        } else {
            StatusTone::Neutral
        },
    }
}

fn detail(app: App, full_name: String, release: &GitHubRelease) -> impl IntoView + use<> {
    let url = release.html_url.clone();
    let (id, tag) = (release.id, release.tag_name.clone());
    // 不可变的 Release 只能改说明,附件由 GitHub 锁定。
    let writable = !release.immutable;
    let assets = release.assets.clone();
    let has_assets = !assets.is_empty();
    let assets = computed(move || assets.clone());
    let (edited, edit_name) = (release.clone(), full_name.clone());
    let (upload_name, asset_name) = (full_name.clone(), full_name.clone());
    let busy = move || app.busy.with(Option::is_some);
    kit::fill().children((
        kit::bar().children((
            kit::heading(title(release)),
            kit::spacer(),
            writable.then(|| {
                kit::action("上传附件", icons::UPLOAD)
                    .disabled(busy)
                    .on_activate(move || app.upload_assets(upload_name.clone(), id))
            }),
            kit::action("编辑", icons::PENCIL)
                .disabled(busy)
                .on_activate(move || {
                    let (full_name, release) = (edit_name.clone(), edited.clone());
                    app.present(move |app| edit(app, full_name.clone(), &release));
                }),
            more_menu().children((
                menu_item("在 GitHub 查看", false, move || {
                    app.open_url(url.clone())
                }),
                menu_item("删除", true, move || {
                    let full_name = full_name.clone();
                    app.confirm(
                        format!("删除 {tag}"),
                        "附件会一起删除,Git 标签保留。",
                        "删除",
                        true,
                        move || {
                            let full_name = full_name.clone();
                            app.operate_github(
                                "删除 Release",
                                move |context| {
                                    github::github_delete_release(context, full_name, id)
                                },
                                |()| {},
                            );
                        },
                    );
                }),
            )),
        )),
        kit::scroll((
            kit::facts(
                [release.tag_name.clone(), release.target_commitish.clone()]
                    .into_iter()
                    .chain(kind(release).map(str::to_owned)),
            ),
            super::conversation::markdown(app, release.body.as_deref().unwrap_or_default()),
            has_assets.then(|| {
                column().gap(4).children((
                    kit::heading("附件"),
                    each(
                        assets,
                        |asset: &GitHubReleaseAsset| asset.id,
                        move |asset: GitHubReleaseAsset| {
                            let url = asset.browser_download_url.clone();
                            let (asset_id, name) = (asset.id, asset.name.clone());
                            let full_name = asset_name.clone();
                            kit::record(&Record {
                                key: asset.id.to_string(),
                                title: asset.name.clone(),
                                detail: format!(
                                    "{} · 下载 {} 次",
                                    file_size(asset.size),
                                    asset.download_count
                                ),
                                trailing: String::new(),
                                icon: icons::DOWNLOAD,
                                tone: StatusTone::Neutral,
                            })
                            .tools(row().children(writable.then(|| {
                                icon_button(icons::TRASH, "删除附件")
                                    .compact(true)
                                    .on_activate(move || {
                                        app.delete_asset(full_name.clone(), id, asset_id, &name);
                                    })
                            })))
                            .on_activate(move || app.open_url(url.clone()))
                        },
                    )
                    .gap(2),
                ))
            }),
        )),
    ))
}

fn edit(app: App, full_name: String, release: &GitHubRelease) -> impl IntoView + use<> {
    let id = release.id;
    let name = signal(release.name.clone().unwrap_or_default());
    let body = signal(release.body.clone().unwrap_or_default());
    let prerelease = signal(release.prerelease);
    let was_draft = release.draft;
    let draft = signal(was_draft);
    dialogs::form(
        app,
        "编辑 Release",
        (
            dialogs::line("标题", name, "默认使用标签名"),
            dialogs::paragraphs("说明", body),
            row().gap(16).children((
                checkbox("预发布").model(prerelease),
                // 发布之后不能退回草稿。
                was_draft.then(|| checkbox("草稿").model(draft)),
            )),
        ),
        "保存",
        || true,
        move || {
            let full_name = full_name.clone();
            let request = GitHubUpdateReleaseRequest {
                name: Some(name.get_untracked()),
                body: Some(body.get_untracked()),
                prerelease: Some(prerelease.get_untracked()),
                draft: was_draft.then(|| draft.get_untracked()),
                tag_name: None,
                target_commitish: None,
                make_latest: None,
            };
            app.operate_github(
                "保存 Release",
                move |context| github::github_update_release(context, full_name, id, request),
                move |_| app.overlay.set(None),
            );
        },
    )
}

impl App {
    fn upload_assets(self, full_name: String, release_id: u64) {
        spawn_local(async move {
            let files: Vec<String> = self
                .pick(FileDialogKind::OpenFiles, "选择附件")
                .await
                .into_iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect();
            if files.is_empty() {
                return;
            }
            self.operate_github(
                "上传附件",
                move |context| async move {
                    // 一个失败不影响其余文件,已上传的也要显示出来。
                    let mut failures = Vec::new();
                    for file in files {
                        let uploaded = github::github_upload_release_asset(
                            context.clone(),
                            full_name.clone(),
                            release_id,
                            file.clone(),
                            None,
                        )
                        .await;
                        if let Err(message) = uploaded {
                            failures.push(format!("{file}:{message}"));
                        }
                    }
                    Ok(failures)
                },
                move |failures| {
                    if !failures.is_empty() {
                        self.notify(StatusTone::Danger, "部分附件没有上传", failures.join("\n"));
                    }
                },
            );
        });
    }

    fn delete_asset(self, full_name: String, release_id: u64, asset_id: u64, name: &str) {
        self.confirm(
            format!("删除 {name}"),
            "删除后需要重新上传才能恢复。",
            "删除",
            true,
            move || {
                let full_name = full_name.clone();
                self.operate_github(
                    "删除附件",
                    move |context| {
                        github::github_delete_release_asset(
                            context, full_name, release_id, asset_id,
                        )
                    },
                    |()| {},
                );
            },
        );
    }
}
