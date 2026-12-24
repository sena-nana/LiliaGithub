//! 依赖更新:从标题里认出版本,以及一个接一个地合并。

use lilia_github_contracts::checkouts::PullMergeAttempt;
use lilia_github_contracts::inbox::{InboxItem, InboxTarget};
use lilia_github_workspace::workspace::checkouts;
use nana_ui::runtime::StatusTone;
use nana_ui::runtime::view::spawn_local;

use crate::inbox::Entry;
use crate::state::{App, Route};

/// 依赖名,以及「旧版本 → 新版本」。认不出来时整个标题就是名字。
pub fn parse_title(title: &str) -> (String, String) {
    parse(title).unwrap_or_else(|| (title.to_owned(), String::new()))
}

fn parse(title: &str) -> Option<(String, String)> {
    // 去掉「chore(deps): 」这类前缀。
    let subject = match title.split_once(": ") {
        Some((prefix, rest)) if !prefix.contains(' ') => rest,
        _ => title,
    };
    let (verb, rest) = subject.split_once(' ')?;
    if !["bump", "update", "upgrade"].contains(&verb.to_lowercase().as_str()) {
        return None;
    }
    let rest = rest.strip_prefix("dependency ").unwrap_or(rest);
    let version = |text: &str| {
        text.split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    if let Some((name, versions)) = rest.split_once(" from ") {
        let (from, to) = versions.split_once(" to ")?;
        return (!name.contains(' ')).then(|| {
            (
                name.to_owned(),
                format!("{} → {}", version(from), version(to)),
            )
        });
    }
    let (name, to) = rest.split_once(" to ")?;
    (!name.contains(' ')).then(|| (name.to_owned(), version(to)))
}

#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Waiting,
    Merging,
    Merged,
    Skipped {
        conflict: bool,
        reason: String,
    },
    /// 停止之后没有再处理。
    Left,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    pub rows: Vec<(InboxItem, Progress)>,
    pub running: bool,
    pub stopping: bool,
}

impl Batch {
    pub fn merged(&self) -> usize {
        self.rows
            .iter()
            .filter(|(_, progress)| *progress == Progress::Merged)
            .count()
    }

    pub fn skipped(&self) -> usize {
        self.rows
            .iter()
            .filter(|(_, progress)| matches!(progress, Progress::Skipped { .. }))
            .count()
    }

    /// 正在处理第几个。
    pub fn position(&self) -> usize {
        self.rows
            .iter()
            .filter(|(_, progress)| *progress != Progress::Waiting)
            .count()
    }

    pub fn holds(&self, id: &str) -> bool {
        self.rows.iter().any(|(item, _)| item.id == id)
    }
}

impl App {
    /// 按顺序合并。前一个合并后,后面的可能产生冲突,那时跳过。
    pub fn merge_dependencies(self, items: Vec<InboxItem>) {
        if items.is_empty()
            || self
                .batch
                .with_untracked(|batch| batch.as_ref().is_some_and(|batch| batch.running))
        {
            return;
        }
        let targets: Vec<_> = items
            .iter()
            .map(|item| {
                let InboxTarget::PullRequest { full_name, number } = &item.target else {
                    return None;
                };
                let sha = item.pull_request.as_ref()?.head_sha.clone();
                Some((full_name.clone(), *number, sha))
            })
            .collect();
        self.batch.set(Some(Batch {
            rows: items
                .into_iter()
                .map(|item| (item, Progress::Waiting))
                .collect(),
            running: true,
            stopping: false,
        }));
        spawn_local(async move {
            for (index, target) in targets.into_iter().enumerate() {
                let stopping = self
                    .batch
                    .with_untracked(|batch| batch.as_ref().is_none_or(|batch| batch.stopping));
                if stopping {
                    break;
                }
                let Some((full_name, number, sha)) = target else {
                    continue;
                };
                self.set_progress(index, Progress::Merging);
                let result = self
                    .call(move |context| {
                        checkouts::dependency_merge(context, full_name, number, sha)
                    })
                    .await;
                match result {
                    Ok(PullMergeAttempt::Merged) => self.set_progress(index, Progress::Merged),
                    Ok(PullMergeAttempt::Skipped { conflict, reason }) => {
                        let reason = crate::state::error_text(reason);
                        self.set_progress(index, Progress::Skipped { conflict, reason });
                    }
                    Err(message) => {
                        self.set_progress(index, Progress::Left);
                        self.notify(StatusTone::Danger, "合并中断", message);
                        break;
                    }
                }
            }
            self.batch.update(|batch| {
                let Some(batch) = batch else { return };
                batch.running = false;
                for (_, progress) in &mut batch.rows {
                    if matches!(progress, Progress::Waiting) {
                        *progress = Progress::Left;
                    }
                }
            });
            self.refresh_tick.update(|tick| *tick += 1);
            self.load_inbox(None);
            // 正看着结果时不用再说一遍。
            let watching = self.route.get_untracked() == Route::Inbox
                && self
                    .inbox_shown
                    .with_untracked(|shown| matches!(shown, Some(Entry::Dependencies(_))));
            let counts = self
                .batch
                .with_untracked(|batch| batch.as_ref().map(|it| (it.merged(), it.skipped())));
            if let Some((merged, skipped)) = counts.filter(|_| !watching) {
                self.notify(
                    if skipped > 0 {
                        StatusTone::Warning
                    } else {
                        StatusTone::Success
                    },
                    format!("合并了 {merged} 个依赖更新"),
                    if skipped > 0 {
                        format!("跳过 {skipped} 个,留在收件箱里。")
                    } else {
                        String::new()
                    },
                );
            }
        });
    }

    /// 当前这个合并完就停下。
    pub fn stop_dependencies(self) {
        self.batch.update(|batch| {
            if let Some(batch) = batch {
                batch.stopping = true;
            }
        });
    }

    fn set_progress(self, index: usize, progress: Progress) {
        self.batch.update(|batch| {
            if let Some((_, current)) = batch.as_mut().and_then(|batch| batch.rows.get_mut(index)) {
                *current = progress;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::parse_title;

    #[test]
    fn versions_are_recognised_in_the_titles_bots_write() {
        for (title, name, versions) in [
            ("Bump semver from 7.8.0 to 7.8.6", "semver", "7.8.0 → 7.8.6"),
            (
                "chore(deps): bump @types/node from 20.1.0 to 22.0.0 in /web",
                "@types/node",
                "20.1.0 → 22.0.0",
            ),
            ("Update dependency vite to v6", "vite", "v6"),
            (
                "Bump the npm group with 3 updates",
                "Bump the npm group with 3 updates",
                "",
            ),
            ("Lock file maintenance", "Lock file maintenance", ""),
        ] {
            assert_eq!(parse_title(title), (name.to_owned(), versions.to_owned()));
        }
    }
}
