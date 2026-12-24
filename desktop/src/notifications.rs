//! 系统通知:收件箱有新事项而窗口不在前台时弹出,点击后打开对应事项。
//! 哪些算新事项由后端判断。

use std::sync::atomic::{AtomicBool, Ordering};

use lilia_github_contracts::inbox::{InboxItem, InboxNotifications, InboxTarget};
use lilia_github_workspace::runtime::WorkspaceContext;
use lilia_github_workspace::workspace::inbox as backend;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::spawn_local;
use nana_ui::{NotificationEvent, NotificationHost, NotificationRequest};
use tokio::sync::mpsc;

use crate::inbox::{Entry, entries, locate};
use crate::state::{App, Route};

/// 多件事合成的那条通知。单件事用事项自己的编号。
const SUMMARY: &str = "inbox";

static ENABLED: AtomicBool = AtomicBool::new(false);

/// 由 `main` 调用。测试里的窗口不该打扰桌面。
pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

/// 标题与正文。
fn message(items: &[InboxItem]) -> (String, String) {
    if let [item] = items {
        let number = match item.target {
            InboxTarget::PullRequest { number, .. } | InboxTarget::Issue { number, .. } => {
                format!(" #{number}")
            }
            _ => String::new(),
        };
        let body = format!("{}{number} · {}", item.repository, item.reason);
        return (item.title.clone(), body);
    }
    let titles: Vec<_> = items.iter().take(2).map(|item| &*item.title).collect();
    let more = if items.len() > 2 { " 等" } else { "" };
    (
        format!("{} 件新事项需要处理", items.len()),
        format!("{}{more}", titles.join("、")),
    )
}

impl App {
    pub fn start_notifications(self) {
        spawn_local(async move {
            if let Ok(settings) = self.call_sync(backend::inbox_get_notifications).await {
                self.notifications.set(settings);
            }
        });
        if !ENABLED.load(Ordering::Relaxed) {
            return;
        }
        let (wake, mut activity) = mpsc::unbounded_channel::<()>();
        let host = NotificationHost::new();
        host.set_wake(move || {
            let _ = wake.send(());
        });
        spawn_local(async move {
            let probe = host.clone();
            let available = self
                .call_sync(move |_| Ok(probe.support().is_available()))
                .await;
            if available != Ok(true) {
                return;
            }
            self.notifier.set(Some(host.clone()));
            while activity.recv().await.is_some() {
                for event in host.take_events() {
                    if let NotificationEvent::Activated { id, .. } = event {
                        self.open_notification(&id);
                    }
                }
            }
        });
    }

    /// 退出后再点通知打不开任何东西,所以一并撤下。
    pub fn clear_notifications(self) {
        if let Some(host) = self.notifier.get_untracked() {
            let _ = host.clear();
        }
    }

    pub fn announce(self, items: Vec<InboxItem>) {
        let Some(host) = self.notifier.get_untracked() else {
            return;
        };
        if self.focused.get_untracked() || items.is_empty() {
            return;
        }
        let tag = match &*items {
            [item] => item.id.clone(),
            _ => SUMMARY.to_owned(),
        };
        let (title, body) = message(&items);
        self.announced.update(|announced| {
            announced.extend(items.into_iter().map(|item| (item.id.clone(), item)));
        });
        // 弹不出来时清单里仍然有这些事项。
        drop(self.call_sync(move |_| {
            host.present(NotificationRequest::new(title, body).tag(tag))
                .map_err(|error| error.to_string())
        }));
    }

    fn open_notification(self, id: &str) {
        self.show_window();
        self.route.set(Route::Inbox);
        if id == SUMMARY {
            return;
        }
        // 已经离开清单的事项仍按通知时的样子打开。
        let entry = locate(&entries(self.inbox(), false), id).or_else(|| {
            self.announced
                .with_untracked(|announced| announced.get(id).cloned())
                .map(|item| Entry::Single(Box::new(item)))
        });
        if entry.is_some() {
            self.inbox_shown.set(entry);
        }
    }

    pub fn set_notifications(self, enabled: bool) {
        self.change_notifications(move |context| {
            backend::inbox_set_notifications(context, enabled)
        });
    }

    pub fn mute_notifications(self, full_name: String, muted: bool) {
        self.change_notifications(move |context| {
            backend::inbox_mute_notifications(context, full_name, muted)
        });
    }

    fn change_notifications(
        self,
        change: impl FnOnce(WorkspaceContext) -> Result<InboxNotifications, String> + Send + 'static,
    ) {
        spawn_local(async move {
            match self.call_sync(change).await {
                Ok(settings) => self.notifications.set(settings),
                Err(message) => {
                    // 让开关回到实际的状态。
                    self.notifications.update(|_| {});
                    self.notify(StatusTone::Danger, "通知设置未保存", message);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lilia_github_contracts::inbox::{InboxAction, InboxGroup};

    #[test]
    fn several_items_share_one_message() {
        let item = |title: &str, target| InboxItem {
            id: title.to_owned(),
            version: String::new(),
            group: InboxGroup::Action,
            action: InboxAction::Review,
            title: title.to_owned(),
            reason: "等你审查".to_owned(),
            repository: "me/app".to_owned(),
            timestamp: 0,
            target,
            pull_request: None,
            dependency_update: false,
            handoff: None,
            hidden: false,
        };
        let pull = |title| {
            item(
                title,
                InboxTarget::PullRequest {
                    full_name: "me/app".to_owned(),
                    number: 7,
                },
            )
        };
        let text = |items: &[InboxItem]| {
            let (title, body) = message(items);
            format!("{title}|{body}")
        };
        assert_eq!(text(&[pull("甲")]), "甲|me/app #7 · 等你审查");
        assert_eq!(text(&[pull("甲"), pull("乙")]), "2 件新事项需要处理|甲、乙");
        assert_eq!(
            text(&[pull("甲"), pull("乙"), pull("丙")]),
            "3 件新事项需要处理|甲、乙 等"
        );
    }
}
