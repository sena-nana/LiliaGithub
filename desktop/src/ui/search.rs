//! 搜索页:所有本地仓库的代码,以及它们在 GitHub 上的 Issue 与 PR。

use std::sync::Arc;
use std::time::Duration;

use lilia_github_contracts::search::{
    CodeExcerpt, CodeSearch, CodeSearchFile, IssueSearch, IssueSearchHit, IssueSearchState,
};
use lilia_github_workspace::workspace::{search, system};
use nana_ui::core::{RichSpanStyle, RichText, SemanticColorMix, SemanticColorRole, SpacingStep};
use nana_ui::icons_tabler as icons;
use nana_ui::runtime::view::{
    AnyView, Computed, IntoView, Resource, Signal, column, computed, dynamic, each_virtual,
    resource, row, search_input, segmented, segmented_option, signal, spawn_local, watch_effect,
    widget,
};
use nana_ui::runtime::{Icon, ListItem, RichTextView, Stack, StatusTone};

use super::kit::{self, Loaded, Record, Records, loaded};
use super::repo::review::Review;
use super::repo::{issues, pulls};
use crate::format::{occurrences, relative_github_time};
use crate::state::{App, Overlay, RepoKey, Tab};

const PAUSE: Duration = Duration::from_millis(300);
const MIN_CHARS: usize = 2;
const LIST_WIDTH: f32 = 340.0;
const ROW_HEIGHT: f32 = 34.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Code,
    Issues,
}

/// 选中的一处代码。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Place {
    repo_id: String,
    repo_name: String,
    path: String,
    line: u32,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Row {
    File { name: String, path: String },
    Line { place: Place, text: String },
}

fn rows(files: &[CodeSearchFile]) -> Vec<Row> {
    files
        .iter()
        .flat_map(|file| {
            let header = Row::File {
                name: file.repo_name.clone(),
                path: file.path.clone(),
            };
            [header]
                .into_iter()
                .chain(file.lines.iter().map(|line| Row::Line {
                    place: Place {
                        repo_id: file.repo_id.clone(),
                        repo_name: file.repo_name.clone(),
                        path: file.path.clone(),
                        line: line.number,
                    },
                    text: line.text.clone(),
                }))
        })
        .collect()
}

fn searchable(text: &str) -> bool {
    text.trim().chars().count() >= MIN_CHARS
}

pub fn view(app: App) -> impl IntoView {
    let page = signal(Page::Code);
    // 停下来之后才搜索。
    let query = signal(app.search_text.get_untracked().trim().to_owned());
    watch_effect(move || {
        let text = app.search_text.get();
        spawn_local(async move {
            app.sleep(PAUSE).await;
            if app.search_text.get_untracked() == text {
                query.try_set_if_changed(text.trim().to_owned());
            }
        });
    });
    let code = resource(
        move || (query.get(), app.refresh_tick.get()),
        move |(text, _)| async move {
            if !searchable(&text) {
                return Loaded::new(Ok(CodeSearch::default()));
            }
            Loaded::new(
                app.call(move |context| search::workspace_search_code(context, text))
                    .await,
            )
        },
    );
    let found = resource(
        move || (query.get(), app.signed_in.get(), app.refresh_tick.get()),
        move |(text, signed_in, _)| async move {
            if !searchable(&text) || !signed_in {
                return Loaded::new(Ok(IssueSearch::default()));
            }
            Loaded::new(
                app.call(move |context| search::workspace_search_issues(context, text))
                    .await,
            )
        },
    );
    let code_count = computed(move || {
        code.with(|code| {
            code.and_then(Loaded::ok).map_or_else(String::new, |code| {
                let lines: usize = code.files.iter().map(|file| file.lines.len()).sum();
                let more = if code.truncated { "+" } else { "" };
                format!(" {lines}{more}")
            })
        })
    });
    let found_count = computed(move || {
        if !app.signed_in.get() {
            return String::new();
        }
        found.with(|found| {
            found
                .and_then(Loaded::ok)
                .map_or_else(String::new, |found| format!(" {}", found.hits.len()))
        })
    });
    let choice = move |value: Page, label: &'static str, count: Computed<String>| {
        segmented_option(move || {
            let count = if searchable(&query.get()) {
                count.get()
            } else {
                String::new()
            };
            Arc::from(format!("{label}{count}"))
        })
        .selected(move || page.get() == value)
        .on_select(move || page.set(value))
    };
    let review = Review::default();
    let place = signal(None::<Place>);
    let hit = signal(None::<String>);
    let controls = move || {
        column().children((
            kit::bar().children(kit::title("搜索")),
            kit::bar().children(
                widget(Stack::fill_row(0.0)).children(
                    search_input(app.search_text)
                        .placeholder("代码、Issue 与 Pull Request")
                        .accessible_name("搜索内容")
                        .clear_label("清空"),
                ),
            ),
            kit::bar().children(segmented().children((
                choice(Page::Code, "代码", code_count),
                choice(Page::Issues, "Issue 与 PR", found_count),
            ))),
        ))
    };
    let list = kit::fill().children((
        controls(),
        dynamic(
            move || (page.get(), searchable(&query.get()), app.signed_in.get()),
            move |(page, ready, signed_in): &(Page, bool, bool)| match page {
                Page::Issues if !signed_in => kit::centered(
                    nana_ui::runtime::view::empty_state("需要登录 GitHub")
                        .icon(Some(icons::BRAND_GITHUB))
                        .action(
                            kit::primary("登录 GitHub", icons::LOGIN)
                                .on_activate(move || app.overlay.set(Some(Overlay::SignIn))),
                        ),
                )
                .into_any(),
                _ if !ready => ().into_any(),
                Page::Code => code_list(code, query, place).into_any(),
                Page::Issues => issue_list(found, hit).into_any(),
            },
        )
        .grow(),
    ));
    let first = computed(move || {
        code.with(|code| {
            let file = code.and_then(Loaded::ok)?.files.first()?;
            Some(Place {
                repo_id: file.repo_id.clone(),
                repo_name: file.repo_name.clone(),
                path: file.path.clone(),
                line: file.lines.first()?.number,
            })
        })
    });
    let shown = computed(move || match page.get() {
        Page::Code => place.get().or_else(|| first.get()).map(Shown::Code),
        Page::Issues => found.with(|found| {
            let found = found.and_then(Loaded::ok)?;
            let wanted = hit.get();
            let found = &found.hits;
            found
                .iter()
                .find(|hit| Some(hit_key(hit)) == wanted)
                .or(found.first())
                .map(|hit| Shown::Hit(hit.repo_full_name.clone(), hit.number, hit.pull_request))
        }),
    });
    // 换了内容或换了条目,选择与审查从头开始。
    watch_effect(move || {
        query.get();
        place.set(None);
        hit.set(None);
    });
    watch_effect(move || {
        shown.get();
        review.reset();
    });
    kit::split(
        LIST_WIDTH,
        review.beside("返回搜索", list),
        dynamic(shown, move |shown: &Option<Shown>| match shown {
            None => ().into_any(),
            Some(Shown::Code(place)) => {
                excerpt(app, place.clone(), query.get_untracked()).into_any()
            }
            Some(Shown::Hit(name, number, true)) => {
                pulls::detail(app, name.clone(), *number, review, None).into_any()
            }
            Some(Shown::Hit(name, number, false)) => {
                issues::detail(app, name.clone(), *number, None).into_any()
            }
        })
        .grow(),
    )
}

#[derive(Clone, PartialEq)]
enum Shown {
    Code(Place),
    /// 仓库、编号、是不是 PR。
    Hit(String, u64, bool),
}

// ---- 代码 ----

fn code_list(
    code: Resource<Loaded<CodeSearch>>,
    query: Signal<String>,
    selected: Signal<Option<Place>>,
) -> impl IntoView {
    loaded(code, move |code: &CodeSearch| {
        if code.files.is_empty() {
            return kit::fill()
                .children((summary(code), kit::empty(icons::SEARCH, "没有找到代码", "")))
                .into_any();
        }
        let all = rows(&code.files);
        let first = all.iter().find_map(|row| match row {
            Row::Line { place, .. } => Some(place.clone()),
            Row::File { .. } => None,
        });
        let current = computed(move || selected.get().or_else(|| first.clone()));
        let text = query.get_untracked();
        let all = signal(all);
        kit::fill()
            .children((
                summary(code),
                kit::inset(
                    each_virtual(all, Row::clone, ROW_HEIGHT, move |row| {
                        entry(row, &text, current, selected)
                    })
                    .grow(),
                ),
            ))
            .into_any()
    })
}

fn summary(code: &CodeSearch) -> impl IntoView {
    let more = if code.truncated {
        ",只列出一部分"
    } else {
        ""
    };
    column().children((
        kit::bar().children(kit::meta(format!(
            "{} 个本地仓库,{} 个文件{more}",
            code.repositories,
            code.files.len()
        ))),
        (!code.failed.is_empty()).then(|| {
            kit::bar().children(kit::fact(
                icons::ALERT_TRIANGLE,
                StatusTone::Warning,
                format!("没有读取:{}", code.failed.join("、")),
            ))
        }),
    ))
}

fn entry(
    value: Row,
    query: &str,
    current: Computed<Option<Place>>,
    selected: Signal<Option<Place>>,
) -> AnyView {
    match value {
        Row::File { name, path } => kit::line()
            .height(kit::px(ROW_HEIGHT))
            .children((
                kit::meta(name)
                    .foreground(Some(SemanticColorRole::Text))
                    .flex_shrink(Some(0.0)),
                kit::meta(path),
            ))
            .into_any(),
        Row::Line { place, text } => {
            let own = place.clone();
            widget(ListItem::new(text.clone()).auto_height(true))
                .height(kit::px(ROW_HEIGHT))
                .content(
                    widget(Stack::fill_row(0.0).gap_step(SpacingStep::Sm))
                        .children((number(place.line), code_text(&text, query))),
                )
                .selected(move || current.with(|current| current.as_ref() == Some(&own)))
                .on_activate(move || selected.set(Some(place.clone())))
                .into_any()
        }
    }
}

fn number(line: u32) -> impl IntoView {
    row().width(kit::px(36.0)).flex_shrink(Some(0.0)).children((
        kit::spacer(),
        kit::code_line(line.to_string(), false).foreground(Some(SemanticColorRole::Muted)),
    ))
}

/// 等宽的一行代码,找到的部分加底色。
fn code_text(text: &str, query: &str) -> impl IntoView + use<> {
    let mark = RichSpanStyle::new().background_color(nana_ui::core::PaintColor::ThemeMix(
        SemanticColorMix::new(
            SemanticColorRole::Warning,
            SemanticColorRole::Background,
            0.35,
        ),
    ));
    let mut value = RichText::new(text);
    for range in occurrences(text, query) {
        value = value.with_span(range, mark.clone());
    }
    let mut view = RichTextView::new(value);
    view.style = kit::code_style();
    widget(view)
}

fn excerpt(app: App, place: Place, query: String) -> impl IntoView {
    let source = place.clone();
    let data = resource(
        move || (source.clone(), app.refresh_tick.get()),
        move |(place, _)| async move {
            Loaded::new(
                app.call(move |context| {
                    search::repo_read_excerpt(context, place.repo_id, place.path, place.line)
                })
                .await,
            )
        },
    );
    let branch = computed(move || {
        data.with(|data| {
            data.and_then(Loaded::ok)
                .and_then(|excerpt: &CodeExcerpt| excerpt.branch.clone())
        })
    });
    let (id, name, path) = (
        place.repo_id.clone(),
        place.repo_name.clone(),
        place.path.clone(),
    );
    kit::fill().children((
        kit::bar().children((
            column()
                .gap(2)
                .min_width(kit::px(0.0))
                .flex_shrink(Some(1.0))
                .children((
                    kit::heading(path),
                    kit::meta(move || {
                        branch
                            .get()
                            .map_or_else(|| name.clone(), |branch| format!("{name} · {branch}"))
                    }),
                )),
            kit::spacer(),
            kit::action("打开仓库", icons::FOLDER_OPEN)
                .on_activate(move || app.open_repo(RepoKey::Local(id.clone()), Tab::Files)),
            kit::action("用 VS Code 打开", icons::PENCIL)
                .on_activate(move || app.open_in_editor(&place)),
        )),
        loaded(data, move |excerpt: &CodeExcerpt| {
            kit::scroll(
                column().children(
                    excerpt
                        .lines
                        .iter()
                        .map(|line| {
                            row()
                                .gap(16)
                                .height(kit::px(22.0))
                                .children((number(line.number), code_text(&line.text, &query)))
                        })
                        .collect::<Vec<_>>(),
                ),
            )
        }),
    ))
}

// ---- Issue 与 PR ----

pub fn hit_state(state: IssueSearchState) -> &'static str {
    match state {
        IssueSearchState::Open => "开放",
        IssueSearchState::Draft => "草稿",
        IssueSearchState::Closed => "已关闭",
        IssueSearchState::Merged => "已合并",
    }
}

/// `aurora #7`。
pub fn hit_place(hit: &IssueSearchHit) -> String {
    let name = hit.repo_full_name.rsplit('/').next().unwrap_or_default();
    format!("{name} #{}", hit.number)
}

fn hit_key(hit: &IssueSearchHit) -> String {
    format!("{}#{}", hit.repo_full_name, hit.number)
}

fn hit_look(hit: &IssueSearchHit) -> (Icon, StatusTone) {
    match (hit.pull_request, hit.state) {
        (true, IssueSearchState::Open) => (icons::GIT_PULL_REQUEST, StatusTone::Success),
        (true, IssueSearchState::Draft) => (icons::GIT_PULL_REQUEST_DRAFT, StatusTone::Neutral),
        (true, IssueSearchState::Closed) => (icons::GIT_PULL_REQUEST_CLOSED, StatusTone::Danger),
        (_, IssueSearchState::Merged) => (icons::GIT_MERGE, StatusTone::Info),
        (false, IssueSearchState::Closed) => (icons::CIRCLE_CHECK, StatusTone::Neutral),
        (false, _) => (icons::CIRCLE_DOT, StatusTone::Success),
    }
}

fn issue_list(
    found: Resource<Loaded<IssueSearch>>,
    selected: Signal<Option<String>>,
) -> impl IntoView {
    loaded(found, move |found: &IssueSearch| {
        let items: Vec<Record> = found
            .hits
            .iter()
            .map(|hit| {
                let (icon, tone) = hit_look(hit);
                Record {
                    key: hit_key(hit),
                    title: hit.title.clone(),
                    detail: format!("{} · {}", hit_place(hit), hit_state(hit.state)),
                    trailing: relative_github_time(&hit.updated_at),
                    icon,
                    tone,
                }
            })
            .collect();
        let first = items.first().map(|item| item.key.clone());
        let incomplete = found.incomplete.then(|| {
            kit::bar().children(kit::fact(
                icons::ALERT_TRIANGLE,
                StatusTone::Warning,
                "部分仓库没有搜索成功",
            ))
        });
        let records = kit::records(Records {
            items: computed(move || items.clone()),
            selected,
            current: computed(move || selected.get().or_else(|| first.clone())),
            empty: (icons::SEARCH, "没有找到 Issue 或 Pull Request"),
        });
        kit::fill().children((incomplete, records))
    })
}

impl App {
    pub fn open_hit(self, hit: &IssueSearchHit) {
        let tab = if hit.pull_request {
            Tab::PullRequests
        } else {
            Tab::Issues
        };
        self.open_repo(self.key_for(&hit.repo_full_name), tab);
        self.focus_number.set(Some(hit.number));
    }

    /// 命令面板里的输入。本地内容立刻筛选,停下来之后再到 GitHub 上找。
    pub fn search_palette(self, query: String) {
        self.palette_hits.set(Vec::new());
        self.palette_query.set(query.clone());
        if !searchable(&query) || !self.signed_in.get_untracked() {
            return;
        }
        spawn_local(async move {
            let same = || {
                self.palette_query
                    .with_untracked(|current| *current == query)
            };
            self.sleep(PAUSE).await;
            if !same() {
                return;
            }
            let text = query.clone();
            // 找不到时不打断;搜索页会说明原因。
            let found = self
                .call(move |context| search::workspace_search_issues(context, text))
                .await;
            if let Ok(found) = found
                && same()
            {
                self.palette_hits.set(found.hits);
            }
        });
    }

    fn open_in_editor(self, place: &Place) {
        let Some(folder) = self.repos.with_untracked(|repos| {
            repos
                .iter()
                .find(|repo| repo.id == place.repo_id)
                .map(|repo| repo.path.clone())
        }) else {
            return;
        };
        let (path, line) = (place.path.clone(), place.line);
        let opened = self.call_sync(move |_| system::system_open_in_editor(folder, path, line));
        spawn_local(async move {
            if let Err(message) = opened.await {
                self.notify(StatusTone::Danger, "无法打开文件", message);
            }
        });
    }
}
