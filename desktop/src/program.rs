//! 窗口程序:命令、快捷键、命令面板与主题。

use std::collections::HashMap;
use std::sync::Arc;

use lilia_github_contracts::search::IssueSearchHit;
use nana_ui::runtime::view::{entity_ref, widget, with_refs};
use nana_ui::runtime::{
    ActionDescriptor, ActionRegistry, AppContext, CONTEXT_MODAL, CapturedStroke, CommandPalette,
    CommandPaletteEvent, CommandPaletteItem, ContextPredicate, DocumentId, Entity, FrameworkError,
    KeyBinding, KeyContext, KeyModifiers, Keymap, KeymapState, OverlayHost,
};
use nana_ui::theme::{CompiledTheme, builtin_theme_arc};
use nana_ui::{
    ApplicationState, ApplicationWindow, RoutedInput, RuntimeProgramContext, RuntimeProgramUpdate,
};
use nana_ui_platform::host::WindowCommand;
use nana_ui_platform::{WindowEvent, WindowId};

use crate::state::{App, Overlay, RepoKey, Route, Tab};
use crate::ui::search::{hit_place, hit_state};
use crate::{host, ui};

const PALETTE: &str = "palette.open";
const REFRESH: &str = "view.refresh";
const COMMIT: &str = "repo.commit";
const SYNC: &str = "repo.sync";
const INBOX: &str = "go.inbox";
const REPOSITORIES: &str = "go.repositories";
const SETTINGS: &str = "go.settings";
const SEARCH: &str = "go.search";
const ADD_REPOSITORY: &str = "repo.add";
const NEW_BRANCH: &str = "repo.branch";
const SIGN_IN: &str = "account.sign-in";
const REPO_PREFIX: &str = "repo:";
const TAB_PREFIX: &str = "tab:";
const HIT_PREFIX: &str = "hit:";
const SEARCH_EVERYWHERE: &str = "search.everywhere";
/// 面板里最多列出这么多 Issue 与 PR,其余的在搜索页看。
const HIT_LIMIT: usize = 8;
const RESULT_LIMIT: usize = 40;

#[derive(Clone, Debug)]
pub enum Message {
    OpenPalette,
    Palette(CommandPaletteEvent),
}

struct Session {
    app: App,
    document: DocumentId,
    overlays: Entity<OverlayHost>,
    palette: Option<Entity<CommandPalette>>,
    keymap: Keymap,
    keys: KeymapState,
    registry: ActionRegistry,
}

#[derive(Default)]
pub struct Desktop {
    session: Option<Session>,
}

impl Desktop {
    pub fn app(&self) -> Option<App> {
        self.session.as_ref().map(|session| session.app)
    }
}

/// 窗口级命令的名称与快捷键;命令面板和按键共用这一份。
fn commands() -> [(
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
); 10] {
    [
        (INBOX, "收件箱", "前往", Some("1")),
        (REPOSITORIES, "全部仓库", "前往", Some("2")),
        (SEARCH, "搜索", "前往", None),
        (SETTINGS, "设置", "前往", Some(",")),
        (REFRESH, "刷新", "操作", Some("r")),
        (COMMIT, "提交", "操作", Some("Enter")),
        (SYNC, "同步当前仓库", "操作", Some("s")),
        (NEW_BRANCH, "新建分支", "操作", None),
        (ADD_REPOSITORY, "添加仓库", "操作", Some("o")),
        (SIGN_IN, "登录 GitHub", "操作", None),
    ]
}

/// 当前状态下能执行的命令。不能执行的不出现在面板里。
fn available(app: App, id: &str) -> bool {
    let local = app.local_id().is_some();
    match id {
        COMMIT => {
            local
                && app
                    .commit_message
                    .with_untracked(|message| !message.trim().is_empty())
                && app.busy.get_untracked().is_none()
        }
        SYNC => {
            app.busy.get_untracked().is_none()
                && app.next_sync().is_some_and(|(step, _)| step.available())
        }
        NEW_BRANCH => local,
        ADD_REPOSITORY | REPOSITORIES | INBOX | SEARCH => app.has_workspace_now(),
        SIGN_IN => !app.signed_in.get_untracked(),
        _ => true,
    }
}

fn run(app: App, id: &str) {
    if let Some(repo) = id.strip_prefix(REPO_PREFIX) {
        app.open_repo(RepoKey::Local(repo.to_owned()), Tab::Changes);
        return;
    }
    if let Some(label) = id.strip_prefix(TAB_PREFIX) {
        let tabs = app.repo_key_untracked().map(|key| Tab::of(&key));
        if let Some(tab) = tabs
            .unwrap_or_default()
            .into_iter()
            .find(|tab| tab.label() == label)
        {
            app.tab.set(tab);
        }
        return;
    }
    if id == SEARCH_EVERYWHERE {
        app.search_text
            .set(app.palette_query.get_untracked().trim().to_owned());
        app.route.set(Route::Search);
        return;
    }
    if let Some(index) = id.strip_prefix(HIT_PREFIX) {
        let hit = app
            .palette_hits
            .with_untracked(|hits| hits.get(index.parse::<usize>().ok()?).cloned());
        if let Some(hit) = hit {
            app.open_hit(&hit);
        }
        return;
    }
    if !available(app, id) {
        return;
    }
    match id {
        INBOX => app.route.set(Route::Inbox),
        REPOSITORIES => app.route.set(Route::Repositories),
        SEARCH => app.route.set(Route::Search),
        SETTINGS => app.route.set(Route::Settings),
        REFRESH => app.refresh(),
        COMMIT => app.commit(false),
        SYNC => app.run_next_sync(),
        NEW_BRANCH => app.overlay.set(Some(Overlay::NewBranch)),
        ADD_REPOSITORY => app.overlay.set(Some(Overlay::AddRepository)),
        SIGN_IN => app.overlay.set(Some(Overlay::SignIn)),
        _ => {}
    }
}

/// 面板内容:命令、当前仓库的页签、所有本地仓库、Issue 与 PR,最后是到搜索页继续找。
fn palette_items(app: App, query: &str, hits: &[IssueSearchHit]) -> Vec<CommandPaletteItem> {
    let text = query.trim();
    let query = text.to_lowercase();
    let matches = |text: &str| query.is_empty() || text.to_lowercase().contains(&query);
    let mut items = Vec::new();
    for (id, label, category, key) in commands() {
        if matches(label) && available(app, id) {
            let mut item = CommandPaletteItem::new(id, label).category(category);
            if let Some(key) = key {
                item = item.shortcut(shortcut_text(key));
            }
            items.push(item);
        }
    }
    let tabs = app
        .repo_key_untracked()
        .map(|key| Tab::of(&key))
        .unwrap_or_default();
    items.extend(
        tabs.into_iter()
            .filter(|tab| matches(tab.label()))
            .map(|tab| {
                CommandPaletteItem::new(format!("{TAB_PREFIX}{}", tab.label()), tab.label())
                    .category("当前仓库")
            }),
    );
    app.repos.with_untracked(|repos| {
        items.extend(
            repos
                .iter()
                .filter(|repo| {
                    matches(&repo.name) || repo.github_full_name.as_deref().is_some_and(&matches)
                })
                .map(|repo| {
                    CommandPaletteItem::new(format!("{REPO_PREFIX}{}", repo.id), repo.name.clone())
                        .category("仓库")
                }),
        );
    });
    items.truncate(RESULT_LIMIT);
    items.extend(hits.iter().take(HIT_LIMIT).enumerate().map(|(index, hit)| {
        CommandPaletteItem::new(format!("{HIT_PREFIX}{index}"), hit.title.clone())
            .category(hit_facts(hit))
    }));
    if !text.is_empty() && app.has_workspace_now() {
        items.push(
            CommandPaletteItem::new(SEARCH_EVERYWHERE, format!("在所有仓库里搜索「{text}」"))
                .category("Issue、Pull Request 与代码"),
        );
    }
    items
}

fn hit_facts(hit: &IssueSearchHit) -> String {
    let kind = if hit.pull_request {
        "Pull Request"
    } else {
        "Issue"
    };
    format!("{kind} · {} · {}", hit_place(hit), hit_state(hit.state))
}

fn shortcut_text(key: &str) -> String {
    let modifier = if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl+"
    };
    let key = match key {
        "Enter" => "Enter".to_owned(),
        key => key.to_uppercase(),
    };
    format!("{modifier}{key}")
}

fn keymap() -> Keymap {
    let primary = KeyModifiers::primary();
    let unblocked = || ContextPredicate::always().none_of([CONTEXT_MODAL]);
    let commands = commands().into_iter().filter_map(|(id, _, _, key)| {
        Some(KeyBinding::new(id, CapturedStroke::new(key?, primary)).when(unblocked()))
    });
    Keymap::new(
        commands
            .chain([KeyBinding::new(PALETTE, CapturedStroke::new("k", primary)).when(unblocked())]),
    )
}

fn registry() -> Result<ActionRegistry, FrameworkError> {
    let mut registry = ActionRegistry::new();
    let all = commands()
        .into_iter()
        .map(|(id, label, category, _)| (id, label, category))
        .chain([(PALETTE, "搜索或执行命令", "操作")]);
    for (id, label, category) in all {
        registry
            .register(ActionDescriptor::labeled(id, label).category(category))
            .expect("命令编号唯一");
    }
    Ok(registry)
}

impl Session {
    fn key_context(&self, cx: &AppContext) -> KeyContext {
        cx.document_key_context(self.document, KeyContext::new(["lilia"]))
    }

    fn open_palette(&mut self, cx: &mut AppContext) -> Result<(), FrameworkError> {
        if self.palette.is_some() {
            return Ok(());
        }
        let app = self.app;
        app.search_palette(String::new());
        let mounted = cx.mount_view_detached(self.document, || {
            let mut shown = String::new();
            widget(CommandPalette::new("搜索仓库或命令", []).filtered_items(true))
                .bind(move |view: &mut CommandPalette| {
                    let query = app.palette_query.get();
                    let items = app
                        .palette_hits
                        .with(|hits| palette_items(app, &query, hits));
                    // 陆续找到的内容不挪动已经选中的一项。
                    view.selected = view
                        .items
                        .get(view.selected)
                        .filter(|_| query == shown)
                        .and_then(|own| items.iter().position(|item| item.action == own.action))
                        .unwrap_or(0);
                    view.items = items;
                    shown = query;
                })
                .on_cx(|_, event: &CommandPaletteEvent, cx| {
                    cx.dispatch_program_all(Message::Palette(event.clone()));
                })
        })?;
        let palette = Entity::<CommandPalette>::from_stable_id(mounted.roots()[0]);
        cx.append_child(self.overlays, palette)?;
        cx.activate_overlay(self.overlays, palette)?;
        self.palette = Some(palette);
        Ok(())
    }

    fn close_palette(&mut self, cx: &mut AppContext) -> Result<(), FrameworkError> {
        if let Some(palette) = self.palette.take() {
            cx.dismiss_overlay(self.overlays)?;
            cx.remove_view(palette)?;
        }
        Ok(())
    }

    fn handle(&mut self, message: Message, cx: &mut AppContext) -> Result<(), FrameworkError> {
        match message {
            Message::OpenPalette => self.open_palette(cx)?,
            Message::Palette(CommandPaletteEvent::Search(query)) => {
                self.app.search_palette(query);
            }
            Message::Palette(CommandPaletteEvent::Select(action)) => {
                self.close_palette(cx)?;
                run(self.app, action.as_str());
            }
            Message::Palette(CommandPaletteEvent::Dismiss) => self.close_palette(cx)?,
            Message::Palette(CommandPaletteEvent::Navigate(_)) => {}
        }
        cx.flush_reactive()?;
        Ok(())
    }
}

impl ApplicationState for Desktop {
    type Message = Message;
    type Error = FrameworkError;

    fn initialize(_: &RuntimeProgramContext<Message>) -> Result<Self, FrameworkError> {
        Ok(Self::default())
    }

    fn build(
        &mut self,
        window: &mut ApplicationWindow,
        context: &RuntimeProgramContext<Message>,
    ) -> Result<(), FrameworkError> {
        let document = window.document.document();
        let handle = context.window();
        let cx = window.document.context_mut();
        nana_ui::runtime::register_builtins(cx);
        let mut created = None;
        let (_, overlays) = cx.mount_view_root(document, || {
            let app = App::new(host::data_directory().expect("找不到用户数据目录"));
            app.attach_window(handle);
            app.start();
            app.start_tray();
            app.start_notifications();
            created = Some(app);
            let overlays = entity_ref::<OverlayHost>();
            with_refs(ui::shell::view(app, overlays), overlays)
        })?;
        let app = created.expect("视图已经建立");
        for (id, ..) in commands() {
            cx.bind_action_handler(id, move |_| {
                run(app, id);
                Ok(())
            })?;
        }
        cx.bind_action_handler(PALETTE, move |_| {
            app.palette_requested.set(true);
            Ok(())
        })?;
        self.session = Some(Session {
            app,
            document,
            overlays,
            palette: None,
            keymap: keymap(),
            keys: KeymapState::default(),
            registry: registry()?,
        });
        Ok(())
    }

    fn update(
        &mut self,
        message: Message,
        windows: &mut HashMap<WindowId, ApplicationWindow>,
        context: &RuntimeProgramContext<Message>,
    ) -> RuntimeProgramUpdate {
        let id = context.window_id();
        if let (Some(window), Some(session)) = (windows.get_mut(&id), self.session.as_mut())
            && let Err(error) = session.handle(message, window.document.context_mut())
        {
            eprintln!("命令面板错误:{error}");
        }
        RuntimeProgramUpdate::redraw(id)
    }

    fn input_event(
        &mut self,
        id: WindowId,
        input: RoutedInput<'_>,
        windows: &mut HashMap<WindowId, ApplicationWindow>,
        _: &RuntimeProgramContext<Message>,
    ) -> Result<RuntimeProgramUpdate, FrameworkError> {
        let (Some(window), Some(session)) = (windows.get_mut(&id), self.session.as_mut()) else {
            return Ok(RuntimeProgramUpdate::default());
        };
        let cx = window.document.context_mut();
        let key_context = session.key_context(cx);
        let handled = cx
            .dispatch_routed_key(
                &session.keymap,
                &mut session.keys,
                &session.registry,
                input.event,
                input.disposition,
                &key_context,
            )
            .is_ok_and(|matched| matched.consumed());
        if !handled {
            return Ok(RuntimeProgramUpdate::default());
        }
        if session.app.palette_requested.get_untracked() {
            session.app.palette_requested.set(false);
            session.open_palette(cx)?;
        }
        cx.flush_reactive()?;
        Ok(RuntimeProgramUpdate::redraw(id))
    }

    fn window_event(
        &mut self,
        event: &WindowEvent,
        _: &RuntimeProgramContext<Message>,
    ) -> RuntimeProgramUpdate {
        if let Some(app) = self.app() {
            match event {
                WindowEvent::FileDialogCompleted { result, .. } => {
                    app.finish_dialog(result.clone());
                }
                WindowEvent::FileDialogRejected { request_id, .. } => {
                    app.reject_dialog(*request_id);
                }
                WindowEvent::FocusChanged { focused, .. } => app.focused.set(*focused),
                _ => {}
            }
        }
        RuntimeProgramUpdate::default()
    }

    fn close_requested(
        &mut self,
        id: WindowId,
        _: &mut HashMap<WindowId, ApplicationWindow>,
        _: &RuntimeProgramContext<Message>,
    ) -> RuntimeProgramUpdate {
        match self.app().filter(|app| app.closes_to_tray()) {
            Some(app) => {
                app.hide_window();
                RuntimeProgramUpdate::default()
            }
            None => RuntimeProgramUpdate {
                window_commands: vec![WindowCommand::Close(id)],
                ..RuntimeProgramUpdate::default()
            },
        }
    }

    /// 窗口关闭后停掉应用启动的项目进程,再让后台收尾。
    fn window_closed(&mut self, _: WindowId) {
        if let Some(session) = self.session.take() {
            nana_ui::remove_tray();
            session.app.clear_notifications();
            session.app.shutdown();
        }
    }

    fn theme(&self) -> Arc<CompiledTheme> {
        builtin_theme_arc(
            self.app()
                .map_or(nana_ui::theme::ThemeAppearance::Dark, |app| {
                    app.appearance.get_untracked()
                }),
        )
    }
}
