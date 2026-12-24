//! 收件箱的界面状态:读取、忽略与稍后,以及清单里的条目。归类规则在后端。

use lilia_github_contracts::inbox::{InboxGroup, InboxItem, InboxState, InboxTarget};
use lilia_github_workspace::runtime::WorkspaceContext;
use lilia_github_workspace::workspace::inbox as backend;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::spawn_local;

use crate::dependencies::Batch;
use crate::format::now_seconds;
use crate::state::{App, RepoKey, Tab};

/// 清单里的一行。依赖更新不止一个时合成一行。
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Single(Box<InboxItem>),
    Dependencies(Vec<InboxItem>),
}

impl Entry {
    pub fn items(&self) -> &[InboxItem] {
        match self {
            Self::Single(item) => std::slice::from_ref(item),
            Self::Dependencies(items) => items,
        }
    }

    pub fn key(&self) -> String {
        match self {
            Self::Single(item) => item.id.clone(),
            Self::Dependencies(items) => {
                format!("dependencies:{:?}:{}", items[0].group, items[0].hidden)
            }
        }
    }

    pub fn group(&self) -> InboxGroup {
        self.items()[0].group
    }

    pub fn hidden(&self) -> bool {
        self.items()[0].hidden
    }
}

pub fn entries(items: Vec<InboxItem>, hidden: bool) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for item in items.into_iter().filter(|item| item.hidden == hidden) {
        if item.dependency_update {
            let group = item.group;
            if let Some(Entry::Dependencies(items)) = entries.iter_mut().find(
                |entry| matches!(entry, Entry::Dependencies(items) if items[0].group == group),
            ) {
                items.push(item);
            } else {
                entries.push(Entry::Dependencies(vec![item]));
            }
        } else {
            entries.push(Entry::Single(Box::new(item)));
        }
    }
    for entry in &mut entries {
        if let Entry::Dependencies(items) = entry
            && items.len() == 1
        {
            *entry = Entry::Single(Box::new(items.remove(0)));
        }
    }
    entries
}

/// 批量合并开始后,清单里始终有「依赖更新」一行,可以回去看结果或停止。
fn keep_batch(mut entries: Vec<Entry>, batch: &Batch) -> Vec<Entry> {
    let mut items: Vec<_> = batch.rows.iter().map(|(item, _)| item.clone()).collect();
    let Some(group) = items.first().map(|item| item.group) else {
        return entries;
    };
    if entries
        .iter()
        .any(|entry| matches!(entry, Entry::Dependencies(_)) && entry.group() == group)
    {
        return entries;
    }
    // 只剩一个时会单独成行,并回来。
    entries.retain(|entry| {
        let rest = entry.items()[0].dependency_update && entry.group() == group;
        if rest && !batch.holds(&entry.items()[0].id) {
            items.push(entry.items()[0].clone());
        }
        !rest
    });
    entries.insert(0, Entry::Dependencies(items));
    entries
}

fn holds(entry: &Entry, key: &str) -> bool {
    entry.key() == key || entry.items().iter().any(|item| item.id == key)
}

/// 按编号找到最新的条目。依赖更新里的单个 PR 也能找到。
pub fn locate(entries: &[Entry], key: &str) -> Option<Entry> {
    if let Some(entry) = entries.iter().find(|entry| entry.key() == key) {
        return Some(entry.clone());
    }
    entries
        .iter()
        .flat_map(Entry::items)
        .find(|item| item.id == key)
        .map(|item| Entry::Single(Box::new(item.clone())))
}

/// `key` 离开清单后,原来位置上的下一条。
fn next_after(before: &[Entry], after: &[Entry], key: &str) -> Option<Entry> {
    let position = before
        .iter()
        .position(|entry| holds(entry, key))
        .unwrap_or_default();
    after.get(position).or(after.last()).cloned()
}

/// 清单在后台变化后,右侧应该显示哪一条。
///
/// 正在看的 PR 或 Issue 离开清单时保留它,免得丢掉写了一半的回复;
/// 本地事项和依赖更新的分组没有可保留的内容,直接换到下一条。
pub fn follow(
    shown: Option<&Entry>,
    before: &[Entry],
    visible: &[Entry],
    hidden: &[Entry],
) -> Option<Entry> {
    let Some(shown) = shown else {
        return visible.first().cloned();
    };
    let key = shown.key();
    if let Some(entry) = locate(visible, &key).or_else(|| locate(hidden, &key)) {
        return Some(entry);
    }
    if let Entry::Dependencies(items) = shown {
        // 分组随状态重新划分时,跟到第一个 PR 现在所在的那一行。
        return visible
            .iter()
            .find(|entry| holds(entry, &items[0].id))
            .cloned()
            .or_else(|| next_after(before, visible, &key));
    }
    match shown.items()[0].target {
        InboxTarget::Changes { .. } => next_after(before, visible, &key),
        _ => Some(shown.clone()),
    }
}

/// 用户开始处理的事项。处理完成后它若已离开清单,就换到下一条。
pub struct Handled {
    key: String,
    before: Vec<Entry>,
}

impl App {
    /// 先显示上次保存的结果,新的读到后替换。
    pub fn restore_inbox(self) {
        spawn_local(async move {
            if let Ok((remote, state)) = self.call_sync(backend::inbox_get_snapshot).await {
                if self.inbox_remote.with_untracked(Option::is_none) {
                    self.inbox_remote.set(remote);
                }
                self.inbox_state.set(state);
            }
        });
    }

    /// 重新读取 GitHub。`handled` 是这次读取之前用户正在处理的事项。
    pub fn load_inbox(self, handled: Option<Handled>) {
        if !self.signed_in.get_untracked() {
            self.inbox_remote.set(None);
            self.inbox_error.set(None);
            return;
        }
        if !self.has_workspace_now() {
            return;
        }
        self.inbox_loading.set(true);
        spawn_local(async move {
            match self.call(backend::inbox_refresh).await {
                Ok(remote) => {
                    self.inbox_error.set(None);
                    self.inbox_remote.set(Some(remote));
                    self.settle(handled);
                }
                Err(message) => self.inbox_error.set(Some(message)),
            }
            self.inbox_loading.set(false);
        });
    }

    pub fn reload_inbox_state(self) {
        spawn_local(async move {
            if let Ok(state) = self.call_sync(backend::inbox_get_state).await {
                self.inbox_state.set(state);
            }
        });
    }

    /// 收件箱事项,随仓库状态与 GitHub 数据变化。包含被忽略的。
    pub fn inbox(self) -> Vec<InboxItem> {
        self.inbox_clock.get();
        self.repos.with(|repos| {
            self.inbox_remote.with(|remote| {
                self.inbox_state
                    .with(|state| backend::build(repos, remote.as_ref(), state, now_seconds()))
            })
        })
    }

    /// 清单里的条目。
    pub fn listed(self) -> Vec<Entry> {
        let entries = entries(self.inbox(), false);
        self.batch.with(|batch| match batch {
            Some(batch) => keep_batch(entries, batch),
            None => entries,
        })
    }

    /// 忽略,或在 `delay` 秒后再提醒。
    pub fn hide_entry(self, entry: &Entry, delay: Option<i64>) {
        let finished = self
            .batch
            .with_untracked(|batch| batch.as_ref().is_some_and(|batch| !batch.running));
        if finished && matches!(entry, Entry::Dependencies(_)) {
            self.batch.set(None);
        }
        let items = entry
            .items()
            .iter()
            .map(|item| (item.id.clone(), item.version.clone()))
            .collect();
        let until = delay.map(|delay| now_seconds() + delay);
        self.change_marks(move |context| backend::inbox_mark(context, items, until));
    }

    pub fn restore_entry(self, entry: &Entry) {
        let ids = entry.items().iter().map(|item| item.id.clone()).collect();
        self.change_marks(move |context| backend::inbox_unmark(context, ids));
    }

    fn change_marks(
        self,
        change: impl FnOnce(WorkspaceContext) -> Result<InboxState, String> + Send + 'static,
    ) {
        let handled = self.handling();
        spawn_local(async move {
            match self.call_sync(change).await {
                Ok(state) => {
                    self.inbox_state.set(state);
                    self.settle(handled);
                }
                Err(message) => self.notify(StatusTone::Danger, "收件箱未更改", message),
            }
        });
    }

    pub fn handling(self) -> Option<Handled> {
        let key = self
            .inbox_shown
            .with_untracked(|shown| shown.as_ref().map(Entry::key))?;
        Some(Handled {
            key,
            before: self.listed(),
        })
    }

    fn settle(self, handled: Option<Handled>) {
        let Some(Handled { key, before }) = handled else {
            return;
        };
        let still_shown = self
            .inbox_shown
            .with_untracked(|shown| shown.as_ref().is_some_and(|shown| shown.key() == key));
        let after = self.listed();
        if still_shown && !after.iter().any(|entry| holds(entry, &key)) {
            self.inbox_shown.set(next_after(&before, &after, &key));
        }
    }

    pub fn open_run(self, full_name: &str, run_id: u64) {
        self.open_repo(self.key_for(full_name), Tab::Actions);
        self.focus_number.set(Some(run_id));
    }

    pub fn open_item(self, item: &InboxItem) {
        let (key, tab, number) = match &item.target {
            InboxTarget::Changes { repo_id } => {
                (RepoKey::Local(repo_id.clone()), Tab::Changes, None)
            }
            InboxTarget::PullRequest { full_name, number } => {
                (self.key_for(full_name), Tab::PullRequests, Some(*number))
            }
            InboxTarget::Issue { full_name, number } => {
                (self.key_for(full_name), Tab::Issues, Some(*number))
            }
            InboxTarget::Run { full_name, run_id } => {
                (self.key_for(full_name), Tab::Actions, Some(*run_id))
            }
        };
        self.open_repo(key, tab);
        self.focus_number.set(number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lilia_github_contracts::inbox::InboxAction;

    fn item(id: &str, group: InboxGroup, dependency_update: bool) -> InboxItem {
        InboxItem {
            id: id.to_owned(),
            version: String::new(),
            group,
            action: InboxAction::Merge,
            title: id.to_owned(),
            reason: String::new(),
            repository: "me/app".to_owned(),
            timestamp: 0,
            target: InboxTarget::Changes {
                repo_id: id.to_owned(),
            },
            pull_request: None,
            dependency_update,
            handoff: None,
            hidden: false,
        }
    }

    fn keys(entries: &[Entry]) -> Vec<String> {
        entries.iter().map(Entry::key).collect()
    }

    #[test]
    fn dependency_updates_share_a_row_only_when_there_are_several() {
        use InboxGroup::{Action, Active};
        let entries = entries(
            vec![
                item("a", Action, true),
                item("b", Action, false),
                item("c", Action, true),
                item("d", Active, true),
            ],
            false,
        );
        assert_eq!(keys(&entries), ["dependencies:Action:false", "b", "d"]);
        assert_eq!(entries[0].items().len(), 2);
    }

    fn pull(id: &str) -> InboxItem {
        InboxItem {
            target: InboxTarget::PullRequest {
                full_name: "me/app".to_owned(),
                number: 1,
            },
            ..item(id, InboxGroup::Action, false)
        }
    }

    #[test]
    fn a_background_refresh_keeps_what_is_being_read() {
        let list = |ids: &[&str]| entries(ids.iter().map(|id| pull(id)).collect(), false);
        let before = list(&["a", "b", "c"]);
        let after = list(&["a", "c"]);
        let shown = |shown: Option<&Entry>, visible: &[Entry], hidden: &[Entry]| {
            follow(shown, &before, visible, hidden).map(|entry| entry.key())
        };
        assert_eq!(shown(None, &before, &[]).as_deref(), Some("a"));
        assert_eq!(shown(Some(&before[1]), &after, &[]).as_deref(), Some("b"));
        let local = entries(vec![item("b", InboxGroup::Local, false)], false);
        assert_eq!(shown(local.first(), &after, &[]).as_deref(), Some("c"));

        let mut ignored = pull("b");
        ignored.hidden = true;
        let hidden = entries(vec![ignored], true);
        assert!(
            follow(Some(&before[1]), &before, &after, &hidden)
                .unwrap()
                .hidden()
        );
    }

    #[test]
    fn handling_an_item_moves_to_the_one_that_took_its_place() {
        let list = |ids: &[&str]| entries(ids.iter().map(|id| pull(id)).collect(), false);
        let before = list(&["a", "b", "c"]);
        let next =
            |after: &[&str], key| next_after(&before, &list(after), key).map(|entry| entry.key());
        assert_eq!(next(&["a", "c"], "b").as_deref(), Some("c"));
        assert_eq!(next(&["a", "b"], "c").as_deref(), Some("b"));
        assert_eq!(next(&[], "a"), None);
    }

    #[test]
    fn a_pull_request_opened_from_a_group_keeps_its_latest_state() {
        let group = |reason: &str| {
            entries(
                ["a", "b"]
                    .map(|id| InboxItem {
                        reason: reason.to_owned(),
                        ..item(id, InboxGroup::Action, true)
                    })
                    .to_vec(),
                false,
            )
        };
        let single = entries(vec![item("a", InboxGroup::Active, true)], false);
        let regrouped = follow(group("旧").first(), &group("旧"), &single, &[]);
        assert_eq!(regrouped, single.first().cloned());

        let opened = locate(&group("旧"), "b").unwrap();
        let updated = follow(Some(&opened), &group("旧"), &group("新"), &[]).unwrap();
        assert_eq!(updated.key(), "b");
        assert_eq!(updated.items()[0].reason, "新");
    }

    #[test]
    fn a_batch_stays_in_the_list_until_it_is_left() {
        use crate::dependencies::Progress;
        let rows =
            ["1", "2", "3"].map(|id| (item(id, InboxGroup::Action, true), Progress::Waiting));
        let batch = Batch {
            rows: rows.to_vec(),
            running: true,
            stopping: false,
        };
        let key = entries(rows.iter().map(|(item, _)| item.clone()).collect(), false)[0].key();
        // 合并到只剩一个、或一个不剩时,仍是同一行。
        for remaining in [&["3"][..], &["9"], &[]] {
            let items = remaining
                .iter()
                .map(|id| item(id, InboxGroup::Action, true))
                .chain([item("other", InboxGroup::Action, false)])
                .collect();
            let listed = keep_batch(entries(items, false), &batch);
            assert_eq!(listed.len(), 2);
            assert_eq!(listed[0].key(), key);
        }
    }
}
