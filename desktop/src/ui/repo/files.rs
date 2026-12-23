//! 文件:目录树与只读预览。目录在展开时才读取;没有克隆的仓库直接读 GitHub。

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use lilia_github_contracts::workspace::{RepoFilePreview, RepoFileTreeEntry};
use lilia_github_workspace::runtime::WorkspaceContext;
use lilia_github_workspace::workspace::{file_browser, github};
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{AnyView, IntoView, dynamic, resource, signal, spawn_local, widget};
use nana_ui::runtime::{
    MarkdownBlock, NativeMarkdown, SelectionState, StatusTone, TreeNode, TreeSelectionRequested,
    TreeView, TreeViewEvent,
};

use super::super::kit::{self, Loaded, loaded};
use super::super::repositories::{menu_item, more_menu};
use crate::format::file_size;
use crate::state::{App, RepoKey};

async fn list(
    context: WorkspaceContext,
    key: RepoKey,
    parent: Option<String>,
) -> Result<Vec<RepoFileTreeEntry>, String> {
    match key {
        RepoKey::Local(id) => file_browser::repo_list_files(context, id, parent).await,
        RepoKey::Remote(name) => {
            github::github_list_repo_files(context, name, parent, None, None).await
        }
    }
}

async fn read(
    context: WorkspaceContext,
    key: RepoKey,
    path: String,
) -> Result<RepoFilePreview, String> {
    match key {
        RepoKey::Local(id) => file_browser::repo_get_file_preview(context, id, path).await,
        RepoKey::Remote(name) => {
            github::github_get_repo_file_preview(context, name, path, None, None).await
        }
    }
}

type Directories = HashMap<String, Vec<RepoFileTreeEntry>>;

pub fn view(app: App) -> impl IntoView {
    let directories = signal(Directories::new());
    let expanded = signal(BTreeSet::<String>::new());
    let failure = signal(None::<String>);
    let selected = signal(None::<String>);

    let load = move |parent: Option<String>| {
        let Some(key) = app.repo_key_untracked() else {
            return;
        };
        spawn_local(async move {
            let request = parent.clone();
            let result = app.call(move |context| list(context, key, request)).await;
            match result {
                Ok(entries) => {
                    failure.set(None);
                    directories.update(|all| {
                        all.insert(parent.unwrap_or_default(), entries);
                    });
                }
                Err(message) if parent.is_none() => failure.set(Some(message)),
                Err(message) => app.notify(StatusTone::Danger, "目录读取失败", message),
            }
        });
    };
    load(None);

    let tree = move || {
        widget(TreeView::new([]).label("文件"))
            .bind(move |tree| {
                tree.nodes = directories
                    .with(|directories| expanded.with(|expanded| nodes(directories, expanded, "")));
                let mut selection = SelectionState::single();
                if let Some(path) = selected.get() {
                    selection.select_only(Arc::from(path));
                }
                tree.selection = selection.into();
            })
            .on(move |event: &TreeViewEvent<Arc<str>>| {
                if let TreeViewEvent::Toggle(path) = event {
                    let opened = expanded.with_untracked(|expanded| !expanded.contains(&**path));
                    expanded.update(|expanded| {
                        if opened {
                            expanded.insert(path.to_string());
                        } else {
                            expanded.remove(&**path);
                        }
                    });
                    if opened && directories.with_untracked(|all| !all.contains_key(&**path)) {
                        load(Some(path.to_string()));
                    }
                }
            })
            .on(move |event: &TreeSelectionRequested| {
                let is_file = directories.with_untracked(|directories| {
                    directories
                        .values()
                        .flatten()
                        .any(|entry| entry.path == *event.id && entry.kind != "dir")
                });
                if is_file {
                    selected.set(Some(event.id.to_string()));
                }
            })
    };

    kit::split(
        300.0,
        dynamic(
            move || (directories.with(|all| all.contains_key("")), failure.get()),
            move |(ready, failure): &(bool, Option<String>)| match (ready, failure) {
                (_, Some(message)) => kit::failure(message.clone(), move || load(None)),
                (false, None) => kit::loading(),
                (true, None) => kit::scroll(tree()).into_any(),
            },
        )
        .grow(),
        dynamic(selected, move |path: &Option<String>| match path {
            None => kit::empty(icons::FILE, "选择一个文件预览", ""),
            Some(path) => {
                let parent = path.rsplit_once('/').map(|(parent, _)| parent.to_owned());
                preview(app, path.clone(), move || {
                    selected.set(None);
                    load(parent.clone());
                })
                .into_any()
            }
        })
        .grow(),
    )
}

fn nodes(
    directories: &Directories,
    expanded: &BTreeSet<String>,
    parent: &str,
) -> Vec<TreeNode<Arc<str>>> {
    directories
        .get(parent)
        .into_iter()
        .flatten()
        .map(|entry| {
            let id = Arc::from(entry.path.as_str());
            if entry.kind == "dir" {
                TreeNode::branch(
                    id,
                    entry.name.clone(),
                    expanded.contains(&entry.path),
                    nodes(directories, expanded, &entry.path),
                )
            } else {
                TreeNode::leaf(id, entry.name.clone())
            }
        })
        .collect()
}

fn preview(
    app: App,
    path: String,
    removed: impl Fn() + Clone + Send + Sync + 'static,
) -> impl IntoView {
    let source = path.clone();
    let data = resource(
        move || source.clone(),
        move |path| async move {
            let Some(key) = app.repo_key_untracked() else {
                return Loaded::new(Err("仓库已关闭".to_owned()));
            };
            Loaded::new(app.call(move |context| read(context, key, path)).await)
        },
    );
    let local = app.local_id().is_some().then(|| {
        let (open, delete) = (path.clone(), path.clone());
        (
            kit::action("打开", icons::EXTERNAL_LINK)
                .on_activate(move || app.open_repo_file(open.clone())),
            more_menu().children(menu_item("删除文件", true, move || {
                app.delete_repo_file(delete.clone(), removed.clone());
            })),
        )
    });
    kit::fill().children((
        kit::bar().children((kit::heading(path), kit::spacer(), local)),
        loaded(data, move |file: &RepoFilePreview| content(app, file)),
    ))
}

/// 文件内容的只读呈现,文件页与 Actions 产物共用。
pub fn content(app: App, file: &RepoFilePreview) -> AnyView {
    let size = kit::meta(if file.truncated {
        format!("{} · 只显示开头部分", file_size(file.size))
    } else {
        file_size(file.size)
    });
    match (file.preview_kind.as_str(), &file.content) {
        ("markdown", Some(text)) => {
            kit::scroll((size, super::conversation::markdown(app, text))).into_any()
        }
        ("text", Some(text)) => {
            let language = file
                .name
                .rsplit_once('.')
                .map(|(_, suffix)| suffix.to_owned());
            kit::scroll((
                size,
                widget(NativeMarkdown::from_blocks([MarkdownBlock::Code {
                    language,
                    source: text.clone(),
                }])),
            ))
            .into_any()
        }
        ("tooLarge", _) => kit::empty(icons::FILE, "文件太大,无法预览", ""),
        ("image", _) => kit::empty(icons::PHOTO, "图片无法在这里预览", ""),
        _ => kit::empty(icons::FILE, "二进制文件无法预览", ""),
    }
}

impl App {
    fn delete_repo_file(self, path: String, done: impl Fn() + Clone + Send + Sync + 'static) {
        self.confirm(
            "删除文件",
            format!("{path} 会从磁盘删除。没有提交过的内容无法找回。"),
            "删除",
            true,
            move || {
                let (path, done) = (path.clone(), done.clone());
                self.operate(
                    "删除文件",
                    move |context, id| file_browser::repo_delete_file(context, id, path),
                    move |_| {
                        done();
                        None
                    },
                );
            },
        );
    }

    fn open_repo_file(self, path: String) {
        let Some(summary) = self.summary_untracked() else {
            return;
        };
        let target = std::path::Path::new(&summary.path)
            .join(path)
            .to_string_lossy()
            .into_owned();
        let task = self.call_sync(move |context| {
            lilia_github_workspace::workspace::system::system_open_path(context, target)
        });
        spawn_local(async move {
            if let Err(message) = task.await {
                self.notify(StatusTone::Danger, "无法打开文件", message);
            }
        });
    }
}
