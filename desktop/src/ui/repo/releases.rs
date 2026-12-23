//! Releases:说明、附件与新建。

use lilia_github_contracts::workspace::{GitHubRelease, GitHubReleaseAsset};
use lilia_github_workspace::workspace::github;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{IntoView, column, computed, each, resource, signal};

use super::super::kit::{self, Loaded, Record};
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
        items,
        query,
        status: kit::list_status(list),
        retry: Box::new(move || list.refetch()),
        filter: ().into_any(),
        create: Some(("新建 Release", Overlay::NewRelease)),
        empty: (icons::TAG, "还没有 Release"),
        detail: Box::new(move |key| {
            list.with(|list| {
                list.and_then(Loaded::ok)?
                    .iter()
                    .find(|release| release.id.to_string() == key)
                    .map(|release| detail(app, full_name.clone(), release).into_any())
            })
            .unwrap_or_else(|| ().into_any())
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
    let assets = release.assets.clone();
    let has_assets = !assets.is_empty();
    let assets = computed(move || assets.clone());
    kit::fill().children((
        kit::bar().children((
            kit::heading(title(release)),
            kit::spacer(),
            kit::action("在 GitHub 查看", icons::EXTERNAL_LINK)
                .on_activate(move || app.open_url(url.clone())),
            kit::action("删除", icons::TRASH)
                .disabled(move || app.busy.with(Option::is_some))
                .on_activate(move || {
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
        kit::scroll((
            kit::facts(
                [release.tag_name.clone(), release.target_commitish.clone()]
                    .into_iter()
                    .chain(kind(release).map(str::to_owned)),
            ),
            super::markdown(app, release.body.as_deref().unwrap_or_default()),
            has_assets.then(|| {
                column().gap(4).children((
                    kit::heading("附件"),
                    each(
                        assets,
                        |asset: &GitHubReleaseAsset| asset.id,
                        move |asset: GitHubReleaseAsset| {
                            let url = asset.browser_download_url.clone();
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
                            .on_activate(move || app.open_url(url.clone()))
                        },
                    )
                    .gap(2),
                ))
            }),
        )),
    ))
}
