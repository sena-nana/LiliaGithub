//! 页面共用的布局与状态表达。这里只有「怎么摆」,没有业务。

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use nana_ui::SplitAxis;
use nana_ui::core::{ButtonKind, ControlSize, SpacingStep, TypeRole, WhiteSpaceSpec};
use nana_ui::runtime::view::{
    AnyView, Computed, El, EntityRef, IntoProp, IntoView, Resource, Signal, SplitPaneElExt, column,
    computed, dynamic, each_virtual, empty_state, entity_ref, icon, icon_button, row, search_input,
    segmented, segmented_option, signal, spinner, status_badge, untrack, watch_effect, widget,
};
use nana_ui::runtime::{
    Button, Card, DiffView, Icon, LengthSpec, ListItem, NodeStyle, ScrollAxes, ScrollView,
    SemanticColorRole, SplitPane, SplitPaneModel, Stack, StatusTone, Text,
};

use super::repo::review::Review;
use crate::state::{App, Overlay};

pub fn px(value: f32) -> Option<LengthSpec> {
    Some(LengthSpec::Px(value))
}

/// 占满父级剩余空间的竖排容器,自身不留白。
pub fn fill() -> El<Stack> {
    widget(Stack::fill_column(0.0))
}

/// 固定在滚动区上方的一行:标题在左,操作在右。
pub fn bar() -> El<Stack> {
    widget(
        Stack::bar(0.0)
            .gap_step(SpacingStep::Sm)
            .padding_step(SpacingStep::Lg, SpacingStep::Sm),
    )
}

/// 正文里占满整行的一行,可以用 [`spacer`] 把后面的内容推到右侧。
pub fn line() -> El<Stack> {
    widget(Stack::bar(0.0).gap_step(SpacingStep::Sm))
}

pub fn spacer() -> El<Stack> {
    widget(Stack::spacer())
}

/// 可滚动的正文,统一负责页面的左右留白。
pub fn scroll(content: impl IntoView) -> impl IntoView {
    scroll_in(entity_ref(), content)
}

/// 同 [`scroll`],之后可以通过 `scroll` 移动位置。
pub fn scroll_in(scroll: EntityRef<ScrollView>, content: impl IntoView) -> impl IntoView {
    widget(ScrollView::fill(ScrollAxes::Vertical))
        .entity_ref(scroll)
        .children(
            widget(
                Stack::column(0.0)
                    .gap_step(SpacingStep::Lg)
                    .padding_step(SpacingStep::Lg, SpacingStep::Md),
            )
            .children(content),
        )
}

/// 可滚动的分组清单,边距与 [`records`] 一致。
pub fn scroll_list(content: impl IntoView) -> impl IntoView {
    widget(ScrollView::fill(ScrollAxes::Vertical)).children(
        widget(
            Stack::column(0.0)
                .gap_step(SpacingStep::Md)
                .padding_step(SpacingStep::Sm, SpacingStep::Xs),
        )
        .children(content),
    )
}

/// 左侧清单、右侧详情。
pub fn split(width: f32, list: impl IntoView, detail: impl IntoView) -> impl IntoView {
    let model = SplitPaneModel::new(SplitAxis::Horizontal, width, 240.0, 560.0);
    widget(SplitPane::new(&model)).first(list).second(detail)
}

pub fn heading(value: impl IntoProp<String>) -> El<Text> {
    widget(Text::new("").role(TypeRole::Section).truncating()).value(value)
}

pub fn title(value: impl IntoProp<String>) -> El<Text> {
    widget(Text::new("").role(TypeRole::Heading)).value(value)
}

pub fn meta(value: impl IntoProp<String>) -> El<Text> {
    widget(
        Text::new("")
            .role(TypeRole::Meta)
            .color(SemanticColorRole::Muted)
            .truncating(),
    )
    .value(value)
}

pub fn paragraph(value: impl IntoProp<String>) -> El<Text> {
    widget(
        Text::new("")
            .role(TypeRole::Body)
            .color(SemanticColorRole::Muted),
    )
    .value(value)
}

pub fn action(label: impl IntoProp<String>, glyph: Icon) -> El<Button> {
    widget(Button::new("").size(ControlSize::Small))
        .label(label)
        .icon(Some(glyph))
        .kind(ButtonKind::Subtle)
}

pub fn primary(label: impl IntoProp<String>, glyph: Icon) -> El<Button> {
    action(label, glyph).kind(ButtonKind::Primary)
}

pub fn centered(content: impl IntoView) -> impl IntoView {
    use nana_ui::core::{AlignSpec, JustifySpec};
    widget(
        Stack::fill_column(0.0)
            .align(AlignSpec::Center)
            .justify(JustifySpec::Center),
    )
    .children(content)
}

pub fn empty(glyph: Icon, label: &'static str, message: &'static str) -> AnyView {
    let mut view = empty_state(label).icon(Some(glyph));
    if !message.is_empty() {
        view = view.message(Some(Arc::from(message)));
    }
    centered(view).into_any()
}

pub fn failure(message: String, retry: impl Fn() + Send + 'static) -> AnyView {
    centered(
        empty_state("读取失败")
            .icon(Some(nana_ui::icons_tabler::ALERT_TRIANGLE))
            .message(Some(Arc::from(message)))
            .action(action("重试", nana_ui::icons_tabler::REFRESH).on_activate(retry)),
    )
    .into_any()
}

pub fn loading() -> AnyView {
    centered(spinner().label("读取中")).into_any()
}

// ---- 异步数据 ----

/// 一次读取的结果。相等比较只看是不是同一次读取,界面据此决定是否重建。
pub struct Loaded<T> {
    stamp: u64,
    result: Arc<Result<T, String>>,
}

impl<T> Clone for Loaded<T> {
    fn clone(&self) -> Self {
        Self {
            stamp: self.stamp,
            result: Arc::clone(&self.result),
        }
    }
}

impl<T> PartialEq for Loaded<T> {
    fn eq(&self, other: &Self) -> bool {
        self.stamp == other.stamp
    }
}

impl<T> Loaded<T> {
    pub fn new(result: Result<T, String>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            stamp: NEXT.fetch_add(1, Ordering::Relaxed),
            result: Arc::new(result),
        }
    }

    pub fn ok(&self) -> Option<&T> {
        self.result.as_ref().as_ref().ok()
    }

    pub fn error(&self) -> Option<&String> {
        self.result.as_ref().as_ref().err()
    }
}

/// 读取中、读取失败、读取完成三种状态的统一呈现。
pub fn loaded<T, V>(
    data: Resource<Loaded<T>>,
    view: impl Fn(&T) -> V + Send + 'static,
) -> impl IntoView
where
    T: Send + Sync + 'static,
    V: IntoView,
{
    loaded_or(data, || (), view)
}

/// 同 [`loaded`],读取失败时在上方保留 `controls`。
pub fn loaded_or<T, V, C>(
    data: Resource<Loaded<T>>,
    controls: impl Fn() -> C + Send + 'static,
    view: impl Fn(&T) -> V + Send + 'static,
) -> impl IntoView
where
    T: Send + Sync + 'static,
    V: IntoView,
    C: IntoView,
{
    dynamic(
        move || data.get(),
        move |state: &Option<Loaded<T>>| match state {
            None => loading(),
            Some(loaded) => match loaded.result.as_ref() {
                Ok(value) => view(value).into_any(),
                Err(message) => fill()
                    .children((controls(), failure(message.clone(), move || data.refetch())))
                    .into_any(),
            },
        },
    )
    .grow()
}

/// 始终是最近一次读到的内容。
pub struct Latest<T: 'static>(Signal<Loaded<T>>);

impl<T> Clone for Latest<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Latest<T> {}

impl<T> Latest<T> {
    pub fn with<R>(self, read: impl FnOnce(&T) -> R) -> R {
        self.0
            .with(|loaded| read(loaded.ok().expect("只保存读取成功的结果")))
    }

    pub fn with_untracked<R>(self, read: impl FnOnce(&T) -> R) -> R {
        untrack(|| self.with(read))
    }

    /// 每次重新读取后都会变化。
    pub fn changes(self) -> Signal<Loaded<T>> {
        self.0
    }
}

/// 同 [`loaded_or`],但界面只建一次,重新读取后内容通过 [`Latest`] 更新,
/// 滚动位置与写了一半的内容都会留下。
pub fn live<T, V, C>(
    data: Resource<Loaded<T>>,
    controls: impl Fn() -> C + Send + 'static,
    view: impl Fn(Latest<T>) -> V + Send + 'static,
) -> impl IntoView
where
    T: Send + Sync + 'static,
    V: IntoView,
    C: IntoView,
{
    let read = move || data.get().filter(|loaded| loaded.ok().is_some());
    let status = list_status(data);
    // 读到过一次之后,重新读取失败也不换掉已有的内容。
    let shown = signal(false);
    watch_effect(move || {
        if read().is_some() {
            shown.set_if_changed(true);
        }
    });
    let stage = computed(move || {
        if shown.get() {
            ListStatus::Ready
        } else {
            status.get()
        }
    });
    dynamic(stage, move |stage: &ListStatus| {
        match (stage, untrack(read)) {
            (ListStatus::Failed(message), _) => fill()
                .children((controls(), failure(message.clone(), move || data.refetch())))
                .into_any(),
            (ListStatus::Ready, Some(first)) => {
                let latest = signal(first);
                watch_effect(move || {
                    if let Some(loaded) = read() {
                        latest.set_if_changed(loaded);
                    }
                });
                fill()
                    .children((
                        dynamic(status, move |status: &ListStatus| match status {
                            ListStatus::Failed(message) => bar()
                                .children((
                                    fact(
                                        nana_ui::icons_tabler::ALERT_TRIANGLE,
                                        StatusTone::Warning,
                                        format!("没有刷新:{message}"),
                                    ),
                                    spacer(),
                                    action("重试", nana_ui::icons_tabler::REFRESH)
                                        .on_activate(move || data.refetch()),
                                ))
                                .into_any(),
                            _ => ().into_any(),
                        }),
                        view(Latest(latest)),
                    ))
                    .into_any()
            }
            _ => loading(),
        }
    })
    .grow()
}

/// 高度随内容的差异,由外层滚动。
pub fn diff(mut view: DiffView) -> El<DiffView> {
    Arc::make_mut(&mut view.style.layout).height = Some(LengthSpec::Shrink);
    widget(view)
}

/// 带底色的一块内容。
pub fn card() -> El<Card> {
    widget(Card::new()).width(Some(LengthSpec::Fill))
}

/// 图标与一句说明,用于状态条。
pub fn fact(glyph: Icon, tone: StatusTone, text: impl IntoProp<String>) -> impl IntoView {
    row()
        .gap(6)
        .children((icon(glyph).foreground(Some(tone_color(tone))), meta(text)))
}

// ---- 清单 ----

/// 清单里的一行:标题、说明、右侧短信息。
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub key: String,
    pub title: String,
    pub detail: String,
    pub trailing: String,
    pub icon: Icon,
    pub tone: StatusTone,
}

pub const fn tone_color(tone: StatusTone) -> SemanticColorRole {
    match tone {
        StatusTone::Neutral => SemanticColorRole::Muted,
        StatusTone::Info => SemanticColorRole::Accent,
        StatusTone::Success => SemanticColorRole::Success,
        StatusTone::Warning => SemanticColorRole::Warning,
        StatusTone::Danger => SemanticColorRole::Danger,
    }
}

pub const RECORD_HEIGHT: f32 = 52.0;

/// 两行式条目,用于所有可选中的清单。
pub fn record(record: &Record) -> El<ListItem> {
    let two_lines = !record.detail.is_empty();
    widget(ListItem::new(record.title.clone()).auto_height(true))
        .height(px(RECORD_HEIGHT))
        .leading(icon(record.icon).foreground(Some(tone_color(record.tone))))
        .content(
            widget(Stack::fill_row(0.0).gap_step(SpacingStep::Sm)).children((
                column()
                    .gap(2)
                    .min_width(px(0.0))
                    .flex_grow(Some(1.0))
                    .flex_shrink(Some(1.0))
                    .children((
                        widget(Text::new(record.title.clone()).truncating()),
                        two_lines.then(|| meta(record.detail.clone())),
                    )),
                (!record.trailing.is_empty())
                    .then(|| meta(record.trailing.clone()).flex_shrink(Some(0.0))),
            )),
        )
}

pub struct Records {
    pub items: Computed<Vec<Record>>,
    /// 用户点选的条目。
    pub selected: Signal<Option<String>>,
    /// 实际显示的条目,没有点选时由页面决定默认项。
    pub current: Computed<Option<String>>,
    pub empty: (Icon, &'static str),
}

/// 可滚动、可选中的清单。
pub fn records(list: Records) -> impl IntoView {
    let Records {
        items,
        selected,
        current,
        empty: (glyph, label),
    } = list;
    let has_items = computed(move || items.with(|items| !items.is_empty()));
    dynamic(has_items, move |has_items: &bool| {
        if !*has_items {
            return empty(glyph, label, "");
        }
        inset(
            each_virtual(
                items,
                |item: &Record| {
                    (
                        item.key.clone(),
                        item.title.clone(),
                        item.detail.clone(),
                        item.trailing.clone(),
                    )
                },
                RECORD_HEIGHT,
                move |item: Record| {
                    let key = item.key.clone();
                    let own = item.key.clone();
                    record(&item)
                        .selected(move || current.with(|value| value.as_ref() == Some(&own)))
                        .on_activate(move || selected.set(Some(key.clone())))
                },
            )
            .gap(2.0)
            .grow(),
        )
        .into_any()
    })
    .grow()
}

/// 清单的左右边距。
pub fn inset(content: impl IntoView) -> impl IntoView {
    widget(Stack::fill_column(0.0).padding_step(SpacingStep::Sm, SpacingStep::Xs)).children(content)
}

pub fn badge(label: impl IntoProp<Arc<str>>, tone: StatusTone) -> impl IntoView {
    status_badge(label).tone(tone).compact(true)
}

/// 一行短属性:`分支 main · 3 天前 · …`。
pub fn facts(values: impl IntoIterator<Item = String>) -> El<Text> {
    let joined: Vec<_> = values
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect();
    meta(joined.join(" · "))
}

pub fn wrap_row() -> El<Stack> {
    widget(Stack::row(0.0).gap_step(SpacingStep::Sm).wrap(true))
}

/// 等宽、不换行、保留空格的代码。
pub fn code_style() -> NodeStyle {
    let mut style = Text::new("").role(TypeRole::Meta).style;
    let layout = Arc::make_mut(&mut style.layout);
    layout.white_space = WhiteSpaceSpec::Pre;
    layout.text_ext.font_family = Some("Cascadia Mono".to_owned());
    style
}

/// 等宽的一行输出。
pub fn code_line(line: String, danger: bool) -> El<Text> {
    let mut text = Text::new(line).role(TypeRole::Meta).nowrap(true);
    Arc::make_mut(&mut text.style.layout).text_ext.font_family = Some("Cascadia Mono".to_owned());
    widget(text).foreground(Some(if danger {
        SemanticColorRole::Danger
    } else {
        SemanticColorRole::Text
    }))
}

// ---- GitHub 清单页 ----

#[derive(Clone, Debug, PartialEq)]
pub enum ListStatus {
    Loading,
    Failed(String),
    Ready,
}

pub fn list_status<T: 'static>(data: Resource<Loaded<T>>) -> Computed<ListStatus> {
    computed(move || {
        data.with(|data| match data {
            None => ListStatus::Loading,
            Some(loaded) => loaded.error().map_or(ListStatus::Ready, |message| {
                ListStatus::Failed(message.clone())
            }),
        })
    })
}

/// 开放 / 已关闭 这类筛选。
pub fn state_filter(
    state: Signal<&'static str>,
    options: &'static [(&'static str, &'static str)],
) -> impl IntoView {
    segmented().children(
        options
            .iter()
            .map(|(value, label)| {
                segmented_option(*label)
                    .selected(move || state.get() == *value)
                    .on_select(move || state.set(value))
            })
            .collect::<Vec<_>>(),
    )
}

/// 清单上方的新建按钮。
pub struct Create {
    label: &'static str,
    open: Box<dyn Fn(App) + Send>,
}

impl Create {
    pub fn new(label: &'static str, open: impl Fn(App) + Send + 'static) -> Self {
        Self {
            label,
            open: Box::new(open),
        }
    }

    pub fn overlay(label: &'static str, overlay: Overlay) -> Self {
        Self::new(label, move |app| app.overlay.set(Some(overlay.clone())))
    }
}

pub struct MasterDetail {
    pub app: App,
    /// 审查 PR 时清单一列换成文件,并给出返回按钮的文字。
    pub review: Option<(Review, &'static str)>,
    pub items: Computed<Vec<Record>>,
    pub query: Signal<String>,
    pub status: Computed<ListStatus>,
    pub retry: Box<dyn Fn() + Send + Sync>,
    pub filter: AnyView,
    pub create: Option<Create>,
    pub empty: (Icon, &'static str),
    pub detail: Box<dyn Fn(&str) -> AnyView + Send>,
}

/// Issues、PR、Actions、Releases 的共同形态:可筛选的清单加详情。
pub fn master_detail(page: MasterDetail) -> impl IntoView {
    let MasterDetail {
        app,
        review,
        items,
        query,
        status,
        retry,
        filter,
        create,
        empty,
        detail,
    } = page;
    let retry: Arc<dyn Fn() + Send + Sync> = Arc::from(retry);
    let selected = signal(None::<String>);
    // 从收件箱跳来时直接打开对应条目。
    watch_effect(move || {
        if let Some(number) = app.focus_number.get() {
            selected.set(Some(number.to_string()));
            app.focus_number.set(None);
        }
    });
    let visible = computed(move || {
        query.with(|query| {
            let query = query.trim().to_lowercase();
            items.with(|items| {
                items
                    .iter()
                    .filter(|item| {
                        query.is_empty()
                            || item.title.to_lowercase().contains(&query)
                            || item.detail.to_lowercase().contains(&query)
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    });
    let current = computed(move || {
        selected
            .get()
            .or_else(|| visible.with(|items| items.first().map(|item| item.key.clone())))
    });
    let list = fill().children((
        bar().children((filter, spacer(), refresh(app))),
        bar().children((
            widget(Stack::fill_row(0.0)).children(
                search_input(query)
                    .placeholder("筛选")
                    .accessible_name("筛选")
                    .clear_label("清空"),
            ),
            create.map(|create| {
                icon_button(nana_ui::icons_tabler::PLUS, create.label)
                    .on_activate(move || (create.open)(app))
            }),
        )),
        dynamic(status, move |status: &ListStatus| match status {
            ListStatus::Loading => loading(),
            ListStatus::Failed(message) => {
                let retry = Arc::clone(&retry);
                failure(message.clone(), move || retry())
            }
            ListStatus::Ready => records(Records {
                items: visible,
                selected,
                current,
                empty,
            })
            .into_any(),
        })
        .grow(),
    ));
    let list = match review {
        Some((review, back)) => review.beside(back, list).into_any(),
        None => list.into_any(),
    };
    split(
        360.0,
        list,
        dynamic(current, move |key: &Option<String>| match key {
            Some(key) => detail(key),
            None => ().into_any(),
        })
        .grow(),
    )
}

fn refresh(app: App) -> impl IntoView {
    icon_button(nana_ui::icons_tabler::REFRESH, "刷新")
        .on_activate(move || app.refresh_tick.update(|tick| *tick += 1))
}
