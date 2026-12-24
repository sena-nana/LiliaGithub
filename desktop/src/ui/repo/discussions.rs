//! Discussions:清单、正文、评论与回复、采纳答案、关闭与锁定。

use std::collections::BTreeSet;
use std::sync::Arc;

use lilia_github_contracts::workspace::{
    GitHubCreateDiscussionCommentRequest, GitHubCreateRepositoryDiscussionRequest,
    GitHubDiscussionAnswerRequest, GitHubDiscussionStateRequest, GitHubRepositoryDiscussion,
    GitHubRepositoryDiscussionComment, GitHubRepositoryDiscussionMetadata,
    GitHubRepositoryDiscussionSummary, GitHubUpdateDiscussionCommentRequest,
};
use lilia_github_workspace::runtime::WorkspaceContext;
use lilia_github_workspace::workspace::github_discussions as backend;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{
    AnyView, IntoView, Signal, column, computed, dynamic, resource, row, signal, when,
};

use super::super::dialogs;
use super::super::kit::{self, Create, Loaded, Record, loaded};
use super::super::repositories::{menu_item, more_menu};
use super::conversation::{comment, comment_menu, markdown, reply_box};
use crate::format::relative_github_time;
use crate::state::App;

/// GitHub 单次最多返回的条数。
const PAGE: u32 = 50;
const LIST_LIMIT: usize = 100;
const COMMENT_LIMIT: usize = 500;

pub fn view(app: App, full_name: String) -> impl IntoView {
    let metadata = {
        let full_name = full_name.clone();
        resource(
            || (),
            move |()| {
                let full_name = full_name.clone();
                let request = app.call(move |context| {
                    backend::github_get_discussion_metadata(context, full_name)
                });
                async move { Loaded::new(request.await) }
            },
        )
    };
    loaded(
        metadata,
        move |metadata: &GitHubRepositoryDiscussionMetadata| {
            if metadata.enabled {
                pages(app, full_name.clone(), metadata.clone()).into_any()
            } else {
                kit::empty(icons::MESSAGES, "这个仓库没有启用 Discussions", "")
            }
        },
    )
}

async fn list_all(
    context: WorkspaceContext,
    full_name: String,
    state: String,
) -> Result<Vec<GitHubRepositoryDiscussionSummary>, String> {
    let (mut items, mut after) = (Vec::new(), None);
    loop {
        let page = backend::github_list_discussions(
            context.clone(),
            full_name.clone(),
            Some(PAGE),
            after,
            None,
            None,
            Some(state.clone()),
            None,
            None,
        )
        .await?;
        items.extend(page.items);
        after = page.page_info.end_cursor;
        if !page.page_info.has_next_page || after.is_none() || items.len() >= LIST_LIMIT {
            return Ok(items);
        }
    }
}

fn pages(
    app: App,
    full_name: String,
    metadata: GitHubRepositoryDiscussionMetadata,
) -> impl IntoView {
    let state = signal("open");
    let list = {
        let full_name = full_name.clone();
        resource(
            move || (state.get(), app.refresh_tick.get()),
            move |(state, _)| {
                let full_name = full_name.clone();
                let request =
                    app.call(move |context| list_all(context, full_name, state.to_owned()));
                async move { Loaded::new(request.await) }
            },
        )
    };
    let items = computed(move || {
        list.with(|list| {
            list.and_then(Loaded::ok)
                .map(|items| items.iter().map(record).collect::<Vec<_>>())
                .unwrap_or_default()
        })
    });
    let create = (!metadata.creatable_categories.is_empty()).then(|| {
        let (full_name, metadata) = (full_name.clone(), Arc::new(metadata));
        Create::new("发起讨论", move |app| {
            let (full_name, metadata) = (full_name.clone(), Arc::clone(&metadata));
            app.present(move |app| new_discussion(app, full_name.clone(), &metadata));
        })
    });
    kit::master_detail(kit::MasterDetail {
        app,
        review: None,
        items,
        query: signal(String::new()),
        status: kit::list_status(list),
        retry: Box::new(move || list.refetch()),
        filter: kit::state_filter(state, &[("open", "开放"), ("closed", "已关闭")]).into_any(),
        create,
        empty: (icons::MESSAGES, "没有讨论"),
        detail: Box::new(move |key| {
            key.parse().map_or_else(
                |_| ().into_any(),
                |number| detail(app, full_name.clone(), number).into_any(),
            )
        }),
    })
}

fn record(item: &GitHubRepositoryDiscussionSummary) -> Record {
    let mut detail = vec![item.category.name.clone()];
    detail.extend(item.author.as_ref().map(|author| author.login.clone()));
    if item.is_answered {
        detail.push("已解答".to_owned());
    }
    if item.comment_count > 0 {
        detail.push(format!("{} 条评论", item.comment_count));
    }
    Record {
        key: item.number.to_string(),
        title: item.title.clone(),
        detail: detail.join(" · "),
        trailing: relative_github_time(&item.updated_at),
        icon: if item.is_answered {
            icons::CIRCLE_CHECK
        } else {
            icons::MESSAGES
        },
        tone: if item.is_answered {
            StatusTone::Success
        } else {
            StatusTone::Neutral
        },
    }
}

fn new_discussion(
    app: App,
    full_name: String,
    metadata: &GitHubRepositoryDiscussionMetadata,
) -> impl IntoView + use<> {
    let category = signal(
        metadata
            .creatable_categories
            .first()
            .map(|category| Arc::<str>::from(category.id.as_str())),
    );
    let title = signal(String::new());
    let body = signal(String::new());
    dialogs::form(
        app,
        "发起讨论",
        (
            dialogs::choice(
                "分类",
                metadata
                    .creatable_categories
                    .iter()
                    .map(|category| (category.id.clone(), category.name.clone()))
                    .collect(),
                category,
            ),
            dialogs::line("标题", title, ""),
            dialogs::paragraphs("内容", body),
        ),
        "发布",
        move || dialogs::filled(title) && dialogs::filled(body) && category.with(Option::is_some),
        move || {
            let Some(category_id) = dialogs::chosen(category) else {
                return;
            };
            let full_name = full_name.clone();
            let request = GitHubCreateRepositoryDiscussionRequest {
                category_id,
                title: dialogs::taken(title),
                body: dialogs::taken(body),
            };
            app.operate_github(
                "发起讨论",
                move |context| backend::github_create_discussion(context, full_name, request),
                move |discussion| {
                    app.overlay.set(None);
                    app.focus_number.set(Some(discussion.number));
                },
            );
        },
    )
}

// ---- 详情 ----

struct Thread {
    discussion: GitHubRepositoryDiscussion,
    comments: Vec<GitHubRepositoryDiscussionComment>,
}

async fn read_thread(
    context: WorkspaceContext,
    full_name: String,
    number: u64,
) -> Result<Thread, String> {
    let discussion =
        backend::github_get_discussion(context.clone(), full_name.clone(), number).await?;
    let (mut comments, mut after) = (Vec::new(), None);
    loop {
        let page = backend::github_list_discussion_comments(
            context.clone(),
            full_name.clone(),
            number,
            Some(PAGE),
            after,
        )
        .await?;
        comments.extend(page.items);
        after = page.page_info.end_cursor;
        if !page.page_info.has_next_page || after.is_none() || comments.len() >= COMMENT_LIMIT {
            return Ok(Thread {
                discussion,
                comments,
            });
        }
    }
}

fn detail(app: App, full_name: String, number: u64) -> impl IntoView {
    // 展开的回复在刷新后保持展开。
    let expanded = signal(BTreeSet::<String>::new());
    let data = {
        let full_name = full_name.clone();
        resource(
            move || app.refresh_tick.get(),
            move |_| {
                let full_name = full_name.clone();
                let request = app.call(move |context| read_thread(context, full_name, number));
                async move { Loaded::new(request.await) }
            },
        )
    };
    loaded(data, move |thread: &Thread| {
        let discussion = &thread.discussion;
        let author = |author: &Option<_>| author_name(author.as_ref());
        let truncated = (thread.comments.len() as u64) < discussion.comment_count
            && thread.comments.len() >= COMMENT_LIMIT;
        let comments: Vec<_> = thread
            .comments
            .iter()
            .filter(|comment| comment.reply_to_id.is_none())
            .map(|comment| comment_view(app, full_name.clone(), discussion, comment, expanded))
            .collect();
        let state = [
            Some(if discussion.closed {
                "已关闭"
            } else {
                "开放"
            }),
            discussion.locked.then_some("已锁定"),
            discussion.is_answered.then_some("已解答"),
        ];
        kit::fill().children((
            kit::bar().children((
                kit::heading(discussion.title.clone()),
                kit::spacer(),
                actions(app, discussion),
            )),
            kit::scroll((
                kit::facts(
                    [
                        format!("#{number}"),
                        discussion.category.name.clone(),
                        author(&discussion.author),
                        relative_github_time(&discussion.created_at),
                    ]
                    .into_iter()
                    .chain(state.into_iter().flatten().map(str::to_owned)),
                ),
                markdown(app, &discussion.body),
                comments,
                truncated.then(|| kit::paragraph("评论较多,其余的请在 GitHub 查看")),
                if discussion.locked {
                    kit::paragraph("讨论已锁定,不能回复").into_any()
                } else {
                    send_comment(app, "回复", 88.0, discussion.id.clone(), None).into_any()
                },
            )),
        ))
    })
}

fn author_name(
    author: Option<&lilia_github_contracts::workspace::GitHubRepositoryDiscussionAuthor>,
) -> String {
    author.map_or_else(|| "已注销的用户".to_owned(), |author| author.login.clone())
}

fn actions(app: App, discussion: &GitHubRepositoryDiscussion) -> impl IntoView + use<> {
    let change = move |name: &'static str, action: &'static str| {
        let discussion_id = discussion.id.clone();
        move || {
            let request = GitHubDiscussionStateRequest {
                discussion_id: discussion_id.clone(),
                action: action.to_owned(),
            };
            app.operate_github(
                name,
                move |context| backend::github_update_discussion_state(context, request),
                |()| {},
            );
        }
    };
    let toggle = if discussion.closed {
        kit::action("重新打开", icons::MESSAGES).on_activate(change("重新打开", "reopen"))
    } else {
        kit::action("关闭", icons::CIRCLE_CHECK).on_activate(change("关闭讨论", "close"))
    };
    let lock = if discussion.locked {
        menu_item("解除锁定", false, change("解除锁定", "unlock")).into_any()
    } else {
        menu_item("锁定", false, change("锁定", "lock")).into_any()
    };
    let url = discussion.url.clone();
    row().gap(8).children((
        toggle.disabled(move || app.busy.with(Option::is_some)),
        more_menu().children((
            lock,
            menu_item("在 GitHub 查看", false, move || {
                app.open_url(url.clone())
            }),
        )),
    ))
}

fn comment_view(
    app: App,
    full_name: String,
    discussion: &GitHubRepositoryDiscussion,
    item: &GitHubRepositoryDiscussionComment,
    expanded: Signal<BTreeSet<String>>,
) -> AnyView {
    let answer = discussion.category.is_answerable.then(|| {
        let (id, marked) = (item.id.clone(), item.is_answer);
        kit::action(
            if marked {
                "取消采纳"
            } else {
                "采纳为答案"
            },
            icons::CIRCLE_CHECK,
        )
        .disabled(move || app.busy.with(Option::is_some))
        .on_activate(move || {
            let request = GitHubDiscussionAnswerRequest {
                comment_id: id.clone(),
                mark: !marked,
            };
            app.operate_github(
                if marked {
                    "取消采纳"
                } else {
                    "采纳答案"
                },
                move |context| backend::github_update_discussion_answer(context, request),
                |()| {},
            );
        })
    });
    let (own, toggled, shown) = (item.id.clone(), item.id.clone(), item.id.clone());
    let open = computed(move || expanded.with(|expanded| expanded.contains(&own)));
    let count = item.reply_count;
    let (discussion_id, locked) = (discussion.id.clone(), discussion.locked);
    column()
        .gap(6)
        .children((
            comment(
                app,
                comment_facts(item),
                &item.body,
                (answer, own_comment(app, item)),
            ),
            (count > 0 || !locked).then(|| {
                row().children(
                    kit::action(
                        move || match (open.get(), count) {
                            (true, _) => "收起回复".to_owned(),
                            (false, 0) => "回复".to_owned(),
                            (false, count) => format!("{count} 条回复"),
                        },
                        icons::CORNER_DOWN_RIGHT,
                    )
                    .on_activate(move || {
                        expanded.update(|expanded| {
                            if !expanded.remove(&toggled) {
                                expanded.insert(toggled.clone());
                            }
                        });
                    }),
                )
            }),
            when(
                move || open.get(),
                move || {
                    column().gap(12).padding(16).children((
                        (count > 0).then(|| replies(app, full_name.clone(), shown.clone())),
                        (!locked).then(|| {
                            send_comment(
                                app,
                                "回复这条评论",
                                64.0,
                                discussion_id.clone(),
                                Some(shown.clone()),
                            )
                        }),
                    ))
                },
            ),
        ))
        .into_any()
}

fn comment_facts(item: &GitHubRepositoryDiscussionComment) -> [String; 3] {
    [
        author_name(item.author.as_ref()),
        relative_github_time(&item.created_at),
        if item.is_answer { "答案" } else { "" }.to_owned(),
    ]
}

fn own_comment(
    app: App,
    item: &GitHubRepositoryDiscussionComment,
) -> Option<impl IntoView + use<>> {
    let author = item.author.as_ref().map(|author| author.login.clone());
    if author.is_none() || author != app.login() {
        return None;
    }
    let (edited, deleted) = (item.id.clone(), item.id.clone());
    Some(comment_menu(
        app,
        item.body.clone(),
        move |body| {
            let request = GitHubUpdateDiscussionCommentRequest {
                comment_id: edited.clone(),
                body,
            };
            app.operate_github(
                "编辑评论",
                move |context| backend::github_update_discussion_comment(context, request),
                move |_| app.overlay.set(None),
            );
        },
        move || {
            let id = deleted.clone();
            app.operate_github(
                "删除评论",
                move |context| backend::github_delete_discussion_comment(context, id),
                |()| {},
            );
        },
    ))
}

fn replies(app: App, full_name: String, comment_id: String) -> impl IntoView {
    let data = resource(
        || (),
        move |()| {
            let (full_name, comment_id) = (full_name.clone(), comment_id.clone());
            let request = app.call(move |context| {
                backend::github_list_discussion_comment_replies(
                    context,
                    full_name,
                    comment_id,
                    Some(PAGE),
                    None,
                )
            });
            async move { Loaded::new(request.await) }
        },
    );
    dynamic(
        move || data.get(),
        move |state: &Option<Loaded<_>>| match state {
            None => kit::meta("读取回复").into_any(),
            Some(page) => match (page.ok(), page.error()) {
                (_, Some(message)) => kit::paragraph(message.clone()).into_any(),
                (Some(page), _) => replies_page(app, page).into_any(),
                (None, None) => ().into_any(),
            },
        },
    )
}

fn replies_page(
    app: App,
    page: &lilia_github_contracts::workspace::GitHubRepositoryDiscussionCommentPage,
) -> impl IntoView + use<> {
    let rest = page.total_count.saturating_sub(page.items.len() as u64);
    column().gap(12).children((
        page.items
            .iter()
            .map(|item| comment(app, comment_facts(item), &item.body, own_comment(app, item)))
            .collect::<Vec<_>>(),
        (rest > 0).then(|| kit::paragraph(format!("还有 {rest} 条回复,请在 GitHub 查看"))),
    ))
}

fn send_comment(
    app: App,
    label: &'static str,
    height: f32,
    discussion_id: String,
    reply_to_id: Option<String>,
) -> impl IntoView {
    let draft = signal(String::new());
    reply_box(app, label, height, draft, move |body| {
        let request = GitHubCreateDiscussionCommentRequest {
            discussion_id: discussion_id.clone(),
            body,
            reply_to_id: reply_to_id.clone(),
        };
        app.operate_github(
            "回复",
            move |context| backend::github_create_discussion_comment(context, request),
            move |_| {
                draft.try_set_if_changed(String::new());
            },
        );
    })
}
