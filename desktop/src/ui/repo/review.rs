//! 审查页:左边是文件清单与已看标记,右边是全部文件的差异,讨论就在对应的行下面。

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use lilia_github_contracts::code_review::{
    GitHubCreatePullRequestLineCommentRequest, GitHubPullRequestChangedFile,
    GitHubPullRequestCodeReviewEvent, GitHubPullRequestDiffSide, GitHubPullRequestReviewThread,
    GitHubReplyPullRequestReviewThreadRequest, GitHubSubmitPullRequestCodeReviewRequest,
};
use lilia_github_workspace::workspace::code_review;
use nana_ui::core::SpacingStep;
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    AnyView, EntityRef, IntoView, NodeRef, Signal, checkbox, column, computed, dynamic, each,
    entity_ref, icon, node_ref, on_mount, resource, row, signal, spawn_local, text_area,
    watch_effect, when, widget,
};
use nana_ui::runtime::{
    AppContext, DiffEvent, DiffHunk, DiffLayout, DiffLine, DiffLineKind, DiffReviewActions,
    DiffView, ListItem, ScrollOffset, ScrollView, SemanticColorRole, Stack, Text, ToggleChanged,
};

use super::super::dialogs;
use super::super::kit::{self, Loaded};
use super::conversation;
use crate::format::relative_github_time;
use crate::state::App;

/// 清单一列与差异一列共用的审查状态。由放清单的页面持有。
#[derive(Clone, Copy)]
pub struct Review {
    /// 清单一列正在显示文件。
    pub open: Signal<bool>,
    /// 只看这个提交之后的改动。
    pub since: Signal<Option<String>>,
    /// 新旧两栏并排。
    pub split: Signal<bool>,
    files: Signal<Vec<File>>,
    /// 标为已看的文件与当时的内容编号。
    seen: Signal<HashMap<String, String>>,
    current: Signal<Option<String>>,
    /// 每次点文件都是一次新的跳转。
    jump: Signal<Option<(u64, String)>>,
}

#[derive(Clone, PartialEq)]
struct File {
    path: String,
    /// 文件内容的编号;为空时文件已经没有改动。
    sha: String,
    additions: u64,
    deletions: u64,
    hunks: Vec<DiffHunk>,
    /// 差异内容的摘要。同一份文件与不同的提交比较时也不同。
    diff: u64,
    /// 相对目标分支的全部改动,而不是只有后来的提交。
    whole: bool,
    /// 差异太大,GitHub 没有给出全部。
    truncated: bool,
    url: Option<String>,
    threads: Vec<GitHubPullRequestReviewThread>,
}

impl File {
    fn open_threads(&self) -> usize {
        self.threads
            .iter()
            .filter(|thread| !thread.is_resolved)
            .count()
    }

    /// 变化时才重建这个文件。
    fn version(&self) -> String {
        let diff = format!("{:x}{}", self.diff, self.whole);
        let threads = self.threads.iter().flat_map(|thread| {
            let comments = thread
                .comments
                .iter()
                .flat_map(|comment| [comment.id.as_str(), comment.updated_at.as_str()]);
            [
                thread.id.as_str(),
                if thread.is_resolved { "+" } else { "-" },
            ]
            .into_iter()
            .chain(comments)
        });
        [self.path.as_str(), self.sha.as_str(), diff.as_str()]
            .into_iter()
            .chain(threads)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// 差异里的一段:连续的行,或插在行下面的讨论。
#[derive(Debug, PartialEq)]
enum Piece {
    Lines(DiffHunk),
    Threads(Vec<usize>),
}

/// 把未解决的讨论放到所在的行下面。返回的编号是在差异里找不到位置的讨论。
fn pieces(
    hunks: &[DiffHunk],
    threads: &[GitHubPullRequestReviewThread],
    whole: bool,
) -> (Vec<Piece>, Vec<usize>) {
    let mut left: Vec<usize> = (0..threads.len())
        .filter(|index| !threads[*index].is_resolved)
        .collect();
    let mut pieces = Vec::new();
    for hunk in hunks {
        // 只留下所在的函数或段落,行号已经说明了位置。
        let mut header = hunk
            .header
            .splitn(3, "@@")
            .nth(2)
            .map(str::trim)
            .unwrap_or_default()
            .to_owned();
        let mut lines = Vec::new();
        for line in hunk.lines.iter() {
            lines.push(line.clone());
            let here: Vec<usize> = left
                .extract_if(.., |index| {
                    let thread = &threads[*index];
                    // 旧版本的行号只在全部改动里对得上。
                    (whole || thread.side.as_deref() != Some("LEFT")) && is_on(thread, line)
                })
                .collect();
            if !here.is_empty() {
                pieces.push(Piece::Lines(DiffHunk::new(
                    std::mem::take(&mut header),
                    std::mem::take(&mut lines),
                )));
                pieces.push(Piece::Threads(here));
            }
        }
        if !lines.is_empty() {
            pieces.push(Piece::Lines(DiffHunk::new(header, lines)));
        }
    }
    (pieces, left)
}

fn is_on(thread: &GitHubPullRequestReviewThread, line: &DiffLine) -> bool {
    let number = if thread.side.as_deref() == Some("LEFT") {
        line.old_number.filter(|_| line.kind != DiffLineKind::Added)
    } else {
        line.new_number
            .filter(|_| line.kind != DiffLineKind::Removed)
    };
    number.is_some() && number.map(u64::from) == thread.line
}

/// 一次读到的审查内容。
struct Content {
    head_sha: String,
    files: Vec<File>,
}

fn content(
    head_sha: String,
    files: Vec<GitHubPullRequestChangedFile>,
    threads: Vec<GitHubPullRequestReviewThread>,
    whole: bool,
) -> Content {
    let mut files: Vec<File> = files
        .into_iter()
        .map(|file| File {
            hunks: DiffHunk::parse_unified(file.patch.as_deref().unwrap_or_default()),
            diff: {
                let mut hasher = DefaultHasher::new();
                file.patch.hash(&mut hasher);
                hasher.finish()
            },
            whole,
            path: file.filename,
            sha: file.sha,
            additions: file.additions,
            deletions: file.deletions,
            truncated: file.truncated,
            url: file.blob_url,
            threads: Vec::new(),
        })
        .collect();
    for thread in threads {
        if let Some(file) = files.iter_mut().find(|file| file.path == thread.path) {
            file.threads.push(thread);
        } else if whole {
            // 讨论还在,但文件后来不再有改动。
            files.push(File {
                path: thread.path.clone(),
                sha: String::new(),
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
                diff: 0,
                whole,
                truncated: false,
                url: None,
                threads: vec![thread],
            });
        }
    }
    Content { head_sha, files }
}

impl Default for Review {
    fn default() -> Self {
        Self {
            open: signal(false),
            since: signal(None),
            split: signal(false),
            files: signal(Vec::new()),
            seen: signal(HashMap::new()),
            current: signal(None),
            jump: signal(None),
        }
    }
}

impl Review {
    /// 换到另一个 PR 时重新开始。
    pub fn reset(self) {
        self.open.set_if_changed(false);
        self.since.set_if_changed(None);
        self.files.set_if_changed(Vec::new());
        self.seen.set_if_changed(HashMap::new());
        self.current.set_if_changed(None);
        self.jump.set_if_changed(None);
    }

    /// 平时显示 `list`,审查时换成文件清单。
    pub fn beside(self, back: &'static str, list: impl IntoView) -> impl IntoView {
        kit::fill().children((
            kit::fill().visible(move || !self.open.get()).children(list),
            dynamic(self.open, move |open: &bool| {
                if *open {
                    self.file_list(back).into_any()
                } else {
                    ().into_any()
                }
            }),
        ))
    }

    fn is_seen(self, path: &str, sha: &str) -> bool {
        self.seen
            .with(|seen| seen.get(path).is_some_and(|known| known == sha))
    }

    fn file_list(self, back: &'static str) -> impl IntoView {
        let rows = computed(move || {
            self.files.with(|files| {
                files
                    .iter()
                    .map(|file| FileRow {
                        path: file.path.clone(),
                        additions: file.additions,
                        deletions: file.deletions,
                        open_threads: file.open_threads(),
                        seen: self.is_seen(&file.path, &file.sha),
                    })
                    .collect::<Vec<_>>()
            })
        });
        kit::fill().children((
            kit::bar().children(
                kit::action(back, icons::CHEVRON_LEFT).on_activate(move || self.open.set(false)),
            ),
            kit::scroll_list(
                column().gap(2).children((
                    kit::meta(move || {
                        rows.with(|rows| {
                            let seen = rows.iter().filter(|row| row.seen).count();
                            format!("{} 个文件 · 已看 {seen}", rows.len())
                        })
                    }),
                    each(
                        rows,
                        |row: &FileRow| row.clone(),
                        move |file: FileRow| self.file_row(file),
                    )
                    .gap(2),
                )),
            ),
        ))
    }

    fn file_row(self, file: FileRow) -> impl IntoView {
        let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        let mut title = Text::new(name).truncating();
        if file.seen {
            title = title.color(SemanticColorRole::Muted);
        }
        let (own, path) = (file.path.clone(), file.path.clone());
        widget(ListItem::new(file.path.clone()).auto_height(true))
            .height(kit::px(kit::RECORD_HEIGHT))
            .leading(if file.seen {
                icon(icons::CIRCLE_CHECK).foreground(Some(SemanticColorRole::Success))
            } else {
                icon(icons::FILE).foreground(Some(SemanticColorRole::Muted))
            })
            .content(
                widget(Stack::fill_row(0.0).gap_step(SpacingStep::Sm)).children((
                    column()
                        .gap(2)
                        .min_width(kit::px(0.0))
                        .flex_grow(Some(1.0))
                        .flex_shrink(Some(1.0))
                        .children((
                            widget(title),
                            (!folder.is_empty()).then(|| kit::meta(folder.to_owned())),
                        )),
                    (file.open_threads > 0).then(|| {
                        row().gap(4).flex_shrink(Some(0.0)).children((
                            icon(icons::MESSAGE).foreground(Some(SemanticColorRole::Warning)),
                            kit::meta(file.open_threads.to_string())
                                .foreground(Some(SemanticColorRole::Warning)),
                        ))
                    }),
                    counts(file.additions, file.deletions),
                )),
            )
            .selected(move || self.current.with(|current| current.as_ref() == Some(&own)))
            .on_activate(move || {
                self.current.set(Some(path.clone()));
                let next = self
                    .jump
                    .with_untracked(|jump| jump.as_ref().map_or(0, |(count, _)| count + 1));
                self.jump.set(Some((next, path.clone())));
            })
    }

    fn mark(self, app: App, full_name: String, number: u64, file: (String, String), seen: bool) {
        self.seen.update(|all| {
            if seen {
                all.insert(file.0, file.1);
            } else {
                all.remove(&file.0);
            }
        });
        let files = self.seen.get_untracked();
        let task = app.call_sync(move |context| {
            code_review::review_set_seen(context, full_name, number, files)
        });
        spawn_local(async move {
            if let Err(message) = task.await {
                app.notify(
                    nana_ui::runtime::StatusTone::Danger,
                    "已看标记未保存",
                    message,
                );
            }
        });
    }

    /// 全部文件的差异与讨论。`own` 表示这是自己的 PR,不能审查自己。
    pub fn page(
        self,
        app: App,
        full_name: String,
        number: u64,
        own: bool,
        draft: Signal<String>,
    ) -> impl IntoView {
        let marks = {
            let full_name = full_name.clone();
            app.call_sync(move |context| code_review::review_get_seen(context, full_name, number))
        };
        spawn_local(async move {
            if let Ok(seen) = marks.await {
                self.seen.set(seen);
            }
        });
        let data = {
            let full_name = full_name.clone();
            resource(
                move || (app.refresh_tick.get(), self.since.get()),
                move |(_, since)| {
                    let full_name = full_name.clone();
                    let request = app.call(move |context| async move {
                        let review = code_review::github_get_pull_request_code_review(
                            context.clone(),
                            full_name.clone(),
                            number,
                        )
                        .await?;
                        let whole = since.is_none();
                        let files = match since {
                            None => review.files,
                            Some(base) => {
                                code_review::github_compare_commits(
                                    context,
                                    full_name,
                                    base,
                                    review.head_sha.clone(),
                                )
                                .await?
                                .files
                            }
                        };
                        Ok(content(review.head_sha, files, review.threads, whole))
                    });
                    async move { Loaded::new(request.await) }
                },
            )
        };
        kit::live(
            data,
            || (),
            move |content: kit::Latest<Content>| {
                watch_effect(move || {
                    let files = content.with(|content| content.files.clone());
                    let current = self.current.get_untracked();
                    if !files
                        .iter()
                        .any(|file| Some(&file.path) == current.as_ref())
                    {
                        self.current
                            .set(files.first().map(|file| file.path.clone()));
                    }
                    self.files.set_if_changed(files);
                });
                let scroll = entity_ref::<ScrollView>();
                let anchors = signal(HashMap::<String, NodeRef>::new());
                let comment = {
                    let full_name = full_name.clone();
                    move |path: &str, line: &DiffLine| {
                        let head = content.with_untracked(|content| content.head_sha.clone());
                        app.comment_line(full_name.clone(), number, head, path, line);
                    }
                };
                let context = Shared {
                    app,
                    review: self,
                    full_name: full_name.clone(),
                    number,
                    anchors,
                    comment: Arc::new(comment),
                };
                kit::fill().children((
                    kit::scroll_in(
                        scroll,
                        (
                            tools(self, app, full_name.clone(), number, own, draft),
                            each(self.files, File::version, move |file: File| {
                                file_view(&context, file)
                            })
                            .gap(20),
                        ),
                    ),
                    dynamic(self.jump, move |target: &Option<(u64, String)>| {
                        if let Some((_, path)) = target.clone() {
                            on_mount(move |cx| scroll_to_file(cx, scroll, anchors, &path));
                        }
                    }),
                ))
            },
        )
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FileRow {
    path: String,
    additions: u64,
    deletions: u64,
    open_threads: usize,
    seen: bool,
}

fn counts(additions: u64, deletions: u64) -> impl IntoView {
    row().gap(6).flex_shrink(Some(0.0)).children((
        kit::meta(format!("+{additions}")).foreground(Some(SemanticColorRole::Success)),
        kit::meta(format!("−{deletions}")).foreground(Some(SemanticColorRole::Danger)),
    ))
}

fn scroll_to_file(
    cx: &mut AppContext,
    scroll: EntityRef<ScrollView>,
    anchors: Signal<HashMap<String, NodeRef>>,
    path: &str,
) {
    let target = anchors
        .with_untracked(|anchors| anchors.get(path).copied())
        .and_then(|node| node.get_untracked());
    let (Some(target), Some(scroll)) = (target, scroll.get()) else {
        return;
    };
    let top = |id| cx.world().layout_box(id).map(|area| area.y);
    let (Some(to), Some(from)) = (top(target), top(scroll.stable_id())) else {
        return;
    };
    let _ = cx.scroll_to(
        scroll,
        ScrollOffset {
            x: 0.0,
            y: (to - from - 8.0).max(0.0),
        },
    );
}

/// 评论某个文件的一行。
type OnLine = Arc<dyn Fn(&str, &DiffLine) + Send + Sync>;

#[derive(Clone)]
struct Shared {
    app: App,
    review: Review,
    full_name: String,
    number: u64,
    anchors: Signal<HashMap<String, NodeRef>>,
    comment: OnLine,
}

fn file_view(shared: &Shared, file: File) -> impl IntoView + use<> {
    let Shared {
        app,
        review,
        full_name,
        number,
        anchors,
        ..
    } = shared.clone();
    let anchor = node_ref();
    anchors.update(|anchors| {
        anchors.insert(file.path.clone(), anchor);
    });
    let identity = (file.path.clone(), file.sha.clone());
    let seen = {
        let (path, sha) = identity.clone();
        move || review.is_seen(&path, &sha)
    };
    let gone = file.sha.is_empty();
    let (placed, left) = pieces(&file.hunks, &file.threads, file.whole);
    let body: Vec<AnyView> = if gone {
        vec![kit::paragraph("这个文件已经没有改动").into_any()]
    } else if placed.is_empty() {
        vec![
            kit::line()
                .children((
                    kit::paragraph(if file.truncated {
                        "差异太大,没有显示"
                    } else {
                        "没有可显示的文本差异"
                    }),
                    file.url.clone().filter(|_| file.truncated).map(|url| {
                        kit::action("在 GitHub 查看", icons::BRAND_GITHUB)
                            .on_activate(move || app.open_url(url.clone()))
                    }),
                ))
                .into_any(),
        ]
    } else {
        placed
            .into_iter()
            .map(|piece| match piece {
                Piece::Lines(hunk) => lines(shared, file.path.clone(), file.whole, hunk),
                Piece::Threads(indexes) => threads(app, &full_name, &file.threads, &indexes, false),
            })
            .collect()
    };
    let resolved: Vec<_> = file
        .threads
        .iter()
        .filter(|thread| thread.is_resolved)
        .cloned()
        .collect();
    let leftover = (!left.is_empty()).then(|| threads(app, &full_name, &file.threads, &left, true));
    column().gap(6).children((
        kit::line().node_ref(anchor).children((
            widget(Text::new(file.path.clone()).truncating())
                .flex_shrink(Some(1.0))
                .min_width(kit::px(0.0)),
            kit::spacer(),
            counts(file.additions, file.deletions),
            (!gone).then(|| {
                let full_name = full_name.clone();
                checkbox("已看")
                    .checked(seen)
                    .on_change(move |event: &ToggleChanged| {
                        review.mark(
                            app,
                            full_name.clone(),
                            number,
                            identity.clone(),
                            event.checked,
                        );
                    })
            }),
        )),
        body,
        leftover,
        (!resolved.is_empty()).then(|| resolved_threads(app, full_name, resolved)),
    ))
}

fn lines(shared: &Shared, path: String, whole: bool, hunk: DiffHunk) -> AnyView {
    let split = shared.review.split;
    let layout = move || {
        if split.get() {
            DiffLayout::Split
        } else {
            DiffLayout::Unified
        }
    };
    let shown = hunk.lines.clone();
    let comment = Arc::clone(&shared.comment);
    kit::diff(
        DiffView::new([hunk])
            .layout_toolbar(false)
            // 只看一部分提交时,行号不一定对得上 PR 的差异。
            .review_actions(if whole {
                DiffReviewActions::LineOnly
            } else {
                DiffReviewActions::None
            })
            .accept_label("评论")
            .allow_reject(false)
            .line_actions_on_hover(true),
    )
    .bind(move |view| view.layout = layout())
    .on(move |event: &DiffEvent| {
        if let DiffEvent::LineAccepted { line, .. } = event
            && let Some(line) = shown.get(*line)
        {
            comment(&path, line);
        }
    })
    .into_any()
}

/// 缩进在所属行下面的讨论。`displaced` 的讨论找不到对应的行,写明原来的位置。
fn threads(
    app: App,
    full_name: &str,
    all: &[GitHubPullRequestReviewThread],
    indexes: &[usize],
    displaced: bool,
) -> AnyView {
    indented(
        indexes
            .iter()
            .map(|index| thread(app, full_name.to_owned(), &all[*index], displaced))
            .collect::<Vec<_>>(),
    )
    .into_any()
}

fn indented(content: impl IntoView) -> impl IntoView {
    kit::line().gap(0).children((
        column().width(kit::px(64.0)).flex_shrink(Some(0.0)),
        column()
            .gap(8)
            .min_width(kit::px(0.0))
            .flex_grow(Some(1.0))
            .flex_shrink(Some(1.0))
            .children(content),
    ))
}

fn thread(
    app: App,
    full_name: String,
    thread: &GitHubPullRequestReviewThread,
    displaced: bool,
) -> AnyView {
    let comments: Vec<_> = thread
        .comments
        .iter()
        .map(|comment| {
            conversation::comment(
                app,
                [
                    comment.author.clone(),
                    relative_github_time(&comment.created_at),
                ],
                &comment.body,
                (),
            )
        })
        .collect();
    let place = displaced.then(|| {
        kit::meta(match thread.line.or(thread.original_line) {
            Some(line) => format!("第 {line} 行"),
            None => "关于整个文件".to_owned(),
        })
    });
    let busy = move || app.busy.with(Option::is_some);
    let resolved = thread.is_resolved;
    let (reply_name, reply_id, id) = (full_name.clone(), thread.id.clone(), thread.id.clone());
    kit::card()
        .children(
            column().gap(12).children((
                place,
                comments,
                kit::line().children((
                    kit::action("回复", icons::CORNER_DOWN_RIGHT).on_activate(move || {
                        app.reply_thread(reply_name.clone(), reply_id.clone());
                    }),
                    kit::action(
                        if resolved {
                            "重新打开"
                        } else {
                            "标为已解决"
                        },
                        if resolved {
                            icons::ARROW_BACK_UP
                        } else {
                            icons::CIRCLE_CHECK
                        },
                    )
                    .disabled(busy)
                    .on_activate(move || {
                        app.resolve_thread(full_name.clone(), id.clone(), !resolved);
                    }),
                )),
            )),
        )
        .into_any()
}

/// 已解决的讨论收成一行,点开才显示。
fn resolved_threads(
    app: App,
    full_name: String,
    resolved: Vec<GitHubPullRequestReviewThread>,
) -> impl IntoView {
    let open = signal(false);
    indented((
        kit::line().children(
            kit::action(
                format!("{} 条讨论已解决", resolved.len()),
                icons::CIRCLE_CHECK,
            )
            .on_activate(move || open.update(|open| *open = !*open)),
        ),
        when(
            move || open.get(),
            move || {
                column().gap(8).children(
                    resolved
                        .iter()
                        .map(|own| thread(app, full_name.clone(), own, false))
                        .collect::<Vec<_>>(),
                )
            },
        ),
    ))
}

impl App {
    fn resolve_thread(self, full_name: String, id: String, resolved: bool) {
        self.operate_github(
            if resolved {
                "标为已解决"
            } else {
                "重新打开讨论"
            },
            move |context| {
                code_review::github_resolve_pull_request_review_thread(
                    context, full_name, id, resolved,
                )
            },
            |()| {},
        );
    }

    fn reply_thread(self, full_name: String, thread_id: String) {
        self.present(move |app| {
            let (full_name, thread_id) = (full_name.clone(), thread_id.clone());
            dialogs::editor(app, "回复讨论", String::new(), "发送", move |body| {
                let full_name = full_name.clone();
                let request = GitHubReplyPullRequestReviewThreadRequest {
                    thread_id: thread_id.clone(),
                    body,
                };
                app.operate_github(
                    "回复",
                    move |context| {
                        code_review::github_reply_pull_request_review_thread(
                            context, full_name, request,
                        )
                    },
                    move |_| app.overlay.set(None),
                );
            })
        });
    }

    fn comment_line(
        self,
        full_name: String,
        number: u64,
        commit_id: String,
        path: &str,
        line: &DiffLine,
    ) {
        // 删除的行只存在于旧版本,其余的按新版本定位。
        let (side, line) = if line.kind == DiffLineKind::Removed {
            (GitHubPullRequestDiffSide::Left, line.old_number)
        } else {
            (GitHubPullRequestDiffSide::Right, line.new_number)
        };
        let Some(line) = line.map(u64::from) else {
            return;
        };
        let path = path.to_owned();
        self.present(move |app| {
            let (full_name, commit_id, path) = (full_name.clone(), commit_id.clone(), path.clone());
            let body = signal(String::new());
            dialogs::form(
                app,
                "评论这一行",
                (
                    kit::facts([format!("{path}:{line}")]),
                    dialogs::paragraphs("内容", body),
                ),
                "发送",
                move || dialogs::filled(body),
                move || {
                    let full_name = full_name.clone();
                    let request = GitHubCreatePullRequestLineCommentRequest {
                        body: dialogs::taken(body),
                        commit_id: commit_id.clone(),
                        path: path.clone(),
                        line,
                        side,
                        start_line: None,
                        start_side: None,
                    };
                    app.operate_github(
                        "评论",
                        move |context| {
                            code_review::github_create_pull_request_line_comment(
                                context, full_name, number, request,
                            )
                        },
                        move |_| app.overlay.set(None),
                    );
                },
            )
        });
    }
}

/// 差异上方的一行:切换范围、打开文件列表,以及提交审查。
fn tools(
    review: Review,
    app: App,
    full_name: String,
    number: u64,
    own: bool,
    draft: Signal<String>,
) -> impl IntoView {
    // 写了一半的意见回来时要看得到。
    let writing = signal(draft.with_untracked(|draft| !draft.is_empty()));
    column().gap(8).children((
        kit::line().children((
            when(
                move || review.since.with(Option::is_some),
                move || {
                    kit::action("显示全部改动", icons::ARROW_BACK_UP)
                        .on_activate(move || review.since.set(None))
                },
            ),
            when(
                move || !review.open.get(),
                move || {
                    kit::action("文件列表", icons::LIST).on_activate(move || review.open.set(true))
                },
            ),
            kit::spacer(),
            (!own).then(|| {
                kit::action(
                    move || {
                        if writing.get() {
                            "收起审查"
                        } else {
                            "提交审查"
                        }
                        .to_owned()
                    },
                    icons::EYE_CHECK,
                )
                .on_activate(move || writing.update(|writing| *writing = !*writing))
            }),
        )),
        submit_review(app, full_name, number, writing, draft),
    ))
}

fn submit_review(
    app: App,
    full_name: String,
    number: u64,
    open: Signal<bool>,
    body: Signal<String>,
) -> impl IntoView {
    let submit = move |name: &'static str, event: GitHubPullRequestCodeReviewEvent| {
        let full_name = full_name.clone();
        move || {
            let full_name = full_name.clone();
            let request = GitHubSubmitPullRequestCodeReviewRequest {
                event,
                body: Some(body.get_untracked().trim().to_owned()).filter(|body| !body.is_empty()),
            };
            app.operate_github(
                name,
                move |context| {
                    code_review::github_submit_pull_request_code_review(
                        context, full_name, number, request,
                    )
                },
                // 提交期间可能已经离开这一页。
                move |_| {
                    body.try_set_if_changed(String::new());
                },
            );
        }
    };
    let busy = move || app.busy.with(Option::is_some);
    let silent = move || busy() || body.with(|body| body.trim().is_empty());
    when(
        move || open.get(),
        move || {
            column().gap(8).children((
                text_area()
                    .label(Some(Arc::from("审查意见")))
                    .placeholder("审查意见")
                    .height(kit::px(88.0))
                    .model(body),
                kit::line().children((
                    kit::spacer(),
                    kit::action("评论", icons::MESSAGE)
                        .disabled(silent)
                        .on_activate(submit("评论", GitHubPullRequestCodeReviewEvent::Comment)),
                    kit::action("要求修改", icons::X)
                        .disabled(silent)
                        .on_activate(submit(
                            "要求修改",
                            GitHubPullRequestCodeReviewEvent::RequestChanges,
                        )),
                    kit::primary("批准", icons::CHECK)
                        .disabled(busy)
                        .on_activate(submit("批准", GitHubPullRequestCodeReviewEvent::Approve)),
                )),
            ))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn thread(
        id: &str,
        side: &str,
        line: Option<u64>,
        resolved: bool,
    ) -> GitHubPullRequestReviewThread {
        serde_json::from_value(json!({
            "id": id, "isResolved": resolved, "path": "a.rs", "line": line, "side": side,
            "comments": []
        }))
        .unwrap()
    }

    #[test]
    fn open_threads_sit_under_their_line_on_the_right_side_of_the_diff() {
        let hunks = DiffHunk::parse_unified(
            "@@ -1,3 +1,3 @@ fn sync()\n one\n-two\n+TWO\n three\n@@ -9,1 +9,1 @@\n nine",
        );
        let threads = [
            thread("旧版本的行", "LEFT", Some(2), false),
            thread("新版本的行", "RIGHT", Some(2), false),
            thread("已解决", "RIGHT", Some(1), true),
            thread("行不在了", "RIGHT", Some(40), false),
            thread("没有行号", "RIGHT", None, false),
        ];
        let (_, unplaced) = pieces(&hunks, &threads, false);
        assert_eq!(unplaced, [0, 3, 4]);
        let (pieces, left) = pieces(&hunks, &threads, true);
        let shape: Vec<_> = pieces
            .iter()
            .map(|piece| match piece {
                Piece::Lines(hunk) => (hunk.header.to_string(), hunk.lines.len(), Vec::new()),
                Piece::Threads(indexes) => (String::new(), 0, indexes.clone()),
            })
            .collect();
        assert_eq!(
            shape,
            [
                ("fn sync()".to_owned(), 2, vec![]),
                (String::new(), 0, vec![0]),
                (String::new(), 1, vec![]),
                (String::new(), 0, vec![1]),
                (String::new(), 1, vec![]),
                (String::new(), 1, vec![]),
            ]
        );
        assert_eq!(left, [3, 4]);
    }
}
