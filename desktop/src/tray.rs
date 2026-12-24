//! 托盘:关闭窗口后仍能打开主窗口、启动或停止最近的项目。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use lilia_github_workspace::{
    LaunchTrayMenuNode, handle_launch_tray_event, launch_tray_menu_nodes,
};
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::{spawn_local, watch_effect};
use nana_ui::{MenuEntry, Tray, TraySupport, install_tray, take_menu_activations};
use tokio::sync::mpsc;

use crate::state::App;

const SHOW: u32 = 1;
const QUIT: u32 = 2;
const FIRST_PROJECT: u32 = 100;

static ENABLED: AtomicBool = AtomicBool::new(false);

/// 由 `main` 调用。测试里的窗口不该在桌面上留下图标。
pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

/// 菜单项编号从 `FIRST_PROJECT` 起,按显示顺序对应项目操作。
fn menu(nodes: &[LaunchTrayMenuNode]) -> (Vec<MenuEntry>, Vec<String>) {
    let mut entries = vec![MenuEntry::item(SHOW, "显示主窗口")];
    let mut projects = Vec::new();
    for node in nodes {
        entries.push(match node {
            LaunchTrayMenuNode::Separator => MenuEntry::Separator,
            LaunchTrayMenuNode::Item { id, label } => {
                projects.push(id.clone());
                MenuEntry::item(FIRST_PROJECT + projects.len() as u32 - 1, label.clone())
            }
        });
    }
    if !matches!(entries.last(), Some(MenuEntry::Separator)) {
        entries.push(MenuEntry::Separator);
    }
    entries.push(MenuEntry::item(QUIT, "退出"));
    (entries, projects)
}

impl App {
    pub fn start_tray(self) {
        if !ENABLED.load(Ordering::Relaxed) {
            return;
        }
        let (wake, mut chosen) = mpsc::unbounded_channel::<()>();
        let latest = Arc::new(AtomicU64::new(0));
        // 项目启动、停止或换了工作区,菜单都要跟着变。
        watch_effect(move || {
            self.launch_status.with(|_| ());
            self.settings.with(|_| ());
            let (wake, latest) = (wake.clone(), Arc::clone(&latest));
            let turn = latest.fetch_add(1, Ordering::Relaxed) + 1;
            spawn_local(async move {
                let nodes = self
                    .call_sync(|context| Ok(launch_tray_menu_nodes(&context)))
                    .await
                    .unwrap_or_default();
                // 读取期间又变过,由后来的那次更新菜单。
                if latest.load(Ordering::Relaxed) != turn {
                    return;
                }
                let (menu, projects) = menu(&nodes);
                self.tray_projects.set(projects);
                let support = install_tray(
                    &Tray {
                        tooltip: "Lilia GitHub".to_owned(),
                        icon_png: include_bytes!("../../src-tauri/icons/32x32.png").to_vec(),
                        menu,
                        primary: Some(SHOW),
                        double_click: Some(SHOW),
                        ..Tray::default()
                    },
                    move || {
                        let _ = wake.send(());
                    },
                );
                self.in_tray.set(support != TraySupport::Unavailable);
            });
        });
        spawn_local(async move {
            while chosen.recv().await.is_some() {
                for id in take_menu_activations() {
                    self.tray_chosen(id);
                }
            }
        });
    }

    fn tray_chosen(self, id: u32) {
        match id {
            SHOW => self.show_window(),
            QUIT => self.quit(),
            _ => {
                let project = id.checked_sub(FIRST_PROJECT).and_then(|index| {
                    self.tray_projects
                        .with_untracked(|projects| projects.get(index as usize).cloned())
                });
                if let Some(project) = project {
                    self.toggle_project(project);
                }
            }
        }
    }

    fn toggle_project(self, id: String) {
        spawn_local(async move {
            let result = self
                .call(move |context| async move { handle_launch_tray_event(context, &id).await })
                .await;
            if let Err(message) = result {
                // 窗口可能藏着,失败必须看得见。
                self.show_window();
                self.notify(StatusTone::Danger, "快速启动失败", message);
            }
        });
    }

    pub fn show_window(self) {
        if let Some(window) = self.window() {
            spawn_local(async move {
                let _ = window.set_visible(true).await;
                let _ = window.set_minimized(false).await;
                let _ = window.focus().await;
            });
        }
    }

    pub fn hide_window(self) {
        if let Some(window) = self.window() {
            spawn_local(async move {
                let _ = window.set_visible(false).await;
            });
        }
    }

    fn quit(self) {
        self.quitting.set(true);
        if let Some(window) = self.window() {
            spawn_local(async move {
                let _ = window.close().await;
            });
        }
    }

    /// 托盘还在时,关闭窗口只是收起来。
    pub fn closes_to_tray(self) -> bool {
        self.in_tray.get_untracked() && !self.quitting.get_untracked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_entries_keep_the_order_they_are_routed_by() {
        let item = |id: &str| LaunchTrayMenuNode::Item {
            id: id.to_owned(),
            label: id.to_owned(),
        };
        let (entries, projects) = menu(&[
            LaunchTrayMenuNode::Separator,
            item("stop:a"),
            item("start:0"),
        ]);
        assert_eq!(projects, ["stop:a", "start:0"]);
        let ids: Vec<_> = entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(ids, [SHOW, FIRST_PROJECT, FIRST_PROJECT + 1, QUIT]);
    }
}
