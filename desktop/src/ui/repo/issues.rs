//! Issues:清单、正文、讨论与关闭。

use lilia_github_contracts::workspace::{
    GitHubIssue, GitHubIssueDiscussion, GitHubUpdateIssueRequest,
};
use lilia_github_workspace::workspace::github;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{IntoView, computed, resource, signal};

use super::super::kit::{self, Loaded, Record};
use super::conversation::{self, Editable};
use crate::format::relative_github_time;
use crate::state::{App, Overlay};
use crate::ui::inbox::{self, Context};

pub fn view(app: App, full_name: String) -> impl IntoView {
    let state = signal("open");
    let list = {
        let full_name = full_name.clone();
        resource(
            move || (state.get(), app.refresh_tick.get()),
            move |(state, tick)| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    github::github_list_issues(
                        context,
                        full_name,
                        Some(state.to_owned()),
                        Some(100),
                        Some("updated".to_owned()),
                        Some("desc".to_owned()),
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                        Some(tick > 0),
                    )
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    let items = computed(move || {
        list.with(|list| {
            list.and_then(Loaded::ok)
                .map(|issues| issues.iter().map(record).collect::<Vec<_>>())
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
        filter: kit::state_filter(state, &[("open", "开放"), ("closed", "已关闭")]).into_any(),
        create: Some(kit::Create::overlay("新建 Issue", Overlay::NewIssue)),
        empty: (icons::CIRCLE_DOT, "没有 Issue"),
        detail: Box::new(move |key| {
            key.parse().map_or_else(
                |_| ().into_any(),
                |number| detail(app, full_name.clone(), number, None).into_any(),
            )
        }),
    })
}

fn record(issue: &GitHubIssue) -> Record {
    let mut detail = vec![format!("#{}", issue.number)];
    detail.extend(issue.author.clone());
    detail.extend(issue.labels.iter().cloned());
    Record {
        key: issue.number.to_string(),
        title: issue.title.clone(),
        detail: detail.join(" · "),
        trailing: relative_github_time(&issue.updated_at),
        icon: if issue.state == "open" {
            icons::CIRCLE_DOT
        } else {
            icons::CIRCLE_CHECK
        },
        tone: if issue.state == "open" {
            StatusTone::Success
        } else {
            StatusTone::Neutral
        },
    }
}

pub fn detail(app: App, full_name: String, number: u64, context: Option<Context>) -> impl IntoView {
    // 重新读取会重建内容,写了一半的回复要留下。
    let draft = signal(String::new());
    // 收件箱据此做决定,不使用上次保存的内容。
    let fresh = context.is_some();
    let data = {
        let full_name = full_name.clone();
        resource(
            move || app.refresh_tick.get(),
            move |tick| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    github::github_get_issue_discussion(
                        context,
                        full_name,
                        number,
                        Some(tick > 0 || fresh),
                    )
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    inbox::loaded(context, data, move |discussion: &GitHubIssueDiscussion| {
        let issue = &discussion.issue;
        let open = issue.state == "open";
        let url = issue.html_url.clone();
        let target = full_name.clone();
        kit::fill().children((
            kit::bar().children((
                kit::heading(issue.title.clone()),
                kit::spacer(),
                context.map(Context::controls),
                kit::action("编辑", icons::PENCIL).on_activate({
                    let full_name = full_name.clone();
                    let editable = Editable {
                        is_pull: false,
                        number,
                        title: issue.title.clone(),
                        body: issue.body.clone().unwrap_or_default(),
                        labels: issue.labels.clone(),
                        assignees: issue.assignees.clone(),
                    };
                    move || {
                        let (full_name, editable) = (full_name.clone(), editable.clone());
                        app.present(move |app| {
                            conversation::edit(app, full_name.clone(), editable.clone())
                        });
                    }
                }),
                kit::action("在 GitHub 查看", icons::EXTERNAL_LINK)
                    .on_activate(move || app.open_url(url.clone())),
                kit::action(
                    if open { "关闭" } else { "重新打开" },
                    if open {
                        icons::CIRCLE_CHECK
                    } else {
                        icons::CIRCLE_DOT
                    },
                )
                .disabled(move || app.busy.with(Option::is_some))
                .on_activate(move || {
                    let full_name = target.clone();
                    let request = GitHubUpdateIssueRequest {
                        state: Some(if open { "closed" } else { "open" }.to_owned()),
                        ..Default::default()
                    };
                    app.operate_github(
                        if open {
                            "关闭 Issue"
                        } else {
                            "重新打开 Issue"
                        },
                        move |context| {
                            github::github_update_issue(context, full_name, number, request)
                        },
                        |_| {},
                    );
                }),
            )),
            kit::scroll((
                kit::facts(
                    [
                        format!("#{number}"),
                        if open { "开放" } else { "已关闭" }.to_owned(),
                        issue.author.clone().unwrap_or_default(),
                        relative_github_time(&issue.created_at),
                    ]
                    .into_iter()
                    .chain((!issue.labels.is_empty()).then(|| issue.labels.join("、")))
                    .chain(
                        (!issue.assignees.is_empty())
                            .then(|| format!("负责人 {}", issue.assignees.join("、"))),
                    ),
                ),
                conversation::markdown(app, issue.body.as_deref().unwrap_or_default()),
                conversation::timeline(app, &full_name, &discussion.timeline),
                conversation::reply(app, full_name.clone(), number, draft),
            )),
        ))
    })
}
