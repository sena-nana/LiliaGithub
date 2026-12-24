//! 检出与合并 PR 时的浮层。

use lilia_github_contracts::checkouts::{
    PullCheckoutMode, PullCheckoutRepository, PullCheckoutState, PullMergeRequest,
};
use lilia_github_contracts::workspace::GitHubPullRequest;
use lilia_github_workspace::workspace::checkouts;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{
    IntoView, checkbox, column, segmented, segmented_option, signal, spawn_local, untrack, when,
};

use super::super::dialogs;
use super::super::inbox::check_fact;
use super::super::kit::{self, Record};
use crate::state::App;

/// 读取本地仓库此刻的状态,再继续 `next`。
fn with_local(
    app: App,
    name: &'static str,
    full_name: &str,
    pull: &GitHubPullRequest,
    next: impl FnOnce(PullCheckoutState) + 'static,
) {
    if app.busy.with_untracked(Option::is_some) {
        return;
    }
    app.busy.set(Some(name.to_owned()));
    let state = {
        let (full_name, pull) = (full_name.to_owned(), pull.clone());
        app.call(move |context| checkouts::pull_checkout_state(context, full_name, pull))
    };
    spawn_local(async move {
        let state = state.await;
        app.busy.set(None);
        match state {
            Ok(state) => next(state),
            Err(message) => {
                app.notify(StatusTone::Danger, format!("{name}失败"), message);
            }
        }
    });
}

/// 有没提交的改动时先问放在哪里。
pub fn start_checkout(app: App, full_name: String, pull: GitHubPullRequest) {
    let (own_name, own_pull) = (full_name.clone(), pull.clone());
    with_local(app, "检出", &own_name, &own_pull, move |state| match state
        .repository
        .filter(|repository| !repository.conflicted)
    {
        Some(repository) if repository.dirty > 0 => app
            .present(move |app| checkout(app, full_name.clone(), pull.clone(), repository.clone())),
        Some(repository) => app.check_out(
            full_name,
            pull,
            PullCheckoutMode::Switch,
            Some(repository.repo_id),
        ),
        None => app.check_out(full_name, pull, PullCheckoutMode::Separate, None),
    });
}

pub fn start_merge(app: App, full_name: String, pull: GitHubPullRequest, sha: Option<String>) {
    let (own_name, own_pull) = (full_name.clone(), pull.clone());
    with_local(app, "合并", &own_name, &own_pull, move |local| {
        app.present(move |app| {
            merge(
                app,
                full_name.clone(),
                pull.clone(),
                sha.clone(),
                local.clone(),
            )
        });
    });
}

/// 用户的仓库里有没提交的改动,问在哪里检出。
fn checkout(
    app: App,
    full_name: String,
    pull: GitHubPullRequest,
    repository: PullCheckoutRepository,
) -> impl IntoView {
    let mode = signal(PullCheckoutMode::Separate);
    let option = move |value: PullCheckoutMode, title: &str, detail: &str| {
        let record = move |icon, tone| Record {
            key: String::new(),
            title: String::new(),
            detail: String::new(),
            trailing: String::new(),
            icon,
            tone,
        };
        let build = {
            let (title, detail) = (title.to_owned(), detail.to_owned());
            move |chosen: bool| {
                let mut row = if chosen {
                    record(icons::CIRCLE_DOT, StatusTone::Info)
                } else {
                    record(icons::CIRCLE, StatusTone::Neutral)
                };
                row.title.clone_from(&title);
                row.detail.clone_from(&detail);
                kit::record(&row)
                    .selected(chosen)
                    .on_activate(move || mode.set(value))
            }
        };
        let other = build.clone();
        (
            when(move || mode.get() == value, move || build(true)),
            when(move || mode.get() != value, move || other(false)),
        )
    };
    let place = match &repository.branch {
        Some(branch) => format!(
            "{} 有 {} 个未提交的改动,现在在 {branch} 分支。",
            repository.name, repository.dirty
        ),
        None => format!(
            "{} 有 {} 个未提交的改动。",
            repository.name, repository.dirty
        ),
    };
    dialogs::form(
        app,
        format!("检出 #{}", pull.number),
        (
            kit::facts([repository.name.clone(), pull.head_branch.clone()]),
            kit::paragraph(place),
            column().gap(4).children((
                option(
                    PullCheckoutMode::Separate,
                    "在单独的目录里检出",
                    "现有改动和当前分支都不动",
                ),
                option(
                    PullCheckoutMode::Stash,
                    "收起改动,再切换分支",
                    "改动存为储藏,之后可以在「改动」页恢复",
                ),
            )),
        ),
        "检出",
        || true,
        move || {
            let mode = mode.get_untracked();
            app.check_out(
                full_name.clone(),
                pull.clone(),
                mode,
                (mode == PullCheckoutMode::Stash).then(|| repository.repo_id.clone()),
            );
        },
    )
}

/// 选择合并方式,以及合并之后要做的收尾。
fn merge(
    app: App,
    full_name: String,
    pull: GitHubPullRequest,
    sha: Option<String>,
    local: PullCheckoutState,
) -> impl IntoView {
    let method = signal("squash");
    let choice = move |value: &'static str, label: &'static str| {
        segmented_option(label)
            .selected(move || method.get() == value)
            .on_select(move || method.set(value))
    };
    let repository = local.repository;
    // 单独目录里的分支在应用自己保存的仓库里时,没有用户的仓库,但同样会删除。
    let has_head = local.checkout.is_some()
        || repository
            .as_ref()
            .is_some_and(|repository| repository.has_head);
    let has_base = repository
        .as_ref()
        .is_some_and(|repository| repository.has_base);
    let repo_id = repository.map(|repository| repository.repo_id);
    let cross = pull.cross_repository;
    let deletable = !cross || has_head;
    let delete_branch =
        signal(deletable && (cross || app.is_disposable_branch(&full_name, &pull.head_branch)));
    let update_base = signal(has_base);
    let failed_checks = untrack(|| app.known_pull(&full_name, pull.number))
        .filter(|pull| pull.checks.failed > 0)
        .map(|pull| check_fact(pull.checks).2);
    let base = pull.base_branch.clone();
    let repository_name = full_name
        .rsplit('/')
        .next()
        .unwrap_or(&full_name)
        .to_owned();
    let (head_label, base_label) = (
        format!("删除 {}", pull.head_branch),
        format!("更新本地的 {base}"),
    );
    dialogs::form(
        app,
        format!("合并 #{}", pull.number),
        (
            kit::facts([repository_name, format!("{} → {base}", pull.head_branch)]),
            failed_checks.map(|text| kit::fact(icons::CIRCLE_X, StatusTone::Danger, text)),
            column().gap(6).children((
                segmented().children((
                    choice("squash", "压缩合并"),
                    choice("merge", "合并提交"),
                    choice("rebase", "变基合并"),
                )),
                kit::meta(move || match method.get() {
                    "squash" => format!("所有提交压缩成一个,再合入 {base}"),
                    "rebase" => format!("提交逐个变基到 {base}"),
                    _ => format!("在 {base} 上新建一个合并提交"),
                }),
            )),
            deletable.then(|| {
                column().gap(2).children((
                    checkbox(head_label).model(delete_branch),
                    kit::meta(match (cross, has_head) {
                        (true, _) => "只删除本地的这个分支",
                        (false, true) => "GitHub 和本地的这个分支都会删除",
                        (false, false) => "删除 GitHub 上的这个分支",
                    }),
                ))
            }),
            has_base.then(|| checkbox(base_label).model(update_base)),
        ),
        "合并",
        || true,
        move || {
            let request = PullMergeRequest {
                method: method.get_untracked().to_owned(),
                sha: sha.clone(),
                delete_branch: delete_branch.get_untracked(),
                update_base: update_base.get_untracked(),
            };
            app.merge_pull(full_name.clone(), pull.clone(), request, repo_id.clone());
        },
    )
}
