//! 改动:左边选文件并提交,右边看差异或处理冲突。

use std::sync::Arc;

use lilia_github_contracts::commits::RepoHunkAction;
use lilia_github_contracts::workspace::{
    RepoChange, RepoCommitResult, RepoConflictFile, RepoConflictOperation, RepoOperationResult,
    RepoStashDetail,
};
use lilia_github_workspace::workspace::{hunks, repos};
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    AnyView, Computed, IntoView, Signal, checkbox, column, computed, dynamic, each_virtual,
    icon_button, resource, row, signal, text_area, untrack, when, widget,
};
use nana_ui::runtime::{
    Checkbox, DiffEvent, DiffHunk, DiffLineKind, DiffReviewActions, DiffView, LengthSpec, ListItem,
    StatusTone, ToggleChanged,
};

use super::super::kit::{self, Loaded, loaded};
use super::super::repositories::{menu_item, more_menu};
use crate::state::{App, Outcome};

const LIST_WIDTH: f32 = 340.0;
const ROW_HEIGHT: f32 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Group {
    Conflict,
    Staged,
    Unstaged,
    Stash,
}

impl Group {
    const fn label(self) -> &'static str {
        match self {
            Self::Conflict => "冲突",
            Self::Staged => "已暂存",
            Self::Unstaged => "未暂存",
            Self::Stash => "储藏",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Selection {
    group: Group,
    path: String,
}

#[derive(Clone, PartialEq)]
enum Row {
    Header {
        group: Group,
        count: usize,
    },
    Entry {
        selection: Selection,
        label: String,
        status: String,
    },
}

fn rows(changes: &[RepoChange], stashes: &[(String, String)]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut push = |group: Group, entries: Vec<(String, String, String)>| {
        if entries.is_empty() {
            return;
        }
        rows.push(Row::Header {
            group,
            count: entries.len(),
        });
        rows.extend(entries.into_iter().map(|(path, label, status)| Row::Entry {
            selection: Selection { group, path },
            label,
            status,
        }));
    };
    let files = |keep: &dyn Fn(&RepoChange) -> bool, status: &dyn Fn(&RepoChange) -> String| {
        changes
            .iter()
            .filter(|change| keep(change))
            .map(|change| (change.path.clone(), file_label(change), status(change)))
            .collect::<Vec<_>>()
    };
    push(
        Group::Conflict,
        files(&|change| change.conflicted, &|_| "冲突".to_owned()),
    );
    push(
        Group::Staged,
        files(&|change| change.staged && !change.conflicted, &|change| {
            status_text(&change.index_status)
        }),
    );
    push(
        Group::Unstaged,
        files(
            &|change| (change.unstaged || change.untracked) && !change.conflicted,
            &|change| status_text(&change.worktree_status),
        ),
    );
    push(
        Group::Stash,
        stashes
            .iter()
            .map(|(id, message)| (id.clone(), message.clone(), String::new()))
            .collect(),
    );
    rows
}

/// 文件名在前、目录在后,窄列里先看到最能区分的部分。
fn file_label(change: &RepoChange) -> String {
    match change.path.trim_end_matches('/').rsplit_once('/') {
        Some((directory, name)) => format!("{name}  {directory}"),
        None => change.path.clone(),
    }
}

fn status_text(code: &str) -> String {
    match code {
        "?" => "新增",
        "A" => "新增",
        "M" => "修改",
        "D" => "删除",
        "R" => "改名",
        "C" => "复制",
        "T" => "类型",
        other => other,
    }
    .to_owned()
}

pub fn view(app: App) -> impl IntoView {
    let selected = signal(None::<Selection>);
    let stashes = resource(
        move || {
            app.detail
                .with(|detail| detail.is_some())
                .then(|| app.local_id())
                .flatten()
        },
        move |id| async move {
            let Some(id) = id else { return Vec::new() };
            app.call(move |context| repos::repo_list_stashes(context, id))
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|entry| (entry.id, entry.message))
                .collect::<Vec<_>>()
        },
    );
    let rows = computed(move || {
        let stashes = stashes.get().unwrap_or_default();
        app.detail.with(|detail| {
            detail
                .as_ref()
                .map(|detail| rows(&detail.changes, &stashes))
                .unwrap_or_default()
        })
    });
    // 选中的文件提交或丢弃后不再存在,换到清单里的第一项。
    let current = computed(move || {
        rows.with(|rows| {
            let mut entries = rows.iter().filter_map(|row| match row {
                Row::Entry { selection, .. } => Some(selection),
                Row::Header { .. } => None,
            });
            let wanted = selected.get();
            let first = entries.clone().find(|entry| entry.group != Group::Stash);
            entries
                .find(|entry| Some(*entry) == wanted.as_ref())
                .or_else(|| {
                    let wanted = wanted.as_ref()?;
                    rows.iter().find_map(|row| match row {
                        Row::Entry { selection, .. } if selection.path == wanted.path => {
                            Some(selection)
                        }
                        _ => None,
                    })
                })
                .or(first)
                .cloned()
        })
    });

    let state = computed(move || {
        if app.detail.with(Option::is_some) {
            Ok(rows.with(|rows| rows.is_empty()))
        } else {
            Err(app.detail_error.get())
        }
    });
    dynamic(
        state,
        move |state: &Result<bool, Option<String>>| match state {
            Err(None) => kit::loading(),
            Err(Some(message)) => kit::failure(message.clone(), move || app.reload_detail()),
            Ok(is_clean) => {
                let list = if *is_clean {
                    kit::fill()
                        .children((
                            operation_bar(app),
                            kit::empty(icons::CIRCLE_CHECK, "没有未提交的改动", ""),
                            // 与有改动时在同一个位置。
                            column()
                                .width(kit::px(LIST_WIDTH))
                                .children(commit_box(app)),
                        ))
                        .into_any()
                } else {
                    kit::fill()
                        .children((
                            operation_bar(app),
                            kit::inset(
                                each_virtual(rows, Row::clone, ROW_HEIGHT, move |row| {
                                    entry(app, row, current, selected)
                                })
                                .grow(),
                            ),
                            commit_box(app),
                        ))
                        .into_any()
                };
                if *is_clean {
                    return list;
                }
                kit::split(
                    LIST_WIDTH,
                    list,
                    dynamic(
                        current,
                        move |selection: &Option<Selection>| match selection {
                            None => kit::empty(icons::FILE_DIFF, "选择一个文件查看差异", ""),
                            Some(selection) => {
                                detail(app, selection.clone(), selected, move || stashes.refetch())
                            }
                        },
                    )
                    .grow(),
                )
                .into_any()
            }
        },
    )
    .grow()
}

impl Eq for Row {}

impl std::hash::Hash for Row {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self {
            Self::Header { group, count } => (0, group, count).hash(state),
            Self::Entry {
                selection,
                label,
                status,
            } => (1, selection, label, status).hash(state),
        }
    }
}

fn entry(
    app: App,
    row_value: Row,
    current: Computed<Option<Selection>>,
    selected: Signal<Option<Selection>>,
) -> AnyView {
    match row_value {
        Row::Header { group, count } => {
            let all = move || {
                app.detail.with_untracked(|detail| {
                    detail
                        .iter()
                        .flat_map(|detail| &detail.changes)
                        .filter(|change| match group {
                            Group::Staged => change.staged && !change.conflicted,
                            _ => (change.unstaged || change.untracked) && !change.conflicted,
                        })
                        .map(|change| change.path.clone())
                        .collect::<Vec<_>>()
                })
            };
            kit::line()
                .height(kit::px(ROW_HEIGHT))
                .children((
                    kit::meta(format!("{} {count}", group.label())),
                    kit::spacer(),
                    match group {
                        Group::Unstaged => icon_button(icons::PLUS, "全部暂存")
                            .compact(true)
                            .disabled(move || app.busy.with(Option::is_some))
                            .on_activate(move || app.stage(all()))
                            .into_any(),
                        Group::Staged => icon_button(icons::MINUS, "全部取消暂存")
                            .compact(true)
                            .disabled(move || app.busy.with(Option::is_some))
                            .on_activate(move || app.unstage(all()))
                            .into_any(),
                        Group::Conflict | Group::Stash => ().into_any(),
                    },
                ))
                .into_any()
        }
        Row::Entry {
            selection,
            label,
            status,
        } => {
            let own = selection.clone();
            let kept = selection.clone();
            let press = selection.clone();
            let group = selection.group;
            let path = selection.path.clone();
            let discard_path = path.clone();
            let ignore_path = path.clone();
            let untracked = group == Group::Unstaged
                && app.detail.with_untracked(|detail| {
                    detail
                        .iter()
                        .flat_map(|detail| &detail.changes)
                        .any(|change| change.untracked && change.path == path)
                });
            let item = widget(ListItem::new(label).auto_height(true))
                .height(kit::px(ROW_HEIGHT))
                .detail(status)
                .tooltip(Some(Arc::from(path.as_str())))
                .selected(move || current.with(|current| current.as_ref() == Some(&own)))
                // 选中的行一直显示操作,其余行在指针经过时显示。
                .keep_tools(move || current.with(|current| current.as_ref() == Some(&kept)))
                .on_activate(move || selected.set(Some(press.clone())));
            match group {
                Group::Unstaged => item
                    .tools(
                        row().gap(2).children((
                            untracked.then(|| {
                                icon_button(icons::EYE_OFF, "加入 .gitignore")
                                    .compact(true)
                                    .on_activate(move || app.ignore(ignore_path.clone()))
                            }),
                            icon_button(icons::ARROW_BACK_UP, "丢弃改动")
                                .compact(true)
                                .on_activate(move || app.discard(discard_path.clone())),
                            icon_button(icons::PLUS, "暂存")
                                .compact(true)
                                .on_activate(move || app.stage(vec![path.clone()])),
                        )),
                    )
                    .into_any(),
                Group::Staged => item
                    .tools(
                        icon_button(icons::MINUS, "取消暂存")
                            .compact(true)
                            .on_activate(move || app.unstage(vec![path.clone()])),
                    )
                    .into_any(),
                Group::Conflict | Group::Stash => item.into_any(),
            }
        }
    }
}

/// 合并、变基或拣选进行到一半时,固定显示继续与中止。
fn operation_bar(app: App) -> impl IntoView {
    let state = computed(move || {
        app.detail.with(|detail| {
            let detail = detail.as_ref()?;
            (detail.conflicts.operation != RepoConflictOperation::None).then(|| {
                let name = match detail.conflicts.operation {
                    RepoConflictOperation::Rebase => "变基",
                    RepoConflictOperation::CherryPick => "拣选",
                    _ => "合并",
                };
                let left = detail
                    .changes
                    .iter()
                    .filter(|change| change.conflicted)
                    .count();
                (name, left)
            })
        })
    });
    when(
        move || state.with(Option::is_some),
        move || {
            kit::bar().children((
                kit::meta(move || match state.get() {
                    Some((name, 0)) => format!("{name}可以继续"),
                    Some((name, left)) => format!("{name}中,剩 {left} 个冲突"),
                    None => String::new(),
                }),
                kit::spacer(),
                kit::action("中止", icons::X)
                    .disabled(move || app.busy.with(Option::is_some))
                    .on_activate(move || {
                        app.confirm(
                            "中止当前操作",
                            "回到操作开始前的状态,已处理的冲突会丢失。",
                            "中止",
                            true,
                            move || {
                                app.operate("中止", repos::repo_abort_conflict_operation, |_| {
                                    None
                                });
                            },
                        );
                    }),
                kit::primary("继续", icons::CHECK)
                    .disabled(move || {
                        app.busy.with(Option::is_some)
                            || state.with(|state| state.is_none_or(|state| state.1 > 0))
                    })
                    .on_activate(move || {
                        app.operate("继续", repos::repo_continue_conflict_operation, |_| None);
                    }),
            ))
        },
    )
}

fn commit_box(app: App) -> impl IntoView {
    let staged = computed(move || app.summary().map_or(0, |summary| summary.staged_count));
    let pending = computed(move || {
        app.detail.with(|detail| {
            detail
                .as_ref()
                .is_some_and(|detail| !detail.changes.is_empty())
        })
    });
    let conflicted = computed(move || {
        app.summary()
            .is_some_and(|summary| summary.conflict_count > 0)
    });
    // 合并、变基进行到一半时,上次提交不是用户正在写的那一次。
    let amendable = computed(move || {
        app.detail.with(|detail| {
            detail.as_ref().is_some_and(|detail| {
                detail.conflicts.operation == RepoConflictOperation::None
                    && !detail.commits.is_empty()
            })
        })
    });
    let amending = computed(move || app.amending.with(Option::is_some));
    let push_after = signal(false);
    // 没有改动时也可以只修改上次提交的说明。
    let writing = computed(move || pending.get() || amending.get());
    let commit = move || {
        kit::primary(
            move || {
                if amending.get() {
                    return "修改提交".to_owned();
                }
                // 没有暂存任何文件时,提交按钮直接表示会提交全部。
                match staged.get() {
                    0 => "提交全部".to_owned(),
                    count => format!("提交 {count} 个文件"),
                }
            },
            icons::CHECK,
        )
        .disabled(move || {
            app.busy.with(Option::is_some)
                || app.commit_message.with(|message| message.trim().is_empty())
                || app.nothing_to_amend()
        })
        .on_activate(move || app.commit(push_after.get_untracked()))
    };
    when(
        move || (pending.get() || amendable.get()) && !conflicted.get(),
        move || {
            widget(
                nana_ui::runtime::Stack::column(0.0)
                    .gap_step(nana_ui::core::SpacingStep::Sm)
                    .padding_step(
                        nana_ui::core::SpacingStep::Md,
                        nana_ui::core::SpacingStep::Md,
                    ),
            )
            .children((
                when(
                    move || writing.get(),
                    move || {
                        text_area()
                            .label(Some(Arc::from("提交说明")))
                            .placeholder("提交说明")
                            .height(kit::px(72.0))
                            .model(app.commit_message)
                    },
                ),
                when(
                    move || amending.get(),
                    move || {
                        kit::meta(move || {
                            let hash = app.amending.with(|amending| {
                                amending
                                    .as_ref()
                                    .map(|amending| amending.commit.short_hash.clone())
                                    .unwrap_or_default()
                            });
                            match staged.get() {
                                0 => format!("改写 {hash}"),
                                count => format!("改写 {hash},并加入已暂存的 {count} 个文件"),
                            }
                        })
                    },
                ),
                kit::line().children((
                    column().gap(4).width(Some(LengthSpec::Shrink)).children((
                        when(
                            move || {
                                writing.get()
                                    && app.amending.with(|amending| {
                                        amending
                                            .as_ref()
                                            .is_none_or(|it| it.commit.published.is_empty())
                                    })
                            },
                            move || checkbox("提交后推送").model(push_after),
                        ),
                        when(
                            move || amendable.get(),
                            move || {
                                checkbox("修改上次提交")
                                    // 控件点击后先改自己;没能开始修改时要换回来。
                                    .bind(move |view: &mut Checkbox| {
                                        app.busy.with(|_| ());
                                        view.checked = amending.get();
                                    })
                                    .disabled(move || app.busy.with(Option::is_some))
                                    .on_change(move |event: &ToggleChanged| {
                                        app.set_amending(event.checked);
                                    })
                            },
                        ),
                    )),
                    kit::spacer(),
                    when(
                        move || pending.get(),
                        move || {
                            more_menu().children(menu_item(
                                "储藏全部改动",
                                false,
                                move || {
                                    app.operate(
                                        "储藏",
                                        |context, id| repos::repo_stash_save(context, id, None),
                                        |_| None,
                                    );
                                },
                            ))
                        },
                    ),
                    when(move || writing.get(), commit),
                )),
            ))
        },
    )
}

fn detail(
    app: App,
    selection: Selection,
    selected: Signal<Option<Selection>>,
    reload: impl Fn() + Clone + Send + Sync + 'static,
) -> AnyView {
    if selection.group == Group::Stash {
        return stash(app, selection.path, reload).into_any();
    }
    let own = selection.clone();
    let path = selection.path.clone();
    let group = selection.group;
    let patch = computed(move || {
        app.detail.with(|detail| {
            let change = detail
                .as_ref()?
                .changes
                .iter()
                .find(|change| change.path == selection.path)?;
            Some(if group == Group::Unstaged && change.staged {
                change.unstaged_diff.clone()
            } else {
                change.diff.clone()
            })
        })
    });
    let heading = kit::bar().children(kit::heading(path.clone()));
    if group == Group::Conflict {
        let file = computed(move || {
            app.detail.with(|detail| {
                detail
                    .as_ref()?
                    .conflicts
                    .files
                    .iter()
                    .find(|file| file.path == path)
                    .map(|file| serde_json::to_string(file).unwrap_or_default())
            })
        });
        return kit::fill()
            .children((
                heading,
                dynamic(file, move |file: &Option<String>| {
                    match file
                        .as_deref()
                        .and_then(|file| serde_json::from_str(file).ok())
                    {
                        Some(file) => conflict(app, file).into_any(),
                        None => kit::loading(),
                    }
                })
                .grow(),
            ))
            .into_any();
    }
    kit::fill()
        .children((heading, differences(app, own, selected, patch)))
        .into_any()
}

/// 文件的差异,可以按段暂存、取消暂存或丢弃。
fn differences(
    app: App,
    selection: Selection,
    selected: Signal<Option<Selection>>,
    patch: Computed<Option<String>>,
) -> impl IntoView {
    let group = selection.group;
    let own = selection.path.clone();
    let untracked = computed(move || {
        app.detail.with(|detail| {
            detail
                .iter()
                .flat_map(|detail| &detail.changes)
                .any(|change| change.path == own && change.untracked)
        })
    });
    let hunks = computed(move || {
        patch.with(|patch| {
            DiffHunk::parse_unified(patch.as_deref().unwrap_or_default())
                .into_iter()
                .map(|hunk| DiffHunk::new(hunk_title(&hunk), hunk.lines))
                .collect::<Vec<_>>()
        })
    });
    // 没有纳入版本管理的文件和子模块只能整个处理。
    let divisible = computed(move || {
        !untracked.get()
            && patch.with(|patch| {
                patch.as_deref().is_some_and(|patch| {
                    !patch
                        .lines()
                        .take_while(|line| !line.starts_with("@@ "))
                        .any(|line| line.ends_with(" 160000"))
                        // 链接与普通文件互换时是两份差异。
                        && patch
                            .lines()
                            .filter(|line| line.starts_with("diff --git "))
                            .count()
                            < 2
                })
            })
    });
    let empty = computed(move || hunks.with(Vec::is_empty));
    dynamic(
        move || (empty.get(), divisible.get()),
        move |(empty, divisible): &(bool, bool)| {
            if *empty {
                return kit::scroll(kit::paragraph("没有可显示的文本差异")).into_any();
            }
            let view = DiffView::new([]);
            let view = match (*divisible, group) {
                (false, _) => view.review_actions(false),
                (true, Group::Staged) => view
                    .review_actions(DiffReviewActions::HunkOnly)
                    .accept_label("取消暂存这段")
                    .allow_reject(false),
                (true, _) => view
                    .review_actions(DiffReviewActions::HunkOnly)
                    .accept_label("暂存这段")
                    .reject_label("丢弃这段"),
            };
            let selection = selection.clone();
            // 只换内容,处理完一段后停在原来的位置。
            kit::scroll(
                kit::diff(view)
                    .bind(move |view: &mut DiffView| view.hunks = hunks.get().into())
                    .bind(move |view: &mut DiffView| view.disabled = app.busy.with(Option::is_some))
                    .on(move |event: &DiffEvent| {
                        let (hunk, action) = match event {
                            DiffEvent::HunkAccepted { hunk } if group == Group::Staged => {
                                (*hunk, RepoHunkAction::Unstage)
                            }
                            DiffEvent::HunkAccepted { hunk } => (*hunk, RepoHunkAction::Stage),
                            DiffEvent::HunkRejected { hunk } => (*hunk, RepoHunkAction::Discard),
                            _ => return,
                        };
                        // 同一个文件两边都有时,留在正在看的这一边。
                        selected.set(Some(selection.clone()));
                        let patch = untrack(|| patch.get()).unwrap_or_default();
                        app.apply_hunk(selection.path.clone(), patch, hunk, action);
                    }),
            )
            .into_any()
        },
    )
    .grow()
}

/// `@@ -1,4 +1,5 @@ fn sync()` 写成「第 3 行 · fn sync()」。
fn hunk_title(hunk: &DiffHunk) -> String {
    let line = hunk
        .lines
        .iter()
        .find(|line| line.kind != DiffLineKind::Context)
        .and_then(|line| line.new_number.or(line.old_number))
        .unwrap_or(1);
    let place = hunk
        .header
        .splitn(3, "@@")
        .nth(2)
        .unwrap_or_default()
        .trim();
    if place.is_empty() {
        format!("第 {line} 行")
    } else {
        format!("第 {line} 行 · {place}")
    }
}

/// 两边内容并排对照,整个文件选一边;需要混合时到编辑器里改完再标记。
fn conflict(app: App, file: RepoConflictFile) -> impl IntoView {
    let path = file.path.clone();
    let accept = move |side: &'static str| {
        let path = path.clone();
        move || {
            let path = path.clone();
            app.operate(
                "解决冲突",
                move |context, id| {
                    repos::repo_accept_conflict_file(context, id, path, side.to_owned(), true)
                },
                |_| None,
            );
        }
    };
    let resolved = file.path.clone();
    let remaining = file.hunks.len();
    let hunks: Vec<_> = file
        .hunks
        .iter()
        .map(|hunk| {
            let start = hunk.start_line as u32;
            let ours = hunk.ours_lines.len() as u32;
            let lines = hunk
                .ours_lines
                .iter()
                .enumerate()
                .map(|(index, line)| {
                    nana_ui::runtime::DiffLine::removed(start + index as u32, line.clone())
                })
                .chain(hunk.theirs_lines.iter().enumerate().map(|(index, line)| {
                    nana_ui::runtime::DiffLine::added(start + ours + index as u32, line.clone())
                }))
                .collect::<Vec<_>>();
            nana_ui::runtime::DiffHunk::new(
                format!(
                    "第 {} 行 · {} → {}",
                    hunk.start_line, hunk.ours_label, hunk.theirs_label
                ),
                lines,
            )
        })
        .collect();
    kit::fill().children((
        kit::bar().children((
            kit::action("保留当前分支的内容", icons::ARROW_LEFT).on_activate(accept("ours")),
            kit::action("采用传入的内容", icons::ARROW_RIGHT).on_activate(accept("theirs")),
            kit::spacer(),
            kit::action("用 VS Code 打开", icons::PENCIL)
                .on_activate(move || app.open_directory("vscode")),
            kit::action("标记为已解决", icons::CHECK).on_activate(move || {
                let path = resolved.clone();
                let mark = move || {
                    let path = path.clone();
                    app.operate(
                        "标记",
                        move |context, id| repos::repo_mark_file_resolved(context, id, path),
                        |_| None,
                    );
                };
                // 冲突标记还在文件里时,直接标记会把它们一起提交。
                if remaining > 0 {
                    app.confirm(
                        "仍有冲突标记",
                        format!("文件里还有 {remaining} 处冲突标记,会一起提交。"),
                        "仍然标记",
                        true,
                        mark,
                    );
                } else {
                    mark();
                }
            }),
        )),
        kit::scroll(if file.binary || hunks.is_empty() {
            kit::paragraph("这个文件没有可以并排显示的文本冲突").into_any()
        } else {
            widget(nana_ui::runtime::DiffView::new(hunks).review_actions(false)).into_any()
        }),
    ))
}

fn stash(
    app: App,
    stash_id: String,
    reload: impl Fn() + Clone + Send + Sync + 'static,
) -> impl IntoView {
    let source = stash_id.clone();
    let data = resource(
        move || source.clone(),
        move |stash_id| async move {
            let Some(id) = app.local_id() else {
                return Loaded::new(Err("仓库已关闭".to_owned()));
            };
            Loaded::new(
                app.call(move |context| repos::repo_get_stash_detail(context, id, stash_id))
                    .await,
            )
        },
    );
    let (pop_id, drop_id) = (stash_id.clone(), stash_id);
    kit::fill().children((
        kit::bar().children((
            kit::heading("储藏"),
            kit::spacer(),
            kit::action("删除", icons::TRASH).on_activate({
                let reload = reload.clone();
                move || {
                    let (stash_id, reload) = (drop_id.clone(), reload.clone());
                    app.confirm(
                        "删除这份储藏",
                        "储藏里的改动会永久丢失。",
                        "删除",
                        true,
                        move || {
                            let stash_id = stash_id.clone();
                            app.operate(
                                "删除储藏",
                                move |context, id| repos::repo_stash_drop(context, id, stash_id),
                                |_| None,
                            );
                            reload();
                        },
                    );
                }
            }),
            kit::primary("恢复", icons::ARROW_BACK_UP).on_activate(move || {
                let stash_id = pop_id.clone();
                app.operate(
                    "恢复储藏",
                    move |context, id| repos::repo_stash_pop(context, id, stash_id),
                    operation_outcome("恢复储藏"),
                );
                reload();
            }),
        )),
        loaded(data, |detail: &RepoStashDetail| {
            kit::scroll(super::file_changes(
                detail.files.iter().map(Into::into).collect(),
            ))
        }),
    ))
}

/// 恢复、拣选、还原这类操作:成功在界面上看得到,只有冲突和失败需要说明。
pub fn operation_outcome(
    name: &'static str,
) -> impl FnOnce(&RepoOperationResult) -> Option<Outcome> + 'static {
    move |result| {
        (result.status != "success").then(|| Outcome::sync(name, &result.status, &result.message))
    }
}

pub fn commit_outcome(done: &str, result: &RepoCommitResult) -> Outcome {
    match &result.push_result {
        Some(push) if push.status != "success" => Outcome {
            tone: StatusTone::Danger,
            title: format!("{done},但推送未完成"),
            detail: push.message.clone(),
        },
        Some(_) => Outcome::success(format!("{done}并推送")),
        None => Outcome::success(done),
    }
}

impl App {
    fn stage(self, files: Vec<String>) {
        self.operate(
            "暂存",
            move |context, id| repos::repo_stage_files(context, id, files),
            |_| None,
        );
    }

    fn unstage(self, files: Vec<String>) {
        self.operate(
            "取消暂存",
            move |context, id| repos::repo_unstage_files(context, id, files),
            |_| None,
        );
    }

    fn ignore(self, path: String) {
        self.operate(
            "忽略",
            move |context, id| repos::repo_add_files_to_gitignore(context, id, vec![path]),
            |_| None,
        );
    }

    fn discard(self, path: String) {
        self.confirm(
            "丢弃改动",
            format!("{path} 会恢复到上次提交的内容,无法撤销。"),
            "丢弃",
            true,
            move || {
                let files = vec![path.clone()];
                self.operate(
                    "丢弃",
                    move |context, id| repos::repo_discard_files(context, id, files),
                    |_| None,
                );
            },
        );
    }

    fn apply_hunk(self, path: String, patch: String, hunk: usize, action: RepoHunkAction) {
        let apply = move || {
            let (path, patch) = (path.clone(), patch.clone());
            self.operate(
                match action {
                    RepoHunkAction::Stage => "暂存",
                    RepoHunkAction::Unstage => "取消暂存",
                    RepoHunkAction::Discard => "丢弃",
                },
                move |context, id| hunks::repo_apply_hunk(context, id, path, patch, hunk, action),
                |()| None,
            );
        };
        if action == RepoHunkAction::Discard {
            self.confirm(
                "丢弃这段改动",
                "这段改动会从文件里去掉,无法撤销。",
                "丢弃",
                true,
                apply,
            );
        } else {
            apply();
        }
    }

    pub fn commit(self, push_after: bool) {
        let message = self.commit_message.get_untracked();
        if message.trim().is_empty() {
            return;
        }
        if self.amending.with_untracked(Option::is_some) {
            self.start_amend(push_after);
            return;
        }
        let (staged, all) = self.detail.with_untracked(|detail| {
            let changes = detail
                .as_ref()
                .map(|detail| detail.changes.as_slice())
                .unwrap_or_default();
            let paths = |keep: &dyn Fn(&RepoChange) -> bool| {
                changes
                    .iter()
                    .filter(|change| keep(change))
                    .map(|change| change.path.clone())
                    .collect::<Vec<_>>()
            };
            (paths(&|change| change.staged), paths(&|_| true))
        });
        if all.is_empty() {
            return;
        }
        self.operate(
            "提交",
            move |context, id| async move {
                let files = if staged.is_empty() {
                    repos::repo_stage_files(context.clone(), id.clone(), all.clone()).await?;
                    all
                } else {
                    staged
                };
                repos::repo_commit(context, id, files, message, push_after).await
            },
            move |result: &RepoCommitResult| {
                self.commit_message.set(String::new());
                Some(commit_outcome("已提交", result))
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &str, index: &str, worktree: &str) -> RepoChange {
        RepoChange {
            path: path.to_owned(),
            old_path: None,
            index_status: index.to_owned(),
            worktree_status: worktree.to_owned(),
            staged: index != " " && index != "?",
            unstaged: worktree != " " && worktree != "?",
            untracked: index == "?",
            conflicted: index == "U",
            diff: String::new(),
            unstaged_diff: String::new(),
        }
    }

    #[test]
    fn a_partly_staged_file_appears_on_both_sides_and_a_conflict_only_once() {
        let rows = rows(
            &[
                change("a.rs", "M", "M"),
                change("b.rs", "?", "?"),
                change("c.rs", "U", "U"),
            ],
            &[],
        );
        let entries: Vec<_> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Entry { selection, .. } => Some((selection.group, selection.path.as_str())),
                Row::Header { .. } => None,
            })
            .collect();
        assert_eq!(
            entries,
            [
                (Group::Conflict, "c.rs"),
                (Group::Staged, "a.rs"),
                (Group::Unstaged, "a.rs"),
                (Group::Unstaged, "b.rs"),
            ]
        );
    }
}
